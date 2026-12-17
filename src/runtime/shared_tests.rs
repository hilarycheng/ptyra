use crate::{
    TabId, WindowId,
    tabs::{
        TabPty, TabRegistry,
        output::{TabPtyRead, TabPtyWrite},
    },
};

struct Adapter<const WINDOWS: bool> {
    id: TabId,
    output: Vec<u8>,
    input: Vec<u8>,
}
impl<const W: bool> TabPty for Adapter<W> {
    fn tab(&self) -> TabId {
        self.id
    }
}
impl<const W: bool> TabPtyRead for Adapter<W> {
    fn read_chunk(
        &mut self,
        buffer: &mut [u8],
    ) -> Result<crate::pty::PtyReadResult, crate::pty::PtyReadError> {
        let n = self.output.len();
        buffer[..n].copy_from_slice(&self.output);
        self.output.clear();
        Ok(crate::pty::PtyReadResult {
            tab: self.id,
            status: if n == 0 {
                crate::pty::PtyReadStatus::WouldBlock
            } else {
                crate::pty::PtyReadStatus::Data(n)
            },
        })
    }
}
impl<const W: bool> TabPtyWrite for Adapter<W> {
    fn enqueue_write(&mut self, bytes: &[u8]) -> Result<(), crate::pty::PtyWriteError> {
        self.input.extend(bytes);
        Ok(())
    }
}
#[derive(Default)]
struct Draw(Vec<TabId>);
impl crate::renderer::Renderer for Draw {
    type Frame = ();
    fn render(
        &mut self,
        input: crate::renderer::RenderInput<'_>,
    ) -> Result<crate::renderer::RenderOutput<()>, crate::error::AppError> {
        self.0.push(input.terminal.tab);
        Ok(crate::renderer::RenderOutput {
            window: input.window,
            tab: input.terminal.tab,
            size: input.size,
            frame: (),
        })
    }
}

#[test]
fn shared_runtime_routes_windows_and_linux_tabs_identically() {
    fn sequence<const W: bool>() -> (Vec<TabId>, Vec<String>) {
        let mut tabs = TabRegistry::<Adapter<W>>::with_scrollback(0).unwrap();
        let mut ids = Vec::new();
        for _ in 0..10 {
            ids.push(
                crate::runtime_shared::spawn_tab(&mut tabs, 4, 40, |r| {
                    Ok(Adapter {
                        id: r.tab,
                        output: format!("\x1b]2;tab{}\x07tab{}\x1b[6n", r.tab.0, r.tab.0)
                            .into_bytes(),
                        input: vec![],
                    })
                })
                .unwrap(),
            );
        }
        let size = crate::window::WindowSize::new(400, 100).unwrap();
        let scale = crate::geometry::Scale::new(1).unwrap();
        let clock = crate::clock::FakeClock::default();
        let mut frames = crate::frame::FrameScheduler::new(WindowId(1), size);
        let mut draw = Draw::default();
        let (frame, _) = tabs
            .render_active(&mut frames, &clock, &mut draw, size, scale)
            .unwrap()
            .unwrap();
        frames.frame_done(frame.callback);
        let active = tabs.active().unwrap();
        let mut buffer = [0; 256];
        for &id in ids.iter().filter(|&&id| id != active) {
            tabs.drain_output(id, &mut buffer).unwrap();
            tabs.enqueue_terminal_replies(id).unwrap();
            assert!(!tabs.get(id).unwrap().pty().unwrap().input.is_empty());
            assert!(
                tabs.render_active(&mut frames, &clock, &mut draw, size, scale)
                    .unwrap()
                    .is_none()
            );
        }
        tabs.drain_output(active, &mut buffer).unwrap();
        tabs.enqueue_terminal_replies(active).unwrap();
        for &id in &ids {
            tabs.activate(id);
            let (frame, _) = tabs
                .render_active(&mut frames, &clock, &mut draw, size, scale)
                .unwrap()
                .unwrap();
            frames.frame_done(frame.callback);
            assert_eq!(
                crate::runtime_shared::active_title(&tabs),
                format!("tab{}", id.0)
            );
        }
        let titles = ids
            .iter()
            .map(|&id| tabs.get(id).unwrap().title().to_owned())
            .collect();
        tabs.stop_session(ids[3], crate::tabs::SessionFailure::Io);
        assert!(tabs.get(ids[3]).unwrap().failure().is_some());
        assert!(tabs.get(ids[4]).unwrap().pty().is_some());
        assert!(crate::runtime_shared::close_tab(&mut tabs, ids[2]));
        assert!(!crate::runtime_shared::close_tab(&mut tabs, ids[2]));
        let before = tabs.ids().count();
        assert!(
            crate::runtime_shared::spawn_tab(&mut tabs, 4, 40, |_| Err("injected spawn failure"))
                .is_err()
        );
        assert_eq!(tabs.ids().count(), before);
        (draw.0, titles)
    }
    assert_eq!(sequence::<false>(), sequence::<true>());
}

#[test]
fn pane_io_routes_replies_to_source() {
    use crate::tabs::panes::Axis;
    let mut tabs = TabRegistry::<Adapter<true>>::default();
    let spawn = |r: &crate::tabs::SpawnTab| {
        Ok(Adapter {
            id: r.tab,
            input: vec![],
            output: b"Q\x1b[6n".to_vec(),
        })
    };
    let a = crate::runtime_shared::spawn_tab(&mut tabs, 4, 20, spawn).unwrap();
    let b = tabs
        .spawn_pane(a, Axis::Horizontal, (161, 64), (8, 16), spawn)
        .unwrap();
    let hidden = crate::runtime_shared::spawn_tab(&mut tabs, 4, 20, spawn).unwrap();
    let mut buf = [0; 64];
    for id in [b, hidden] {
        tabs.drain_output(id, &mut buf).unwrap();
        tabs.enqueue_terminal_replies(id).unwrap();
        assert_eq!(tabs.get(id).unwrap().pty().unwrap().input, b"\x1b[1;2R");
        assert_eq!(tabs.visible(id), id == b);
    }
    assert!(tabs.get(a).unwrap().pty().unwrap().input.is_empty());
    tabs.close(b);
    assert!(!tabs.visible(b));
    assert!(tabs.drain_output(b, &mut buf).is_err());
}

#[test]
fn pane_close_prompt_revalidates_target() {
    use crate::runtime_shared::ClosePrompt;
    let mut focus = crate::input::KeyboardFocus::default();
    let id = TabId(4);
    focus.enter(WindowId(1), id);
    let mut prompt = ClosePrompt::capture(&focus);
    let press = |p: &mut Option<ClosePrompt>, f: &crate::input::KeyboardFocus, key| {
        ClosePrompt::resolve(p, f, Some(id), &[key], Default::default())
    };
    assert_eq!(press(&mut prompt, &focus, 0xff0d), None);
    prompt.as_mut().unwrap().presented = true;
    assert_eq!(press(&mut prompt, &focus, 97), None);
    assert_eq!(press(&mut prompt, &focus, 0xff1b), None);
    assert!(prompt.is_none());
    prompt = ClosePrompt::capture(&focus);
    prompt.as_mut().unwrap().presented = true;
    focus.enter(WindowId(1), TabId(5));
    focus.enter(WindowId(1), id);
    assert_eq!(press(&mut prompt, &focus, 0xff0d), None);
    assert!(prompt.is_none());
    prompt = ClosePrompt::capture(&focus);
    prompt.as_mut().unwrap().presented = true;
    assert_eq!(press(&mut prompt, &focus, 0xff0d), Some(id));
    assert_eq!(press(&mut prompt, &focus, 0xff0d), None);
}

#[test]
fn pane_direction_shortcuts_move_focus_once() {
    use crate::{
        config::{Config, bindings::Bindings},
        keymap::Modifiers,
        tabs::panes::Axis,
    };
    let mut tabs = TabRegistry::<Adapter<true>>::default();
    let spawn = |r: &crate::tabs::SpawnTab| {
        Ok(Adapter {
            id: r.tab,
            input: vec![],
            output: vec![],
        })
    };
    let size = (321, 129);
    let cell = (8, 16);
    let left = crate::runtime_shared::spawn_tab(&mut tabs, 8, 40, spawn).unwrap();
    let top = tabs
        .spawn_pane(left, Axis::Horizontal, size, cell, spawn)
        .unwrap();
    tabs.activate(top);
    let lower = tabs
        .spawn_pane(top, Axis::Vertical, size, cell, spawn)
        .unwrap();
    tabs.activate(lower);
    let bindings = Bindings::default();
    let alt = kbvm::ModifierMask::ALT.0;
    let shift = kbvm::ModifierMask::SHIFT.0;
    let key = |b: &Bindings, depressed, symbol| {
        b.action(
            Modifiers {
                depressed,
                ..Default::default()
            },
            &[symbol],
            &[],
        )
    };
    assert_eq!(key(&bindings, alt, 0xff53), None);
    for (mods, symbol, next) in [
        (alt, 0xff52, Some(top)),
        (alt, 0xff52, None),
        (alt, 0xff54, Some(lower)),
        (alt, 0xff51, Some(left)),
        (alt | shift, 0xff53, Some(top)),
    ] {
        let action = key(&bindings, mods, symbol).unwrap();
        let target = crate::runtime_shared::pane_neighbor(&tabs, action, size, cell);
        assert_eq!(target, next);
        if let Some(id) = target {
            assert!(tabs.activate(id));
        }
    }
    let custom = Config::from_toml(Some("[bindings]\npane_left='Alt+j'"))
        .unwrap()
        .bindings;
    assert!(key(&custom, alt, 0xff51).is_none());
    let action = key(&custom, alt, b'j' as u32).unwrap();
    assert_eq!(
        crate::runtime_shared::pane_neighbor(&tabs, action, size, cell),
        Some(left)
    );
    assert!(
        tabs.ids()
            .all(|id| tabs.get(id).unwrap().pty().unwrap().input.is_empty())
    );
}

#[test]
fn pane_split_shortcuts_create_one_focused_shell() {
    use crate::{
        config::bindings::Bindings,
        keymap::Modifiers,
        runtime_shared::{spawn_split, spawn_tab},
    };
    let mut tabs = TabRegistry::<Adapter<true>>::default();
    let calls = std::cell::Cell::new(0);
    let spawn = |r: &crate::tabs::SpawnTab| {
        calls.set(calls.get() + 1);
        Ok(Adapter {
            id: r.tab,
            input: vec![],
            output: vec![],
        })
    };
    let original = spawn_tab(&mut tabs, 8, 40, spawn).unwrap();
    let keys = Bindings::default();
    let mods = Modifiers {
        depressed: kbvm::ModifierMask::ALT.0 | kbvm::ModifierMask::SHIFT.0,
        ..Default::default()
    };
    let action = |c: u8| {
        keys.action(mods, &[c.to_ascii_uppercase() as u32], &[c as u32])
            .unwrap()
    };
    let size = (321, 129);
    let cell = (8, 16);
    let right = spawn_split(&mut tabs, action(b'h'), size, cell, spawn).unwrap();
    assert!(tabs.activate(right));
    let bottom = spawn_split(&mut tabs, action(b'v'), size, cell, spawn).unwrap();
    assert!(tabs.activate(bottom));
    assert_eq!(calls.get(), 3);
    assert_eq!(tabs.tab_ids().collect::<Vec<_>>(), vec![bottom]);
    assert_eq!(tabs.get(original).unwrap().pty().unwrap().id, original);
    let before = tabs.tree(original).unwrap().clone();
    assert!(spawn_split(&mut tabs, action(b'h'), (16, 16), cell, spawn).is_err());
    assert!(spawn_split(&mut tabs, action(b'v'), size, cell, |_| Err("failed")).is_err());
    assert_eq!(calls.get(), 3);
    assert_eq!(tabs.tree(original), Some(&before));
    assert_eq!(tabs.active(), Some(bottom));
    let other = spawn_tab(&mut tabs, 8, 40, spawn).unwrap();
    tabs.activate(other);
    assert_eq!(
        tabs.cycle(crate::tabs::TabDirection::Previous),
        Some(bottom)
    );
    tabs.close(bottom).unwrap();
    assert!(tabs.visible(original) && tabs.visible(right));
    assert_eq!(tabs.pane_sessions(original).len(), 2);
}

#[cfg(windows)]
#[test]
fn windows_mixed_pty_tabs_route_io_by_owner() {
    use crate::input::KeyboardFocus;
    let mut tabs = TabRegistry::<Adapter<true>>::default();
    let mut spawn = |name: &str| {
        crate::runtime_shared::spawn_tab(&mut tabs, 4, 60, |r| {
            Ok(Adapter {
                id: r.tab,
                input: vec![],
                output: format!("{name}\x1b[6n").into_bytes(),
            })
        })
        .unwrap()
    };
    let con = spawn("conpty");
    let msys = spawn("msys");
    let mut focus = KeyboardFocus::default();
    focus.enter(WindowId(1), con);
    let old = focus.target().unwrap();
    let epoch = focus.epoch();
    tabs.activate(msys);
    focus.enter(WindowId(1), msys);
    for id in [msys, con] {
        tabs.drain_output(id, &mut [0; 64]).unwrap();
        tabs.enqueue_terminal_replies(id).unwrap();
    }
    assert!(!focus.matches(old, &epoch));
    assert!(!tabs.enqueue_active_input(con, b"stale paste"));
    assert!(tabs.enqueue_active_input(msys, "輸入".as_bytes()));
    assert_eq!(tabs.get(con).unwrap().pty().unwrap().input, b"\x1b[1;7R");
    assert_eq!(
        tabs.get(msys).unwrap().pty().unwrap().input,
        "\x1b[1;5R輸入".as_bytes()
    );
    tabs.close(msys);
    assert!(tabs.drain_output(msys, &mut [0; 64]).is_err());
    assert!(!tabs.enqueue_active_input(msys, b"stale commit"));
    assert_eq!(tabs.active(), Some(con));
}
