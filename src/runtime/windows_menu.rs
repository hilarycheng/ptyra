//! Windows menu exposes only delivered capabilities. No shell commands or placeholders.
use super::{
    Result,
    pointer::{Kind, Routed},
    raster::Raster,
};
use crate::{TabId, input::Point, keymap::KeyState, terminal::Terminal};

use crate::config::WindowsPty;
const LABELS: [&str; 6] = [
    "Settings (unavailable)",
    "SSH Session (unavailable)",
    "Help (unavailable)",
    "About (unavailable)",
    "New ConPTY Tab",
    "New MSYS2 Tab",
];

pub(super) enum Action {
    Dismiss,
    Open(WindowsPty),
}
impl super::Runtime {
    pub(super) fn menu_action(&mut self, action: Action) {
        match action {
            Action::Dismiss => self.menu = None,
            Action::Open(backend) => self.open_backend(backend),
        }
    }
}
pub(super) struct Menu {
    origin: (u32, u32),
    size: (u32, u32),
    cell: (u32, u32),
    selected: usize,
}
impl Menu {
    pub(super) fn new(anchor: Point, size: (u32, u32), cell: (u32, u32)) -> Option<Self> {
        let width = (size.0 / cell.0).min(29) * cell.0;
        let height = LABELS.len() as u32 * cell.1;
        if width < cell.0 * 2 || height > size.1 {
            return None;
        }
        Some(Self {
            origin: (
                (anchor.x().max(0.) as u32).min(size.0 - width),
                (anchor.y().max(0.) as u32).min(size.1 - height),
            ),
            size: (width, height),
            cell,
            selected: 0,
        })
    }
    fn select(&self) -> Option<Action> {
        match self.selected {
            4 => Some(Action::Open(WindowsPty::Conpty)),
            5 => Some(Action::Open(WindowsPty::Msys2)),
            _ => None,
        }
    }
    pub(super) fn pointer(&mut self, event: &Routed) -> Option<Action> {
        let x = event.position.x() - f64::from(self.origin.0);
        let y = event.position.y() - f64::from(self.origin.1);
        let inside = x >= 0. && y >= 0. && x < f64::from(self.size.0) && y < f64::from(self.size.1);
        if inside {
            self.selected = y as usize / self.cell.1 as usize;
        }
        match event.kind {
            Kind::Button { pressed: true, .. } if !inside => Some(Action::Dismiss),
            Kind::Button {
                pressed: true,
                button: 272,
                ..
            } => self.select(),
            _ => None,
        }
    }
    pub(super) fn key(&mut self, key: &crate::input::windows::Key) -> Option<Action> {
        if key.state == KeyState::Released {
            return None;
        }
        match key.symbol {
            0xff1b => return Some(Action::Dismiss),
            0xff52 => self.selected = (self.selected + LABELS.len() - 1) % LABELS.len(),
            0xff54 => self.selected = (self.selected + 1) % LABELS.len(),
            0xff0d | 0xff8d if key.state == KeyState::Pressed => return self.select(),
            _ => {}
        }
        None
    }
    pub(super) fn draw(
        &self,
        raster: &mut Raster,
        draw: &mut crate::renderer::opengl::Renderer,
    ) -> Result<()> {
        let columns = (self.size.0 / self.cell.0) as u16;
        let mut surface = Terminal::with_scrollback(TabId(0), LABELS.len() as u16, columns, 0)
            .map_err(|_| "menu allocation failed")?;
        let mut text = String::from("\x1b[?25l");
        for (index, name) in LABELS.into_iter().enumerate() {
            let color = if index == self.selected {
                "\x1b[90;44m"
            } else {
                "\x1b[90;40m"
            };
            let label: String = format!(" {name}")
                .chars()
                .take(usize::from(columns))
                .collect();
            text.push_str(&format!(
                "\x1b[{};1H{color}{}\x1b[{};1H{label}",
                index + 1,
                " ".repeat(usize::from(columns)),
                index + 1
            ));
        }
        surface
            .feed(TabId(0), text.as_bytes())
            .map_err(|_| "menu text rejected")?;
        raster.draw_gl_patch(&surface, self.size, self.origin, draw)
    }
}
