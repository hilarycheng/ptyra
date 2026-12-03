use super::{Runtime, notice::Notice, paste::Paste};
use crate::{
    clipboard::{
        SelectionKind,
        windows::{Error, native::Clipboard, read},
    },
    input::windows::Event,
};

impl Runtime {
    pub(super) fn receive_clipboard(&mut self) {
        if let Err(notice) = self.start_paste() {
            self.notice = Some(notice);
            self.dirty = true;
            return;
        }
        let result = {
            read::receive(
                self.clipboard_limit,
                &mut Clipboard::new(self.window.native_window()),
            )
            .map_err(|error| match error {
                Error::TooLarge => Notice::TooLarge,
                Error::InvalidText => Notice::ClipboardUtf16,
                Error::Busy => Notice::Busy,
                Error::Unavailable => Notice::NonText,
                Error::Changed => Notice::OwnerChanged,
                Error::Failed => Notice::TransferFailed,
            })
        };
        match result {
            Ok(text) => self.complete_paste(text),
            Err(notice) => {
                self.cancel_paste();
                self.notice = Some(notice);
            }
        }
        self.dirty = true;
    }
    fn start_paste(&mut self) -> Result<(), Notice> {
        if self.paste.is_some() {
            return Err(Notice::Busy);
        }
        self.cancel_ime();
        let paste = Paste::capture_selection(
            &self.window.native_window().keyboard_focus(),
            SelectionKind::Clipboard,
        )
        .map_err(|_| Notice::TargetChanged)?;
        if self.tabs.active() != Some(paste.target.tab) {
            return Err(Notice::TargetChanged);
        }
        let pty = self
            .tabs
            .get_mut(paste.target.tab)
            .and_then(|tab| tab.pty_mut())
            .ok_or(Notice::TargetChanged)?;
        if pty.has_paste() {
            return Err(Notice::Busy);
        }
        pty.reserve_paste().map_err(|_| Notice::Busy)?;
        self.paste = Some(paste);
        self.cancel_pointer();
        self.notice = None;
        Ok(())
    }
    fn complete_paste(&mut self, text: String) {
        let empty = text.is_empty();
        let result = self
            .paste
            .as_mut()
            .ok_or("paste target changed")
            .and_then(|paste| {
                let terminal = self
                    .tabs
                    .get(paste.target.tab)
                    .ok_or("paste target changed")?
                    .terminal();
                paste.complete(
                    &self.window.native_window().keyboard_focus(),
                    terminal,
                    text,
                )
            });
        if let Err(error) = result {
            self.cancel_paste();
            self.notice = Some(Notice::from_error(error));
        } else if empty {
            self.cancel_paste();
            self.notice = Some(Notice::Empty);
        } else {
            self.pump_paste();
        }
        self.dirty = true;
    }
    pub(super) fn cancel_paste(&mut self) {
        self.dirty |= self.presented_paste.take().is_some();
        if let Some(paste) = self.paste.take()
            && let Some(pty) = self
                .tabs
                .get_mut(paste.target.tab)
                .and_then(|tab| tab.pty_mut())
        {
            pty.cancel_paste();
        }
    }
    pub(super) fn pump_paste(&mut self) {
        if self.paste.as_ref().is_some_and(|paste| {
            !paste.valid(&self.window.native_window().keyboard_focus())
                || self.tabs.active() != Some(paste.target.tab)
        }) {
            self.cancel_paste();
            return;
        }
        let Some(paste) = self.paste.as_mut() else {
            return;
        };
        let Some(pty) = self
            .tabs
            .get_mut(paste.target.tab)
            .and_then(|tab| tab.pty_mut())
        else {
            self.cancel_paste();
            return;
        };
        if paste.queued {
            if !pty.has_paste() {
                self.paste = None;
            }
            return;
        }
        let Some(pending) = paste.pending.as_mut() else {
            return;
        };
        let bracketed = pending.bracketed();
        let Some(bytes) = pending.ready_bytes() else {
            return;
        };
        match pty.enqueue_paste(bytes, bracketed) {
            Ok(_) => {
                paste.queued = true;
                paste.pending = None;
            }
            Err(error) if error.reason == crate::pty::PtyWriteFailure::QueueFull => {}
            Err(_) => {
                self.cancel_paste();
                self.notice = Some(Notice::TargetChanged);
                self.dirty = true;
            }
        }
    }
    pub(super) fn paste_prompt_event(&mut self, event: &Event) {
        let focus = self.window.native_window().keyboard_focus();
        if !self.keyboard.fresh_press(event, &focus) {
            return;
        }
        let Some(key) = event.key() else {
            return;
        };
        let Some(token) = self
            .paste
            .as_ref()
            .and_then(|paste| paste.prompt_token(&focus))
        else {
            return;
        };
        let cancel = key.symbol == 0xff1b;
        let accept = matches!(key.symbol, 0xff0d | 0xff8d)
            && !key.modifiers.ctrl()
            && !key.modifiers.alt()
            && !key.modifiers.shift()
            && self
                .presented_paste
                .as_ref()
                .is_some_and(|shown| std::sync::Arc::ptr_eq(shown, &token));
        if (cancel || accept)
            && self
                .paste
                .as_mut()
                .is_some_and(|paste| paste.decide(&focus, &token, accept))
        {
            drop(focus);
            self.presented_paste = None;
            self.dirty = true;
            if cancel {
                self.cancel_paste();
            } else {
                self.pump_paste();
            }
        }
    }
}

#[cfg(test)]
#[path = "windows_paste_tests.rs"]
mod tests;
