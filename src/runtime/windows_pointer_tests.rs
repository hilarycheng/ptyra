use super::*;
use crate::input::pointer::{Event, NativeKind, NativePointer};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub(super) fn send(app: &mut Runtime, message: u32, wp: usize, x: i32, y: i32) {
    let kind = match message {
        WM_LBUTTONDOWN | WM_LBUTTONUP => Some(NativeKind::Button {
            button: 272,
            pressed: message == WM_LBUTTONDOWN,
        }),
        WM_RBUTTONDOWN | WM_RBUTTONUP => Some(NativeKind::Button {
            button: 273,
            pressed: message == WM_RBUTTONDOWN,
        }),
        WM_MBUTTONDOWN | WM_MBUTTONUP => Some(NativeKind::Button {
            button: 274,
            pressed: message == WM_MBUTTONDOWN,
        }),
        WM_MOUSEMOVE => Some(NativeKind::Motion),
        WM_CANCELMODE => Some(NativeKind::Cancel),
        _ => None,
    };
    if let Some(kind) = kind {
        let event = Event::new(
            &app.window.native_window().keyboard_focus(),
            NativePointer {
                x,
                y,
                kind,
                modifiers: crate::keymap::Modifiers {
                    depressed: if wp & 4 != 0 {
                        kbvm::ModifierMask::SHIFT.0
                    } else {
                        0
                    },
                    ..Default::default()
                },
            },
        )
        .unwrap();
        app.pointer_event(event);
    } else {
        let hwnd = app.window.native_window().live_hwnd().unwrap();
        // SAFETY: synthetic focus updates only the hidden fixture model; no input injection or foreground activation.
        unsafe {
            SendMessageW(hwnd, message, wp, 0);
        }
        app.pump().unwrap();
    }
}

#[test]
fn windows_pointer_hidden_runtime_selection_menu_and_tabs() {
    let mut app = Runtime::new(Config::default()).unwrap();
    for id in [TabId(1), TabId(2)] {
        app.tabs.insert(id, 4, 40).unwrap();
        app.tabs
            .get_mut(id)
            .unwrap()
            .terminal_mut()
            .feed(id, "A中文 xyz".as_bytes())
            .unwrap();
    }
    app.activate_tab(TabId(1));
    send(&mut app, WM_SETFOCUS, 0, 0, 0);
    app.geometry();
    app.draw().unwrap();
    let cell = (app.raster.cell_width as i32, app.raster.cell_height as i32);
    let y = app.layout().height as i32 + cell.1 / 2;
    send(&mut app, WM_LBUTTONDOWN, 1, cell.0 + 1, y);
    assert!(app.tabs.get(TabId(1)).unwrap().frozen_selection().is_some());
    send(&mut app, WM_MOUSEMOVE, 1, 4 * cell.0 + 1, y);
    app.draw().unwrap();
    send(&mut app, WM_LBUTTONUP, 0, 4 * cell.0 + 1, y);
    assert_eq!(
        app.tabs
            .get_mut(TabId(1))
            .unwrap()
            .copy_selection_text(100)
            .unwrap(),
        "中文"
    );
    assert!(app.tabs.get(TabId(2)).unwrap().selection_range().is_none());

    // Capture loss cancels an unfinished drag, even outside the client area.
    app.cancel_pointer();
    send(&mut app, WM_LBUTTONDOWN, 1, 1, y);
    send(&mut app, WM_MOUSEMOVE, 1, -20, -20);
    send(&mut app, WM_CANCELMODE, 0, 0, 0);
    assert!(app.tabs.get(TabId(1)).unwrap().frozen_selection().is_none());
    assert!(app.selection_input.deadline().is_none());

    app.draw().unwrap();
    send(&mut app, WM_RBUTTONDOWN, 2, 1, y);
    send(&mut app, WM_RBUTTONUP, 0, 1, y);
    assert!(app.menu.is_some());
    app.draw().unwrap();
    // Both keyboard navigation and Enter on an unavailable item are consumed.
    for symbol in [0xff54, 0xff0d, 0xff52] {
        let key = crate::input::windows::Key {
            code: 40,
            symbol,
            base: symbol,
            modifiers: Default::default(),
            num_lock: false,
            state: crate::keymap::KeyState::Pressed,
            repeats: 1,
            text: None,
            owner: crate::ime::key::KeyOwner::Terminal,
        };
        let event = crate::input::windows::Event::new(
            &app.window.native_window().keyboard_focus(),
            crate::input::windows::Kind::Key(key),
        )
        .unwrap();
        app.keyboard_event(event);
        assert!(app.menu.is_some());
        assert!(app.notice.is_none());
    }
    let key = crate::input::windows::Key {
        code: 27,
        symbol: 0xff1b,
        base: 0xff1b,
        modifiers: Default::default(),
        num_lock: false,
        state: crate::keymap::KeyState::Pressed,
        repeats: 1,
        text: None,
        owner: crate::ime::key::KeyOwner::Terminal,
    };
    let event = crate::input::windows::Event::new(
        &app.window.native_window().keyboard_focus(),
        crate::input::windows::Kind::Key(key),
    )
    .unwrap();
    app.keyboard_event(event);
    assert!(app.menu.is_none());
    assert!(app.notice.is_none(), "menu escape leaked to the absent PTY");

    // A partial wheel detent accumulates; only the original active tab scrolls.
    for _ in 0..50 {
        app.tabs
            .get_mut(TabId(1))
            .unwrap()
            .terminal_mut()
            .feed(TabId(1), b"history\r\n")
            .unwrap();
    }
    app.dirty = true;
    app.draw().unwrap();
    let wheel = |app: &Runtime, delta| {
        Event::new(
            &app.window.native_window().keyboard_focus(),
            NativePointer {
                x: 1,
                y,
                kind: NativeKind::Wheel {
                    horizontal: false,
                    delta,
                    lines: 3,
                },
                modifiers: Default::default(),
            },
        )
        .unwrap()
    };
    app.pointer_event(wheel(&app, 20));
    assert_eq!(
        app.tabs
            .get(TabId(1))
            .unwrap()
            .terminal()
            .grid()
            .unwrap()
            .display_offset(),
        0
    );
    app.pointer_event(wheel(&app, 20));
    assert_eq!(
        app.tabs
            .get(TabId(1))
            .unwrap()
            .terminal()
            .grid()
            .unwrap()
            .display_offset(),
        1
    );
    assert_eq!(
        app.tabs
            .get(TabId(2))
            .unwrap()
            .terminal()
            .grid()
            .unwrap()
            .display_offset(),
        0
    );

    let mut ctrl = wheel(&app, 120);
    ctrl.input.modifiers.depressed = kbvm::ModifierMask::CONTROL.0;
    app.pointer_event(ctrl);
    assert_eq!(app.tabs.get(TabId(1)).unwrap().font_size, Some(17.0));
    assert_eq!(app.tabs.get(TabId(2)).unwrap().font_size, None);
    app.zoom_font(0);
    send(&mut app, WM_MBUTTONDOWN, 16, 1, y);
    send(&mut app, WM_MBUTTONUP, 0, 1, y);
    assert!(app.notice.is_none(), "local middle click must not paste");
    app.tabs
        .get_mut(TabId(1))
        .unwrap()
        .terminal_mut()
        .feed(TabId(1), b"\x1b[?1000h\x1b[?1006h")
        .unwrap();
    send(&mut app, WM_RBUTTONDOWN, 2, 1, y);
    send(&mut app, WM_RBUTTONUP, 0, 1, y);
    assert!(app.menu.is_none());
    // This fake tab has no PTY: rejection proves the event reached the reporting path.
    // Shared MouseInput tests verify the exact bytes and press/release ownership.
    assert_eq!(app.notice, Some(notice::Notice::MouseRejected));
    app.notice = None;
    send(&mut app, WM_RBUTTONDOWN, 6, 1, y);
    send(&mut app, WM_RBUTTONUP, 4, 1, y);
    assert!(app.menu.is_some());
    assert!(app.notice.is_none());
    app.cancel_pointer();
    app.tabs
        .get_mut(TabId(1))
        .unwrap()
        .terminal_mut()
        .feed(TabId(1), b"\x1b[?1000l\x1b[?1006l")
        .unwrap();

    // Click the painted tab geometry, not a separately calculated label width.
    app.draw().unwrap();
    let second = &app.presented_bar.as_ref().unwrap().items[1];
    let x = second.column as i32 * cell.0 + 1;
    let stale = Event::new(
        &app.window.native_window().keyboard_focus(),
        NativePointer {
            x: 1,
            y,
            kind: NativeKind::Button {
                button: 272,
                pressed: true,
            },
            modifiers: Default::default(),
        },
    )
    .unwrap();
    send(&mut app, WM_LBUTTONDOWN, 1, x, 1);
    send(&mut app, WM_LBUTTONUP, 0, x, 1);
    assert_eq!(app.tabs.active(), Some(TabId(2)));
    app.draw().unwrap();
    app.pointer_event(stale);
    assert!(app.tabs.get(TabId(2)).unwrap().frozen_selection().is_none());
    send(&mut app, WM_LBUTTONDOWN, 1, 1, y);
    send(&mut app, WM_KILLFOCUS, 0, 0, 0);
    assert!(app.tabs.get(TabId(2)).unwrap().frozen_selection().is_none());
    // No fixture ever appears on the input desktop.
    assert_eq!(
        unsafe { IsWindowVisible(app.window.native_window().live_hwnd().unwrap()) },
        0
    );
}
