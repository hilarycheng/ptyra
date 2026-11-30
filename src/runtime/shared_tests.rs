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
