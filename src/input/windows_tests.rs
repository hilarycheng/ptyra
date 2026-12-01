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
