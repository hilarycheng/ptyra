use super::{Result, Runtime};
use crate::{
    TabId, WindowId,
    clock::Clock,
    ime::key::KeyOwner,
    input::KeyboardFocus,
    keymap::{Keymap, Modifiers, TranslatedKey},
    kitty::{KeyboardFlags, encode::KeyEncoder},
    repeat::RepeatScheduler,
};
use std::{fs::File, os::unix::fs::FileExt};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum,
    protocol::{wl_keyboard, wl_seat},
};

#[derive(Default)]
pub(super) struct KeyboardInput {
    pub focus: KeyboardFocus,
    pub reports: super::focus_reports::FocusReports,
    pub map: Option<Keymap>,
    pub repeat: RepeatScheduler,
    pub bindings: crate::config::bindings::Bindings,
    pub action: Option<crate::config::bindings::BindingAction>,
    pub(super) consumed: std::collections::HashSet<u32>,
}
impl KeyboardInput {
    pub(super) fn retarget(&mut self, tab: TabId) {
        self.repeat.cancel();
        if let Some(target) = self.focus.target() {
            self.focus.enter(target.window, tab);
        }
    }
    pub fn clear_focus(&mut self) {
        self.focus.clear();
        self.repeat.cancel();
        self.consumed.clear();
        self.action = None;
    }
    fn menu_press(&mut self, code: u32, pressed: bool) -> Result<Option<TranslatedKey>> {
        self.repeat.cancel();
        if !pressed {
            self.consumed.remove(&code);
            return Ok(None);
        }
        if self.consumed.contains(&code) {
            return Ok(None);
        }
        let (Some(map), Some(route)) = (&self.map, self.focus.route_key(code, true)) else {
            return Ok(None);
        };
        let key = map
            .translate(route, false)
            .map_err(|_| "key translation failed")?;
        if key.is_some() {
            self.consumed.insert(code);
        }
        Ok(key)
    }
    pub fn key(
        &mut self,
        code: u32,
        pressed: bool,
        application_cursor: bool,
        application_keypad: bool,
        flags: KeyboardFlags,
        clock: &impl Clock,
    ) -> Result<Option<Vec<u8>>> {
        let Some(route) = self.focus.route_key(code, pressed) else {
            return Ok(None);
        };
        let Some(map) = &self.map else {
            return Ok(None);
        };
        let Some(key) = map
            .translate(route, false)
            .map_err(|_| "key translation failed")?
        else {
            return Ok(None);
        };
        self.encode(key, application_cursor, application_keypad, flags, clock)
    }
    pub fn tick(
        &mut self,
        application_cursor: bool,
        application_keypad: bool,
        flags: KeyboardFlags,
        clock: &impl Clock,
    ) -> Result<Option<Vec<u8>>> {
        let Some(map) = &self.map else {
            return Ok(None);
        };
        let Some(key) = self
            .repeat
            .poll(clock, &self.focus, map)
            .map_err(|_| "key repeat failed")?
        else {
            return Ok(None);
        };
        self.encode(key, application_cursor, application_keypad, flags, clock)
    }
    fn encode(
        &mut self,
        key: TranslatedKey,
        application_cursor: bool,
        application_keypad: bool,
        flags: KeyboardFlags,
        clock: &impl Clock,
    ) -> Result<Option<Vec<u8>>> {
        use crate::keymap::KeyState;
        if !self.focus.matches(key.target, &key.focus_epoch)
            || self
                .map
                .as_ref()
                .is_none_or(|map| !map.matches(&key.keymap_epoch))
        {
            return Ok(None);
        }
        if self.consumed.contains(&key.physical_code) {
            if key.state == KeyState::Released {
                self.consumed.remove(&key.physical_code);
            }
            return Ok(None);
        }
        if key.state == KeyState::Pressed
            && let Some(action) =
                self.bindings
                    .action(key.modifiers, &key.keysyms, &key.unshifted_keysyms)
        {
            self.repeat.cancel();
            self.consumed.insert(key.physical_code);
            self.action = Some(action);
            return Ok(None);
        }
        let encoder = KeyEncoder {
            flags,
            application_cursor,
            application_keypad,
        };
        let map = self.map.as_ref().ok_or("keymap unavailable")?;
        match encoder.route(
            key,
            KeyOwner::Terminal,
            &self.focus,
            map,
            &mut self.repeat,
            clock,
        ) {
            Ok(bytes) => Ok(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::Unsupported => Ok(None),
            Err(_) => Err("key encoding failed"),
        }
    }
}

fn read_keymap(file: &File, size: usize) -> Result<Keymap> {
    if size == 0 || size > crate::keymap::MAX_KEYMAP_BYTES {
        return Err("unsupported Wayland keymap");
    }
    let mut bytes = vec![0; size];
    // SCM_RIGHTS descriptors can share an offset across clients; never advance it.
    file.read_exact_at(&mut bytes, 0)
        .map_err(|_| "keymap FD read failed")?;
    Keymap::from_bytes(&bytes).map_err(|_| "invalid Wayland keymap")
}

impl Runtime {
    pub(super) fn close_tab(&mut self, id: TabId) {
        let previous = self.tabs.active();
        if !super::sessions::close_tab(&mut self.tabs, id) {
            return;
        }
        if self
            .paste
            .as_ref()
            .is_some_and(|paste| paste.target.tab == id)
            || previous != self.tabs.active()
        {
            self.close_prompt = None;
            self.cancel_paste();
        }
        self.cancel_pointer_drag();
        self.ready_pty.retain(|ready| *ready != id);
        if let Some(active) = self.tabs.active() {
            if previous != Some(active) {
                self.tabs.sync_font(&mut self.raster);
                self.input.retarget(active);
                self.pointer_input.retarget(active);
            }
        } else {
            self.cancel_pointer_drag();
            self.input.clear_focus();
            self.running = false;
        }
        if previous == Some(id) {
            self.close_menu();
        }
        self.sync_focus_reports();
        self.sync_ime_focus();
        self.paint.dirty = true;
    }
    pub(super) fn activate_tab(&mut self, id: TabId) {
        if self.tabs.activate(id) {
            self.tabs.sync_font(&mut self.raster);
            self.close_prompt = None;
            self.cancel_paste();
            self.cancel_pointer_drag();
            self.input.retarget(id);
            self.pointer_input.retarget(id);
            self.close_menu();
            self.sync_focus_reports();
            self.sync_ime_focus();
            self.paint.dirty = true;
        }
    }
    fn dispatch_action(
        &mut self,
        action: crate::config::bindings::BindingAction,
        qh: &QueueHandle<Self>,
    ) {
        use crate::config::bindings::BindingAction;
        match action {
            BindingAction::Copy => {
                if let Err(error) = self.copy_selection(qh) {
                    eprintln!("Ptyra copy: {error}");
                    self.clipboard_error(error);
                } else {
                    self.show_clipboard_notice(super::notice::Notice::Copied);
                }
            }
            BindingAction::Paste => {
                if let Err(error) = self.receive_clipboard() {
                    eprintln!("Ptyra paste: {error}");
                    self.clipboard_error(error);
                }
            }
            BindingAction::NewTab => {
                let size = super::sessions::new_tab_size(
                    &self.tabs,
                    (self.content_geometry().1.1 / self.raster.ui_cell().1).max(1),
                    (self.paint.buffer_size.0 / self.raster.ui_cell().0).max(2),
                );
                if let Some(size) = size {
                    match self.new_session(super::SessionStart::Tab(size)) {
                        Ok(id) => self.activate_tab(id),
                        Err(error) => eprintln!("Ptyra: {error}"),
                    }
                }
            }
            BindingAction::ClosePane => {
                self.cancel_pointer_drag();
                self.cancel_paste();
                self.close_prompt = crate::runtime_shared::ClosePrompt::capture(&self.input.focus);
                self.sync_ime_focus();
                self.paint.dirty = true;
            }
            BindingAction::PaneLeft
            | BindingAction::PaneRight
            | BindingAction::PaneUp
            | BindingAction::PaneDown => {
                if let Some(id) = crate::runtime_shared::pane_neighbor(
                    &self.tabs,
                    action,
                    self.content_geometry().1,
                    (self.raster.cell_width, self.raster.cell_height),
                ) {
                    self.activate_tab(id);
                }
            }
            BindingAction::SplitHorizontal | BindingAction::SplitVertical => {
                match self.new_session(super::SessionStart::Split(action)) {
                    Ok(id) => self.activate_tab(id),
                    Err(_) => self.show_clipboard_notice(super::notice::Notice::SplitRejected),
                }
            }
            BindingAction::CloseTab => {
                if let Some(id) = self.tabs.active() {
                    for session in self.tabs.pane_sessions(id) {
                        self.close_tab(session);
                    }
                }
            }
            BindingAction::NextTab | BindingAction::PreviousTab => {
                let ids: Vec<_> = self.tabs.tab_ids().collect();
                if let Some(index) = ids.iter().position(|id| Some(*id) == self.tabs.active()) {
                    let next = if action == BindingAction::NextTab {
                        (index + 1) % ids.len()
                    } else {
                        (index + ids.len() - 1) % ids.len()
                    };
                    self.activate_tab(ids[next]);
                }
            }
            BindingAction::ScrollPageUp
            | BindingAction::ScrollPageDown
            | BindingAction::ScrollTop
            | BindingAction::ScrollBottom => {
                use alacritty_terminal::grid::Scroll;
                let scroll = match action {
                    BindingAction::ScrollPageUp => Scroll::PageUp,
                    BindingAction::ScrollPageDown => Scroll::PageDown,
                    BindingAction::ScrollTop => Scroll::Top,
                    _ => Scroll::Bottom,
                };
                self.wheel.reset();
                self.scroll_active(scroll);
            }
            BindingAction::FontIncrease => self.zoom_font(1),
            BindingAction::FontDecrease => self.zoom_font(-1),
            BindingAction::FontReset => self.zoom_font(0),
            _ => eprintln!("Ptyra action unavailable: {action:?}"),
        }
    }
    pub(super) fn remove_keyboard(&mut self) {
        self.close_prompt = None;
        self.cancel_paste();
        self.clipboard.clear_external_offers();
        self.primary.clear_external_offers();
        if let Some(keyboard) = self.keyboard.take() {
            keyboard.release();
        }
        self.cancel_pointer_drag();
        self.input.clear_focus();
        self.close_menu();
        self.input.map = None;
        self.sync_focus_reports();
        self.sync_ime_focus();
        self.paint.dirty = true;
    }
    fn keyboard_event(&mut self, event: wl_keyboard::Event, qh: &QueueHandle<Self>) -> Result<()> {
        match event {
            wl_keyboard::Event::Keymap { format, fd, size } => {
                self.input.repeat.cancel();
                self.input.map = None;
                if format != WEnum::Value(wl_keyboard::KeymapFormat::XkbV1)
                    || size == 0
                    || size as usize > crate::keymap::MAX_KEYMAP_BYTES
                {
                    return Err("unsupported Wayland keymap");
                }
                self.input.map = Some(read_keymap(&File::from(fd), size as usize)?);
            }
            wl_keyboard::Event::Enter { surface, keys, .. }
                if self.surface.as_ref() == Some(&surface) =>
            {
                self.close_prompt = None;
                self.cancel_paste();
                self.cancel_pointer_drag();
                self.input.clear_focus();
                self.close_menu();
                // A key held across focus changes has no press in this focus epoch.
                self.input.consumed.extend(
                    keys.chunks_exact(4)
                        .map(|bytes| u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
                );
                self.paint.dirty = true;
                if let Some(id) = self.tabs.active() {
                    self.input.focus.enter(WindowId(1), id);
                }
                self.sync_focus_reports();
                self.sync_ime_focus();
            }
            wl_keyboard::Event::Leave { surface, .. }
                if self.surface.as_ref() == Some(&surface) =>
            {
                self.close_prompt = None;
                self.cancel_paste();
                self.clipboard.clear_external_offers();
                self.primary.clear_external_offers();
                self.cancel_pointer_drag();
                self.input.clear_focus();
                self.close_menu();
                self.sync_focus_reports();
                self.sync_ime_focus();
                self.paint.dirty = true;
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                if let Some(map) = &mut self.input.map {
                    map.update_modifiers(Modifiers {
                        depressed: mods_depressed,
                        latched: mods_latched,
                        locked: mods_locked,
                        group,
                    });
                }
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => self
                .input
                .repeat
                .configure(rate, delay)
                .map_err(|_| "invalid keyboard repeat settings")?,
            wl_keyboard::Event::Key {
                key, state, serial, ..
            } => {
                let pressed = match state {
                    WEnum::Value(wl_keyboard::KeyState::Pressed) => true,
                    WEnum::Value(wl_keyboard::KeyState::Released) => false,
                    _ => return Ok(()),
                };
                if pressed && self.clipboard_notice != Some(super::notice::Notice::InputRejected) {
                    self.clear_clipboard_notice();
                }
                if let Some(trace) = &mut self.input_trace {
                    trace.add(usize::from(!pressed), 1);
                }
                if pressed
                    && let (Some(seat), Some(target)) = (self.seat_name, self.input.focus.target())
                {
                    self.primary.binding.record(
                        crate::clipboard::SeatId(seat),
                        target,
                        serial,
                        crate::clipboard::InputSerialEvent::KeyPress,
                    );
                    self.clipboard.binding.record(
                        crate::clipboard::SeatId(seat),
                        target,
                        serial,
                        crate::clipboard::InputSerialEvent::KeyPress,
                    );
                }
                if self.close_prompt.is_some() {
                    if let Some(key) = self.input.menu_press(key, pressed)? {
                        if let Some(id) = crate::runtime_shared::ClosePrompt::resolve(
                            &mut self.close_prompt,
                            &self.input.focus,
                            self.tabs.active(),
                            &key.keysyms,
                            key.modifiers,
                        ) {
                            self.close_tab(id);
                        }
                        if self.close_prompt.is_none() {
                            self.sync_ime_focus();
                            self.paint.dirty = true;
                        }
                    }
                    return Ok(());
                }
                if self.menu.is_some() {
                    if let Some(key) = self.input.menu_press(key, pressed)? {
                        self.menu_key(&key);
                    }
                    return Ok(());
                }
                if self.paste_prompt_key(key, pressed)? {
                    return Ok(());
                }
                let bytes = self.input.key(
                    key,
                    pressed,
                    self.application_cursor(),
                    self.application_keypad(),
                    self.keyboard_flags(),
                    &self.clock,
                )?;
                self.enqueue_input(bytes);
                if let Some(action) = self.input.action.take() {
                    self.dispatch_action(action, qh);
                }
            }
            _ => {}
        }
        Ok(())
    }
}
impl Dispatch<wl_seat::WlSeat, ()> for Runtime {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if state.seat.as_ref() != Some(seat) {
            return;
        }
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        {
            if capabilities.contains(wl_seat::Capability::Keyboard) {
                if state.keyboard.is_none() {
                    state.keyboard = Some(seat.get_keyboard(qh, ()));
                }
            } else {
                state.remove_keyboard();
            }
            if capabilities.contains(wl_seat::Capability::Pointer) {
                if state.pointer.is_none() {
                    state.pointer = Some(seat.get_pointer(qh, ()));
                }
            } else {
                state.remove_pointer();
            }
        }
    }
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Runtime {
    fn event(
        state: &mut Self,
        keyboard: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if state.keyboard.as_ref() != Some(keyboard) {
            return;
        }
        if let Err(error) = state.keyboard_event(event, qh) {
            state.fail(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        TabId, WindowId,
        clock::FakeClock,
        keymap::{Keymap, Modifiers},
    };
    const LEGACY: KeyboardFlags = KeyboardFlags::empty();

    #[test]
    fn menu_owns_key_press_repeat_and_release_after_dismissal() {
        let clock = FakeClock::default();
        let mut input = KeyboardInput {
            map: Some(
                Keymap::from_bytes(include_bytes!("../../tests/fixtures/keypad.xkb")).unwrap(),
            ),
            ..Default::default()
        };
        input.focus.enter(WindowId(1), TabId(1));
        input.repeat.configure(20, 100).unwrap();
        assert!(
            input
                .key(30, true, false, false, LEGACY, &clock)
                .unwrap()
                .is_some()
        );
        assert!(input.menu_press(28, true).unwrap().is_some());
        assert!(input.menu_press(28, true).unwrap().is_none());
        clock
            .advance(std::time::Duration::from_millis(150))
            .unwrap();
        assert!(input.tick(false, false, LEGACY, &clock).unwrap().is_none());
        let flags = crate::kitty::encode::READY_KEYBOARD_FLAGS;
        assert!(
            input
                .key(28, false, false, false, flags, &clock)
                .unwrap()
                .is_none()
        );
        assert!(!input.consumed.contains(&28));
        assert!(
            input
                .key(28, true, false, false, flags, &clock)
                .unwrap()
                .is_some()
        );
        assert!(input.action.is_none());
    }

    #[test]
    fn legacy_keypad_obeys_terminal_modes() {
        let clock = FakeClock::default();
        let mut input = KeyboardInput {
            map: Some(
                Keymap::from_bytes(include_bytes!("../../tests/fixtures/keypad.xkb")).unwrap(),
            ),
            ..Default::default()
        };
        input.focus.enter(WindowId(1), TabId(1));
        let keys = [
            (82, "\x1b[2~", b'p', "0"),
            (79, "\x1b[F", b'q', "1"),
            (80, "\x1b[B", b'r', "2"),
            (81, "\x1b[6~", b's', "3"),
            (75, "\x1b[D", b't', "4"),
            (76, "\x1b[E", b'u', "5"),
            (77, "\x1b[C", b'v', "6"),
            (71, "\x1b[H", b'w', "7"),
            (72, "\x1b[A", b'x', "8"),
            (73, "\x1b[5~", b'y', "9"),
            (83, "\x1b[3~", b'n', "."),
            (96, "\r", b'M', "\r"),
            (98, "/", b'o', "/"),
            (55, "*", b'j', "*"),
            (74, "-", b'm', "-"),
            (78, "+", b'k', "+"),
            (121, ",", b'l', ","),
            (117, "=", b'X', "="),
        ];
        for app_cursor in [false, true] {
            for app_keypad in [false, true] {
                for locked in [0, 32] {
                    // This fixture binds NumLock to Mod3, not conventional Mod2.
                    input.map.as_mut().unwrap().update_modifiers(Modifiers {
                        locked,
                        ..Default::default()
                    });
                    for (code, normal, suffix, numeric) in keys {
                        let mut expected = if locked != 0 {
                            numeric.as_bytes().to_vec()
                        } else if app_keypad {
                            vec![0x1b, b'O', suffix]
                        } else {
                            normal.as_bytes().to_vec()
                        };
                        if app_cursor
                            && !app_keypad
                            && locked == 0
                            && matches!(code, 79 | 80 | 75 | 77 | 71 | 72)
                        {
                            expected[1] = b'O';
                        }
                        assert_eq!(
                            input
                                .key(code, true, app_cursor, app_keypad, LEGACY, &clock)
                                .unwrap()
                                .unwrap(),
                            expected,
                            "code={code} cursor={app_cursor} keypad={app_keypad} locked={locked}"
                        );
                        assert!(
                            input
                                .key(code, false, app_cursor, app_keypad, LEGACY, &clock)
                                .unwrap()
                                .is_none()
                        );
                    }
                }
            }
        }
        // A non-NumLock real mask must not disable application keypad mode.
        input.map.as_mut().unwrap().update_modifiers(Modifiers {
            locked: 16,
            ..Default::default()
        });
        assert_eq!(
            input
                .key(96, true, false, true, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"\x1bOM"
        );
        input.key(96, false, false, true, LEGACY, &clock).unwrap();
        for app_keypad in [false, true] {
            for (mask, expected) in [
                (1, "\x1b[1;2A"),
                (4, "\x1b[1;5A"),
                (5, "\x1b[1;6A"),
                (9, "\x1b[1;4A"),
                (12, "\x1b[1;7A"),
                (13, "\x1b[1;8A"),
            ] {
                input.map.as_mut().unwrap().update_modifiers(Modifiers {
                    depressed: mask,
                    ..Default::default()
                });
                assert_eq!(
                    input
                        .key(72, true, true, app_keypad, LEGACY, &clock)
                        .unwrap()
                        .unwrap(),
                    expected.as_bytes()
                );
                input
                    .key(72, false, true, app_keypad, LEGACY, &clock)
                    .unwrap();
            }
        }
        input.map.as_mut().unwrap().update_modifiers(Modifiers {
            depressed: 8,
            ..Default::default()
        });
        assert_eq!(
            input
                .key(72, true, false, true, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"\x1b\x1bOx"
        );
        input.key(72, false, false, true, LEGACY, &clock).unwrap();
        input.map.as_mut().unwrap().update_modifiers(Modifiers {
            depressed: 5,
            ..Default::default()
        });
        assert_eq!(
            input
                .key(30, true, false, true, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"\x01"
        );
        input.key(30, false, false, true, LEGACY, &clock).unwrap();
        input.map.as_mut().unwrap().update_modifiers(Modifiers {
            depressed: 64,
            ..Default::default()
        });
        assert!(
            input
                .key(30, true, false, true, LEGACY, &clock)
                .unwrap()
                .is_none()
        );
        input.key(30, false, false, true, LEGACY, &clock).unwrap();
        input
            .map
            .as_mut()
            .unwrap()
            .update_modifiers(Modifiers::default());
        assert_eq!(
            input
                .key(28, true, false, true, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"\r"
        );
        input.key(28, false, false, true, LEGACY, &clock).unwrap();
        assert!(
            input
                .key(69, true, false, true, LEGACY, &clock)
                .unwrap()
                .is_none()
        ); // NumLock is state only.
        input.repeat.configure(20, 100).unwrap();
        assert_eq!(
            input
                .key(72, true, false, false, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"\x1b[A"
        );
        clock
            .advance(std::time::Duration::from_millis(100))
            .unwrap();
        assert_eq!(
            input.tick(false, true, LEGACY, &clock).unwrap().unwrap(),
            b"\x1bOx"
        );
        input.map.as_mut().unwrap().update_modifiers(Modifiers {
            locked: 32,
            ..Default::default()
        });
        clock.advance(std::time::Duration::from_millis(50)).unwrap();
        assert_eq!(
            input.tick(false, true, LEGACY, &clock).unwrap().unwrap(),
            b"8"
        );
        input.key(72, false, false, true, LEGACY, &clock).unwrap();
        input.clear_focus();
        assert!(input.tick(false, true, LEGACY, &clock).unwrap().is_none());
    }
    #[test]
    fn runtime_kitty_ime_ownership_never_duplicates_text_stale_shortcut() {
        let clock = FakeClock::default();
        let mut input = KeyboardInput {
            bindings: crate::config::Config::from_toml(Some("[bindings]\nnew_tab='Ctrl+Shift+a'"))
                .unwrap()
                .bindings,
            map: Some(
                Keymap::from_bytes(include_bytes!("../../tests/fixtures/keyboard.xkb")).unwrap(),
            ),
            ..Default::default()
        };
        input.focus.enter(WindowId(1), TabId(1));
        input.map.as_mut().unwrap().update_modifiers(Modifiers {
            depressed: 5,
            ..Default::default()
        });
        let old = input
            .map
            .as_ref()
            .unwrap()
            .translate(input.focus.route_key(30, true).unwrap(), false)
            .unwrap()
            .unwrap();
        input.retarget(TabId(2));
        assert!(
            input
                .encode(
                    old,
                    false,
                    false,
                    KeyboardFlags::DISAMBIGUATE_ESC_CODES,
                    &clock
                )
                .unwrap()
                .is_none()
        );
        assert!(input.action.is_none(), "stale key must not create a Tab");
        assert!(input.consumed.is_empty());
    }
    #[test]
    fn runtime_shifted_shortcut_matches_base_symbol() {
        use crate::config::{Config, bindings::BindingAction};
        let clock = FakeClock::default();
        let mut input = KeyboardInput {
            bindings: Config::from_toml(Some("[bindings]\nnew_tab='Ctrl+Shift+4'"))
                .unwrap()
                .bindings,
            map: Some(
                Keymap::from_bytes(include_bytes!("../../tests/fixtures/keyboard.xkb")).unwrap(),
            ),
            ..Default::default()
        };
        input.focus.enter(WindowId(1), TabId(1));
        input.map.as_mut().unwrap().update_modifiers(Modifiers {
            depressed: kbvm::ModifierMask::CONTROL.0 | kbvm::ModifierMask::SHIFT.0,
            ..Default::default()
        });
        assert!(
            input
                .key(5, true, false, false, LEGACY, &clock)
                .unwrap()
                .is_none()
        );
        assert_eq!(input.action.take(), Some(BindingAction::NewTab));
        assert!(
            input
                .key(5, false, false, false, LEGACY, &clock)
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn runtime_all_configured_actions_and_ime_ownership() {
        use crate::config::{Config, bindings::BindingAction};
        let clock = FakeClock::default();
        for (name, expected) in [
            ("copy", BindingAction::Copy),
            ("paste", BindingAction::Paste),
            ("new_tab", BindingAction::NewTab),
            ("close_tab", BindingAction::CloseTab),
            ("next_tab", BindingAction::NextTab),
            ("previous_tab", BindingAction::PreviousTab),
            ("scroll_page_up", BindingAction::ScrollPageUp),
            ("scroll_page_down", BindingAction::ScrollPageDown),
            ("scroll_top", BindingAction::ScrollTop),
            ("scroll_bottom", BindingAction::ScrollBottom),
        ] {
            let mut input = KeyboardInput {
                bindings: Config::from_toml(Some(&format!(
                    "[bindings]\n{name}='Ctrl+Alt+Shift+Tab'"
                )))
                .unwrap()
                .bindings,
                map: Some(
                    Keymap::from_bytes(include_bytes!("../../tests/fixtures/keyboard.xkb"))
                        .unwrap(),
                ),
                ..Default::default()
            };
            input.focus.enter(WindowId(1), TabId(1));
            input.map.as_mut().unwrap().update_modifiers(Modifiers {
                depressed: kbvm::ModifierMask::CONTROL.0
                    | kbvm::ModifierMask::SHIFT.0
                    | kbvm::ModifierMask::ALT.0,
                ..Default::default()
            });
            assert!(
                input
                    .key(15, true, false, false, LEGACY, &clock)
                    .unwrap()
                    .is_none()
            );
            assert_eq!(input.action.take(), Some(expected));
            input.retarget(TabId(2));
            assert!(
                input
                    .key(15, true, false, false, LEGACY, &clock)
                    .unwrap()
                    .is_none()
            );
            assert!(input.action.take().is_none());
            assert!(
                input
                    .key(15, false, false, false, LEGACY, &clock)
                    .unwrap()
                    .is_none()
            );
        }
        let mut input = KeyboardInput {
            bindings: Config::from_toml(Some("[bindings]\nime_toggle='Ctrl+a'"))
                .unwrap()
                .bindings,
            map: Some(
                Keymap::from_bytes(include_bytes!("../../tests/fixtures/keyboard.xkb")).unwrap(),
            ),
            ..Default::default()
        };
        input.focus.enter(WindowId(1), TabId(1));
        input.map.as_mut().unwrap().update_modifiers(Modifiers {
            depressed: kbvm::ModifierMask::CONTROL.0,
            ..Default::default()
        });
        assert_eq!(
            input
                .key(30, true, false, false, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"\x01"
        );
        assert!(input.action.is_none());
    }
    #[test]
    fn runtime_tab_switch_retargets_keyboard() {
        let clock = FakeClock::default();
        let mut input = KeyboardInput {
            map: Some(
                Keymap::from_bytes(include_bytes!("../../tests/fixtures/keyboard.xkb")).unwrap(),
            ),
            ..Default::default()
        };
        input.focus.enter(WindowId(1), TabId(1));
        input.repeat.configure(25, 100).unwrap();
        input.key(30, true, false, false, LEGACY, &clock).unwrap();
        let old = input
            .map
            .as_ref()
            .unwrap()
            .translate(input.focus.route_key(30, true).unwrap(), false)
            .unwrap()
            .unwrap();
        input.retarget(TabId(2));
        assert_eq!(input.focus.target().unwrap().tab, TabId(2));
        clock.advance(std::time::Duration::from_secs(1)).unwrap();
        assert!(input.tick(false, false, LEGACY, &clock).unwrap().is_none());
        assert!(
            input
                .encode(old, false, false, LEGACY, &clock)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            input
                .key(30, true, false, false, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"a"
        );
        input.clear_focus();
        input.retarget(TabId(1));
        assert!(input.focus.target().is_none());
    }
    #[test]
    fn runtime_bindings_route_actions_once() {
        use crate::config::{Config, bindings::BindingAction};
        let clock = FakeClock::default();
        let mut input = KeyboardInput {
            bindings: Config::from_toml(Some("[bindings]\nnew_tab='Ctrl+Shift+a'"))
                .unwrap()
                .bindings,
            map: Some(
                Keymap::from_bytes(include_bytes!("../../tests/fixtures/keyboard.xkb")).unwrap(),
            ),
            ..Default::default()
        };
        input.focus.enter(WindowId(1), TabId(1));
        input.repeat.configure(25, 200).unwrap();
        input.map.as_mut().unwrap().update_modifiers(Modifiers {
            depressed: kbvm::ModifierMask::CONTROL.0 | kbvm::ModifierMask::SHIFT.0,
            ..Default::default()
        });
        assert!(
            input
                .key(30, true, false, false, LEGACY, &clock)
                .unwrap()
                .is_none()
        );
        assert_eq!(input.action.take(), Some(BindingAction::NewTab));
        assert!(
            input
                .key(30, true, false, false, LEGACY, &clock)
                .unwrap()
                .is_none()
        );
        assert!(input.action.take().is_none());
        clock.advance(std::time::Duration::from_secs(1)).unwrap();
        assert!(input.tick(false, false, LEGACY, &clock).unwrap().is_none());
        input
            .map
            .as_mut()
            .unwrap()
            .update_modifiers(Modifiers::default());
        assert!(
            input
                .key(30, false, false, false, LEGACY, &clock)
                .unwrap()
                .is_none()
        );
        assert!(input.action.take().is_none());
        assert_eq!(
            input
                .key(30, true, false, false, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"a"
        );
        input.clear_focus();
        assert!(input.action.is_none());
        assert!(input.consumed.is_empty());
    }
    #[test]
    fn runtime_keymap_reads_shared_fd_from_zero() {
        use std::io::{Seek, SeekFrom, Write};
        let mut file = File::from(
            nix::sys::memfd::memfd_create(c"keymap-test", nix::sys::memfd::MFdFlags::MFD_CLOEXEC)
                .unwrap(),
        );
        let data = include_bytes!("../../tests/fixtures/keyboard.xkb");
        file.write_all(data).unwrap();
        let duplicate = file.try_clone().unwrap();
        assert!(read_keymap(&file, data.len()).is_ok());
        assert!(read_keymap(&duplicate, data.len()).is_ok());
        assert_eq!(file.stream_position().unwrap(), data.len() as u64);
        file.seek(SeekFrom::Start(7)).unwrap();
        assert!(read_keymap(&duplicate, data.len()).is_ok());
        assert_eq!(file.stream_position().unwrap(), 7);
        assert!(read_keymap(&file, data.len() + 1).is_err());
    }
    #[test]
    fn runtime_tap_emits_once_and_cancels_repeat() {
        let mut input = KeyboardInput::default();
        let clock = FakeClock::default();
        input.map =
            Some(Keymap::from_bytes(include_bytes!("../../tests/fixtures/keyboard.xkb")).unwrap());
        input.focus.enter(WindowId(1), TabId(1));
        input.repeat.configure(25, 600).unwrap();
        let mut bytes = Vec::new();
        for _ in 0..2 {
            bytes.extend(
                input
                    .key(30, true, false, false, LEGACY, &clock)
                    .unwrap()
                    .unwrap(),
            );
            clock.advance(std::time::Duration::from_millis(50)).unwrap();
            assert!(
                input
                    .key(30, false, false, false, LEGACY, &clock)
                    .unwrap()
                    .is_none()
            );
            clock
                .advance(std::time::Duration::from_millis(700))
                .unwrap();
            assert!(input.tick(false, false, LEGACY, &clock).unwrap().is_none());
        }
        assert_eq!(bytes, b"aa", "two real taps produce exactly two bytes");
    }
    #[test]
    fn runtime_keyboard_routes_to_shell() {
        let mut input = KeyboardInput::default();
        let clock = FakeClock::default();
        input.map =
            Some(Keymap::from_bytes(include_bytes!("../../tests/fixtures/keyboard.xkb")).unwrap());
        assert!(
            input
                .key(30, true, false, false, LEGACY, &clock)
                .unwrap()
                .is_none()
        );
        input.focus.enter(WindowId(1), TabId(1));
        input.repeat.configure(25, 200).unwrap();
        assert_eq!(
            input
                .key(30, true, false, false, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"a"
        );
        input.key(30, false, false, false, LEGACY, &clock).unwrap();
        input.map.as_mut().unwrap().update_modifiers(Modifiers {
            depressed: kbvm::ModifierMask::SHIFT.0,
            ..Default::default()
        });
        assert_eq!(
            input
                .key(30, true, false, false, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"A"
        );
        input.key(30, false, false, false, LEGACY, &clock).unwrap();
        input.map.as_mut().unwrap().update_modifiers(Modifiers {
            depressed: kbvm::ModifierMask::CONTROL.0,
            ..Default::default()
        });
        assert_eq!(
            input
                .key(30, true, false, false, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"\x01"
        );
        input
            .map
            .as_mut()
            .unwrap()
            .update_modifiers(Modifiers::default());
        assert_eq!(
            input
                .key(28, true, false, false, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"\r"
        );
        assert_eq!(
            input
                .key(103, true, false, false, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"\x1b[A"
        );
        input.key(103, false, false, false, LEGACY, &clock).unwrap();
        assert_eq!(
            input
                .key(103, true, true, false, LEGACY, &clock)
                .unwrap()
                .unwrap(),
            b"\x1bOA"
        );
        clock
            .advance(std::time::Duration::from_millis(200))
            .unwrap();
        assert_eq!(
            input.tick(false, false, LEGACY, &clock).unwrap().unwrap(),
            b"\x1b[A"
        );
        input.clear_focus();
        assert!(input.tick(false, false, LEGACY, &clock).unwrap().is_none());
        assert!(
            input
                .key(30, true, false, false, LEGACY, &clock)
                .unwrap()
                .is_none()
        );
    }
}
