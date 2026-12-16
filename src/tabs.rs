//! Ordered, bounded ownership of independent Tab state. No platform I/O in registry operations.
pub mod bar;
mod failure;
pub mod output;
pub mod panes;
pub use failure::SessionFailure;
mod render;
mod resize;
pub use resize::TabPtyResize;
mod routing;
mod selection;
pub use routing::ImeRouteError;
pub(crate) use selection::SelectionAction;
mod title;
use crate::{
    TabId,
    error::{AppError, Component},
    selection::TabSelections,
    terminal::Terminal,
};
use std::io::ErrorKind;

pub const MAX_TABS: usize = 64;
/// Reserved grid/history slots, not measured bytes; glyph caches stay outside Tab ownership.
pub const MAX_TOTAL_TAB_CELLS: usize = 8_000_000;
/// Actual Cell capacity, including one in-flight resize, separate from logical slots.
pub const MAX_TOTAL_TAB_ALLOCATION_CELLS: usize = 40_000_000;

pub enum TabDirection {
    Next,
    Previous,
}

/// A single spawn effect; the adapter consumes it and attaches its result by TabId.
pub struct SpawnTab {
    pub tab: TabId,
    pub rows: u16,
    pub columns: u16,
}

/// Adapter cleanup owns only the removed session. PtySession Drop closes and reaps its own child.
pub struct ClosedTab<P> {
    pub tab: TabId,
    pub pty: Option<P>,
}

pub trait TabPty {
    fn tab(&self) -> TabId;
}

#[cfg(target_os = "linux")]
impl TabPty for crate::pty::PtySession {
    fn tab(&self) -> TabId {
        self.tab()
    }
}

pub struct Tab<P> {
    id: TabId,
    pane: panes::PaneId,
    pub(crate) font_size: Option<f64>,
    terminal: Terminal,
    pty: Option<P>,
    selections: TabSelections,
    selection_epoch: Option<u64>,
    frozen_selection: Option<crate::terminal::SelectionSnapshot>,
    saved_selection: Option<Result<String, &'static str>>,
    title: String,
    dirty: bool,
    preedit: Option<crate::ime::preedit::PreeditState>,
    exit_status: Option<std::process::ExitStatus>,
    failure: Option<SessionFailure>,
    reserved_cells: usize,
    reserved_rows: u16,
    reserved_columns: u16,
}

impl<P> Tab<P> {
    pub fn exit_status(&self) -> Option<std::process::ExitStatus> {
        self.exit_status
    }
    pub fn id(&self) -> TabId {
        self.id
    }
    pub fn pane(&self) -> panes::PaneId {
        self.pane
    }
    pub fn terminal(&self) -> &Terminal {
        &self.terminal
    }
    pub fn terminal_mut(&mut self) -> &mut Terminal {
        self.dirty = true;
        &mut self.terminal
    }
    pub fn pty(&self) -> Option<&P> {
        self.pty.as_ref()
    }
    pub fn pty_mut(&mut self) -> Option<&mut P> {
        self.pty.as_mut()
    }
    #[cfg(target_os = "windows")]
    pub(crate) fn take_pty(&mut self) -> Option<P> {
        self.pty.take()
    }
    pub fn selections(&self) -> &TabSelections {
        &self.selections
    }
    pub fn selections_mut(&mut self) -> &mut TabSelections {
        self.frozen_selection = None;
        self.saved_selection = None;
        self.sync_selection_epoch();
        self.dirty = true;
        &mut self.selections
    }
}

pub struct TabRegistry<P> {
    // 每個葉節點沿用唯一、永不重用嘅 PTY 路由 ID，避免重寫所有平台事件。
    // groups 只保存分頁次序、佈局同焦點。entries 包含全部 session，共用原有上限。
    pub(crate) divider_drag: Option<panes::Divider>,
    groups: Vec<panes::PaneTree>,
    entries: Vec<Tab<P>>,
    next_id: Option<u64>,
    active: Option<TabId>,
    render_target: Option<TabId>,
    scrollback_lines: usize,
    pub(crate) palette: crate::config::palette::Palette,
    graphics_budget: std::rc::Rc<crate::terminal::graphics::Budget>,
    pub(crate) image_limits: crate::kitty::graphics::decode::ImageLimits,
    osc52_write: bool,
    output_cursor: usize,
}

impl<P> Default for TabRegistry<P> {
    fn default() -> Self {
        Self {
            divider_drag: None,
            groups: Vec::new(),
            entries: Vec::new(),
            next_id: Some(1),
            active: None,
            render_target: None,
            scrollback_lines: crate::terminal::DEFAULT_SCROLLBACK_LINES,
            palette: crate::config::palette::Palette::default(),
            graphics_budget: std::rc::Rc::new(crate::terminal::graphics::Budget::new(
                crate::terminal::graphics::GLOBAL_BYTES,
            )),
            image_limits: Default::default(),
            osc52_write: false,
            output_cursor: 0,
        }
    }
}

impl<P: TabPty> TabRegistry<P> {
    /// Explicit application policy only; revocation clears pending writes on every live core.
    pub fn set_osc52_write_enabled(&mut self, enabled: bool) {
        self.osc52_write = enabled;
        for tab in &mut self.entries {
            // A stopped core has already discarded all of its pending requests.
            let _ = tab.terminal.set_osc52_write_enabled(enabled);
        }
    }

    pub fn osc52_write_enabled(&self) -> bool {
        self.osc52_write
    }

    pub fn reserved_cells(&self) -> usize {
        self.entries.iter().map(|tab| tab.reserved_cells).sum()
    }

    pub(crate) fn allocated_cells(&self) -> usize {
        self.entries
            .iter()
            .map(|tab| tab.terminal.allocated_cells())
            .sum()
    }

    /// Keep the PTY for final output drainage; child exit never closes other Tabs.
    pub fn apply_effect(&mut self, effect: &crate::AppEffect) -> bool {
        let crate::AppEffect::PtyExited { tab, status } = effect else {
            return false;
        };
        let Some(tab) = self
            .get_mut(*tab)
            .filter(|tab| tab.pty.is_some() && tab.exit_status.is_none())
        else {
            return false;
        };
        tab.exit_status = Some(*status);
        tab.dirty = true;
        true
    }

    pub fn with_scrollback(lines: usize) -> Result<Self, AppError> {
        if lines > crate::terminal::MAX_SCROLLBACK_LINES {
            return Err(AppError::new(Component::Config, ErrorKind::InvalidInput));
        }
        Ok(Self {
            scrollback_lines: lines,
            ..Self::default()
        })
    }

    /// One New Tab event reserves one state and emits one effect, without spawning in the reducer.
    pub fn new_tab(&mut self, rows: u16, columns: u16) -> Result<SpawnTab, AppError> {
        let id = TabId(
            self.next_id
                .ok_or_else(|| AppError::new(Component::Terminal, ErrorKind::InvalidInput))?,
        );
        self.insert(id, rows, columns)?;
        Ok(SpawnTab {
            tab: id,
            rows,
            columns,
        })
    }

    /// IDs are monotonic and never reused, including after a Tab closes.
    pub fn insert(&mut self, id: TabId, rows: u16, columns: u16) -> Result<(), AppError> {
        if self.next_id.is_none_or(|next| id.0 < next) || self.entries.len() >= MAX_TABS {
            return Err(AppError::new(Component::Terminal, ErrorKind::InvalidInput));
        }
        let reserved_cells =
            crate::terminal::cell_reservation(rows, columns, self.scrollback_lines)
                .ok_or_else(|| AppError::new(Component::Terminal, ErrorKind::InvalidInput))?;
        if reserved_cells > MAX_TOTAL_TAB_CELLS - self.reserved_cells()
            || reserved_cells > MAX_TOTAL_TAB_ALLOCATION_CELLS - self.allocated_cells()
        {
            return Err(AppError::new(Component::Terminal, ErrorKind::OutOfMemory));
        }
        self.entries
            .try_reserve(1)
            .map_err(|_| AppError::new(Component::Terminal, ErrorKind::OutOfMemory))?;
        let mut terminal = Terminal::with_scrollback(id, rows, columns, self.scrollback_lines)
            .map_err(|error| error.error)?;
        terminal.set_palette(self.palette);
        terminal.set_image_limits(self.image_limits)?;
        terminal.bind_graphics_budget(self.graphics_budget.clone())?;
        terminal
            .set_osc52_write_enabled(self.osc52_write)
            .map_err(|error| error.error)?;
        let tree = panes::PaneTree::new(id);
        let pane = tree.first().unwrap();
        self.groups.push(tree);
        self.entries.push(Tab {
            id,
            pane,
            font_size: None,
            terminal,
            pty: None,
            selections: TabSelections::new(id),
            selection_epoch: Some(0),
            frozen_selection: None,
            saved_selection: None,
            title: "Terminal".into(),
            dirty: true,
            preedit: None,
            exit_status: None,
            failure: None,
            reserved_cells,
            reserved_rows: rows,
            reserved_columns: columns,
        });
        self.next_id = id.0.checked_add(1);
        if self.active.is_none() {
            self.active = Some(id);
        }
        Ok(())
    }

    /// Return rejected sessions to the caller, rather than silently dropping a live child.
    pub fn attach_pty(&mut self, pty: P) -> Result<(), P> {
        let Some(tab) = self
            .get_mut(pty.tab())
            .filter(|tab| tab.pty.is_none() && tab.failure.is_none())
        else {
            return Err(pty);
        };
        tab.pty = Some(pty);
        Ok(())
    }

    pub(crate) fn sync_presented(&mut self) {
        if let Some(id) = self.active
            && let Some(tab) = self.get_mut(id)
        {
            tab.terminal.sync_presented();
        }
    }
    pub(crate) fn refresh_deadlines(
        &mut self,
        clock: &impl crate::clock::Clock,
    ) -> Option<crate::clock::Deadline> {
        self.entries
            .iter_mut()
            .flat_map(|tab| {
                let term = &mut tab.terminal;
                term.sync_update(clock)
                    .into_iter()
                    .chain(term.resize_deadline(clock))
            })
            .min_by_key(|deadline| deadline.remaining(clock))
    }

    pub fn ids(&self) -> impl Iterator<Item = TabId> + '_ {
        self.entries.iter().map(|tab| tab.id)
    }

    pub fn tree(&self, id: TabId) -> Option<&panes::PaneTree> {
        let owner = self.get(id)?.pane.tab;
        self.groups.iter().find(|g| g.owner() == Some(owner))
    }

    pub fn session(&self, pane: panes::PaneId) -> Option<TabId> {
        self.entries
            .iter()
            .find(|entry| entry.pane == pane)
            .map(|entry| entry.id)
    }

    pub fn tab_ids(&self) -> impl Iterator<Item = TabId> + '_ {
        self.groups.iter().filter_map(|g| self.session(g.focus()?))
    }

    /// 先驗證原格可分割，啟動成功後先改佈局。舊焦點留到平台完成輸入路由切換。
    pub fn spawn_pane(
        &mut self,
        source: TabId,
        axis: panes::Axis,
        size: (u32, u32),
        cell: (u32, u32),
        spawn: impl FnOnce(&SpawnTab) -> Result<P, &'static str>,
    ) -> Result<TabId, &'static str> {
        if self.active != Some(source) {
            return Err("stale pane focus");
        }
        let tree = self.tree(source).ok_or("missing pane")?;
        let current = tree.focus().ok_or("missing pane")?;
        let bounds = tree.rect(current, size, cell).ok_or("no space for pane")?;
        let fits = match axis {
            panes::Axis::Horizontal => bounds.width > cell.0.saturating_mul(4),
            panes::Axis::Vertical => bounds.height > cell.1.saturating_mul(2),
        };
        if !fits {
            return Err("no space for pane");
        }
        let mut plan = tree.clone();
        let next = plan.split(current, axis).ok_or("pane limit reached")?;
        let rect = plan.rect(next, size, cell).ok_or("no space for pane")?;
        let rows = u16::try_from(rect.height / cell.1).map_err(|_| "pane too tall")?;
        let columns = u16::try_from(rect.width / cell.0).map_err(|_| "pane too wide")?;
        let id = crate::runtime_shared::spawn_tab(self, rows, columns, spawn)?;
        if self.join_pane(source, id, axis).is_none() {
            self.close(id);
            return Err("pane attachment failed");
        }
        self.get_mut(id).unwrap().terminal.set_cell_pixels(cell);
        Ok(id)
    }

    /// 將剛建立嘅單格 session 掛到指定葉節點。平台同步焦點前保留舊焦點。
    pub fn join_pane(
        &mut self,
        source: TabId,
        new: TabId,
        axis: panes::Axis,
    ) -> Option<panes::PaneId> {
        let from = self.get(source)?;
        let original = from.pane;
        let font = from.font_size;
        if self.active != Some(source)
            || new == source
            || self.groups.last()?.owner() != Some(new)
            || self.tree(new)?.is_split()
        {
            return None;
        }
        let tree = self
            .groups
            .iter_mut()
            .find(|g| g.owner() == Some(original.tab))?;
        let pane = tree.split(original, axis)?;
        tree.select(original);
        self.groups.pop();
        let entry = self.get_mut(new).unwrap();
        entry.pane = pane;
        entry.font_size = font;
        Some(pane)
    }

    pub(crate) fn move_divider(&mut self, point: (i32, i32)) -> bool {
        let Some(d) = self.divider_drag else {
            return false;
        };
        let Some(id) = self.active.and_then(|id| self.get(id)).map(|t| t.pane.tab) else {
            return false;
        };
        self.groups
            .iter_mut()
            .find(|g| g.owner() == Some(id))
            .is_some_and(|g| g.drag(d, point))
    }
    pub fn pane_sessions(&self, id: TabId) -> Vec<TabId> {
        let Some(tab) = self.get(id) else {
            return vec![];
        };
        self.entries
            .iter()
            .filter(|t| t.pane.tab == tab.pane.tab)
            .map(|t| t.id)
            .collect()
    }
    pub fn visible(&self, id: TabId) -> bool {
        let Some(active) = self.active else {
            return false;
        };
        if id == active {
            return true;
        }
        self.get(id)
            .zip(self.get(active))
            .is_some_and(|(a, b)| a.pane.tab == b.pane.tab)
    }

    pub fn active(&self) -> Option<TabId> {
        self.active
    }

    /// Choose the next neighbor, or the previous neighbor when closing the last item.
    pub fn close(&mut self, id: TabId) -> Option<ClosedTab<P>> {
        let index = self.entries.iter().position(|tab| tab.id == id)?;
        let pane = self.entries[index].pane;
        let group = self
            .groups
            .iter()
            .position(|g| g.owner() == Some(pane.tab))?;
        self.divider_drag = None;
        if self.groups[group].remove(pane)? {
            self.groups.remove(group);
        }
        let removed = self.entries.remove(index);
        if self.active == Some(id) {
            self.active = self
                .groups
                .get(group.min(self.groups.len().saturating_sub(1)))
                .and_then(|g| self.session(g.focus()?));
        }
        Some(ClosedTab {
            tab: id,
            pty: removed.pty,
        })
    }

    pub fn cycle(&mut self, direction: TabDirection) -> Option<TabId> {
        let owner = self.get(self.active?)?.pane.tab;
        let index = self.groups.iter().position(|g| g.owner() == Some(owner))?;
        let count = self.groups.len();
        let next = match direction {
            TabDirection::Next => (index + 1) % count,
            TabDirection::Previous => (index + count - 1) % count,
        };
        let id = self.session(self.groups[next].focus()?)?;
        self.activate(id);
        Some(id)
    }

    /// False means no change, including unknown IDs; other Tab state is untouched.
    pub fn activate(&mut self, id: TabId) -> bool {
        if self.active == Some(id) || self.get(id).is_none() {
            return false;
        }
        let pane = self.get(id).unwrap().pane;
        if !self
            .groups
            .iter_mut()
            .any(|g| g.owner() == Some(pane.tab) && g.select(pane))
        {
            return false;
        }
        self.divider_drag = None;
        self.active = Some(id);
        true
    }
    pub fn get(&self, id: TabId) -> Option<&Tab<P>> {
        self.entries.iter().find(|tab| tab.id == id)
    }
    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab<P>> {
        self.entries.iter_mut().find(|tab| tab.id == id)
    }
}

#[cfg(test)]
mod tests;
