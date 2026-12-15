//! Win32 ownership: one UI thread owns the HWND and boxed callback state.
//! No RefCell borrow crosses a Win32 call that can re-enter the window procedure.
use super::*;
#[path = "ime.rs"]
mod ime;
#[path = "keyboard.rs"]
mod keyboard;
#[path = "pointer.rs"]
mod pointer;
use crate::ime::key::KeyOwner;
use crate::input::windows::Kind as InputKind;
use std::{
    cell::RefCell,
    marker::PhantomData,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::null,
    ptr::null_mut,
    rc::Rc,
    sync::{Arc, OnceLock},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
        System::{LibraryLoader::GetModuleHandleW, Registry::*, Threading::*},
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            HiDpi::*,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const CLASS: *const u16 = w!("Ptyra.NativeWindow");

fn system_dark_title_bar() -> bool {
    let mut light = 1u32;
    let mut bytes = std::mem::size_of_val(&light) as u32;
    let mut contrast = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: 唯讀固定 registry DWORD 及系統設定；同步寫入有界 stack buffers，無保留指標。
    unsafe {
        let theme = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut light as *mut u32).cast(),
            &mut bytes,
        );
        let accessible = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            (&mut contrast as *mut HIGHCONTRASTW).cast(),
            0,
        );
        dark_title_bar(
            (theme == ERROR_SUCCESS).then_some(light),
            (accessible != 0).then_some(contrast.dwFlags & HCF_HIGHCONTRASTON != 0),
        )
    }
}

fn apply_theme(hwnd: HWND) {
    let dark = i32::from(system_dark_title_bar());
    // SAFETY: 呼叫者提供同 thread 嘅有效 HWND；DWM 同步讀取一個 BOOL，無保留指標。
    let result = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            std::mem::size_of_val(&dark) as u32,
        )
    };
    if result < 0 {
        // 外觀功能不可用時保留原生視窗，唔阻止 Shell 啟動。
        eprintln!(
            "Ptyra: Windows title bar theme unavailable (0x{:08X})",
            result as u32
        );
    }
}

struct DpiGuard(DPI_AWARENESS_CONTEXT);
impl DpiGuard {
    fn enter() -> io::Result<Self> {
        // Only this thread is changed, then restored; no system/process setting is written.
        let old =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        if old.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(old))
        }
    }
}
impl Drop for DpiGuard {
    fn drop(&mut self) {
        // SAFETY: old is a context returned by the same thread's successful setter.
        unsafe {
            SetThreadDpiAwarenessContext(self.0);
        }
    }
}

#[derive(Clone)]
pub struct WindowWake(Arc<OwnedHandle>);
impl WindowWake {
    pub fn wake(&self) -> io::Result<()> {
        // SAFETY: Arc keeps the event handle alive, including during a concurrent wait.
        if unsafe { SetEvent(self.0.as_raw_handle()) } == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

struct NativeState {
    hwnd: HWND,
    model: WindowState,
    error: Option<io::Error>,
    dpi: u32,
    dead_layout: Option<windows_sys::Win32::UI::Input::KeyboardAndMouse::HKL>,
    ime: crate::ime::windows::Source,
    pointer_buttons: u8,
}

/// Thread-bound window adapter. Close requests are delivered before explicit destruction.
pub struct NativeWindow {
    state: Box<RefCell<NativeState>>,
    wake: WindowWake,
    _thread: PhantomData<Rc<()>>,
}

impl NativeWindow {
    pub fn new(window: WindowId, tab: TabId, logical: WindowSize) -> io::Result<Self> {
        let _dpi = DpiGuard::enter()?;
        // SAFETY: static UTF-16 strings and callback live for the process lifetime.
        unsafe {
            static CLASS_RESULT: OnceLock<Result<u16, u32>> = OnceLock::new();
            let class = CLASS_RESULT.get_or_init(|| {
                let instance = GetModuleHandleW(null());
                // 固定資源 ID 1 由本程式提供，系統擁有共享圖示，毋須 DestroyIcon。
                let icon = LoadIconW(instance, std::ptr::without_provenance(1));
                if icon.is_null() {
                    return Err(GetLastError());
                }
                let definition = WNDCLASSW {
                    style: CS_OWNDC,
                    lpfnWndProc: Some(window_proc),
                    hInstance: instance,
                    hIcon: icon,
                    lpszClassName: CLASS,
                    hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                    ..std::mem::zeroed()
                };
                let atom = RegisterClassW(&definition);
                if atom == 0 {
                    Err(GetLastError())
                } else {
                    Ok(atom)
                }
            });
            if let Err(error) = class {
                return Err(io::Error::from_raw_os_error(*error as i32));
            }
            let handle = CreateEventW(null(), 0, 0, null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let wake = WindowWake(Arc::new(OwnedHandle::from_raw_handle(handle)));
            let mut state = Box::new(RefCell::new(NativeState {
                hwnd: null_mut(),
                model: WindowState::new(window, tab),
                error: None,
                dpi: 96,
                dead_layout: None,
                ime: Default::default(),
                pointer_buttons: 0,
            }));
            let hwnd = CreateWindowExW(
                0,
                CLASS,
                w!("Ptyra"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                100,
                100,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                (&mut *state as *mut RefCell<NativeState>).cast(),
            );
            if hwnd.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut native = Self {
                state,
                wake,
                _thread: PhantomData,
            };
            apply_theme(hwnd);
            let dpi = GetDpiForWindow(hwnd);
            native.state.borrow_mut().dpi = dpi;
            let width = logical
                .width()
                .checked_mul(dpi)
                .and_then(|n| n.checked_add(95))
                .map(|n| n / 96)
                .ok_or(io::ErrorKind::InvalidInput)?;
            let height = logical
                .height()
                .checked_mul(dpi)
                .and_then(|n| n.checked_add(95))
                .map(|n| n / 96)
                .ok_or(io::ErrorKind::InvalidInput)?;
            Geometry::new(width, height, dpi, false)?;
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: width as i32,
                bottom: height as i32,
            };
            if AdjustWindowRectExForDpi(&mut rect, WS_OVERLAPPEDWINDOW, 0, 0, dpi) == 0
                || SetWindowPos(
                    hwnd,
                    null_mut(),
                    0,
                    0,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            sync_geometry(hwnd, &native.state);
            native.check_error()?;
            Ok(native)
        }
    }

    pub fn wake_handle(&self) -> WindowWake {
        self.wake.clone()
    }
    pub fn geometry(&self) -> Geometry {
        self.state.borrow().model.geometry()
    }
    pub fn select_tab(&mut self, tab: TabId) {
        if self.state.borrow().model.tab != tab {
            ime::cancel(&self.state);
            clear_keyboard(&self.state);
        }
        self.state.borrow_mut().model.select_tab(tab);
    }

    pub(crate) fn keyboard_focus(&self) -> std::cell::Ref<'_, crate::input::KeyboardFocus> {
        std::cell::Ref::map(self.state.borrow(), |state| &state.model.focus)
    }

    pub(crate) fn cancel_ime(&self) {
        ime::cancel(&self.state);
    }

    pub(crate) fn discard_dead_key(&self) {
        clear_keyboard(&self.state);
    }

    pub fn show(&mut self) -> io::Result<()> {
        let _dpi = DpiGuard::enter()?;
        let hwnd = self.live_hwnd()?;
        // SAFETY: live thread-owned window; no state borrow is held across callbacks.
        unsafe {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        self.check_error()
    }

    pub(crate) fn live_hwnd(&self) -> io::Result<HWND> {
        let hwnd = self.state.borrow().hwnd;
        if hwnd.is_null() {
            Err(io::ErrorKind::BrokenPipe.into())
        } else {
            Ok(hwnd)
        }
    }

    fn check_error(&mut self) -> io::Result<()> {
        // Keep failures latched: the caller must dispose of an inconsistent adapter.
        match &self.state.borrow().error {
            Some(error) => Err(io::Error::new(error.kind(), error.to_string())),
            None => Ok(()),
        }
    }

    /// Dispatch at most 64 queued messages per turn so callers can service other work.
    pub fn poll_event(&mut self) -> io::Result<Option<WindowEvent>> {
        let _dpi = DpiGuard::enter()?;
        self.check_error()?;
        if let Some(event) = self.state.borrow_mut().model.pop_event() {
            return Ok(Some(event));
        }
        // SAFETY: MSG is initialized; dispatch occurs on the owning UI thread.
        unsafe {
            for _ in 0..64 {
                let mut message: MSG = std::mem::zeroed();
                if PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) == 0 {
                    // PeekMessage can dispatch sent messages even when it returns zero.
                    self.check_error()?;
                    return Ok(self.state.borrow_mut().model.pop_event());
                }
                if message.message == WM_QUIT {
                    record(&self.state, Message::Close);
                } else {
                    // Our key adapter calls ToUnicodeEx once; translating again duplicates text/dead keys.
                    if message.hwnd != self.state.borrow().hwnd
                        || matches!(message.wParam, 0xe5 | 0xe7) // VK_PROCESSKEY / VK_PACKET
                        || !matches!(
                            message.message,
                            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP
                        )
                    {
                        TranslateMessage(&message);
                    }
                    DispatchMessageW(&message);
                }
                self.check_error()?;
                if let Some(event) = self.state.borrow_mut().model.pop_event() {
                    return Ok(Some(event));
                }
            }
        }
        Ok(Some(self.wake_event()))
    }

    fn wake_event(&self) -> WindowEvent {
        WindowEvent {
            window: self.state.borrow().model.window,
            kind: EventKind::Wake,
        }
    }

    pub fn wait_event(&mut self) -> io::Result<WindowEvent> {
        self.wait_event_timeout(INFINITE)
    }

    /// A finite timeout is for an outstanding runtime deadline, never idle polling.
    pub fn wait_event_timeout(&mut self, milliseconds: u32) -> io::Result<WindowEvent> {
        let start = std::time::Instant::now();
        loop {
            if let Some(event) = self.poll_event()? {
                return Ok(event);
            }
            self.live_hwnd()?;
            let handle = self.wake.0.as_raw_handle();
            let remaining = if milliseconds == INFINITE {
                INFINITE
            } else {
                milliseconds
                    .saturating_sub(start.elapsed().as_millis().min(u128::from(u32::MAX)) as u32)
            };
            // SAFETY: owned event remains live for the whole wait.
            let result = unsafe {
                MsgWaitForMultipleObjectsEx(1, &handle, remaining, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
            };
            match result {
                WAIT_OBJECT_0 | WAIT_TIMEOUT => return Ok(self.wake_event()),
                WAIT_FAILED => return Err(io::Error::last_os_error()),
                _ => {}
            }
        }
    }

    pub fn set_title(&mut self, title: &str) -> io::Result<()> {
        if title.len() > 256 || title.chars().any(char::is_control) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let text: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
        // SAFETY: owned UI-thread HWND and a bounded, NUL-terminated buffer, not retained.
        if unsafe { SetWindowTextW(self.live_hwnd()?, text.as_ptr()) } == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub fn close(&mut self) -> io::Result<()> {
        ime::cancel(&self.state);
        clear_keyboard(&self.state);
        let hwnd = self.state.borrow().hwnd;
        // SAFETY: destruction and WM_NCDESTROY complete before boxed state is freed.
        if !hwnd.is_null() && unsafe { DestroyWindow(hwnd) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for NativeWindow {
    fn drop(&mut self) {
        if self.close().is_err() {
            // A surviving HWND must never retain a pointer into freed callback state.
            let hwnd = self.state.borrow().hwnd;
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
        }
    }
}

fn record(state: &RefCell<NativeState>, message: Message) {
    let mut state = state.borrow_mut();
    if state.error.is_none()
        && let Err(error) = state.model.apply(message)
    {
        state.model.focus.clear();
        state.error = Some(error);
    }
}

fn clear_keyboard(state: &RefCell<NativeState>) {
    let layout = state.borrow_mut().dead_layout.take();
    if let Some(layout) = layout {
        keyboard::clear_dead(layout);
    }
}

fn fail(state: &RefCell<NativeState>, error: io::Error) {
    let mut state = state.borrow_mut();
    state.model.focus.clear();
    state.error.get_or_insert(error);
}

fn sync_geometry(hwnd: HWND, state: &RefCell<NativeState>) {
    // SAFETY: callback/method supplies a live HWND and writable stack RECT.
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        if GetClientRect(hwnd, &mut rect) == 0 {
            fail(state, io::Error::last_os_error());
            return;
        }
        let dpi = state.borrow().dpi;
        let minimized = IsIconic(hwnd) != 0;
        if minimized {
            ime::cancel(state);
            clear_keyboard(state);
        }
        record(
            state,
            Message::Geometry {
                width: rect.right as u32,
                height: rect.bottom as u32,
                dpi,
                minimized,
            },
        );
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Win32 supplies CREATESTRUCTW/RECT for these synchronous messages.
    // USERDATA points to a stable Box until WM_NCDESTROY, always on the owner thread.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lp as *const CREATESTRUCTW);
            let pointer = create.lpCreateParams as *const RefCell<NativeState>;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, pointer as isize);
            (*pointer).borrow_mut().hwnd = hwnd;
        }
        let pointer = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<NativeState>;
        if pointer.is_null() {
            return DefWindowProcW(hwnd, message, wp, lp);
        }
        let state = &*pointer;
        if let Some(result) = ime::handle(hwnd, state, message, wp, lp) {
            return result;
        }
        if pointer::handle(hwnd, state, message, wp, lp) {
            return 0;
        }
        match message {
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOMPOSITIONCHANGED => apply_theme(hwnd),
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => {
                // Unicode input methods use VK_PACKET -> TranslateMessage -> WM_CHAR.
                if wp == windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_PACKET as usize {
                    return 0;
                }
                // Preserve native window-management shortcuts, including Alt+F4 and Alt+Space.
                if matches!(message, WM_SYSKEYDOWN | WM_SYSKEYUP) && matches!(wp, 0x73 | 0x20) {
                    return DefWindowProcW(hwnd, message, wp, lp);
                }
                if state.borrow().model.focus.target().is_none() {
                    return 0;
                }
                let ime = state.borrow().ime.active();
                match keyboard::read(wp, lp, matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN), ime) {
                    Ok((key, dead, layout)) => {
                        if let Some(dead) = dead {
                            state.borrow_mut().dead_layout = dead.then_some(layout);
                        }
                        record(state, Message::Input(InputKind::Key(key)));
                    }
                    Err(error) => fail(state, error),
                }
                return 0;
            }
            WM_CHAR | WM_SYSCHAR => {
                if let Ok(unit) = u16::try_from(wp) {
                    let owner = if state.borrow().ime.active() {
                        KeyOwner::Ime
                    } else {
                        KeyOwner::Terminal
                    };
                    record(
                        state,
                        Message::Input(InputKind::Text {
                            unit,
                            repeats: (lp as u16).max(1),
                            alt: message == WM_SYSCHAR,
                            owner,
                        }),
                    );
                } else {
                    fail(state, io::ErrorKind::InvalidData.into());
                }
                return 0;
            }
            WM_UNICHAR => {
                if wp == 0xffff {
                    return 1;
                }
                if let Some(ch) = u32::try_from(wp).ok().and_then(char::from_u32) {
                    let owner = if state.borrow().ime.active() {
                        KeyOwner::Ime
                    } else {
                        KeyOwner::Terminal
                    };
                    for unit in ch.encode_utf16(&mut [0; 2]) {
                        record(
                            state,
                            Message::Input(InputKind::Text {
                                unit: *unit,
                                repeats: (lp as u16).max(1),
                                alt: false,
                                owner,
                            }),
                        );
                    }
                } else {
                    fail(state, io::ErrorKind::InvalidData.into());
                }
                return 0;
            }
            WM_DEADCHAR | WM_SYSDEADCHAR => return 0,
            WM_INPUTLANGCHANGE => {
                ime::cancel(state);
                clear_keyboard(state);
                record(state, Message::InputReset);
            }
            WM_CLOSE => {
                ime::cancel(state);
                clear_keyboard(state);
                record(state, Message::Close);
                return 0;
            }
            WM_SETFOCUS => record(state, Message::Focus(true)),
            WM_KILLFOCUS => {
                clear_keyboard(state);
                ime::cancel(state);
                record(state, Message::Focus(false));
            }
            WM_SIZE => sync_geometry(hwnd, state),
            WM_DPICHANGED => {
                let dpi = (wp & 0xffff) as u32;
                if lp == 0 || !(1..=960).contains(&dpi) {
                    fail(state, io::ErrorKind::InvalidInput.into());
                    return 0;
                }
                let rect = *(lp as *const RECT);
                let width = rect.right.checked_sub(rect.left);
                let height = rect.bottom.checked_sub(rect.top);
                match (width, height) {
                    (Some(width), Some(height))
                        if width > 0
                            && height > 0
                            && u64::from(width as u32) * u64::from(height as u32) <= MAX_PIXELS =>
                    {
                        state.borrow_mut().dpi = dpi;
                        if SetWindowPos(
                            hwnd,
                            null_mut(),
                            rect.left,
                            rect.top,
                            width,
                            height,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        ) == 0
                        {
                            fail(state, io::Error::last_os_error());
                        }
                        sync_geometry(hwnd, state);
                    }
                    _ => fail(state, io::ErrorKind::InvalidInput.into()),
                }
                return 0;
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                state.borrow_mut().hwnd = null_mut();
                record(state, Message::Destroyed);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, message, wp, lp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::StationsAndDesktops::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};

    fn verify_title_bar(window: &NativeWindow) {
        use windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute;
        let hwnd = window.live_hwnd().unwrap();
        let expected = i32::from(system_dark_title_bar());
        // SAFETY: fixture 自己嘅 HWND，同步讀寫固定 BOOL；只改呢個視窗，唔改系統設定。
        unsafe {
            assert_ne!(GetClassLongPtrW(hwnd, GCLP_HICON), 0);
            let read = || {
                let mut dark = -1i32;
                assert!(
                    DwmGetWindowAttribute(
                        hwnd,
                        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                        (&mut dark as *mut i32).cast(),
                        std::mem::size_of_val(&dark) as u32,
                    ) >= 0
                );
                dark
            };
            assert_eq!(read(), expected);
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            assert_eq!(style as u32 & WS_OVERLAPPEDWINDOW, WS_OVERLAPPEDWINDOW);
            let geometry = window.geometry();
            for message in [WM_SETTINGCHANGE, WM_THEMECHANGED, WM_DWMCOMPOSITIONCHANGED] {
                let opposite = 1 - expected;
                assert!(
                    DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                        (&opposite as *const i32).cast(),
                        std::mem::size_of_val(&opposite) as u32,
                    ) >= 0
                );
                assert_eq!(read(), opposite);
                SendMessageW(hwnd, message, 0, 0);
                assert_eq!(read(), expected);
                assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE), style);
                assert_eq!(window.geometry(), geometry);
            }
        }
    }

    fn drain(window: &mut NativeWindow) -> Vec<WindowEvent> {
        let mut events = Vec::new();
        for _ in 0..1024 {
            match window.poll_event().unwrap() {
                Some(event) => events.push(event),
                None => return events,
            }
        }
        panic!("native event queue did not settle");
    }

    #[test]
    fn windows_native_window_headless() {
        // SAFETY: test-local desktop, never switched onto the display. Restore the
        // borrowed original only after all test windows and worker threads are gone.
        unsafe {
            let original = GetThreadDesktop(GetCurrentThreadId());
            let name: Vec<u16> = format!(
                "Ptyra.Test.{}.{}\0",
                GetCurrentProcessId(),
                GetCurrentThreadId()
            )
            .encode_utf16()
            .collect();
            let desktop = CreateDesktopW(
                name.as_ptr(),
                null(),
                null(),
                0,
                DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS,
                null(),
            );
            assert!(!desktop.is_null(), "{}", io::Error::last_os_error());
            let result = std::panic::catch_unwind(|| {
                assert_ne!(
                    SetThreadDesktop(desktop),
                    0,
                    "{}",
                    io::Error::last_os_error()
                );
                let mut input: i32 = 1;
                assert_ne!(
                    GetUserObjectInformationW(
                        desktop,
                        UOI_IO,
                        (&mut input as *mut i32).cast(),
                        std::mem::size_of_val(&input) as u32,
                        null_mut()
                    ),
                    0
                );
                assert_eq!(input, 0, "headless desktop must not receive user input");
                exercise_native_window();
            });
            let restored = SetThreadDesktop(original);
            let closed = CloseDesktop(desktop);
            assert_ne!(restored, 0, "failed to restore test thread desktop");
            assert_ne!(
                closed,
                0,
                "failed to release headless desktop: {}",
                io::Error::last_os_error()
            );
            if let Err(error) = result {
                std::panic::resume_unwind(error);
            }
        }
    }

    #[test]
    #[ignore = "requires an interactive Windows desktop; creates and moves native windows"]
    fn windows_native_window_lifecycle() {
        exercise_native_window();
    }

    #[test]
    #[ignore = "requires an interactive Windows desktop; previews two title bars for 60 seconds"]
    fn windows_native_title_bar_preview() {
        let mut windows = Vec::new();
        for (index, title) in ["Ptyra — 原有淺色標題列", "Ptyra — 系統主題標題列"]
            .into_iter()
            .enumerate()
        {
            let mut window = NativeWindow::new(
                WindowId(index as u64 + 1),
                TabId(1),
                WindowSize::new(480, 240).unwrap(),
            )
            .unwrap();
            window.set_title(title).unwrap();
            let hwnd = window.live_hwnd().unwrap();
            // SAFETY: 只定位及設定 fixture 自己嘅 HWND，唔改系統主題或其他 app。
            unsafe {
                assert_ne!(
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        80 + index as i32 * 520,
                        100,
                        500,
                        280,
                        SWP_NOZORDER | SWP_NOACTIVATE
                    ),
                    0
                );
                if index == 0 {
                    let light = 0i32;
                    assert!(
                        DwmSetWindowAttribute(
                            hwnd,
                            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                            (&light as *const i32).cast(),
                            std::mem::size_of_val(&light) as u32
                        ) >= 0
                    );
                }
            }
            window.show().unwrap();
            windows.push(window);
        }
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            if windows.iter_mut().any(|window| {
                drain(window)
                    .iter()
                    .any(|event| matches!(event.kind, EventKind::Close | EventKind::Destroyed))
            }) {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    fn exercise_native_window() {
        // SAFETY: this probe touches only its own windows, on their creating thread.
        unsafe {
            let before = GetThreadDpiAwarenessContext();
            assert!(
                NativeWindow::new(
                    WindowId(9),
                    TabId(9),
                    WindowSize::new(i32::MAX as u32, 2).unwrap()
                )
                .is_err()
            );
            let mut window =
                NativeWindow::new(WindowId(1), TabId(1), WindowSize::new(640, 480).unwrap())
                    .unwrap();
            assert_ne!(
                AreDpiAwarenessContextsEqual(before, GetThreadDpiAwarenessContext()),
                0
            );
            let hwnd = window.live_hwnd().unwrap();
            verify_title_bar(&window);
            ime::exercise(&mut window);
            assert_ne!(
                AreDpiAwarenessContextsEqual(
                    GetWindowDpiAwarenessContext(hwnd),
                    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
                ),
                0
            );
            assert_eq!(window.geometry().logical_size(), Some((640.0, 480.0)));
            window.show().unwrap();
            assert_ne!(IsWindowVisible(hwnd), 0);
            drain(&mut window);

            let _dpi = DpiGuard::enter().unwrap();
            let mut old: RECT = std::mem::zeroed();
            assert_ne!(GetWindowRect(hwnd, &mut old), 0);
            assert_ne!(
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    old.left + 31,
                    old.top + 17,
                    700,
                    500,
                    SWP_NOZORDER | SWP_NOACTIVATE
                ),
                0
            );
            let mut moved: RECT = std::mem::zeroed();
            assert_ne!(GetWindowRect(hwnd, &mut moved), 0);
            assert_eq!(
                (
                    moved.left,
                    moved.top,
                    moved.right - moved.left,
                    moved.bottom - moved.top
                ),
                (old.left + 31, old.top + 17, 700, 500)
            );
            assert!(
                drain(&mut window)
                    .iter()
                    .any(|event| matches!(event.kind, EventKind::Geometry(_)))
            );
            SetFocus(hwnd);
            assert_eq!(GetFocus(), hwnd);
            let pending = window
                .state
                .borrow()
                .model
                .keyboard_focus()
                .route_key(30, true)
                .unwrap();
            ShowWindow(hwnd, SW_MINIMIZE);
            assert_ne!(IsIconic(hwnd), 0);
            assert_eq!(window.geometry().physical, None);
            assert!(
                window
                    .state
                    .borrow()
                    .model
                    .keyboard_focus()
                    .target()
                    .is_none()
            );
            ShowWindow(hwnd, SW_RESTORE);
            assert_eq!(IsIconic(hwnd), 0);
            assert!(window.geometry().physical.is_some());
            SetFocus(hwnd);
            assert!(
                !window
                    .state
                    .borrow()
                    .model
                    .keyboard_focus()
                    .matches(pending.target, &pending.focus_epoch)
            );
            drain(&mut window);

            // Synthetic DPI message exercises the real callback/suggested RECT path.
            let suggested = RECT {
                left: moved.left + 5,
                top: moved.top + 5,
                right: moved.left + 905,
                bottom: moved.top + 705,
            };
            SendMessageW(
                hwnd,
                WM_DPICHANGED,
                144 | (144 << 16),
                &suggested as *const RECT as isize,
            );
            assert_eq!(window.geometry().dpi, 144);
            let mut actual: RECT = std::mem::zeroed();
            assert_ne!(GetWindowRect(hwnd, &mut actual), 0);
            assert_eq!(
                (actual.left, actual.top, actual.right, actual.bottom),
                (
                    suggested.left,
                    suggested.top,
                    suggested.right,
                    suggested.bottom
                )
            );
            drain(&mut window);

            // A sent message can run inside PeekMessage without a queued MSG result.
            let address = hwnd as usize;
            let desktop = GetThreadDesktop(GetCurrentThreadId()) as usize;
            let sent_wake = window.wake_handle();
            let sender = std::thread::spawn(move || {
                let attached = SetThreadDesktop(desktop as HDESK);
                if attached != 0 {
                    std::thread::sleep(Duration::from_millis(50));
                    SendMessageW(address as HWND, WM_KILLFOCUS, 0, 0);
                }
                sent_wake.wake().unwrap();
                assert_ne!(attached, 0);
            });
            assert_eq!(window.wait_event().unwrap().kind, EventKind::Focus(false));
            sender.join().unwrap();
            assert_eq!(window.wait_event().unwrap().kind, EventKind::Wake);

            let wake = window.wake_handle();
            let start = Instant::now();
            let worker = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(150));
                wake.wake().unwrap();
            });
            let event = window.wait_event().unwrap();
            assert_eq!(event.kind, EventKind::Wake);
            assert!(start.elapsed() >= Duration::from_millis(100));
            assert!(start.elapsed() < Duration::from_secs(5));
            worker.join().unwrap();
            pointer::exercise(&mut window);
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
            assert_eq!(
                drain(&mut window)
                    .iter()
                    .filter(|event| event.kind == EventKind::Close)
                    .count(),
                1
            );
            let surviving_wake = window.wake_handle();
            window.close().unwrap();
            assert_eq!(IsWindow(hwnd), 0);
            assert_eq!(
                drain(&mut window).last().unwrap().kind,
                EventKind::Destroyed
            );
            window.close().unwrap();
            drop(window);
            surviving_wake.wake().unwrap();
            eprintln!(
                "PASS: native create/move/resize/focus/minimize/restore/DPI-message/wait/wake/close/destroy; DPI-monitor transition remains synthetic"
            );
        }
    }
}
