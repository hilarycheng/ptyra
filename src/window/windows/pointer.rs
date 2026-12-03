//! Win32 calls stay on the window thread; no borrow crosses a reentrant call.
use super::*;
use crate::input::pointer::{NativeKind, NativePointer};
use crate::keymap::Modifiers;
use windows_sys::Win32::{Graphics::Gdi::ScreenToClient, UI::Input::KeyboardAndMouse::*};

pub(super) fn handle(
    hwnd: HWND,
    state: &RefCell<NativeState>,
    message: u32,
    wp: usize,
    lp: isize,
) -> bool {
    let button = match message {
        WM_LBUTTONDOWN | WM_LBUTTONUP => Some((272, 1, message == WM_LBUTTONDOWN)),
        WM_RBUTTONDOWN | WM_RBUTTONUP => Some((273, 2, message == WM_RBUTTONDOWN)),
        WM_MBUTTONDOWN | WM_MBUTTONUP => Some((274, 4, message == WM_MBUTTONDOWN)),
        _ => None,
    };
    if matches!(message, WM_CAPTURECHANGED | WM_CANCELMODE | WM_KILLFOCUS) {
        let held = state.borrow().pointer_buttons != 0;
        state.borrow_mut().pointer_buttons = 0;
        if held {
            record(
                state,
                Message::Pointer(NativePointer {
                    x: 0,
                    y: 0,
                    kind: NativeKind::Cancel,
                    modifiers: Default::default(),
                }),
            );
        }
        // SAFETY: only release capture owned by this live HWND on its UI thread.
        if message != WM_CAPTURECHANGED && unsafe { GetCapture() } == hwnd {
            unsafe {
                ReleaseCapture();
            }
        }
        return message != WM_KILLFOCUS;
    }
    if button.is_none() && !matches!(message, WM_MOUSEMOVE | WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
        return false;
    }
    let mut point = POINT {
        x: (lp as u16 as i16) as i32,
        y: ((lp as u32 >> 16) as u16 as i16) as i32,
    };
    let mut bits = 0;
    if wp & 4 != 0 {
        bits |= kbvm::ModifierMask::SHIFT.0;
    }
    if wp & 8 != 0 {
        bits |= kbvm::ModifierMask::CONTROL.0;
    }
    // SAFETY: read-only thread key state; no key data is logged or retained.
    if unsafe { GetKeyState(VK_MENU as i32) } < 0 {
        bits |= kbvm::ModifierMask::ALT.0;
    }
    let kind = if let Some((button, mask, pressed)) = button {
        if pressed {
            // SAFETY: HWND is the current callback window. No state borrow survives reentry.
            unsafe {
                SetFocus(hwnd);
                SetCapture(hwnd);
            }
            if unsafe { GetCapture() } != hwnd {
                record(
                    state,
                    Message::Pointer(NativePointer {
                        x: 0,
                        y: 0,
                        kind: NativeKind::Cancel,
                        modifiers: Default::default(),
                    }),
                );
                return true;
            }
            state.borrow_mut().pointer_buttons |= mask;
        } else {
            state.borrow_mut().pointer_buttons &= !mask;
        }
        NativeKind::Button { button, pressed }
    } else if matches!(message, WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
        let mut lines = 3u32;
        let horizontal = message == WM_MOUSEHWHEEL;
        // SAFETY: wheel coordinates are screen pixels; bounded writable local structs, read-only system preference.
        unsafe {
            if ScreenToClient(hwnd, &mut point) == 0 {
                fail(state, io::Error::last_os_error());
                return true;
            }
            if SystemParametersInfoW(
                if horizontal {
                    SPI_GETWHEELSCROLLCHARS
                } else {
                    SPI_GETWHEELSCROLLLINES
                },
                0,
                (&mut lines as *mut u32).cast(),
                0,
            ) == 0
            {
                fail(state, io::Error::last_os_error());
                return true;
            }
        }
        NativeKind::Wheel {
            horizontal,
            delta: ((wp >> 16) as u16) as i16,
            lines,
        }
    } else {
        NativeKind::Motion
    };
    record(
        state,
        Message::Pointer(NativePointer {
            x: point.x,
            y: point.y,
            kind,
            modifiers: Modifiers {
                depressed: bits,
                ..Default::default()
            },
        }),
    );
    if button.is_some_and(|(_, _, pressed)| !pressed) && state.borrow().pointer_buttons == 0 {
        // SAFETY: a completed gesture relinquishes only our own capture; WM_CAPTURECHANGED sees no held buttons.
        if unsafe { GetCapture() } == hwnd {
            unsafe {
                ReleaseCapture();
            }
        }
    }
    true
}

#[cfg(test)]
pub(super) fn exercise(window: &mut NativeWindow) {
    let hwnd = window.live_hwnd().unwrap();
    // SAFETY: this runs inside the existing private-desktop fixture and only sends
    // synchronous messages to its own window; the displayed desktop is never changed.
    unsafe {
        SendMessageW(hwnd, WM_SETFOCUS, 0, 0);
        SendMessageW(hwnd, WM_LBUTTONDOWN, 1, 10 | (50 << 16));
        SendMessageW(hwnd, WM_MOUSEMOVE, 1, 0xfff0 | (50 << 16));
        SendMessageW(hwnd, WM_CANCELMODE, 0, 0);
    }
    let mut events = Vec::new();
    while let Some(event) = window.poll_event().unwrap() {
        if let EventKind::Pointer(event) = event.kind {
            events.push(event.input);
        }
    }
    assert!(events.iter().any(|e| matches!(
        e.kind,
        NativeKind::Button {
            button: 272,
            pressed: true
        }
    )));
    assert!(
        events
            .iter()
            .any(|e| e.x == -16 && matches!(e.kind, NativeKind::Motion))
    );
    assert!(events.iter().any(|e| matches!(e.kind, NativeKind::Cancel)));
    assert!(unsafe { GetCapture() }.is_null());
    // A foreign capture change also cancels a held gesture.
    unsafe {
        SendMessageW(hwnd, WM_LBUTTONDOWN, 1, 10 | (50 << 16));
        ReleaseCapture();
    }
    let mut cancelled = false;
    while let Some(event) = window.poll_event().unwrap() {
        if let EventKind::Pointer(event) = event.kind {
            cancelled |= matches!(event.input.kind, NativeKind::Cancel);
        }
    }
    assert!(cancelled);
}
