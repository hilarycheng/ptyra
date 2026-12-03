use super::*;
use crate::{
    TabId, WindowId,
    config::Config,
    ime::key::KeyOwner,
    input::windows::{Key, Kind},
    keymap::KeyState,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_KILLFOCUS, WM_SETFOCUS};

fn focus(app: &mut Runtime, focused: bool) {
    // SAFETY: fixture-owned hidden HWND, synthetic messages never activate a desktop window.
    unsafe {
        SendMessageW(
            app.window.native_window().live_hwnd().unwrap(),
            if focused { WM_SETFOCUS } else { WM_KILLFOCUS },
            0,
            0,
        );
    }
    app.pump().unwrap();
}
fn enter(app: &mut Runtime, state: KeyState) {
    let event = Event::new(
        &app.window.native_window().keyboard_focus(),
        Kind::Key(Key {
            code: 28,
            symbol: 0xff0d,
            base: 0xff0d,
            modifiers: Default::default(),
            num_lock: false,
            state,
            repeats: 1,
            text: Some(vec![13]),
            owner: KeyOwner::Terminal,
        }),
    )
    .unwrap();
    app.keyboard_event(event);
}
#[test]
fn windows_paste_prompt_requires_presented_fresh_key_and_cancels_on_tab_change() {
    let mut app = Runtime::new(Config::default()).unwrap();
    let first = app.new_tab().unwrap();
    let second = app.new_tab().unwrap();
    app.activate_tab(first);
    focus(&mut app, true);
    app.tabs
        .get_mut(first)
        .unwrap()
        .terminal_mut()
        .feed(first, b"\x1b[?2004l")
        .unwrap();
    app.start_paste().unwrap();
    app.complete_paste("echo task237\r\n".into());
    app.receive_clipboard(); // Busy must preserve the original payload without reading Clipboard.
    assert_eq!(app.notice, Some(Notice::Busy));
    assert!(app.paste.is_some());
    enter(&mut app, KeyState::Pressed);
    assert!(!app.paste.as_ref().unwrap().queued);
    app.draw().unwrap();
    assert!(app.presented_paste.is_some());
    enter(&mut app, KeyState::Pressed); // Still held; cannot accept a newly presented prompt.
    assert!(!app.paste.as_ref().unwrap().queued);
    enter(&mut app, KeyState::Released);
    enter(&mut app, KeyState::Pressed);
    assert!(app.paste.as_ref().unwrap().queued);
    enter(&mut app, KeyState::Released);
    app.activate_tab(second);
    assert!(app.paste.is_none());
    assert!(!app.tabs.get(first).unwrap().pty().unwrap().has_paste());
    assert_eq!(
        app.tabs
            .get(second)
            .unwrap()
            .pty()
            .unwrap()
            .pending_write_bytes(),
        0
    );
    app.start_paste().unwrap();
    app.complete_paste("cancel\n".into());
    focus(&mut app, false);
    assert!(app.paste.is_none());
    focus(&mut app, true);
    app.start_paste().unwrap();
    app.complete_paste("close\n".into());
    app.close_tab(second);
    assert!(app.paste.is_none());
    assert_eq!(app.tabs.active(), Some(first));
    app.close_all();
    app.finish_shutdown().unwrap();
}

#[test]
fn windows_paste_completion_rejects_old_focus_epoch() {
    let mut focus = crate::input::KeyboardFocus::default();
    focus.enter(WindowId(1), TabId(1));
    let terminal = crate::terminal::Terminal::new(TabId(1), 2, 10).unwrap();
    let mut paste = Paste::capture_selection(&focus, SelectionKind::Clipboard).unwrap();
    focus.enter(WindowId(1), TabId(2));
    focus.enter(WindowId(1), TabId(1));
    assert!(paste.complete(&focus, &terminal, "stale".into()).is_err());
}
