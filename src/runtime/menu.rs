//! Native context menu. Geometry is shared by drawing and pointer hit testing.
use super::ssh::{self, Entry, Query, QueryState, TERMS};
mod ssh_page;
use super::{Result, Runtime, damage::Band, pointer, raster::Raster};
use crate::{TabId, input::Point, keymap::TranslatedKey, terminal::Terminal};
use ssh_page::SshPage;
use unicode_width::UnicodeWidthChar;

const ENTRIES: [&str; 4] = ["Settings", "SSH Session", "Help", "About"];

pub(super) struct Menu {
    ssh: Option<SshPage>,
    anchor: Point,
    selected: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    None,
    Close,
    OpenSsh,
    PrepareQuery,
    ConfirmQuery,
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
            ssh: None,
            anchor,
            selected: 0,
        }
    }

    pub(super) fn layout(&self, size: (u32, u32), cell: (u32, u32)) -> Option<Layout> {
        let cols = (size.0 / cell.0).min(if self.ssh.is_some() { 96 } else { 29 });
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

    pub(super) fn ssh_query(&self) -> Option<&Query> {
        self.ssh.as_ref()?.query.as_ref()
    }

    pub(super) fn ssh_query_mut(&mut self) -> Option<&mut Query> {
        self.ssh.as_mut()?.query.as_mut()
    }

    fn count(&self) -> usize {
        self.ssh
            .as_ref()
            .map_or(ENTRIES.len(), |page| page.rows().len())
    }

    fn activate(&self) -> Command {
        if let Some(page) = &self.ssh {
            page.rows()
                .get(self.selected)
                .map_or(Command::None, |(_, cmd)| *cmd)
        } else if self.selected == 1 {
            Command::OpenSsh
        } else {
            Command::None
        }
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
        let ssh_rows = self.ssh.as_ref().map_or_else(Vec::new, SshPage::rows);
        for row in 0..usize::from(rows) {
            let index = layout.first + row;
            let label = if self.ssh.is_some() {
                format!(" {}", ssh_rows[index].0)
            } else if index == 1 {
                " SSH Session".into()
            } else {
                format!(" {} (unavailable)", ENTRIES[index])
            };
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
fn wrap_text(text: &str, columns: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut used = 0;
    for ch in text.chars() {
        let width = ch.width().unwrap_or(0);
        if ch == '\n' || (used > 0 && used + width > columns.max(1)) {
            lines.push(String::new());
            used = 0;
        }
        if !ch.is_control() {
            lines.last_mut().unwrap().push(ch);
            used += width;
        }
    }
    lines
}

impl Runtime {
    fn menu_command(&mut self, command: Command) {
        match command {
            Command::None => {}
            Command::Close => self.close_menu(),
            Command::OpenSsh => {
                if let Some(menu) = &mut self.menu {
                    let columns = (self.paint.buffer_size.0 / self.raster.cell_width).clamp(2, 96);
                    menu.ssh = Some(SshPage::new(columns as usize - 1));
                    menu.selected = 0;
                }
            }
            Command::PrepareQuery => {
                let Some(tab) = self.tabs.active() else {
                    return;
                };
                let Some(menu) = &mut self.menu else { return };
                let Some(page) = &mut menu.ssh else { return };
                match ssh::nonce() {
                    Ok(marker) => {
                        page.query = Some(Query::new(tab, marker));
                        page.error = None;
                    }
                    Err(reason) => {
                        page.query = None;
                        page.error = Some(reason);
                    }
                }
                menu.selected = 0;
            }
            Command::ConfirmQuery => {
                self.begin_ssh_query();
                if let Some(menu) = &mut self.menu {
                    menu.selected = 0;
                }
            }
        }
    }

    pub(super) fn close_menu(&mut self) {
        if self.menu.take().is_some() {
            self.input.repeat.cancel();
            self.sync_ime_focus();
            self.paint.dirty = true;
        }
    }

    pub(super) fn menu_key(&mut self, key: &TranslatedKey) {
        let Some(menu) = &mut self.menu else { return };
        if let Some(&symbol) = key.keysyms.first() {
            let command = menu.key(symbol);
            self.menu_command(command);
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
        if !click && (!matches!(event.kind, pointer::Kind::Motion) || menu.ssh.is_some()) {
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
            if click {
                let command = menu.activate();
                self.menu_command(command);
            }
        } else if click
            && layout.as_ref().is_none_or(|l| {
                event.position.x() < f64::from(l.x)
                    || event.position.x() >= f64::from(l.x + l.width)
                    || event.position.y() < f64::from(l.y)
                    || event.position.y() >= f64::from(l.y + l.height)
            })
        {
            self.close_menu();
        }
        self.paint.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ssh_menu_requires_preview_and_separate_confirmation() {
        let mut menu = Menu::new(Point::new(0., 0.).unwrap());
        menu.selected = 1;
        assert_eq!(menu.activate(), Command::OpenSsh);
        menu.ssh = Some(SshPage::new(32));
        menu.selected = 0;
        assert_eq!(menu.activate(), Command::PrepareQuery);
        menu.ssh.as_mut().unwrap().query = Some(Query::new(TabId(5), 26));
        let preview = menu.ssh.as_ref().unwrap().rows();
        assert!(preview.iter().any(|(text, _)| text.contains("infocmp")));
        assert_eq!(menu.activate(), Command::None);
        menu.selected = preview
            .iter()
            .position(|(_, cmd)| cmd == &Command::ConfirmQuery)
            .unwrap();
        assert_eq!(menu.activate(), Command::ConfirmQuery);
    }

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
