//! IMM32 Unicode bridge. Only this adapter touches the thread-owned input context.
use super::*;
use crate::ime::{
    MAX_IME_TEXT_BYTES,
    windows::{decode, preedit},
};
use windows_sys::Win32::UI::Input::Ime::*;

impl NativeWindow {
    pub(crate) fn position_candidate(&self, rect: crate::damage::Rect) -> bool {
        if !self.state.borrow().ime.active() {
            return false;
        }
        let (Ok(_dpi), Ok(hwnd)) = (DpiGuard::enter(), self.live_hwnd()) else {
            return false;
        };
        let Some(context) = Context::get(hwnd) else {
            return false;
        };
        let form = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_EXCLUDE,
            ptCurrentPos: POINT {
                x: rect.x,
                y: rect.y,
            },
            rcArea: RECT {
                left: rect.x,
                top: rect.y,
                right: rect.x.saturating_add_unsigned(rect.width),
                bottom: rect.y.saturating_add_unsigned(rect.height),
            },
        };
        // SAFETY: 同一 UI thread 暫借目前視窗嘅 HIMC，form 只供同步呼叫讀取，無跨回呼借用。
        unsafe { ImmSetCandidateWindow(context.1, &form) != 0 }
    }
}

struct Context(HWND, HIMC);
impl Context {
    fn get(hwnd: HWND) -> Option<Self> {
        // SAFETY: live UI-thread HWND; the borrowed HIMC is released on this thread.
        let context = unsafe { ImmGetContext(hwnd) };
        (!context.is_null()).then_some(Self(hwnd, context))
    }

    fn string(&self, kind: u32) -> io::Result<Vec<u16>> {
        // SAFETY: size query has no buffer; the subsequent write uses bounded aligned storage.
        let bytes = unsafe { ImmGetCompositionStringW(self.1, kind, null_mut(), 0) };
        let bytes = usize::try_from(bytes).map_err(|_| io::ErrorKind::InvalidData)?;
        if bytes > MAX_IME_TEXT_BYTES * 2 || bytes % 2 != 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut units = vec![0u16; bytes / 2];
        if bytes > 0 {
            let read = unsafe {
                ImmGetCompositionStringW(self.1, kind, units.as_mut_ptr().cast(), bytes as u32)
            };
            if read != bytes as i32 {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        Ok(units)
    }
}
impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: matching HWND/HIMC from ImmGetContext; neither handle is owned by Rust.
        unsafe {
            ImmReleaseContext(self.0, self.1);
        }
    }
}

pub(super) fn cancel(state: &RefCell<NativeState>) {
    let (hwnd, active) = {
        let mut state = state.borrow_mut();
        let active = state.ime.active();
        state.ime.cancel();
        (state.hwnd, active)
    };
    if active && !hwnd.is_null() {
        // Invalidate ownership before cancellation, which can synchronously send result callbacks.
        let cancelled = Context::get(hwnd).is_some_and(|context| unsafe {
            ImmNotifyIME(context.1, NI_COMPOSITIONSTR, CPS_CANCEL, 0) != 0
        });
        if !cancelled {
            record(state, Message::ImeRejected);
        }
    }
}

fn composition(hwnd: HWND, state: &RefCell<NativeState>, flags: u32) -> io::Result<()> {
    if !state.borrow().ime.active() {
        return Ok(());
    }
    let context = Context::get(hwnd).ok_or(io::ErrorKind::NotConnected)?;
    let result = (flags & GCS_RESULTSTR != 0)
        .then(|| context.string(GCS_RESULTSTR).and_then(|s| decode(&s)))
        .transpose()?;
    let composing = if flags & (GCS_COMPSTR | GCS_CURSORPOS | GCS_COMPATTR | GCS_COMPCLAUSE) != 0 {
        let units = context.string(GCS_COMPSTR)?;
        // SAFETY: GCS_CURSORPOS returns a UTF-16 code-unit offset, with no output buffer.
        let cursor = unsafe { ImmGetCompositionStringW(context.1, GCS_CURSORPOS, null_mut(), 0) };
        Some(preedit(&units, cursor)?)
    } else {
        None
    };
    drop(context);
    update(state, composing, result)
}

fn update(
    state: &RefCell<NativeState>,
    composing: Option<crate::ime::ImePreedit>,
    result: Option<String>,
) -> io::Result<()> {
    let event = {
        let NativeState { model, ime, .. } = &mut *state.borrow_mut();
        ime.update(&model.focus, composing, result)?
    };
    if let Some(event) = event {
        record(state, Message::Ime(event));
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn exercise(window: &mut NativeWindow) {
    let hwnd = window.live_hwnd().unwrap();
    while window.poll_event().unwrap().is_some() {}
    // SAFETY: messages target only this fixture HWND; no system keyboard or IME settings change.
    unsafe {
        SendMessageW(hwnd, WM_SETFOCUS, 0, 0);
    }
    while window.poll_event().unwrap().is_some() {}
    let mut routed = crate::ime::windows::State::default();
    unsafe {
        SendMessageW(hwnd, WM_IME_STARTCOMPOSITION, 0, 0);
    }
    let units: Vec<u16> = "倉頡𠀀".encode_utf16().collect();
    update(
        &window.state,
        Some(preedit(&units, units.len() as i32).unwrap()),
        None,
    )
    .unwrap();
    update(&window.state, None, Some(decode(&units).unwrap())).unwrap();
    update(&window.state, None, Some(decode(&units).unwrap())).unwrap();
    unsafe {
        SendMessageW(hwnd, WM_CHAR, '倉' as usize, 1);
        SendMessageW(hwnd, WM_IME_ENDCOMPOSITION, 0, 0);
        SendMessageW(hwnd, WM_IME_CHAR, '倉' as usize, 1);
    }
    let mut commits = Vec::new();
    let mut keyboard = crate::input::windows::Keyboard::new(Default::default());
    let encoder = crate::kitty::encode::KeyEncoder {
        flags: crate::kitty::KeyboardFlags::empty(),
        application_cursor: false,
        application_keypad: false,
    };
    while let Some(event) = window.poll_event().unwrap() {
        let focus = window.keyboard_focus();
        match event.kind {
            EventKind::Ime(event) => {
                if let Some((_, text)) = routed.apply(event, &focus)
                    && !text.is_empty()
                {
                    commits.push(text);
                }
            }
            EventKind::Input(event) => assert!(matches!(
                keyboard.route(event, &focus, false, &encoder).unwrap(),
                crate::input::windows::Output::None
            )),
            EventKind::InputReset => panic!("composition must not rotate the keyboard epoch"),
            _ => {}
        }
    }
    assert_eq!(commits, ["倉頡𠀀"]);
    assert!(
        routed
            .preedit(&window.keyboard_focus())
            .unwrap()
            .text
            .is_empty()
    );
    unsafe {
        SendMessageW(hwnd, WM_IME_STARTCOMPOSITION, 0, 0);
    }
    update(&window.state, None, Some("不得跨 Tab".into())).unwrap();
    let original = window.state.borrow().model.tab;
    window.select_tab(TabId(original.0 + 1));
    window.select_tab(original);
    while let Some(event) = window.poll_event().unwrap() {
        if let EventKind::Ime(event) = event.kind {
            assert!(routed.apply(event, &window.keyboard_focus()).is_none());
        }
    }
    unsafe {
        SendMessageW(hwnd, WM_KILLFOCUS, 0, 0);
    }
    while window.poll_event().unwrap().is_some() {}
}

pub(super) fn handle(
    hwnd: HWND,
    state: &RefCell<NativeState>,
    message: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> Option<LRESULT> {
    match message {
        WM_IME_SETCONTEXT => {
            // SAFETY: preserve native candidate UI; only our shared renderer paints composition.
            Some(unsafe {
                DefWindowProcW(
                    hwnd,
                    message,
                    wp,
                    lp & !(ISC_SHOWUICOMPOSITIONWINDOW as isize),
                )
            })
        }
        WM_IME_STARTCOMPOSITION => {
            clear_keyboard(state);
            let event = {
                let NativeState { model, ime, .. } = &mut *state.borrow_mut();
                if ime.active() {
                    None
                } else {
                    ime.start(&model.focus)
                }
            };
            if let Some(event) = event {
                record(state, Message::Ime(event));
            }
            Some(0)
        }
        WM_IME_ENDCOMPOSITION => {
            let event = state.borrow_mut().ime.end();
            if let Some(event) = event {
                record(state, Message::Ime(event));
            }
            Some(0)
        }
        WM_IME_COMPOSITION => {
            if lp == 0 {
                let event = state.borrow_mut().ime.end();
                if let Some(event) = event {
                    record(state, Message::Ime(event));
                }
            } else if composition(hwnd, state, lp as u32).is_err() {
                cancel(state);
                record(state, Message::ImeRejected);
            }
            Some(0)
        }
        // GCS_RESULTSTR is the sole IME commit path; default handling would generate duplicate WM_CHAR.
        WM_IME_CHAR => Some(0),
        _ => None,
    }
}
