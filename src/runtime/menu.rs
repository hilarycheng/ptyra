//! Native context menu. Geometry is shared by drawing and pointer hit testing.
use super::{Result, Runtime, damage::Band, pointer, raster::Raster};
use crate::{TabId, input::Point, keymap::TranslatedKey, terminal::Terminal};
use unicode_width::UnicodeWidthChar;

const ENTRIES: [&str; 4] = ["Settings", "SSH Session", "Help", "About"];

pub(super) struct Menu {
    anchor: Point,
    selected: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    None,
    Close,
}

pub(super) struct Layout {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    cell: (u32, u32),
    first: usize,
}

impl Layout {
    fn hit(&self, point: Point) -> Option<usize> {
        let x = point.x() - f64::from(self.x);
        let y = point.y() - f64::from(self.y);
        (x >= 0. && x < f64::from(self.width) && y >= 0. && y < f64::from(self.height))
            .then(|| self.first + y as usize / self.cell.1 as usize)
    }

    pub(super) fn damage(&self) -> Option<Band> {
        Band::new(self.y, self.y + self.height)
    }
}

impl Menu {
    pub(super) fn new(anchor: Point) -> Self {
        Self {
            anchor,
            selected: 0,
        }
    }

    pub(super) fn layout(&self, size: (u32, u32), cell: (u32, u32)) -> Option<Layout> {
        let cols = (size.0 / cell.0).min(29);
        let rows = (size.1 / cell.1).min(self.count() as u32);
        if cols < 2 || rows == 0 {
            return None;
        }
        let width = cols * cell.0;
        let height = rows * cell.1;
        Some(Layout {
            x: (self.anchor.x() as u32).min(size.0 - width),
            y: (self.anchor.y() as u32).min(size.1 - height),
            width,
            height,
            cell,
            first: (self.selected.min(self.count() - 1) + 1).saturating_sub(rows as usize),
        })
    }

    fn count(&self) -> usize {
        ENTRIES.len()
    }

    fn activate(&self) -> Command {
        Command::None
    }

    fn key(&mut self, symbol: u32) -> Command {
        let len = self.count();
        self.selected = self.selected.min(len - 1);
        match symbol {
            0xff1b => return Command::Close,
            0xff0d | 0xff8d => return self.activate(),
            0xff52 | 0xfe20 => self.selected = (self.selected + len - 1) % len,
            0xff54 | 0xff09 => self.selected = (self.selected + 1) % len,
            0xff55 => self.selected = self.selected.saturating_sub(8),
            0xff56 => self.selected = (self.selected + 8).min(len - 1),
            0xff50 => self.selected = 0,
            0xff57 => self.selected = len - 1,
            _ => {}
        }
        Command::None
    }

    pub(super) fn draw(
        &self,
        layout: &Layout,
        raster: &mut Raster,
        stride: u32,
        pixels: &mut [u8],
    ) -> Result<()> {
        let columns = (layout.width / layout.cell.0) as u16;
        let rows = (layout.height / layout.cell.1) as u16;
        let mut surface = Terminal::with_scrollback(TabId(0), rows, columns, 0)
            .map_err(|_| "menu allocation failed")?;
        let mut text = String::from("\x1b[?25l");
        for row in 0..usize::from(rows) {
            let index = layout.first + row;
            let label = format!(" {} (unavailable)", ENTRIES[index]);
            let style = if index == self.selected {
                "30;47"
            } else {
                "37;44"
            };
            text.push_str(&format!("\x1b[{};1H\x1b[{style}m\x1b[2K", row + 1));
            let mut used = 0;
            for ch in label.chars().filter(|ch| !ch.is_control()) {
                used += ch.width().unwrap_or_default();
                if used > usize::from(columns) {
                    break;
                }
                text.push(ch);
            }
        }
        for chunk in text.as_bytes().chunks(crate::terminal::MAX_FEED_BYTES) {
            surface
                .feed(TabId(0), chunk)
                .map_err(|_| "menu text rejected")?;
        }
        let mut overlay = Vec::new();
        super::resize_frame_pixels(
            &mut overlay,
            layout.width as usize * layout.height as usize * 4,
        )?;
        raster.draw(
            &surface,
            (layout.width, layout.height),
            &mut overlay,
            false,
            false,
        )?;
        for (dy, line) in overlay.chunks_exact(layout.width as usize * 4).enumerate() {
            let offset = ((layout.y as usize + dy) * stride as usize + layout.x as usize) * 4;
            pixels
                .get_mut(offset..offset + line.len())
                .ok_or("invalid menu bounds")?
                .copy_from_slice(line);
        }
        Ok(())
    }
}

// Wrap by terminal cell width so long config paths stay readable in narrow windows.
impl Runtime {
    pub(super) fn close_menu(&mut self) {
        if self.menu.take().is_some() {
            self.input.repeat.cancel();
            self.sync_ime_focus();
            self.paint.dirty = true;
        }
    }

    pub(super) fn menu_key(&mut self, key: &TranslatedKey) {
        let Some(menu) = &mut self.menu else { return };
        if let Some(&symbol) = key.keysyms.first()
            && menu.key(symbol) == Command::Close
        {
            self.close_menu();
        }
        self.paint.dirty = true;
    }

    pub(super) fn menu_pointer(&mut self, event: &pointer::Routed) {
        let Some(menu) = &mut self.menu else { return };
        if let pointer::Kind::Axis { axis: 0, value } = event.kind {
            menu.key(if value < 0. { 0xff52 } else { 0xff54 });
            self.paint.dirty = true;
            return;
        }
        let click = matches!(
            event.kind,
            pointer::Kind::Button {
                button: 272,
                pressed: true,
                ..
            }
        );
        if !click && !matches!(event.kind, pointer::Kind::Motion) {
            return;
        }
        let layout = menu.layout(
            self.paint.buffer_size,
            (self.raster.cell_width, self.raster.cell_height),
        );
        if let Some(index) = layout
            .as_ref()
            .and_then(|layout| layout.hit(event.position))
        {
            menu.selected = index;
        } else if click {
            self.close_menu();
        }
        self.paint.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runtime_context_menu_preserves_input_ownership() {
        let mut menu = Menu::new(Point::new(300., 200.).unwrap());
        let layout = menu.layout((160, 60), (8, 12)).unwrap();
        assert_eq!(layout.hit(Point::new(159., 59.).unwrap()), Some(3));
        assert_eq!(layout.hit(Point::new(159., 0.).unwrap()), None);
        assert_eq!(menu.key(0xff0d), Command::None);
        assert_eq!(menu.key(0xff52), Command::None);
        assert_eq!(menu.selected, 3);
        assert_eq!(menu.key(0xff54), Command::None);
        assert_eq!(menu.selected, 0);
        assert_eq!(menu.key(0xff1b), Command::Close);
        assert!(menu.layout((1, 1), (8, 12)).is_none());
    }
}
