use super::{MAX_TOTAL_TAB_CELLS, TabPty, TabRegistry};
use crate::error::{AppError, Component};
use crate::renderer::raster::Raster;
use crate::{
    TabId,
    pty::{PtyResizeError, PtyResizeResult, PtySize},
};
use std::io::ErrorKind;

pub trait TabPtyResize: TabPty {
    fn resize(&mut self, size: PtySize) -> Result<PtyResizeResult, PtyResizeError>;
}
impl TabPtyResize for crate::pty::PtySession {
    fn resize(&mut self, size: PtySize) -> Result<PtyResizeResult, PtyResizeError> {
        self.resize(size)
    }
}
impl<P: TabPtyResize> TabRegistry<P> {
    /// Sync only the accepted grid of this Tab; rejected geometry never reaches a PTY.
    /// Report failures to the caller's existing session-stop policy.
    pub fn sync_pty_size(&mut self, id: TabId) -> Result<PtyResizeResult, PtyResizeError> {
        let error = || PtyResizeError {
            tab: id,
            error: AppError::new(Component::Pty, ErrorKind::NotConnected),
        };
        let tab = self.get_mut(id).ok_or_else(error)?;
        let snapshot = tab.terminal.snapshot().ok_or_else(error)?;
        let size = PtySize {
            rows: snapshot.rows as u16,
            columns: snapshot.columns as u16,
        };
        let pty = tab
            .pty
            .as_mut()
            .filter(|pty| pty.tab() == id)
            .ok_or_else(error)?;
        pty.resize(size)
    }
}

impl<P: TabPty> TabRegistry<P> {
    /// A first configure may fit the surface budget but exceed the grid/history
    /// budget. Start a clipped 24x80 (or smaller) grid instead of losing startup.
    pub(crate) fn initial_size(&self, rows: u32, columns: u32) -> (u16, u16) {
        let requested = u16::try_from(rows).ok().zip(u16::try_from(columns).ok());
        requested
            .filter(|&(rows, columns)| {
                crate::terminal::cell_reservation(rows, columns, self.scrollback_lines).is_some()
            })
            .unwrap_or((rows.clamp(1, 24) as u16, columns.clamp(2, 80) as u16))
    }

    /// Raster metrics remain valid even when a requested grid resize is rejected.
    #[cfg(test)]
    pub(crate) fn set_cell_pixels(&mut self, cell: (u32, u32)) {
        for tab in &mut self.entries {
            tab.terminal.set_cell_pixels(cell);
        }
    }

    pub(crate) fn sync_font(&self, raster: &mut Raster) {
        raster.use_font(self.active.and_then(|id| self.get(id)?.font_size));
    }

    pub fn pane_rect(
        &self,
        id: TabId,
        size: (u32, u32),
        cell: (u32, u32),
    ) -> Option<crate::damage::Rect> {
        let tree = self.tree(id)?;
        if !tree.is_split() {
            return Some(crate::damage::Rect {
                x: 0,
                y: 0,
                width: size.0,
                height: size.1,
            });
        }
        tree.rect(self.get(id)?.pane, size, cell)
    }

    fn pane_grid(
        &self,
        id: TabId,
        size: (u32, u32),
        cell: (u32, u32),
    ) -> Result<(u16, u16), AppError> {
        let rect = self
            .pane_rect(id, size, cell)
            .ok_or_else(|| AppError::new(Component::Terminal, ErrorKind::InvalidInput))?;
        Self::grid_for((rect.width, rect.height), cell)
    }

    pub(crate) fn change_font(
        &mut self,
        raster: &mut Raster,
        size: (u32, u32),
        font: Option<f64>,
    ) -> Result<bool, AppError> {
        let invalid = || AppError::new(Component::Terminal, ErrorKind::InvalidInput);
        let id = self.active.ok_or_else(invalid)?;
        let tab = self.get(id).ok_or_else(invalid)?;
        if tab.font_size == font || tab.failure.is_some() {
            return Ok(false);
        }
        let cell = raster.cell_for(font).map_err(|_| invalid())?;
        let owner = tab.pane.tab;
        let mut grids = Vec::with_capacity(self.entries.len());
        for tab in &self.entries {
            let grid = tab.terminal.snapshot().ok_or_else(invalid)?;
            grids.push(if tab.pane.tab == owner {
                self.pane_grid(tab.id, size, cell)?
            } else {
                (grid.rows as u16, grid.columns as u16)
            });
        }
        self.resize_grids(&grids)?;
        for tab in self.entries.iter_mut().filter(|t| t.pane.tab == owner) {
            tab.font_size = font;
            tab.terminal.set_cell_pixels(cell);
        }
        self.sync_font(raster);
        Ok(true)
    }

    fn grid_for(size: (u32, u32), cell: (u32, u32)) -> Result<(u16, u16), AppError> {
        let invalid = |_| AppError::new(Component::Terminal, ErrorKind::InvalidInput);
        let rows = u16::try_from((size.1 / cell.1).max(1)).map_err(invalid)?;
        let columns = u16::try_from((size.0 / cell.0).max(2)).map_err(invalid)?;
        Ok((rows, columns))
    }

    pub(crate) fn resize_view(
        &mut self,
        raster: &Raster,
        size: (u32, u32),
    ) -> Result<bool, AppError> {
        let invalid = || AppError::new(Component::Terminal, ErrorKind::InvalidInput);
        let mut cells = Vec::with_capacity(self.entries.len());
        let mut grids = Vec::with_capacity(self.entries.len());
        for tab in &self.entries {
            let cell = raster.cell_for(tab.font_size).map_err(|_| invalid())?;
            cells.push(cell);
            grids.push(self.pane_grid(tab.id, size, cell)?);
        }
        let changed = self.resize_grids(&grids)?;
        for (tab, cell) in self.entries.iter_mut().zip(cells) {
            tab.terminal.set_cell_pixels(cell);
        }
        Ok(changed)
    }

    pub fn resize_all(&mut self, rows: u16, columns: u16) -> Result<bool, AppError> {
        let invalid = || AppError::new(Component::Terminal, ErrorKind::InvalidInput);
        crate::terminal::cell_reservation(rows, columns, self.scrollback_lines)
            .ok_or_else(invalid)?;
        self.resize_grids(&vec![(rows, columns); self.entries.len()])
    }

    /// Validate every grid and the combined reservation before mutating any Tab.
    fn resize_grids(&mut self, grids: &[(u16, u16)]) -> Result<bool, AppError> {
        let invalid = || AppError::new(Component::Terminal, ErrorKind::InvalidInput);
        // The core retains Vec row capacities on shrink. Keep conservative high-water
        // dimensions until close instead of lending retained capacity to new Tabs.
        let reservations: Vec<_> = self
            .entries
            .iter()
            .zip(grids)
            .map(|(tab, &(rows, columns))| {
                crate::terminal::cell_reservation(rows, columns, self.scrollback_lines)
                    .ok_or_else(invalid)?;
                crate::terminal::cell_reservation(
                    rows.max(tab.reserved_rows),
                    columns.max(tab.reserved_columns),
                    if tab.failure.is_some() {
                        0
                    } else {
                        self.scrollback_lines
                    },
                )
                .ok_or_else(invalid)
            })
            .collect::<Result<_, _>>()?;
        if reservations
            .iter()
            .try_fold(0usize, |sum, value| sum.checked_add(*value))
            .is_none_or(|total| total > MAX_TOTAL_TAB_CELLS)
            || self
                .entries
                .iter()
                .any(|tab| tab.terminal.snapshot().is_none())
        {
            return Err(invalid());
        }
        let allocations = self
            .entries
            .iter()
            .zip(grids)
            .map(|(tab, &(rows, columns))| {
                tab.terminal
                    .resize_allocation(rows, columns)
                    .ok_or_else(invalid)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let total: usize = allocations.iter().map(|(retained, _)| retained).sum();
        if total > super::MAX_TOTAL_TAB_ALLOCATION_CELLS
            || allocations.iter().any(|(retained, peak)| {
                total + peak - retained > super::MAX_TOTAL_TAB_ALLOCATION_CELLS
            })
        {
            return Err(invalid());
        }
        let mut changed = false;
        for ((tab, reservation), &(rows, columns)) in
            self.entries.iter_mut().zip(reservations).zip(grids)
        {
            let snapshot = tab.terminal.snapshot().ok_or_else(invalid)?;
            if snapshot.rows != usize::from(rows) || snapshot.columns != usize::from(columns) {
                tab.terminal
                    .resize(rows, columns)
                    .map_err(|error| error.error)?;
                tab.reserved_cells = reservation;
                tab.reserved_rows = tab.reserved_rows.max(rows);
                tab.reserved_columns = tab.reserved_columns.max(columns);
                tab.dirty = true;
                changed = true;
            }
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TabId, tabs::tests::FakePty};
    #[test]
    fn resize_releases_spare_rows() {
        use crate::clock::FakeClock;
        use alacritty_terminal::index::{Column, Line};
        use std::{sync::Arc, time::Duration};
        let clock = FakeClock::default();
        let mut tabs = TabRegistry::<FakePty>::with_scrollback(100).unwrap();
        let mut discarded = Vec::new();
        for id in [TabId(1), TabId(2)] {
            tabs.insert(id, 8, 20).unwrap();
            let term = tabs.get_mut(id).unwrap().terminal_mut();
            for bytes in [
                "主畫面e\u{301}\x1b7\x1b[8;1Hx\u{301}\x1b[H",
                "\x1b[?1049h\x1b[H替代e\u{301}\x1b7\x1b[8;1Hy\u{301}\x1b[H",
            ] {
                term.feed(id, bytes.as_bytes()).unwrap();
                let cell = &term.grid().unwrap()[Line(7)][Column(0)];
                discarded.push(Arc::downgrade(cell.extra.as_ref().unwrap()));
            }
            if id == TabId(1) {
                term.feed(id, b"\x1b[?1049l").unwrap();
            }
        }
        assert!(tabs.resize_all(6, 20).unwrap());
        let first = tabs.refresh_deadlines(&clock).unwrap();
        assert_eq!(first.remaining(&clock), Duration::from_millis(250));
        clock.advance(Duration::from_millis(200)).unwrap();
        assert!(tabs.resize_all(4, 20).unwrap());
        let next = tabs.refresh_deadlines(&clock).unwrap();
        clock.advance(Duration::from_millis(249)).unwrap();
        assert!(!tabs.resize_all(4, 20).unwrap());
        assert!(tabs.resize_all(0, 20).is_err());
        assert_eq!(tabs.refresh_deadlines(&clock), Some(next));
        assert!(discarded.iter().all(|cell| cell.upgrade().is_some()));
        let budget = tabs.allocated_cells();
        clock.advance(Duration::from_millis(1)).unwrap();
        assert_eq!(tabs.refresh_deadlines(&clock), None);
        assert_eq!(
            discarded
                .iter()
                .map(|cell| cell.upgrade().is_some())
                .collect::<Vec<_>>(),
            [false, false, true, false]
        );
        assert_eq!(tabs.allocated_cells(), budget);
        let alt = tabs.get_mut(TabId(2)).unwrap().terminal_mut();
        assert!(
            alt.mode()
                .unwrap()
                .contains(alacritty_terminal::term::TermMode::ALT_SCREEN)
        );
        assert_eq!(alt.grid().unwrap()[Line(0)][Column(0)].c, '替');
        alt.feed(TabId(2), b"\x1b[?1049l").unwrap();
        assert_eq!(tabs.refresh_deadlines(&clock), None);
        assert!(discarded.iter().all(|cell| cell.upgrade().is_none()));
        for id in [TabId(1), TabId(2)] {
            let grid = tabs.get(id).unwrap().terminal().grid().unwrap();
            assert_eq!(grid[Line(0)][Column(0)].c, '主');
            assert_eq!(grid[Line(0)][Column(6)].zerowidth(), Some(&['\u{301}'][..]));
        }
    }

    #[test]
    fn tab_font_geometry_is_independent() {
        use crate::{config::Config, renderer::raster::Raster};
        let font = ab_glyph::FontVec::try_from_vec(
            include_bytes!("../../tests/fixtures/fallback-primary.ttf").to_vec(),
        )
        .unwrap();
        let mut raster = Raster::new(vec![font], &Config::default()).unwrap();
        let mut tabs = TabRegistry::<FakePty>::with_scrollback(0).unwrap();
        for id in 1..=2 {
            tabs.insert(TabId(id), 2, 8).unwrap();
        }
        let grid = |tabs: &TabRegistry<FakePty>, id| {
            let snap = tabs.get(TabId(id)).unwrap().terminal().snapshot().unwrap();
            (snap.rows, snap.columns)
        };
        let ui = raster.ui_cell();
        tabs.resize_view(&raster, (800, 480)).unwrap();
        let original = grid(&tabs, 2);
        // 視窗尺寸改變訊息尚未處理，縮放唔可以提前改動背景 Tab。
        tabs.change_font(&mut raster, (760, 460), Some(32.0))
            .unwrap();
        assert!(grid(&tabs, 1).0 < original.0);
        assert_eq!(grid(&tabs, 2), original);
        assert_eq!(ui, raster.ui_cell());
        tabs.activate(TabId(2));
        tabs.sync_font(&mut raster);
        assert_eq!(ui, (raster.cell_width, raster.cell_height));
        tabs.activate(TabId(1));
        tabs.sync_font(&mut raster);
        assert!(raster.cell_height > ui.1);
        raster.set_scale(2);
        tabs.resize_view(&raster, (1600, 960)).unwrap();
        assert_eq!(grid(&tabs, 2), original);
        assert!(
            tabs.change_font(&mut raster, (u32::MAX, u32::MAX), Some(8.0))
                .is_err()
        );
        assert_eq!(tabs.get(TabId(1)).unwrap().font_size, Some(32.0));
        tabs.change_font(&mut raster, (1600, 960), None).unwrap();
        assert_eq!(grid(&tabs, 1), original);
    }

    #[test]
    fn runtime_resize_updates_tab_budgets() {
        let mut tabs = TabRegistry::<FakePty>::with_scrollback(10_000).unwrap();
        for id in 1..=5 {
            tabs.insert(TabId(id), 2, 8).unwrap();
        }
        assert!(tabs.resize_all(20, 80).unwrap());
        assert_eq!(
            tabs.reserved_cells(),
            5 * crate::terminal::cell_reservation(20, 80, 10_000).unwrap()
        );
        assert!(!tabs.resize_all(20, 80).unwrap());
        let reservation = tabs.reserved_cells();
        // Even under a rejected configure, a newly inserted Tab receives actual cell pixels.
        tabs.insert(TabId(6), 2, 8).unwrap();
        tabs.set_cell_pixels((9, 21));
        assert!(tabs.resize_all(20, 150).is_err());
        let newest = tabs.get_mut(TabId(6)).unwrap().terminal_mut();
        newest.feed(TabId(6), b"\x1b[14t").unwrap();
        assert_eq!(newest.take_core_replies().0, b"\x1b[4;42;72t");
        tabs.close(TabId(6));
        assert!(tabs.resize_all(20, 150).is_err()); // Each fits, combined budget does not.
        assert!(tabs.resize_all(0, 80).is_err());
        assert_eq!(tabs.reserved_cells(), reservation);
        for id in tabs.ids() {
            let snapshot = tabs.get(id).unwrap().terminal().snapshot().unwrap();
            assert_eq!((snapshot.rows, snapshot.columns), (20, 80));
        }
        assert!(tabs.resize_all(10, 40).unwrap());
        assert_eq!(
            tabs.reserved_cells(),
            reservation,
            "shrinking must not release retained core row capacity"
        );
    }
}
