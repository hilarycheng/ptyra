//! Native context menu. Geometry is shared by drawing and pointer hit testing.
use super::ssh::{self, Entry, Query, QueryState, TERMS};
use super::{Result, Runtime, damage::Band, pointer, raster::Raster};
use crate::config::settings::SettingsDraft;
mod ssh_page;
use crate::{TabId, input::Point, keymap::TranslatedKey, terminal::Terminal};
use ssh_page::SshPage;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(super) struct Menu {
    settings: Option<SettingsPage>,
    ssh: Option<SshPage>,
    anchor: Point,
    selected: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    None,
    Close,
    OpenSettings,
    OpenSsh,
    PrepareQuery,
    ConfirmQuery,
    Apply,
    Save,
}

const ENTRIES: [&str; 4] = ["Settings", "SSH Session", "Help", "About"];

pub(super) struct Layout {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    cell: (u32, u32),
    first: usize,
    header: usize,
}

impl Layout {
    fn hit(&self, point: Point) -> Option<usize> {
        let x = point.x() - f64::from(self.x);
        let y = point.y() - f64::from(self.y);
        (x >= 0. && x < f64::from(self.width) && y >= 0. && y < f64::from(self.height))
            .then(|| y as usize / self.cell.1 as usize)
            .and_then(|row| row.checked_sub(self.header))
            .map(|row| self.first + row)
    }

    pub(super) fn damage(&self) -> Option<Band> {
        Band::new(self.y, self.y + self.height)
    }
}

impl Menu {
    pub(super) fn new(anchor: Point) -> Self {
        Self {
            settings: None,
            ssh: None,
            anchor,
            selected: 0,
        }
    }

    pub(super) fn layout(&self, size: (u32, u32), cell: (u32, u32)) -> Option<Layout> {
        let panel = self.settings.is_some() || self.ssh.is_some();
        let cols = (size.0 / cell.0).min(if panel { 96 } else { 29 });
        let available = size.1 / cell.1;
        let header = if self.settings.is_some() {
            let path_rows = self
                .settings
                .as_ref()
                .filter(|page| self.selected == page.draft.fields.len() + 1)
                .map_or(0, |page| {
                    wrap_text(&page.destination, cols as usize).len() as u32
                });
            available.saturating_sub(1).min(2 + path_rows)
        } else {
            0
        };
        let rows = available.min(self.count() as u32 + header);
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
            first: (self.selected.min(self.count() - 1) + 1)
                .saturating_sub((rows - header) as usize),
            header: header as usize,
        })
    }

    pub(super) fn ssh_query(&self) -> Option<&Query> {
        self.ssh.as_ref()?.query.as_ref()
    }

    pub(super) fn ssh_query_mut(&mut self) -> Option<&mut Query> {
        self.ssh.as_mut()?.query.as_mut()
    }

    fn count(&self) -> usize {
        if let Some(page) = &self.ssh {
            return page.rows().len();
        }
        self.settings
            .as_ref()
            .map_or(ENTRIES.len(), |s| s.draft.fields.len() + 3)
    }

    fn activate(&mut self) -> Command {
        if let Some(settings) = &mut self.settings {
            let len = settings.draft.fields.len();
            if self.selected < len {
                settings.editing = Some(Editor {
                    text: settings.draft.fields[self.selected].value.clone(),
                    replace: true,
                });
                settings.message.clear();
            } else if self.selected == len {
                return Command::Apply;
            } else if self.selected == len + 1 {
                return Command::Save;
            } else {
                return Command::Close;
            }
        } else if let Some(page) = &self.ssh {
            return page
                .rows()
                .get(self.selected)
                .map_or(Command::None, |(_, cmd)| *cmd);
        } else if self.selected == 0 {
            return Command::OpenSettings;
        } else if self.selected == 1 {
            return Command::OpenSsh;
        }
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

    fn label(&self, index: usize, preedit: &str, ssh_rows: &[(String, Command)]) -> String {
        if let Some(s) = &self.settings {
            if let Some(field) = s.draft.fields.get(index) {
                if self.selected == index
                    && let Some(editor) = &s.editing
                {
                    return format!("{} > {}{}▏", field.path, editor.text, preedit);
                }
                return format!("{} = {}   [{}]", field.path, field.value, field.timing);
            }
            return match index - s.draft.fields.len() {
                0 => "Apply".into(),
                1 => format!("Save to {}", s.destination),
                _ => "Cancel".into(),
            };
        }
        if self.ssh.is_some() {
            return ssh_rows
                .get(index)
                .map_or_else(String::new, |(text, _)| text.clone());
        }
        if index <= 1 {
            ENTRIES[index].into()
        } else {
            format!("{} (unavailable)", ENTRIES[index])
        }
    }

    pub(super) fn draw_gl(
        &self,
        layout: &Layout,
        raster: &mut Raster,
        preedit: &str,
        draw: &mut crate::renderer::opengl::Renderer,
    ) -> Result<()> {
        raster.draw_gl_patch(
            &self.surface(layout, preedit)?,
            (layout.width, layout.height),
            (layout.x, layout.y),
            draw,
        )
    }

    fn surface(&self, layout: &Layout, preedit: &str) -> Result<Terminal> {
        let columns = (layout.width / layout.cell.0) as u16;
        let rows = (layout.height / layout.cell.1) as u16;
        let mut surface = Terminal::with_scrollback(TabId(0), rows, columns, 0)
            .map_err(|_| "menu allocation failed")?;
        let mut text = String::from("\x1b[?25l");
        let ssh_rows = self.ssh.as_ref().map_or_else(Vec::new, SshPage::rows);
        for row in 0..usize::from(rows) {
            let (label, style) = if row < layout.header {
                let settings = self.settings.as_ref().expect("settings header");
                let title = if row == 0 {
                    "Settings   Enter edits or confirms   Esc cancels   End for actions".to_string()
                } else if row >= 2 {
                    wrap_text(&settings.destination, usize::from(columns))
                        .get(row - 2)
                        .cloned()
                        .unwrap_or_default()
                } else if !settings.message.is_empty() {
                    settings.message.clone()
                } else if let Some(field) = settings.effective.fields.get(self.selected) {
                    format!("Active: {}   |   {}", field.value, field.timing)
                } else {
                    "Apply validates all fields. Esc cancels.".into()
                };
                (title, "37;40")
            } else {
                let index = layout.first + row - layout.header;
                let mut label = self.label(index, preedit, &ssh_rows);
                if self.selected == index
                    && self.settings.as_ref().is_some_and(|s| s.editing.is_some())
                {
                    let mut width = 1;
                    let mut start = label.len();
                    for (at, ch) in label.char_indices().rev() {
                        width += ch.width().unwrap_or(0);
                        if width > usize::from(columns) {
                            break;
                        }
                        start = at;
                    }
                    label.drain(..start);
                }
                (
                    format!(" {label}"),
                    if index == self.selected {
                        "30;47"
                    } else {
                        "37;44"
                    },
                )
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
        Ok(surface)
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

struct Editor {
    text: String,
    replace: bool,
}

struct SettingsPage {
    destination: String,
    draft: SettingsDraft,
    effective: SettingsDraft,
    editing: Option<Editor>,
    message: String,
}

impl SettingsPage {
    fn insert(&mut self, text: &str) -> bool {
        let Some(editor) = &mut self.editing else {
            return false;
        };
        let len = if editor.replace { 0 } else { editor.text.len() };
        if text.chars().any(char::is_control) || text.len() > 256usize.saturating_sub(len) {
            self.message = "Use up to 256 bytes of single-line text.".into();
            return false;
        }
        if editor.replace {
            editor.text.clear();
            editor.replace = false;
        }
        editor.text.push_str(text);
        self.message.clear();
        true
    }

    fn edit_key(&mut self, index: usize, key: &TranslatedKey) {
        let Some(editor) = &mut self.editing else {
            return;
        };
        let Some(&symbol) = key.keysyms.first() else {
            return;
        };
        match symbol {
            0xff1b => self.editing = None,
            0xff0d | 0xff8d => {
                self.draft.fields[index].value = editor.text.clone();
                self.editing = None;
            }
            0xff08 | 0xffff => {
                if editor.replace {
                    editor.text.clear();
                } else {
                    editor.text.pop();
                }
                editor.replace = false;
            }
            0x61 | 0x41 if key.modifiers.ctrl() => editor.replace = true,
            _ if !key.modifiers.ctrl() && !key.modifiers.alt() => {
                if let Some(ch) = kbvm::Keysym(symbol).char().filter(|ch| !ch.is_control()) {
                    self.insert(ch.encode_utf8(&mut [0; 4]));
                }
            }
            _ => {}
        }
    }
}

impl Runtime {
    pub(super) fn editing_settings(&self) -> bool {
        self.menu
            .as_ref()
            .and_then(|m| m.settings.as_ref())
            .is_some_and(|s| s.editing.is_some())
    }

    pub(super) fn settings_ime_commit(&mut self, text: &str) -> bool {
        let accepted = self
            .menu
            .as_mut()
            .and_then(|m| m.settings.as_mut())
            .is_some_and(|s| s.insert(text));
        self.paint.dirty = true;
        accepted
    }

    pub(super) fn settings_cursor_rect(&self) -> Option<crate::damage::Rect> {
        let menu = self.menu.as_ref()?;
        let settings = menu.settings.as_ref()?;
        let editor = settings.editing.as_ref()?;
        let layout = menu.layout(
            self.paint.buffer_size,
            (self.raster.cell_width, self.raster.cell_height),
        )?;
        let length =
            settings.draft.fields.get(menu.selected)?.path.width() + 4 + editor.text.width();
        let column = (length as u32).min(layout.width / layout.cell.0 - 1);
        let row = layout.header + menu.selected - layout.first;
        let scale = self.paint.scale.max(1);
        Some(crate::damage::Rect {
            x: ((layout.x + column * layout.cell.0) / scale) as i32,
            y: ((layout.y + row as u32 * layout.cell.1) / scale) as i32,
            width: layout.cell.0.div_ceil(scale),
            height: layout.cell.1.div_ceil(scale),
        })
    }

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
            Command::OpenSettings => {
                if let Some(menu) = &mut self.menu {
                    menu.settings = Some(SettingsPage {
                        destination: self.config_file.as_ref().map_or_else(
                            || "(no config path)".into(),
                            |(path, _)| format!("{path:?}"),
                        ),
                        draft: SettingsDraft::new(&self.chosen_config),
                        effective: SettingsDraft::new(&self.runtime_config),
                        editing: None,
                        message: String::new(),
                    });
                    menu.selected = 0;
                }
            }
            Command::Apply | Command::Save => {
                let Some(menu) = &mut self.menu else { return };
                let Some(s) = &mut menu.settings else { return };
                let changed = s.draft.edited().count();
                match s.draft.validate() {
                    Ok(config) if command == Command::Save => {
                        let Some((path, source)) = &mut self.config_file else {
                            s.message = "Save unavailable: no user config path.".into();
                            return;
                        };
                        let result = crate::config::update_document(source.as_deref(), &config)
                            .and_then(|updated| {
                                crate::config::save::replace_config(
                                    path,
                                    source.as_deref(),
                                    &updated,
                                )?;
                                *source = Some(updated);
                                Ok(())
                            });
                        match result {
                            Ok(()) => {
                                s.message =
                                    "Saved. Apply shortcuts now; restart for other fields.".into();
                                s.draft = SettingsDraft::new(&config);
                                self.chosen_config = config;
                            }
                            Err(message) => s.message = format!("Save failed: {message}"),
                        }
                    }
                    Ok(config) => {
                        let bindings_changed = self.input.bindings != config.bindings;
                        self.input.bindings = config.bindings.clone();
                        self.runtime_config.bindings = config.bindings.clone();
                        self.chosen_config = config;
                        s.effective = SettingsDraft::new(&self.runtime_config);
                        s.message = if changed == 0 && !bindings_changed {
                            "No changes to apply.".into()
                        } else {
                            "Shortcuts applied. Other fields take effect after Save and restart."
                                .into()
                        };
                    }
                    Err((index, error)) => {
                        menu.selected = index;
                        s.message = format!("{}: {}", s.draft.fields[index].path, error.reason);
                    }
                }
            }
        }
    }

    fn sync_editor_change(&mut self, editing_before: bool) {
        if editing_before != self.editing_settings() {
            if let Some(target) = self.input.focus.target() {
                self.input.focus.enter(target.window, target.tab);
            }
            self.input.repeat.cancel();
            self.sync_ime_focus();
        }
        self.paint.dirty = true;
    }

    pub(super) fn close_menu(&mut self) {
        let editing = self.editing_settings();
        if self.menu.take().is_some() {
            if editing && let Some(target) = self.input.focus.target() {
                self.input.focus.enter(target.window, target.tab);
            }
            self.input.repeat.cancel();
            self.sync_ime_focus();
            self.paint.dirty = true;
        }
    }

    pub(super) fn menu_key(&mut self, key: &TranslatedKey) {
        let editing = self.editing_settings();
        let Some(menu) = &mut self.menu else { return };
        if editing {
            if let Some(settings) = &mut menu.settings {
                settings.edit_key(menu.selected, key);
            }
        } else if let Some(&symbol) = key.keysyms.first() {
            let command = menu.key(symbol);
            self.menu_command(command);
        }
        self.sync_editor_change(editing);
    }

    pub(super) fn menu_pointer(&mut self, event: &pointer::Routed) {
        let editing = self.editing_settings();
        let Some(menu) = &mut self.menu else { return };
        if matches!(event.kind, pointer::Kind::Axis { axis: 0, .. }) && !editing {
            if let pointer::Kind::Axis { value, .. } = event.kind {
                menu.key(if value < 0. { 0xff52 } else { 0xff54 });
                self.paint.dirty = true;
            }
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
        if !click
            && (!matches!(event.kind, pointer::Kind::Motion)
                || menu.settings.is_some()
                || menu.ssh.is_some())
        {
            return;
        }
        let previous_row = menu.selected;
        let layout = menu.layout(
            self.paint.buffer_size,
            (self.raster.cell_width, self.raster.cell_height),
        );
        let hit = layout
            .as_ref()
            .and_then(|layout| layout.hit(event.position));
        if let Some(index) = hit {
            if editing {
                let s = menu.settings.as_mut().expect("editing settings");
                if let Some(editor) = s.editing.take() {
                    s.draft.fields[menu.selected].value = editor.text;
                }
            }
            menu.selected = index;
            if click {
                let cmd = menu.activate();
                self.menu_command(cmd);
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
        let switched_editor = editing
            && self.editing_settings()
            && self
                .menu
                .as_ref()
                .is_some_and(|m| m.selected != previous_row);
        self.sync_editor_change(if switched_editor { false } else { editing });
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
        assert_eq!(menu.key(0xff0d), Command::OpenSettings);
        assert_eq!(menu.key(0xff52), Command::None);
        assert_eq!(menu.selected, 3);
        assert_eq!(menu.key(0xff54), Command::None);
        assert_eq!(menu.selected, 0);
        assert_eq!(menu.key(0xff1b), Command::Close);
        assert!(menu.layout((1, 1), (8, 12)).is_none());
    }
}
