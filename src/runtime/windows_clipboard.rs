use super::{Runtime, notice::Notice};
use crate::{
    TabId,
    clipboard::{
        SelectionKind,
        windows::{self, Error, native::Clipboard},
    },
};

impl Runtime {
    pub(super) fn copy_selection(&mut self) {
        let result = self
            .tabs
            .active()
            .and_then(|id| self.tabs.get_mut(id))
            .ok_or("no valid selection")
            .and_then(|tab| tab.copy_selection_text(self.clipboard_limit));
        match result {
            Ok(text) => self.publish_clipboard(&text),
            Err(error) => self.notice = Some(Notice::from_error(error)),
        }
    }
    fn publish_clipboard(&mut self, text: &str) {
        self.notice = Some(
            match windows::publish(
                Some(text),
                self.clipboard_limit,
                &mut Clipboard::new(self.window.native_window()),
            ) {
                Ok(_) => Notice::Copied,
                Err(Error::TooLarge) => Notice::TooLarge,
                Err(Error::InvalidText) => Notice::ClipboardNul,
                Err(Error::Busy) => Notice::Busy,
                Err(Error::Failed) => Notice::TransferFailed,
                Err(Error::Unavailable) => Notice::NonText,
                Err(Error::Changed) => Notice::OwnerChanged,
            },
        );
        self.dirty = true;
    }
    pub(super) fn publish_osc52(&mut self, id: TabId) {
        // Drain rejected writes too; never replay them after focus or policy changes.
        for selection in [SelectionKind::Clipboard, SelectionKind::Primary] {
            let Some(write) = self
                .tabs
                .get_mut(id)
                .and_then(|tab| tab.terminal_mut().take_osc52_write(selection))
            else {
                continue;
            };
            if osc52_allowed(
                self.tabs.osc52_write_enabled(),
                selection,
                self.tabs.active(),
                self.window
                    .native_window()
                    .keyboard_focus()
                    .target()
                    .map(|t| t.tab),
                id,
            ) {
                self.publish_clipboard(&write.text);
            }
        }
    }
}

fn osc52_allowed(
    enabled: bool,
    selection: SelectionKind,
    active: Option<TabId>,
    focused: Option<TabId>,
    source: TabId,
) -> bool {
    enabled
        && selection == SelectionKind::Clipboard
        && active == Some(source)
        && focused == Some(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_osc52_requires_opt_in_and_focused_source() {
        let id = TabId(1);
        assert!(osc52_allowed(
            true,
            SelectionKind::Clipboard,
            Some(id),
            Some(id),
            id
        ));
        for (enabled, kind, active, focus) in [
            (false, SelectionKind::Clipboard, Some(id), Some(id)),
            (true, SelectionKind::Primary, Some(id), Some(id)),
            (true, SelectionKind::Clipboard, Some(TabId(2)), Some(id)),
            (true, SelectionKind::Clipboard, Some(id), None),
            (true, SelectionKind::Clipboard, Some(id), Some(TabId(2))),
        ] {
            assert!(!osc52_allowed(enabled, kind, active, focus, id));
        }
    }
}
