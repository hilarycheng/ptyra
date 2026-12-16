use super::{Runtime, notice::Notice};
use alacritty_terminal::grid::Scroll;

impl Runtime {
    pub(super) fn cancel_ime(&mut self) {
        self.window.native_window().cancel_ime();
        self.candidate = None;
        self.ime.clear();
        self.dirty = true;
    }

    pub(super) fn ime_event(&mut self, event: crate::ime::windows::Event) {
        if self.quit || self.close_prompt.is_some() || self.menu.is_some() || self.paste.is_some() {
            self.cancel_ime();
            return;
        }
        let Some((target, text)) = self
            .ime
            .apply(event, &self.window.native_window().keyboard_focus())
        else {
            return;
        };
        self.candidate = None;
        self.dirty = true;
        if self.tabs.active() != Some(target) {
            self.cancel_ime();
            return;
        }
        if !text.is_empty() {
            let accepted = self
                .tabs
                .get_mut(target)
                .and_then(|tab| tab.pty_mut())
                .is_some_and(|pty| pty.enqueue_write(text.as_bytes()).is_ok());
            if accepted {
                self.notice = None;
                self.keyboard_scroll(Scroll::Bottom);
            } else {
                // Same bounded queue policy as keyboard input: report rejection, never replay a commit.
                self.notice = Some(Notice::InputRejected);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::Config,
        ime::windows::{Source, preedit},
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    #[test]
    fn windows_ime_runtime_preedit_and_commit_use_original_conpty() {
        let mut app = Runtime::new(Config::default()).unwrap();
        let first = app.new_tab().unwrap();
        let second = app.new_tab().unwrap();
        let hwnd = app.window.native_window().live_hwnd().unwrap();
        // SAFETY: only our hidden fixture HWND receives this synthetic focus event.
        unsafe {
            SendMessageW(hwnd, WM_SETFOCUS, 0, 0);
        }
        app.pump().unwrap();
        let pending = |app: &Runtime, id| {
            app.tabs
                .get(id)
                .unwrap()
                .pty()
                .unwrap()
                .pending_write_bytes()
        };
        let initial = pending(&app, second);
        let mut source = Source::default();
        let event = source
            .start(&app.window.native_window().keyboard_focus())
            .unwrap();
        app.ime_event(event);
        let units: Vec<_> = "倉頡𠀀".encode_utf16().collect();
        let event = source
            .update(
                &app.window.native_window().keyboard_focus(),
                Some(preedit(&units, 4).unwrap()),
                None,
            )
            .unwrap()
            .unwrap();
        app.ime_event(event);
        assert_eq!(
            pending(&app, second),
            initial,
            "preedit must never enter PTY"
        );
        assert_eq!(
            app.ime
                .preedit(&app.window.native_window().keyboard_focus())
                .unwrap()
                .text,
            "倉頡𠀀"
        );
        app.draw().unwrap();
        let event = source
            .update(
                &app.window.native_window().keyboard_focus(),
                None,
                Some("倉頡𠀀".into()),
            )
            .unwrap()
            .unwrap();
        app.ime_event(event.clone());
        app.ime_event(event);
        app.ime_event(source.end().unwrap());
        assert_eq!(pending(&app, second), initial + "倉頡𠀀".len());
        let event = source
            .start(&app.window.native_window().keyboard_focus())
            .unwrap();
        app.ime_event(event);
        let stale = source
            .update(
                &app.window.native_window().keyboard_focus(),
                None,
                Some("不能誤送".into()),
            )
            .unwrap()
            .unwrap();
        app.activate_tab(first);
        let first_pending = pending(&app, first);
        app.ime_event(stale);
        assert_eq!(pending(&app, first), first_pending);
        assert!(
            app.ime
                .preedit(&app.window.native_window().keyboard_focus())
                .is_none()
        );
        app.close_all();
        app.finish_shutdown().unwrap();
    }
}
