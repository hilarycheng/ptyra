use super::{KeyboardFocus, windows::*};
use crate::{
    TabId, WindowId,
    config::bindings::{BindingAction, Bindings},
    ime::key::KeyOwner,
    keymap::{KeyState, Modifiers},
    kitty::{KeyboardFlags, encode::KeyEncoder},
};

fn key(code: u32, symbol: u32, modifiers: u32) -> Kind {
    Kind::Key(Key {
        code,
        symbol,
        base: symbol,
        modifiers: Modifiers {
            depressed: modifiers,
            ..Default::default()
        },
        num_lock: false,
        state: KeyState::Pressed,
        repeats: 1,
        text: None,
        owner: KeyOwner::Terminal,
    })
}

fn bytes(output: Output) -> Vec<u8> {
    match output {
        Output::Bytes(bytes) => bytes,
        Output::None => vec![],
        Output::Action(_) => panic!("unexpected shortcut"),
    }
}

#[test]
fn windows_navigation_keys_route_to_shell_scrollback_or_tabs() {
    use BindingAction::*;
    use kbvm::ModifierMask as M;
    let mut focus = KeyboardFocus::default();
    focus.enter(WindowId(1), TabId(1));
    let send = |symbol, mods, flags, num_lock| {
        let mut input = key(71, symbol, mods);
        let Kind::Key(ref mut k) = input else {
            unreachable!()
        };
        k.num_lock = num_lock;
        let encoder = KeyEncoder {
            flags,
            application_cursor: false,
            application_keypad: false,
        };
        Keyboard::new(Bindings::default())
            .route(Event::new(&focus, input).unwrap(), &focus, false, &encoder)
            .unwrap()
    };
    let legacy = KeyboardFlags::empty();
    for (main, pad, seq, shift, ctrl, ctrl_seq) in [
        (0xff50, 0xff95, "\x1b[H", ScrollTop, None, "\x1b[1;5H"),
        (0xff57, 0xff9c, "\x1b[F", ScrollBottom, None, "\x1b[1;5F"),
        (
            0xff55,
            0xff9a,
            "\x1b[5~",
            ScrollPageUp,
            Some(PreviousTab),
            "",
        ),
        (0xff56, 0xff9b, "\x1b[6~", ScrollPageDown, Some(NextTab), ""),
    ] {
        for symbol in [main, pad] {
            assert_eq!(bytes(send(symbol, 0, legacy, false)), seq.as_bytes());
            for flags in [legacy, KeyboardFlags::DISAMBIGUATE_ESC_CODES] {
                assert!(
                    matches!(send(symbol, M::SHIFT.0, flags, false), Output::Action(a) if a == shift)
                );
                let result = send(symbol, M::CONTROL.0, flags, false);
                if let Some(expected) = ctrl {
                    assert!(matches!(result, Output::Action(a) if a == expected));
                } else if symbol == main || flags.is_empty() {
                    assert_eq!(bytes(result), ctrl_seq.as_bytes());
                } else {
                    assert!(matches!(result, Output::Bytes(_)));
                }
            }
        }
    }
    assert_eq!(bytes(send(0xffb7, 0, legacy, true)), b"7");
}

#[test]
fn windows_insert_shortcuts_preserve_clipboard_policy_and_tab_target() {
    use kbvm::ModifierMask as M;
    let mut focus = KeyboardFocus::default();
    focus.enter(WindowId(1), TabId(1));
    let encoder = KeyEncoder {
        flags: KeyboardFlags::empty(),
        application_cursor: false,
        application_keypad: false,
    };
    let mut keyboard = Keyboard::new(Bindings::default());
    for symbol in [0xff63, 0xff9e] {
        for (mods, action) in [
            (M::SHIFT.0, BindingAction::Paste),
            (M::CONTROL.0, BindingAction::Copy),
        ] {
            let mut input = key(82, symbol, mods);
            for state in [KeyState::Pressed, KeyState::Repeated, KeyState::Released] {
                let Kind::Key(ref mut k) = input else {
                    unreachable!()
                };
                k.state = state;
                let event = Event::new(&focus, input.clone()).unwrap();
                let result = keyboard.route(event, &focus, false, &encoder).unwrap();
                if state == KeyState::Pressed {
                    assert!(matches!(result, Output::Action(a) if a == action));
                } else {
                    assert!(matches!(result, Output::None));
                }
            }
        }
    }
    let insert = |mods| Event::new(&focus, key(82, 0xff63, mods)).unwrap();
    assert_eq!(
        bytes(keyboard.route(insert(0), &focus, false, &encoder).unwrap()),
        b"\x1b[2~"
    );
    let bindings =
        crate::config::Config::from_toml(Some("[bindings]\npaste='Alt+v'\nnew_tab='Shift+Insert'"))
            .unwrap()
            .bindings;
    let mut custom = Keyboard::new(bindings);
    assert!(matches!(
        custom
            .route(insert(M::SHIFT.0), &focus, false, &encoder)
            .unwrap(),
        Output::Action(BindingAction::NewTab)
    ));
    let stale = insert(M::SHIFT.0);
    focus.enter(WindowId(1), TabId(2));
    assert!(matches!(
        keyboard.route(stale, &focus, false, &encoder).unwrap(),
        Output::None
    ));
}

#[test]
fn windows_ctrl_chords_respect_negotiated_keyboard_mode() {
    use kbvm::ModifierMask as M;
    let mut focus = KeyboardFocus::default();
    focus.enter(WindowId(1), TabId(1));
    let mut keyboard = Keyboard::new(Bindings::default());
    let mut send = |symbol: u32, enhanced: bool, fish: bool| {
        let input = key(30, symbol, M::CONTROL.0);
        let event = Event::new(&focus, input).unwrap();
        let flags = if enhanced {
            KeyboardFlags::DISAMBIGUATE_ESC_CODES
        } else {
            KeyboardFlags::empty()
        };
        let encoder = KeyEncoder {
            flags: event.ctrl_flags(flags, fish),
            application_cursor: false,
            application_keypad: false,
        };
        keyboard.clear();
        bytes(keyboard.route(event, &focus, false, &encoder).unwrap())
    };
    for letter in b'a'..=b'z' {
        let symbol = u32::from(letter);
        assert_eq!(send(symbol, false, false), [letter - b'a' + 1]);
        assert_eq!(send(symbol, true, true), [letter - b'a' + 1]);
        assert_eq!(
            send(symbol, true, false),
            format!("\x1b[{letter};5u").as_bytes()
        );
    }
    for (symbol, expected) in [
        (0xff51, "\x1b[1;5D"),
        (0xff52, "\x1b[1;5A"),
        (0xff53, "\x1b[1;5C"),
        (0xff54, "\x1b[1;5B"),
        (0xffff, "\x1b[3;5~"),
        (0xff08, "\x08"),
    ] {
        assert_eq!(send(symbol, false, false), expected.as_bytes());
        assert_eq!(send(symbol, true, true), expected.as_bytes());
    }
}

#[test]
fn windows_keyboard_preserves_shortcuts_and_text_ownership() {
    use kbvm::ModifierMask as M;
    let mut focus = KeyboardFocus::default();
    focus.enter(WindowId(1), TabId(3));
    let mut keyboard = Keyboard::new(Bindings::default());
    let legacy = KeyEncoder {
        flags: KeyboardFlags::empty(),
        application_cursor: false,
        application_keypad: false,
    };
    let run = |keyboard: &mut Keyboard, kind, blocked| {
        keyboard
            .route(Event::new(&focus, kind).unwrap(), &focus, blocked, &legacy)
            .unwrap()
    };
    let mut shortcut = key(46, b'c' as u32, M::CONTROL.0 | M::SHIFT.0);
    assert!(matches!(
        run(&mut keyboard, shortcut.clone(), false),
        Output::Action(BindingAction::Copy)
    ));
    let Kind::Key(ref mut value) = shortcut else {
        unreachable!()
    };
    value.state = KeyState::Repeated;
    assert!(bytes(run(&mut keyboard, shortcut.clone(), false)).is_empty());
    let Kind::Key(ref mut value) = shortcut else {
        unreachable!()
    };
    value.state = KeyState::Released;
    assert!(bytes(run(&mut keyboard, shortcut, false)).is_empty());
    assert_eq!(
        bytes(run(
            &mut keyboard,
            key(46, b'c' as u32, M::CONTROL.0),
            false
        )),
        b"\x03"
    );
    assert_eq!(
        bytes(run(&mut keyboard, key(30, b'a' as u32, M::ALT.0), false)),
        b"\x1ba"
    );
    assert_eq!(
        bytes(run(&mut keyboard, key(105, 0xff51, 0), false)),
        b"\x1b[D"
    );

    // Layout-resolved text, including AltGr and composed dead keys, is emitted once.
    for text in ["@", "é", "繁", "😀", "´x"] {
        keyboard.clear();
        let mut input = key(18, b'e' as u32, 0);
        let Kind::Key(ref mut value) = input else {
            unreachable!()
        };
        value.text = Some(text.encode_utf16().collect());
        assert_eq!(
            bytes(run(&mut keyboard, input.clone(), false)),
            text.as_bytes()
        );
        let Kind::Key(ref mut value) = input else {
            unreachable!()
        };
        value.state = KeyState::Repeated;
        value.repeats = 2;
        assert_eq!(
            bytes(run(&mut keyboard, input.clone(), false)),
            text.repeat(2).as_bytes()
        );
        let Kind::Key(ref mut value) = input else {
            unreachable!()
        };
        value.state = KeyState::Released;
        assert!(bytes(run(&mut keyboard, input, false)).is_empty());
    }
    keyboard.clear();
    let mut dead = key(40, b'\'' as u32, 0);
    let Kind::Key(ref mut value) = dead else {
        unreachable!()
    };
    value.text = Some(vec![]);
    assert!(bytes(run(&mut keyboard, dead, false)).is_empty());

    // A UI or IME owner keeps repeats/releases after its dismissal.
    for ime in [false, true] {
        keyboard.clear();
        let mut input = key(28, 0xff0d, 0);
        let Kind::Key(ref mut value) = input else {
            unreachable!()
        };
        value.owner = if ime {
            KeyOwner::Ime
        } else {
            KeyOwner::Terminal
        };
        assert!(bytes(run(&mut keyboard, input.clone(), !ime)).is_empty());
        let Kind::Key(ref mut value) = input else {
            unreachable!()
        };
        value.owner = KeyOwner::Terminal;
        value.state = KeyState::Repeated;
        assert!(bytes(run(&mut keyboard, input.clone(), false)).is_empty());
        let Kind::Key(ref mut value) = input else {
            unreachable!()
        };
        value.state = KeyState::Released;
        assert!(bytes(run(&mut keyboard, input, false)).is_empty());
    }

    let stale = Event::new(&focus, key(28, 0xff0d, 0)).unwrap();
    focus.enter(WindowId(1), TabId(9));
    assert!(bytes(keyboard.route(stale, &focus, false, &legacy).unwrap()).is_empty());
    let mut held = key(28, 0xff0d, 0);
    let Kind::Key(ref mut value) = held else {
        unreachable!()
    };
    value.state = KeyState::Repeated;
    assert!(
        bytes(
            keyboard
                .route(Event::new(&focus, held).unwrap(), &focus, false, &legacy)
                .unwrap()
        )
        .is_empty()
    );
}

#[test]
fn windows_keyboard_utf16_limits_and_kitty_modes() {
    let mut focus = KeyboardFocus::default();
    focus.enter(WindowId(1), TabId(1));
    let mut keyboard = Keyboard::new(Bindings::default());
    let encoder = KeyEncoder {
        flags: KeyboardFlags::DISAMBIGUATE_ESC_CODES,
        application_cursor: false,
        application_keypad: false,
    };
    let text = |unit| Kind::Text {
        unit,
        repeats: 1,
        alt: false,
        owner: KeyOwner::Terminal,
    };
    assert!(
        bytes(
            keyboard
                .route(
                    Event::new(&focus, text(0xd83d)).unwrap(),
                    &focus,
                    false,
                    &encoder
                )
                .unwrap()
        )
        .is_empty()
    );
    assert_eq!(
        bytes(
            keyboard
                .route(
                    Event::new(&focus, text(0xde00)).unwrap(),
                    &focus,
                    false,
                    &encoder
                )
                .unwrap()
        ),
        "😀".as_bytes()
    );
    assert!(
        keyboard
            .route(
                Event::new(&focus, text(0xde00)).unwrap(),
                &focus,
                false,
                &encoder
            )
            .is_err()
    );
    keyboard
        .route(
            Event::new(&focus, text(0xd83d)).unwrap(),
            &focus,
            false,
            &encoder,
        )
        .unwrap();
    focus.leave(WindowId(1));
    focus.enter(WindowId(1), TabId(1));
    assert!(
        keyboard
            .route(
                Event::new(&focus, text(0xde00)).unwrap(),
                &focus,
                false,
                &encoder
            )
            .is_err()
    );
    assert_eq!(
        bytes(
            keyboard
                .route(
                    Event::new(&focus, key(1, 0xff1b, 0)).unwrap(),
                    &focus,
                    false,
                    &encoder
                )
                .unwrap()
        ),
        b"\x1b[27u"
    );
    let mut oversized = key(30, b'a' as u32, 0);
    let Kind::Key(ref mut value) = oversized else {
        unreachable!()
    };
    value.repeats = u16::MAX;
    assert!(
        keyboard
            .route(
                Event::new(&focus, oversized).unwrap(),
                &focus,
                false,
                &encoder
            )
            .is_err()
    );
}
