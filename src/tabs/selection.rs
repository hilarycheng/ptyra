use super::Tab;
use crate::selection::Screen;
use alacritty_terminal::{grid::Dimensions, index::Point, selection::SelectionRange};

#[cfg_attr(
    target_os = "windows",
    allow(
        dead_code,
        reason = "Windows selection input is TASK-235; shared selection tests remain enabled"
    )
)]
pub(crate) enum SelectionAction {
    Press,
    Motion,
    Release,
    Word,
    Line,
}
impl<P> Tab<P> {
    pub(super) fn sync_reset(&mut self) {
        if self.terminal.take_reset() {
            self.frozen_selection = None;
            self.saved_selection = None;
            self.selections = crate::selection::TabSelections::new(self.id);
            self.selection_epoch = self.terminal.content_epoch();
            self.dirty = true;
        }
    }

    #[cfg_attr(
        target_os = "windows",
        allow(
            dead_code,
            reason = "Windows selection input is TASK-235; shared selection tests remain enabled"
        )
    )]
    pub(crate) fn begin_selection_snapshot(&mut self) -> bool {
        self.frozen_selection = None;
        self.saved_selection = None;
        self.sync_selection_epoch();
        self.frozen_selection = self.terminal.selection_snapshot();
        self.frozen_selection.is_some()
    }

    pub(crate) fn frozen_selection(&self) -> Option<&crate::terminal::SelectionSnapshot> {
        let frozen = self.frozen_selection.as_ref()?;
        let grid = self.terminal.grid()?;
        (self.failure.is_none()
            && grid.screen_lines() == frozen.grid.screen_lines()
            && self.terminal.selection_layout_epoch() == Some(frozen.layout_epoch)
            && grid.columns() == frozen.grid.columns()
            && Screen::from_mode(self.terminal.mode()?) == frozen.screen)
            .then_some(frozen)
    }

    #[cfg_attr(
        target_os = "windows",
        allow(dead_code, reason = "Windows selection input is TASK-235")
    )]
    pub(crate) fn scroll_selection(&mut self, lines: i32) -> bool {
        if self.frozen_selection().is_none() {
            return false;
        }
        let changed = self.frozen_selection.as_mut().unwrap().scroll(lines);
        self.dirty |= changed;
        changed
    }

    #[cfg_attr(
        target_os = "windows",
        allow(
            dead_code,
            reason = "Windows selection input is TASK-235; shared selection tests remain enabled"
        )
    )]
    pub(crate) fn selection_owner(&self) -> Option<(Screen, u64, usize)> {
        if let Some(frozen) = self.frozen_selection() {
            Some((frozen.screen, self.selection_epoch?, frozen.offset))
        } else {
            Some((
                Screen::from_mode(self.terminal.mode()?),
                self.terminal.content_epoch()?,
                self.terminal.grid()?.display_offset(),
            ))
        }
    }

    #[cfg_attr(
        target_os = "windows",
        allow(
            dead_code,
            reason = "Windows selection input is TASK-235; shared selection tests remain enabled"
        )
    )]
    pub(crate) fn copy_selection_text(&mut self, limit: usize) -> Result<String, &'static str> {
        self.sync_reset();
        if let Some(saved) = &self.saved_selection {
            let text = saved.as_ref().map_err(|error| *error)?;
            if text.len() > limit {
                return Err("selection exceeds clipboard limit");
            }
            let mut copy = String::new();
            copy.try_reserve_exact(text.len())
                .map_err(|_| "selection unavailable")?;
            copy.push_str(text);
            return Ok(copy);
        }
        let range = self.selection_range().ok_or("no valid selection")?;
        match self.frozen_selection() {
            Some(frozen) => frozen.copy(range, limit),
            None => self.terminal.copy_range_text_with_limit(range, limit),
        }
        .ok_or("selection exceeds clipboard limit")
    }

    pub(crate) fn selection_overlay_snapshot(
        &self,
    ) -> Option<crate::terminal::TerminalSnapshot<'_>> {
        let mut snapshot = match self.frozen_selection() {
            Some(frozen) => frozen.snapshot(self.id),
            None => self.terminal.snapshot()?,
        };
        snapshot.content.selection = self.selection_range();
        Some(snapshot)
    }

    pub(super) fn sync_selection_epoch(&mut self) {
        self.sync_reset();
        if self.frozen_selection().is_some() {
            return;
        }
        let epoch = self.terminal.content_epoch();
        if self.selection_epoch != epoch {
            self.selections = crate::selection::TabSelections::new(self.id);
            self.selection_epoch = epoch;
        }
    }
    pub fn selection_range(&self) -> Option<SelectionRange> {
        if let Some(frozen) = self.frozen_selection() {
            let range = self.selections.range(self.id, frozen.screen)?;
            return frozen.range(range);
        }
        if self.selection_epoch.is_none() || self.selection_epoch != self.terminal.content_epoch() {
            return None;
        }
        let screen = Screen::from_mode(self.terminal.mode()?);
        crate::selection::whole_glyph_range(
            self.terminal.grid()?,
            self.selections.range(self.id, screen)?,
        )
    }
    #[cfg_attr(
        target_os = "windows",
        allow(
            dead_code,
            reason = "Windows selection input is TASK-235; shared selection tests remain enabled"
        )
    )]
    pub(crate) fn select(&mut self, screen: Screen, action: SelectionAction, point: Point) -> bool {
        if matches!(
            action,
            SelectionAction::Press | SelectionAction::Word | SelectionAction::Line
        ) {
            self.saved_selection = None;
        }
        self.sync_selection_epoch();
        if self.selection_epoch.is_none() {
            return false;
        }
        let selection = self
            .selections
            .selection_mut(self.id, screen)
            .expect("owned selection");
        let changed = match action {
            SelectionAction::Press => selection.press(self.id, point),
            SelectionAction::Motion => selection.motion(self.id, point),
            SelectionAction::Release => selection.release(self.id, point),
            SelectionAction::Word => self
                .terminal
                .grid()
                .and_then(|grid| selection.double_click(self.id, grid, point)),
            SelectionAction::Line => self
                .terminal
                .grid()
                .and_then(|grid| selection.triple_click(self.id, grid, point)),
        }
        .is_some();
        self.dirty |= changed;
        changed
    }
    #[cfg_attr(
        target_os = "windows",
        allow(
            dead_code,
            reason = "Windows selection input is TASK-235; shared selection tests remain enabled"
        )
    )]
    pub(crate) fn cancel_selection_drag(&mut self, screen: Screen) {
        self.frozen_selection = None;
        self.selections
            .selection_mut(self.id, screen)
            .expect("owned selection")
            .cancel();
        self.dirty = true;
    }
}

impl<P: super::TabPty> super::TabRegistry<P> {
    #[cfg_attr(
        target_os = "windows",
        allow(
            dead_code,
            reason = "Windows selection input is TASK-235; shared selection tests remain enabled"
        )
    )]
    pub(crate) fn save_selection(
        &mut self,
        id: crate::TabId,
        limit: usize,
    ) -> Result<(), &'static str> {
        let used: usize = self
            .entries
            .iter()
            .filter(|tab| tab.id != id)
            .filter_map(|tab| tab.saved_selection.as_ref()?.as_ref().ok())
            .map(String::len)
            .sum();
        let tab = self.get_mut(id).ok_or("selection unavailable")?;
        let text = tab.copy_selection_text(
            limit.min(crate::clipboard::write::MAX_CLIPBOARD_BYTES.saturating_sub(used)),
        );
        let result = text.as_ref().map(|_| ()).map_err(|error| *error);
        tab.saved_selection = Some(text);
        tab.frozen_selection = None;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        TabId,
        clipboard::write::MAX_CLIPBOARD_BYTES,
        tabs::{TabRegistry, tests::FakePty},
    };
    use alacritty_terminal::index::{Column, Line};

    #[test]
    fn terminal_reset_clears_history_modes_and_saved_selection() {
        use alacritty_terminal::{
            grid::Scroll,
            index::{Column, Line},
            term::TermMode,
        };
        for alternate in [false, true] {
            let mut tabs = TabRegistry::<FakePty>::with_scrollback(20).unwrap();
            let id = TabId(1);
            for target in [id, TabId(2)] {
                tabs.insert(target, 3, 8).unwrap();
                let tab = tabs.get_mut(target).unwrap();
                tab.terminal_mut()
                    .feed(target, b"old\r\nold\r\nold\r\nold")
                    .unwrap();
                tab.select(
                    Screen::Main,
                    SelectionAction::Press,
                    Point::new(Line(0), Column(0)),
                );
                tab.select(
                    Screen::Main,
                    SelectionAction::Release,
                    Point::new(Line(0), Column(2)),
                );
                tabs.save_selection(target, 1024).unwrap();
            }
            let tab = tabs.get_mut(id).unwrap();
            if alternate {
                tab.terminal_mut().feed(id, b"\x1b[?1049hALT").unwrap();
            }
            tab.terminal_mut()
                .feed(
                    id,
                    b"\x1b[31;44m\x1b[?1000h\x1b[?2004h\x1b[?1h\x1b=\x1b[?25l\x1b[>1u",
                )
                .unwrap();
            tab.terminal_mut().scroll_viewport(Scroll::Top).unwrap();
            // Split RIS must not clear state until the command is complete.
            tab.terminal_mut().feed(id, b"\x1b").unwrap();
            assert_eq!(tab.copy_selection_text(1024).unwrap(), "old");
            tab.terminal_mut().feed(id, b"c").unwrap();
            assert_eq!(tab.copy_selection_text(1024), Err("no valid selection"));
            assert!(tab.saved_selection.is_none());
            assert!(tab.selection_range().is_none());
            let grid = tab.terminal().grid().unwrap();
            assert_eq!(grid.history_size(), 0);
            assert_eq!(grid.display_offset(), 0);
            assert_eq!(grid.cursor.point, Point::new(Line(0), Column(0)));
            assert!(grid.display_iter().all(|cell| cell.c == ' '));
            assert_eq!(*tab.terminal().mode().unwrap(), TermMode::default());
            assert!(!tab.terminal_mut().scroll_viewport(Scroll::Top).unwrap());
            tab.terminal_mut().feed(id, b"\x1b[?1049h").unwrap();
            assert!(
                tab.terminal()
                    .grid()
                    .unwrap()
                    .display_iter()
                    .all(|cell| cell.c == ' ')
            );
            assert_eq!(
                tabs.get_mut(TabId(2))
                    .unwrap()
                    .copy_selection_text(1024)
                    .unwrap(),
                "old"
            );
            assert!(
                tabs.get(TabId(2))
                    .unwrap()
                    .terminal()
                    .grid()
                    .unwrap()
                    .history_size()
                    > 0
            );
        }
        assert!(crate::terminfo::SOURCE.contains("rs2=\\Ec,"));
    }

    #[test]
    fn selection_snapshots_share_a_bounded_text_budget() {
        let mut tabs = TabRegistry::<FakePty>::with_scrollback(0).unwrap();
        for id in [1, 2] {
            tabs.insert(TabId(id), 1, 8).unwrap();
        }
        tabs.get_mut(TabId(1)).unwrap().saved_selection =
            Some(Ok("x".repeat(MAX_CLIPBOARD_BYTES - 1)));
        let point = Point::new(Line(0), Column(0));
        let tab = tabs.get_mut(TabId(2)).unwrap();
        tab.terminal_mut().feed(TabId(2), "中".as_bytes()).unwrap();
        tab.select(Screen::Main, SelectionAction::Word, point);
        assert_eq!(
            tabs.save_selection(TabId(2), MAX_CLIPBOARD_BYTES),
            Err("selection exceeds clipboard limit")
        );
        tabs.close(TabId(1));
        tabs.get_mut(TabId(2))
            .unwrap()
            .select(Screen::Main, SelectionAction::Word, point);
        assert!(tabs.save_selection(TabId(2), MAX_CLIPBOARD_BYTES).is_ok());
        assert_eq!(
            tabs.get_mut(TabId(2))
                .unwrap()
                .copy_selection_text(3)
                .unwrap(),
            "中"
        );
        *tabs.get_mut(TabId(2)).unwrap().selections_mut() =
            crate::selection::TabSelections::new(TabId(2));
        assert_eq!(
            tabs.get_mut(TabId(2)).unwrap().copy_selection_text(3),
            Err("no valid selection")
        );
    }
}
