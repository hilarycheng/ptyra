//! Native Windows presentation and ConPTY event loop; reducers retain all Tab ownership.
#[path = "bar.rs"]
mod bar;
#[path = "windows_detect.rs"]
mod detect;
#[path = "windows_menu.rs"]
mod menu;
#[path = "mouse.rs"]
mod mouse;
#[path = "windows_pointer.rs"]
mod pointer;
#[path = "scroll.rs"]
mod scroll;
#[path = "selection.rs"]
mod selection;
#[cfg(test)]
#[path = "selection_overlay.rs"]
mod selection_overlay;
#[cfg(test)]
const MAX_PIXELS: usize = 4 * 1024 * 1024;
#[cfg(test)]
fn resize_frame_pixels(pixels: &mut Vec<u8>, bytes: usize) -> Result<()> {
    if bytes > MAX_PIXELS * 4 {
        return Err("frame exceeds pixel limit");
    }
    pixels
        .try_reserve_exact(bytes.saturating_sub(pixels.len()))
        .map_err(|_| "frame allocation failed")?;
    pixels.resize(bytes, 0);
    Ok(())
}
#[path = "windows_clipboard.rs"]
mod clipboard;
#[path = "cursor.rs"]
mod cursor;
#[path = "focus_reports.rs"]
mod focus_reports;
#[path = "windows_keyboard.rs"]
mod keyboard;
#[path = "notice.rs"]
mod notice;
#[path = "paste.rs"]
mod paste;
#[path = "sync.rs"]
mod sync;
#[path = "windows_wait.rs"]
mod wait;
#[path = "windows_ime.rs"]
mod windows_ime;
#[path = "windows_paste.rs"]
mod windows_paste;
mod raster {
    pub(super) use crate::renderer::raster::Raster;
}
use crate::config::WindowsPty;
use crate::{
    TabId, WindowId,
    clock::{Deadline, MonotonicClock},
    config::Config,
    pty::{PtyReadStatus, PtySession, PtySpawnRequest, ShutdownStatus},
    renderer::windows::Window,
    runtime_shared as sessions,
    tabs::{SessionFailure, TabRegistry},
    window::{
        WindowSize,
        windows::{EventKind, WindowEvent, native::NativeWindow},
    },
};
use raster::Raster;
use std::{
    ffi::{OsStr, OsString},
    time::Duration,
};
type Result<T> = std::result::Result<T, &'static str>;

pub fn run(config: Config) -> std::result::Result<(), String> {
    let mut app = Runtime::new(config)?;
    app.new_tab()?;
    app.window.show()?;
    let result = app.event_loop();
    app.close_all();
    let cleanup = app.finish_shutdown();
    result.and(cleanup).map_err(str::to_owned)
}

/// Constructed hidden for native headless fixtures; run() shows the interactive window.
struct Runtime {
    pane_resize: bool,
    candidate: Option<crate::damage::Rect>,
    reports: focus_reports::FocusReports,
    windows_pty: WindowsPty,
    msys2: Option<crate::config::shell::Shell>,
    shell: Option<crate::config::shell::Shell>,
    window: Window,
    tabs: TabRegistry<PtySession>,
    raster: Raster,
    focus: crate::input::KeyboardFocus,
    keyboard: crate::input::windows::Keyboard,
    ime: crate::ime::windows::State,
    cursor: cursor::State,
    clock: MonotonicClock,
    closing: Vec<(PtySession, Deadline)>,
    exiting: Vec<(TabId, Deadline)>,
    history: sessions::ExitHistory,
    dirty: bool,
    quit: bool,
    notice: Option<notice::Notice>,
    selection_input: selection::SelectionInput,
    mouse: mouse::MouseInput,
    wheel: scroll::Wheel,
    menu: Option<menu::Menu>,
    presented_bar: Option<bar::Layout>,
    clipboard_limit: usize,
    close_prompt: Option<crate::runtime_shared::ClosePrompt>,
    paste: Option<paste::Paste>,
    presented_paste: Option<std::sync::Arc<()>>,
}
impl Runtime {
    fn new(config: Config) -> Result<Self> {
        let raster = Raster::windows(&config)?;
        let tabs = config
            .tab_registry()
            .map_err(|_| "invalid Tab configuration")?;
        let window = Window::new(
            NativeWindow::new(WindowId(1), TabId(0), WindowSize::new(800, 600).unwrap())
                .map_err(|_| "Windows window creation failed")?,
        )?;
        Ok(Self {
            pane_resize: false,
            candidate: None,
            reports: Default::default(),
            keyboard: crate::input::windows::Keyboard::new(config.bindings),
            ime: Default::default(),
            windows_pty: config.windows_pty,
            msys2: config.msys2,
            shell: config.shell,
            window,
            tabs,
            raster,
            focus: Default::default(),
            cursor: Default::default(),
            clock: Default::default(),
            closing: vec![],
            exiting: vec![],
            history: Default::default(),
            dirty: true,
            quit: false,
            notice: None,
            selection_input: selection::SelectionInput::with_limit(config.clipboard_bytes),
            mouse: Default::default(),
            wheel: Default::default(),
            menu: None,
            presented_bar: None,
            clipboard_limit: config.clipboard_bytes,
            close_prompt: None,
            paste: None,
            presented_paste: None,
        })
    }
    fn new_tab(&mut self) -> std::result::Result<TabId, String> {
        self.new_session(self.windows_pty, None)
    }
    fn open_backend(&mut self, backend: WindowsPty) {
        self.menu = None;
        self.notice = self
            .new_session(backend, None)
            .err()
            .map(|_| match backend {
                WindowsPty::Msys2 => notice::Notice::MsysUnavailable,
                WindowsPty::Conpty => notice::Notice::InputRejected,
                WindowsPty::Auto => notice::Notice::AutoUnavailable,
            });
        self.dirty = true;
    }
    fn active_backend(&self) -> WindowsPty {
        if self
            .tabs
            .active()
            .and_then(|id| self.tabs.get(id)?.pty())
            .is_some_and(PtySession::is_msys)
        {
            WindowsPty::Msys2
        } else {
            WindowsPty::Conpty
        }
    }
    fn profile(&self, msys: bool) -> Option<&crate::config::shell::Shell> {
        if msys {
            self.msys2.as_ref().or(self.shell.as_ref())
        } else {
            self.shell.as_ref()
        }
    }
    fn new_session(
        &mut self,
        backend: WindowsPty,
        split: Option<crate::config::bindings::BindingAction>,
    ) -> std::result::Result<TabId, String> {
        // 自動選擇只決定傳輸方式，唔可以將原有 [shell] 偷換成 [msys2]。
        let dedicated = backend == WindowsPty::Msys2
            && self.msys2.is_some()
            && (split.is_none()
                || self
                    .tabs
                    .active()
                    .and_then(|id| self.tabs.get(id)?.pty())
                    .is_some_and(|pty| pty.msys_profile));
        let (program, args) = if let Some(shell) = self.profile(dedicated) {
            shell.command()
        } else if backend == WindowsPty::Msys2 {
            return Err("MSYS2: configure [msys2] or [shell] first".into());
        } else {
            let (program, args) =
                crate::pty::default_shell().map_err(|_| "Windows default Shell unavailable")?;
            (program.into_os_string(), args)
        };
        let msys = detect::resolve(backend, std::path::Path::new(&program)) == WindowsPty::Msys2;
        self.spawn_in(program.as_os_str(), &args, split, msys, dedicated)
    }
    #[cfg(test)]
    fn spawn(&mut self, program: &OsStr, args: &[OsString]) -> std::result::Result<TabId, String> {
        self.spawn_in(program, args, None, false, false)
    }
    fn spawn_in(
        &mut self,
        program: &OsStr,
        args: &[OsString],
        split: Option<crate::config::bindings::BindingAction>,
        msys: bool,
        dedicated: bool,
    ) -> std::result::Result<TabId, String> {
        if self.tabs.ids().count() + self.closing.len() >= crate::tabs::MAX_TABS {
            return Err("Tab session limit reached".into());
        }
        let cwd = crate::config::shell::working_directory(self.profile(dedicated))?;
        let environment: Vec<_> = std::env::vars_os().collect();
        let layout = self.layout();
        let mut spawn_error = None;
        let spawn = |r: &crate::tabs::SpawnTab| {
            PtySession::spawn_with_helper(
                PtySpawnRequest {
                    tab: r.tab,
                    program,
                    args,
                    cwd: &cwd,
                    environment: &environment,
                    size: crate::pty::PtySize {
                        rows: r.rows,
                        columns: r.columns,
                    },
                },
                msys,
            )
            .map(|mut pty| {
                pty.msys_profile = dedicated;
                pty
            })
            .map_err(|error| {
                spawn_error = Some(error);
                if msys {
                    "MSYS2: check shell, runtime and local helper cache"
                } else {
                    "cannot start Windows Shell PTY"
                }
            })
        };
        let id = if let Some(action) = split {
            crate::runtime_shared::spawn_split(
                &mut self.tabs,
                action,
                layout.content,
                (self.raster.cell_width, self.raster.cell_height),
                spawn,
            )
        } else {
            let cell = self.raster.ui_cell();
            let rows = (layout.content.1 / cell.1).max(1);
            let columns = (layout.content.0 / cell.0).max(2);
            let size = sessions::new_tab_size(&self.tabs, rows, columns).unwrap_or_else(|| {
                let (rows, columns) = self.tabs.initial_size(rows, columns);
                crate::pty::PtySize { rows, columns }
            });
            sessions::spawn_tab(&mut self.tabs, size.rows, size.columns, spawn)
        }
        .map_err(|message| match spawn_error {
            Some(error) => format!("{message}: {error}"),
            None => message.to_owned(),
        })?;
        if split.is_some() {
            self.pane_resize = true;
        } else {
            self.tabs
                .get_mut(id)
                .unwrap()
                .terminal_mut()
                .set_cell_pixels(self.raster.ui_cell());
        }
        self.activate_tab(id);
        Ok(id)
    }
    fn sync_focus_reports(&mut self) {
        if self.reports.update(&mut self.tabs, self.focus.target()) {
            self.notice = Some(notice::Notice::FocusRejected);
        }
    }
    fn activate_tab(&mut self, id: TabId) -> bool {
        if self.tabs.get(id).is_none() {
            return false;
        }
        // Creating/closing a Tab can already change the registry's active ID; always synchronize native focus.
        self.cancel_ime();
        self.close_prompt = None;
        self.cancel_paste();
        self.cancel_pointer();
        self.presented_bar = None;
        let changed = self.tabs.activate(id);
        self.tabs.sync_font(&mut self.raster);
        self.window.select_tab(id);
        if changed || self.focus.target().is_some_and(|target| target.tab != id) {
            self.keyboard.clear();
            if self.focus.target().is_some() {
                self.focus.enter(WindowId(1), id);
            }
        }
        self.sync_focus_reports();
        self.dirty = true;
        true
    }
    fn close_tab(&mut self, id: TabId) -> bool {
        let focused = self.tabs.active() == Some(id);
        let split = self.tabs.tree(id).is_some_and(|t| t.is_split());
        if focused {
            self.cancel_ime();
            self.close_prompt = None;
            self.cancel_paste();
            self.cancel_pointer();
        }
        let Some(closed) = self.tabs.close(id) else {
            return false;
        };
        self.exiting.retain(|(tab, _)| *tab != id);
        if let Some(pty) = closed.pty {
            self.retire(pty);
        }
        self.presented_bar = None;
        self.dirty = true;
        self.pane_resize |= split;
        if !focused {
            return true;
        }
        if let Some(active) = self.tabs.active() {
            self.activate_tab(active);
        } else {
            self.focus.clear();
            self.keyboard.clear();
        }
        self.dirty = true;
        true
    }
    fn retire(&mut self, mut pty: PtySession) {
        if pty.begin_shutdown().is_err() {
            self.notice = Some(notice::Notice::PtyStopped);
        }
        self.closing.push((
            pty,
            Deadline::after(&self.clock, Duration::from_secs(2)).unwrap(),
        ));
    }
    fn stop(&mut self, id: TabId, failure: SessionFailure) {
        if self.tabs.active() == Some(id) {
            self.cancel_ime();
        }
        if self
            .paste
            .as_ref()
            .is_some_and(|paste| paste.target.tab == id)
        {
            self.close_prompt = None;
            self.cancel_paste();
        }
        if let Some(pty) = self.tabs.get_mut(id).and_then(|t| t.take_pty()) {
            self.retire(pty);
        }
        self.tabs.stop_session(id, failure);
        self.exiting.retain(|(tab, _)| *tab != id);
        self.dirty = true;
    }
    fn layout(&self) -> bar::Layout {
        let size = self
            .window
            .geometry()
            .physical
            .map(|s| (s.width(), s.height()))
            .unwrap_or((1, 1));
        bar::Layout::new(
            &self.tabs,
            size,
            self.raster.ui_cell(),
            self.window.geometry().dpi.div_ceil(96).clamp(1, 4),
        )
    }
    fn geometry(&mut self) {
        if let Some(p) = &mut self.close_prompt {
            p.presented = false;
        }
        self.presented_paste = None;
        self.cancel_pointer();
        self.presented_bar = None;
        self.selection_input
            .set_scale(self.window.geometry().dpi.div_ceil(96));
        if self.window.geometry().physical.is_none() {
            return;
        }
        // shortcut: shared raster currently supports integer scale; fractional font metrics need a shared raster upgrade.
        self.raster
            .set_scale(self.window.geometry().dpi.div_ceil(96));
        self.sync_pane_sizes();
    }
    fn sync_pane_sizes(&mut self) {
        self.pane_resize = false;
        let layout = self.layout();
        if self.tabs.resize_view(&self.raster, layout.content).is_ok() {
            let ids: Vec<_> = self.tabs.ids().collect();
            for id in ids {
                if self
                    .tabs
                    .get(id)
                    .is_some_and(|t| t.pty().is_some() && t.exit_status().is_none())
                    && self.tabs.sync_pty_size(id).is_err()
                {
                    // Exit can race a configure; retain final output for the exit/drain path.
                    let exited = self
                        .tabs
                        .get_mut(id)
                        .and_then(|t| t.pty_mut())
                        .is_some_and(|p| matches!(p.try_wait(), Ok(Some(_))));
                    if !exited {
                        self.stop(id, SessionFailure::Io);
                    }
                }
            }
        }
        self.dirty = true;
    }
    fn event(&mut self, event: WindowEvent) {
        match event.kind {
            EventKind::Close | EventKind::Destroyed => {
                self.cancel_ime();
                self.close_prompt = None;
                self.cancel_paste();
                self.quit = true;
            }
            EventKind::Geometry(geometry) => {
                if geometry.minimized {
                    self.ime.clear();
                    self.close_prompt = None;
                    self.cancel_paste();
                    self.focus.clear();
                    self.keyboard.clear();
                }
                self.sync_focus_reports();
                self.geometry();
            }
            EventKind::Focus(focused) => {
                self.ime.clear();
                self.close_prompt = None;
                self.cancel_paste();
                self.cancel_pointer();
                self.keyboard.clear();
                if let Some(id) = self.tabs.active().filter(|_| focused) {
                    self.focus.enter(WindowId(1), id);
                } else {
                    self.focus.clear();
                }
                self.sync_focus_reports();
                self.dirty = true;
            }
            EventKind::Wake => {}
            EventKind::Input(input) => self.keyboard_event(input),
            EventKind::Ime(event) => self.ime_event(event),
            EventKind::ImeRejected => {
                self.ime.clear();
                self.notice = Some(notice::Notice::InputRejected);
                self.dirty = true;
            }
            EventKind::Pointer(event) => self.pointer_event(event),
            EventKind::InputReset => {
                self.ime.clear();
                self.close_prompt = None;
                self.cancel_paste();
                self.keyboard.clear();
                self.cancel_pointer();
            }
        }
    }
    fn pump(&mut self) -> Result<()> {
        for _ in 0..64 {
            let Some(event) = self.window.poll_event()? else {
                break;
            };
            self.event(event);
        }
        self.pump_paste();
        if let Some(id) = self.tabs.active()
            && let Some(pty) = self.tabs.get_mut(id).and_then(|tab| tab.pty_mut())
            && pty.pending_write_bytes() > 0
            && pty.flush_write().is_err()
        {
            self.stop(id, SessionFailure::Io);
        }
        let ids: Vec<_> = self.tabs.ids().collect();
        let mut ready = Vec::new();
        for &id in &ids {
            if let Some(pty) = self.tabs.get(id).and_then(|t| t.pty())
                && wait::ready(pty.read_event())?
            {
                ready.push(id);
            }
        }
        let mut buffer = [0; crate::pty::MAX_PTY_READ_BYTES];
        for id in self.tabs.read_batch(&ready) {
            let old_title = self.tabs.get(id).unwrap().title().to_owned();
            match self.tabs.drain_output(id, &mut buffer) {
                Ok(result) => match result.status {
                    PtyReadStatus::Data(_) => {
                        self.publish_osc52(id);
                        if self.tabs.enqueue_terminal_replies(id).is_err() {
                            self.notice = Some(notice::Notice::ReplyRejected);
                            self.dirty = true;
                        }
                        self.dirty |= self.tabs.visible(id)
                            || self.tabs.get(id).unwrap().title() != old_title;
                    }
                    PtyReadStatus::Eof => {
                        let status = self
                            .tabs
                            .get_mut(id)
                            .and_then(|t| t.pty_mut())
                            .map(PtySession::try_wait)
                            .transpose();
                        let status = match status {
                            Ok(status) => status.flatten(),
                            Err(_) => {
                                self.stop(id, SessionFailure::Io);
                                continue;
                            }
                        };
                        if status.is_none()
                            && self
                                .tabs
                                .get(id)
                                .and_then(|t| t.pty())
                                .is_some_and(PtySession::is_msys)
                        {
                            // Helper 嘅 stdout 可能比 process handle 早一步關閉。
                            self.exiting.push((
                                id,
                                Deadline::after(&self.clock, Duration::from_secs(2)).unwrap(),
                            ));
                        } else {
                            self.history.record(&mut self.tabs, id, status);
                            self.close_tab(id);
                        }
                    }
                    _ => {}
                },
                Err(error) => self.stop(id, SessionFailure::from_error(error)),
            }
        }
        for id in ids {
            let Some(pty) = self.tabs.get_mut(id).and_then(|t| t.pty_mut()) else {
                continue;
            };
            if pty.pending_write_bytes() > 0 && pty.flush_write().is_err() {
                self.stop(id, SessionFailure::Io);
                continue;
            }
            match pty.take_exit_event() {
                Ok(Some(crate::AppEvent::PtyExited { status, .. })) => {
                    self.history.record(&mut self.tabs, id, Some(status));
                    if self.exiting.iter().any(|(tab, _)| *tab == id) {
                        self.close_tab(id);
                        continue;
                    }
                    self.exiting.push((
                        id,
                        Deadline::after(&self.clock, Duration::from_secs(2)).unwrap(),
                    ));
                }
                Err(_) => self.stop(id, SessionFailure::Io),
                _ => {}
            }
        }
        // Conhost may retain its output handle after child exit. Bound that final drain.
        let expired: Vec<_> = self
            .exiting
            .iter()
            .filter(|(_, d)| d.is_due(&self.clock))
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            self.history.record(&mut self.tabs, id, None);
            self.close_tab(id);
        }
        self.reap()?;
        Ok(())
    }
    fn reap(&mut self) -> Result<()> {
        let mut i = 0;
        while i < self.closing.len() {
            match self.closing[i].0.poll_shutdown() {
                Ok(ShutdownStatus::Closed) => {
                    self.closing.swap_remove(i);
                }
                Ok(ShutdownStatus::Pending) if !self.closing[i].1.is_due(&self.clock) => i += 1,
                _ => return Err("Windows PTY shutdown failed or timed out"),
            }
        }
        if self.pane_resize && self.tabs.active().is_some() {
            self.sync_pane_sizes();
        }
        Ok(())
    }
    fn draw(&mut self) -> Result<bool> {
        if sync::held(&self.tabs) || self.tabs.active().is_none() || self.quit {
            return Ok(false);
        }
        if self.dirty {
            self.window.damage();
        }
        let geometry = self.pointer_geometry();
        self.selection_input.validate(&mut self.tabs, geometry.size);
        let tab = self.tabs.get(self.tabs.active().unwrap()).unwrap();
        let layout = self.layout();
        let focused = cursor::focused(&self.tabs, &self.focus);
        let closing = self.close_prompt.is_some();
        let mut close_shown = false;
        let prompt = self
            .paste
            .as_ref()
            .and_then(|paste| paste.prompt_token(&self.window.native_window().keyboard_focus()));
        let mut presented = None;
        let preedit = self
            .ime
            .preedit(&self.window.native_window().keyboard_focus())
            .cloned();
        if self.dirty
            && preedit.is_some()
            && let Some(snapshot) = tab.terminal().snapshot()
            && let Some(pane) = self.tabs.pane_rect(tab.id(), layout.content, geometry.cell)
        {
            let native = self.window.native_window();
            let rect = self.ime.candidate_anchor(
                &native.keyboard_focus(),
                snapshot,
                &self.raster.layout((pane.width, pane.height))?,
                (pane.x as u32, layout.height + pane.y as u32),
            );
            if rect != self.candidate {
                self.candidate = rect.filter(|r| native.position_candidate(*r));
            }
        } else if preedit.is_none() {
            self.candidate = None
        }
        if self.dirty {
            self.window.set_title(sessions::active_title(&self.tabs))?;
        }
        let notice = tab
            .failure()
            .map(|f| match f {
                SessionFailure::Io => notice::Notice::PtyStopped,
                _ => notice::Notice::StreamStopped,
            })
            .or(self.notice);
        let drawn = self
            .window
            .render(self.raster.glyph_generation(), |draw, size| {
                if self.tabs.tree(tab.id()).is_some_and(|tree| tree.is_split()) {
                    if self.selection_input.needs_capture() {
                        self.selection_input.mark_captured(geometry.size)
                    }
                    sessions::draw_panes(
                        &self.tabs,
                        &mut self.raster,
                        draw,
                        layout.content,
                        layout.height,
                        (focused, self.cursor.visible()),
                        preedit.as_ref(),
                    )?;
                } else {
                    if let Some(snapshot) = tab.frozen_selection() {
                        self.raster.draw_gl_history(
                            snapshot,
                            tab.id(),
                            layout.content,
                            layout.height,
                            draw,
                        )?;
                    } else {
                        self.raster.draw_gl(
                            tab.terminal(),
                            layout.content,
                            layout.height,
                            draw,
                            (focused, self.cursor.visible()),
                        )?;
                    }
                    if self.selection_input.needs_capture() {
                        self.selection_input.mark_captured(layout.content);
                    }
                    crate::renderer::selection::draw_gl(
                        tab,
                        layout.content,
                        (self.raster.cell_width, self.raster.cell_height),
                        layout.height,
                        draw,
                    )?;
                    if let Some(preedit) = &preedit {
                        self.raster.paint_preedit(
                            tab.terminal(),
                            layout.content,
                            &mut crate::renderer::raster::Canvas::Gl(draw, (0, layout.height)),
                            preedit,
                        )?;
                    }
                }
                self.raster.with_ui(|raster| {
                    layout.draw_gl(&self.tabs, raster, size.0, draw)?;
                    if let Some(notice) = notice {
                        notice::draw_gl(raster, size, draw, notice)?;
                    }
                    if let Some(menu) = &self.menu {
                        menu.draw(raster, draw)?;
                    }
                    if closing {
                        close_shown = paste::draw_gl(raster, size, draw, true)?;
                    } else if prompt.is_some() && paste::draw_gl(raster, size, draw, false)? {
                        presented = prompt.clone();
                    }
                    Ok(())
                })
            })?;
        if drawn {
            if let Some(prompt) = &mut self.close_prompt {
                prompt.presented = close_shown;
            }
            self.presented_paste = presented;
            self.dirty = false;
            self.tabs.sync_presented();
            self.presented_bar = Some(layout);
        }
        Ok(drawn)
    }
    fn wait(&mut self, timeout: u32) -> Result<()> {
        let handles: Vec<_> = self
            .tabs
            .ids()
            .filter_map(|id| self.tabs.get(id)?.pty())
            .flat_map(|p| {
                [p.read_event(), p.write_event(), p.process_event()]
                    .into_iter()
                    .flatten()
            })
            .chain(self.closing.iter().flat_map(|(p, _)| p.shutdown_events()))
            .collect();
        let waits = wait::Waits::new(handles, self.window.wake_handle())?;
        let event = self.window.wait_event_timeout(timeout)?;
        drop(waits);
        self.event(event);
        Ok(())
    }
    fn timeout(&self, sync: Option<Deadline>) -> u32 {
        self.closing
            .iter()
            .map(|(_, d)| *d)
            .chain(self.exiting.iter().map(|(_, d)| *d))
            .chain(sync)
            .chain(self.selection_input.deadline())
            .chain(
                self.cursor
                    .deadline()
                    .filter(|_| !self.quit && self.tabs.active().is_some()),
            )
            .map(|d| {
                d.remaining(&self.clock)
                    .as_millis()
                    .max(1)
                    .min(u128::from(u32::MAX - 1)) as u32
            })
            .min()
            .unwrap_or(u32::MAX)
    }
    fn event_loop(&mut self) -> Result<()> {
        self.geometry();
        loop {
            self.pump()?;
            if self.quit || self.tabs.active().is_none() {
                return Ok(());
            }
            let geometry = self.pointer_geometry();
            self.dirty |= self
                .selection_input
                .tick(&mut self.tabs, geometry, &self.clock);
            let sync = sync::refresh(&mut self.tabs, &self.clock);
            self.dirty |= self.cursor.refresh(
                &self.tabs,
                &self.focus,
                self.window.geometry().physical.is_some(),
                &self.clock,
            );
            self.draw()?;
            self.wait(self.timeout(sync))?;
        }
    }
    fn close_all(&mut self) {
        for id in self.tabs.ids().collect::<Vec<_>>() {
            self.close_tab(id);
        }
    }
    fn finish_shutdown(&mut self) -> Result<()> {
        while !self.closing.is_empty() {
            self.reap()?;
            if !self.closing.is_empty() {
                self.wait(self.timeout(None))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "windows_pointer_tests.rs"]
mod pointer_tests;
#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
