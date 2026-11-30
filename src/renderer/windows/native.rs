//! WGL owns the native window until GL objects, contexts and the DC are released.
use super::{FrameState, Result};
use crate::{
    renderer::opengl::Renderer,
    window::windows::{
        EventKind, WindowEvent,
        native::{NativeWindow, WindowWake},
    },
};
use glow::HasContext;
use std::{
    ffi::{CStr, c_void},
    ptr::null_mut,
};
use windows_sys::{
    Win32::{
        Graphics::{
            Gdi::{GetDC, HDC, ReleaseDC},
            OpenGL::*,
        },
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
    },
    core::w,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Dc,
    PixelFormat,
    Bootstrap,
    Core,
    Current,
    Renderer,
}

struct RestoreCurrent {
    dc: HDC,
    context: HGLRC,
}
impl RestoreCurrent {
    fn capture() -> Self {
        // SAFETY: queries only this thread's current context; callers keep it alive.
        unsafe {
            Self {
                dc: wglGetCurrentDC(),
                context: wglGetCurrentContext(),
            }
        }
    }
}
impl Drop for RestoreCurrent {
    fn drop(&mut self) {
        // SAFETY: captured handles are borrowed for the enclosing operation only.
        unsafe {
            wglMakeCurrent(self.dc, self.context);
        }
    }
}

/// Thread-bound Windows GL 3.3 core surface. `render` is a no-op until damaged.
pub struct Window {
    draw: Option<Renderer>,
    context: HGLRC,
    bootstrap: HGLRC,
    dc: HDC,
    frames: FrameState,
    window: NativeWindow,
}

impl Window {
    #[cfg(test)]
    pub(crate) fn native_window(&self) -> &NativeWindow {
        &self.window
    }
    pub fn new(window: NativeWindow) -> Result<Self> {
        Self::create(window, |_| Ok(()))
    }

    fn create(window: NativeWindow, checkpoint: impl Fn(Stage) -> Result<()>) -> Result<Self> {
        let hwnd = window
            .live_hwnd()
            .map_err(|_| "Windows OpenGL window unavailable")?;
        let mut this = Self {
            draw: None,
            context: null_mut(),
            bootstrap: null_mut(),
            dc: null_mut(),
            frames: FrameState::default(),
            window,
        };
        let _restore = RestoreCurrent::capture();
        // SAFETY: owned live HWND, CS_OWNDC, one UI thread. Self rolls back every
        // acquired handle on error, including either context before it is current.
        unsafe {
            this.dc = GetDC(hwnd);
            if this.dc.is_null() {
                return Err("Windows OpenGL DC unavailable");
            }
            checkpoint(Stage::Dc)?;
            let requested = PIXELFORMATDESCRIPTOR {
                nSize: size_of::<PIXELFORMATDESCRIPTOR>() as u16,
                nVersion: 1,
                dwFlags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
                iPixelType: PFD_TYPE_RGBA,
                cColorBits: 24,
                cAlphaBits: 8,
                ..std::mem::zeroed()
            };
            let format = ChoosePixelFormat(this.dc, &requested);
            let mut actual: PIXELFORMATDESCRIPTOR = std::mem::zeroed();
            if format == 0
                || DescribePixelFormat(
                    this.dc,
                    format,
                    size_of::<PIXELFORMATDESCRIPTOR>() as u32,
                    &mut actual,
                ) == 0
                || actual.dwFlags & requested.dwFlags != requested.dwFlags
                || actual.iPixelType != PFD_TYPE_RGBA
                || actual.cRedBits < 8
                || actual.cGreenBits < 8
                || actual.cBlueBits < 8
                || actual.cAlphaBits < 8
                || SetPixelFormat(this.dc, format, &actual) == 0
            {
                return Err("Windows OpenGL RGBA double-buffer pixel format unavailable");
            }
            checkpoint(Stage::PixelFormat)?;
            this.bootstrap = wglCreateContext(this.dc);
            if this.bootstrap.is_null() || wglMakeCurrent(this.dc, this.bootstrap) == 0 {
                return Err("Windows WGL bootstrap context unavailable");
            }
            checkpoint(Stage::Bootstrap)?;
            let address = proc_address(c"wglCreateContextAttribsARB");
            if address.is_null() {
                return Err("Windows driver lacks WGL_ARB_create_context");
            }
            // Signature and attribute constants are defined by WGL_ARB_create_context.
            let create: unsafe extern "system" fn(HDC, HGLRC, *const i32) -> HGLRC =
                std::mem::transmute(address);
            this.context = create(
                this.dc,
                null_mut(),
                [0x2091, 3, 0x2092, 3, 0x9126, 1, 0].as_ptr(),
            );
            if this.context.is_null() {
                return Err("Windows OpenGL 3.3 core context unavailable");
            }
            checkpoint(Stage::Core)?;
            if wglMakeCurrent(this.dc, this.context) == 0 {
                return Err("Windows OpenGL context cannot become current");
            }
            checkpoint(Stage::Current)?;
            if wglDeleteContext(this.bootstrap) == 0 {
                return Err("Windows WGL bootstrap release failed");
            }
            this.bootstrap = null_mut();
            let gl = glow::Context::from_loader_function_cstr(|name| proc_address(name));
            if gl.version().is_embedded
                || (gl.version().major, gl.version().minor) < (3, 3)
                || gl.get_parameter_i32(glow::CONTEXT_PROFILE_MASK)
                    & glow::CONTEXT_CORE_PROFILE_BIT as i32
                    == 0
            {
                return Err("Windows driver did not provide OpenGL 3.3 core");
            }
            this.draw = Some(Renderer::new(gl)?);
        }
        checkpoint(Stage::Renderer)?;
        this.frames.configure(this.window.geometry().physical)?;
        Ok(this)
    }

    pub fn show(&mut self) -> Result<()> {
        self.window
            .show()
            .map_err(|_| "Windows OpenGL window show failed")
    }
    pub fn wake_handle(&self) -> WindowWake {
        self.window.wake_handle()
    }
    pub fn damage(&mut self) {
        self.frames.damage();
    }
    pub fn geometry(&self) -> crate::window::windows::Geometry {
        self.window.geometry()
    }
    pub fn select_tab(&mut self, tab: crate::TabId) {
        self.window.select_tab(tab);
    }
    pub fn set_title(&mut self, title: &str) -> Result<()> {
        self.window
            .set_title(title)
            .map_err(|_| "Windows title update failed")
    }
    pub fn wait_event_timeout(&mut self, milliseconds: u32) -> Result<WindowEvent> {
        let event = self
            .window
            .wait_event_timeout(milliseconds)
            .map_err(|_| "Windows event wait failed")?;
        self.event(event)
    }

    fn event(&mut self, event: WindowEvent) -> Result<WindowEvent> {
        match event.kind {
            EventKind::Geometry(_) => {
                self.frames.configure(self.window.geometry().physical)?;
                self.frames.damage();
            }
            EventKind::Close | EventKind::Destroyed => {
                self.frames.error = Some("Windows OpenGL window closed")
            }
            _ => {}
        }
        Ok(event)
    }

    pub fn poll_event(&mut self) -> Result<Option<WindowEvent>> {
        self.window
            .poll_event()
            .map_err(|_| {
                self.frames.error = Some("Windows event dispatch failed");
                "Windows event dispatch failed"
            })?
            .map(|event| self.event(event))
            .transpose()
    }

    pub fn wait_event(&mut self) -> Result<WindowEvent> {
        let event = self.window.wait_event().map_err(|_| {
            self.frames.error = Some("Windows event wait failed");
            "Windows event wait failed"
        })?;
        self.event(event)
    }

    /// The draw closure runs with this window's context current, then flushes and swaps once.
    pub fn render(
        &mut self,
        generation: u64,
        draw: impl FnOnce(&mut Renderer, (u32, u32)) -> Result<()>,
    ) -> Result<bool> {
        self.frames.configure(self.window.geometry().physical)?;
        self.frames.paint(|size| {
            let _restore = RestoreCurrent::capture();
            // SAFETY: context and DC are owned on this thread; the window outlives both.
            if unsafe { wglMakeCurrent(self.dc, self.context) } == 0 {
                return Err("Windows OpenGL context cannot become current");
            }
            let size = (size.width(), size.height());
            let renderer = self
                .draw
                .as_mut()
                .ok_or("Windows OpenGL renderer unavailable")?;
            renderer.begin(size, generation)?;
            draw(renderer, size)?;
            renderer.flush()?;
            renderer.release_image();
            if unsafe { SwapBuffers(self.dc) } == 0 {
                return Err("Windows OpenGL swap failed");
            }
            Ok(())
        })
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let mut restore = RestoreCurrent::capture();
        // SAFETY: no handle escapes the owning UI thread. GL objects die before
        // their context; release both WGL contexts and the DC before the HWND.
        unsafe {
            if restore.context == self.context || restore.context == self.bootstrap {
                restore.context = null_mut();
                restore.dc = null_mut();
            }
            if let Some(mut draw) = self.draw.take() {
                if wglMakeCurrent(self.dc, self.context) == 0 {
                    draw.abandon_context();
                }
                drop(draw);
            }
            if wglGetCurrentContext() == self.context || wglGetCurrentContext() == self.bootstrap {
                wglMakeCurrent(null_mut(), null_mut());
            }
            for context in [self.context, self.bootstrap] {
                if !context.is_null() {
                    wglDeleteContext(context);
                }
            }
            if !self.dc.is_null()
                && let Ok(hwnd) = self.window.live_hwnd()
            {
                ReleaseDC(hwnd, self.dc);
            }
        }
    }
}

unsafe fn proc_address(name: &CStr) -> *const c_void {
    // SAFETY: context is current. opengl32 is already loaded by the static WGL imports.
    unsafe {
        let address = wglGetProcAddress(name.as_ptr().cast())
            .map_or(std::ptr::null(), |p| p as *const c_void);
        if matches!(address as isize, -1..=3) {
            GetProcAddress(GetModuleHandleW(w!("opengl32.dll")), name.as_ptr().cast())
                .map_or(std::ptr::null(), |p| p as *const c_void)
        } else {
            address
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TabId, WindowId, renderer::opengl::gpu_tests::Fixture, window::WindowSize};
    use windows_sys::Win32::{
        Foundation::RECT,
        UI::{
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
            WindowsAndMessaging::*,
        },
    };

    fn native() -> NativeWindow {
        NativeWindow::new(WindowId(1), TabId(1), WindowSize::new(192, 96).unwrap()).unwrap()
    }

    fn drain(window: &mut Window) {
        for _ in 0..1024 {
            if window.poll_event().unwrap().is_none() {
                return;
            }
        }
        panic!("Windows GL event queue did not settle");
    }

    #[test]
    fn windows_system_fonts_render_headless() {
        let config = crate::config::Config {
            font_size: 18.,
            ..crate::config::Config::default()
        };
        let fonts = crate::font::windows::load(&config).unwrap();
        let mut fixture = Fixture::with_fonts(fonts, &config);
        let mut window = Window::new(native()).unwrap();
        for scale in [1, 2] {
            fixture.raster.set_scale(scale);
            window.damage();
            assert!(
                window
                    .render(fixture.raster.glyph_generation(), |draw, size| {
                        // SAFETY: render keeps this hidden HWND's context current through readback.
                        unsafe {
                            let read =
                                glow::Context::from_loader_function_cstr(|name| proc_address(name));
                            fixture.draw_and_check(draw, &read, size);
                        }
                        Ok(())
                    })
                    .unwrap()
            );
        }
    }

    #[test]
    fn windows_gl_headless_pixels_and_cleanup() {
        // SAFETY: hidden owned windows/contexts on one thread; no ShowWindow or activation.
        unsafe {
            let original = RestoreCurrent::capture();
            let anchor = Window::new(native()).unwrap();
            assert_eq!(wglGetCurrentContext(), original.context);
            assert_ne!(wglMakeCurrent(anchor.dc, anchor.context), 0);
            for failure in [
                Stage::Dc,
                Stage::PixelFormat,
                Stage::Bootstrap,
                Stage::Core,
                Stage::Current,
                Stage::Renderer,
            ] {
                let native = native();
                let hwnd = native.live_hwnd().unwrap();
                let result = Window::create(native, |stage| {
                    if stage == failure {
                        Err("injected context creation failure")
                    } else {
                        Ok(())
                    }
                });
                assert!(
                    matches!(result, Err("injected context creation failure")),
                    "{failure:?}"
                );
                assert_eq!(IsWindow(hwnd), 0, "partial window leaked at {failure:?}");
                assert_eq!(wglGetCurrentContext(), anchor.context);
                assert_eq!(wglGetCurrentDC(), anchor.dc);
            }
            let mut window = Window::new(native()).unwrap();
            let hwnd = window.window.live_hwnd().unwrap();
            assert_eq!(IsWindowVisible(hwnd), 0);
            drain(&mut window);
            let mut fixture = Fixture::new();
            for (width, height, scale) in [(192, 96, 1), (192, 96, 1), (256, 128, 2), (192, 96, 1)]
            {
                let mut rect = RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                };
                assert_ne!(
                    AdjustWindowRectExForDpi(
                        &mut rect,
                        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                        0,
                        0,
                        GetDpiForWindow(hwnd)
                    ),
                    0
                );
                assert_ne!(
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        0,
                        0,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE
                    ),
                    0
                );
                drain(&mut window);
                fixture.raster.set_scale(scale);
                window.damage();
                assert!(
                    window
                        .render(fixture.raster.glyph_generation(), |draw, size| {
                            assert_eq!(size, (width as u32, height as u32));
                            let read =
                                glow::Context::from_loader_function_cstr(|name| proc_address(name));
                            let driver = read.get_parameter_string(glow::RENDERER);
                            let version = read.get_parameter_string(glow::VERSION);
                            eprintln!(
                                "Windows headless GPU: {driver}; {version}; {size:?}; scale {scale}"
                            );
                            assert!(
                                !["gdi generic", "llvmpipe", "softpipe"]
                                    .iter()
                                    .any(|software| driver.to_lowercase().contains(software)),
                                "hardware GPU required"
                            );
                            fixture.draw_and_check(draw, &read, size);
                            Ok(())
                        })
                        .unwrap()
                );
                assert_eq!(wglGetCurrentContext(), anchor.context);
                assert_eq!(wglGetCurrentDC(), anchor.dc);
                assert!(
                    !window
                        .render(0, |_, _| panic!("idle frame rendered"))
                        .unwrap()
                );
            }
            assert_eq!(IsWindowVisible(hwnd), 0);
            window.damage();
            assert_eq!(
                window.render(0, |_, _| Err("injected draw failure")),
                Err("injected draw failure")
            );
            assert_eq!(wglGetCurrentContext(), anchor.context);
            assert_eq!(
                window.render(0, |_, _| panic!("failed frame retried")),
                Err("injected draw failure")
            );
            drop(window);
            assert_eq!(IsWindow(hwnd), 0);
            assert_eq!(wglGetCurrentContext(), anchor.context);
            drop(anchor);
            assert!(wglGetCurrentContext().is_null());
        }
    }
}
