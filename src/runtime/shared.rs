//! Transactional native-session creation; the registry owns every terminal and PTY.
type Result<T> = std::result::Result<T, &'static str>;
use crate::{
    TabId,
    tabs::{SpawnTab, TabPty, TabRegistry},
};

pub(crate) fn spawn_tab<P: TabPty>(
    tabs: &mut TabRegistry<P>,
    rows: u16,
    columns: u16,
    spawn: impl FnOnce(&SpawnTab) -> Result<P>,
) -> Result<TabId> {
    let request = tabs
        .new_tab(rows, columns)
        .map_err(|_| "tab allocation limit reached")?;
    let result =
        spawn(&request).and_then(|pty| tabs.attach_pty(pty).map_err(|_| "invalid spawned tab"));
    if let Err(error) = result {
        tabs.close(request.tab);
        return Err(error);
    }
    Ok(request.tab)
}

/// A stale close does nothing; only the returned session is dropped/reaped.
#[cfg(any(test, target_os = "linux"))]
pub(crate) fn close_tab<P: TabPty>(tabs: &mut TabRegistry<P>, id: TabId) -> bool {
    tabs.close(id).is_some()
}

/// Bounded exit metadata, never terminal payloads. EOF policy is close-after-drain.
#[derive(Default)]
pub(crate) struct ExitHistory(
    pub std::collections::VecDeque<(TabId, Option<std::process::ExitStatus>)>,
);
impl ExitHistory {
    pub fn record<P: TabPty>(
        &mut self,
        tabs: &mut TabRegistry<P>,
        id: TabId,
        status: Option<std::process::ExitStatus>,
    ) {
        if tabs.get(id).is_none() || self.0.iter().any(|(old, _)| *old == id) {
            return;
        }
        if let Some(status) = status {
            tabs.apply_effect(&crate::AppEffect::PtyExited { tab: id, status });
        }
        if self.0.len() == crate::tabs::MAX_TABS {
            self.0.pop_front();
        }
        self.0.push_back((id, status));
    }
}

pub(crate) fn active_title<P: TabPty>(tabs: &TabRegistry<P>) -> &str {
    tabs.active()
        .and_then(|id| tabs.get(id))
        .map(|tab| tab.title())
        .unwrap_or(crate::APP_NAME)
}

/// A stopped Tab's tiny diagnostic is not a replacement shell's initial size.
pub(crate) fn new_tab_size<P: TabPty>(
    tabs: &TabRegistry<P>,
    rows: u32,
    columns: u32,
) -> Option<crate::pty::PtySize> {
    let tab = tabs.get(tabs.active()?)?;
    let (rows, columns) =
        if tab.failure().is_some() || tab.font_size.is_some() || tabs.tree(tab.id())?.is_split() {
            tabs.initial_size(rows, columns)
        } else {
            let snapshot = tab.terminal().snapshot()?;
            (snapshot.rows as u16, snapshot.columns as u16)
        };
    Some(crate::pty::PtySize { rows, columns })
}

pub(crate) fn draw_panes<P: TabPty>(
    tabs: &TabRegistry<P>,
    raster: &mut crate::renderer::raster::Raster,
    draw: &mut crate::renderer::opengl::Renderer,
    size: (u32, u32),
    top: u32,
    cursor: (bool, bool),
    preedit: Option<&crate::ime::ImePreedit>,
) -> Result<()> {
    let active = tabs.active().ok_or("missing active session")?;
    let tree = tabs.tree(active).ok_or("missing pane tree")?;
    let cell = (raster.cell_width, raster.cell_height);
    let mut result = Ok(());
    let fits = tree.layout(size, cell, |leaf, r| {
        if result.is_err() {
            return;
        }
        let region = (r.x as u32, top + r.y as u32, r.width, r.height);
        let Some(leaf) = leaf else {
            result = draw.solid(region, 0x778391);
            return;
        };
        let Some(tab) = tabs.session(leaf).and_then(|id| tabs.get(id)) else {
            result = Err("missing pane session");
            return;
        };
        let focused = active == tab.id();
        let local = (r.width, r.height);
        result = draw.in_pane(region, |draw| {
            if let Some(snapshot) = tab.frozen_selection() {
                raster.draw_gl_history(snapshot, tab.id(), local, 0, draw)?;
            } else {
                raster.draw_gl(
                    tab.terminal(),
                    local,
                    0,
                    draw,
                    (focused && cursor.0, focused && cursor.1),
                )?;
            }
            crate::renderer::selection::draw_gl(tab, local, cell, 0, draw)?;
            if focused {
                if let Some(text) = preedit {
                    raster.paint_preedit(
                        tab.terminal(),
                        local,
                        &mut crate::renderer::raster::Canvas::Gl(draw, (0, 0)),
                        text,
                    )?;
                }
                draw.solid((0, 0, r.width, 1), 0x61afef)?;
            }
            Ok(())
        });
    });
    if !fits {
        return draw.solid((0, top, size.0, size.1), 0x191c20);
    }
    result
}

// 每格獨有、永不重用嘅 PTY 路由 ID 同原生焦點世代一齊驗證。
pub(crate) struct ClosePrompt {
    target: crate::input::FocusTarget,
    epoch: std::sync::Arc<()>,
    pub presented: bool,
}
impl ClosePrompt {
    pub fn capture(focus: &crate::input::KeyboardFocus) -> Option<Self> {
        Some(Self {
            target: focus.target()?,
            epoch: focus.epoch(),
            presented: false,
        })
    }
    pub fn resolve(
        slot: &mut Option<Self>,
        focus: &crate::input::KeyboardFocus,
        active: Option<TabId>,
        keys: &[u32],
        mods: crate::keymap::Modifiers,
    ) -> Option<TabId> {
        let prompt = slot.as_ref()?;
        if !focus.matches(prompt.target, &prompt.epoch)
            || active != Some(prompt.target.tab)
            || keys.contains(&0xff1b)
        {
            *slot = None;
            return None;
        }
        if prompt.presented
            && !mods.ctrl()
            && !mods.alt()
            && !mods.shift()
            && keys.iter().any(|k| matches!(*k, 0xff0d | 0xff8d))
        {
            return slot.take().map(|prompt| prompt.target.tab);
        }
        None
    }
}

pub(crate) fn pane_neighbor<P: TabPty>(
    tabs: &TabRegistry<P>,
    action: crate::config::bindings::BindingAction,
    size: (u32, u32),
    cell: (u32, u32),
) -> Option<TabId> {
    use crate::{config::bindings::BindingAction::*, tabs::panes::Direction};
    let direction = match action {
        PaneLeft => Direction::Left,
        PaneRight => Direction::Right,
        PaneUp => Direction::Up,
        PaneDown => Direction::Down,
        _ => return None,
    };
    let tree = tabs.tree(tabs.active()?)?;
    tabs.session(tree.neighbor(tree.focus()?, direction, size, cell)?)
}

pub(crate) fn spawn_split<P: TabPty>(
    tabs: &mut TabRegistry<P>,
    action: crate::config::bindings::BindingAction,
    size: (u32, u32),
    cell: (u32, u32),
    spawn: impl FnOnce(&SpawnTab) -> Result<P>,
) -> Result<TabId> {
    use crate::{config::bindings::BindingAction::*, tabs::panes::Axis};
    let axis = match action {
        SplitHorizontal => Axis::Horizontal,
        SplitVertical => Axis::Vertical,
        _ => return Err("invalid split action"),
    };
    let source = tabs.active().ok_or("missing active pane")?;
    tabs.spawn_pane(source, axis, size, cell, spawn)
}
