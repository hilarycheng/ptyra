use super::{Runtime, notice::Notice};
use crate::{
    config::bindings::BindingAction,
    input::windows::{Event, Output},
    kitty::encode::KeyEncoder,
};
use alacritty_terminal::{grid::Scroll, term::TermMode};

impl Runtime {
    pub(super) fn keyboard_event(&mut self, event: Event) {
        let target = event.target.tab;
        if self.quit || self.tabs.active() != Some(target) {
            return;
        }
        let Some(tab) = self.tabs.get(target) else {
            return;
        };
        let mode = tab.terminal().mode().copied().unwrap_or_default();
        let encoder = KeyEncoder {
            flags: event.ctrl_flags(
                tab.terminal().keyboard_flags().unwrap_or_default(),
                !mode.contains(TermMode::ALT_SCREEN) && tab.pty().is_some_and(|pty| pty.fish_shell),
            ),
            application_cursor: mode.contains(TermMode::APP_CURSOR),
            application_keypad: mode.contains(TermMode::APP_KEYPAD),
        };
        let prompt = self
            .paste
            .as_ref()
            .and_then(|paste| paste.prompt_token(&self.window.native_window().keyboard_focus()))
            .is_some();
        let blocked = self.menu.is_some() || prompt || self.close_prompt.is_some();
        if self.close_prompt.is_some() {
            let focus = self.window.native_window().keyboard_focus();
            if self.keyboard.fresh_press(&event, &focus)
                && let Some(key) = event.key()
            {
                let accepted = crate::runtime_shared::ClosePrompt::resolve(
                    &mut self.close_prompt,
                    &focus,
                    self.tabs.active(),
                    &[key.symbol],
                    key.modifiers,
                );
                drop(focus);
                if let Some(id) = accepted {
                    self.close_tab(id);
                }
                self.dirty |= self.close_prompt.is_none();
            }
        }
        if prompt {
            self.paste_prompt_event(&event);
        }
        if event.current(&self.window.native_window().keyboard_focus())
            && let Some(menu) = self.menu.as_mut()
            && let Some(key) = event.key()
        {
            if let Some(action) = menu.key(key) {
                self.menu_action(action);
            }
            self.dirty = true;
        }
        let outcome = self.keyboard.route(
            event,
            &self.window.native_window().keyboard_focus(),
            blocked,
            &encoder,
        );
        match outcome {
            Ok(Output::None) => {}
            Ok(Output::Action(action)) => self.keyboard_action(action),
            Ok(Output::Bytes(bytes)) => {
                if self.tabs.enqueue_active_input(target, &bytes) {
                    self.notice = None;
                    self.keyboard_scroll(Scroll::Bottom);
                } else {
                    self.notice = Some(Notice::InputRejected);
                }
                self.dirty = true;
            }
            Err(_) => {
                self.notice = Some(Notice::InputRejected);
                self.dirty = true;
            }
        }
    }

    fn keyboard_action(&mut self, action: BindingAction) {
        self.window.native_window().discard_dead_key();
        match action {
            BindingAction::NewTab => {
                self.open_backend(self.windows_pty);
            }
            BindingAction::ClosePane => {
                self.cancel_pointer();
                self.cancel_ime();
                self.cancel_paste();
                self.close_prompt = crate::runtime_shared::ClosePrompt::capture(
                    &self.window.native_window().keyboard_focus(),
                );
                self.dirty = true;
            }
            BindingAction::PaneLeft
            | BindingAction::PaneRight
            | BindingAction::PaneUp
            | BindingAction::PaneDown => {
                if let Some(id) = crate::runtime_shared::pane_neighbor(
                    &self.tabs,
                    action,
                    self.layout().content,
                    (self.raster.cell_width, self.raster.cell_height),
                ) {
                    self.activate_tab(id);
                }
            }
            BindingAction::SplitHorizontal | BindingAction::SplitVertical => {
                let backend = self.active_backend();
                if self.new_session(backend, Some(action)).is_err() {
                    self.notice = Some(if backend == crate::config::WindowsPty::Msys2 {
                        Notice::MsysUnavailable
                    } else {
                        Notice::SplitRejected
                    });
                    self.dirty = true;
                } else {
                    self.notice = None;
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
            BindingAction::ScrollPageUp => self.keyboard_scroll(Scroll::PageUp),
            BindingAction::ScrollPageDown => self.keyboard_scroll(Scroll::PageDown),
            BindingAction::ScrollTop => self.keyboard_scroll(Scroll::Top),
            BindingAction::ScrollBottom => self.keyboard_scroll(Scroll::Bottom),
            BindingAction::FontIncrease => self.zoom_font(1),
            BindingAction::FontDecrease => self.zoom_font(-1),
            BindingAction::FontReset => self.zoom_font(0),
            BindingAction::Copy => self.copy_selection(),
            BindingAction::Paste => {
                self.receive_clipboard();
            }
            BindingAction::ImeToggle => {}
        }
        self.dirty = true;
    }

    pub(super) fn keyboard_scroll(&mut self, scroll: Scroll) {
        self.dirty |= self.selection_input.cancel(&mut self.tabs);
        if let Some(tab) = self.tabs.active().and_then(|id| self.tabs.get_mut(id)) {
            self.dirty |= tab.terminal_mut().scroll_viewport(scroll).unwrap_or(false);
        }
    }
}
