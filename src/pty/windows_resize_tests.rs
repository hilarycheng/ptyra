use super::*;
use crate::tabs::{TabPty, TabPtyResize, TabRegistry};

struct Fake {
    tab: TabId,
    state: ResizeState,
    alive: bool,
    fail: bool,
    calls: Vec<PtySize>,
}
impl TabPty for Fake {
    fn tab(&self) -> TabId {
        self.tab
    }
}
impl TabPtyResize for Fake {
    fn resize(&mut self, size: PtySize) -> Result<PtyResizeResult, PtyResizeError> {
        resize_conpty(
            &mut self.state,
            self.tab,
            size,
            || Ok(self.alive),
            |size| {
                self.calls.push(size);
                if self.fail {
                    Err(io::ErrorKind::PermissionDenied.into())
                } else {
                    Ok(())
                }
            },
        )
    }
}

#[test]
fn windows_conpty_resize_tracks_tab_grid() {
    let initial = PtySize {
        rows: 24,
        columns: 80,
    };
    let mut first = Fake {
        tab: TabId(1),
        state: ResizeState { size: initial },
        alive: true,
        fail: false,
        calls: vec![],
    };
    assert_eq!(
        first.resize(initial).unwrap().status,
        PtyResizeStatus::Unchanged
    );
    assert!(first.calls.is_empty());
    for (rows, columns) in [(1, 1), (1, 32767), (32767, 1), (128, 256)] {
        let size = PtySize { rows, columns };
        assert_eq!(first.resize(size).unwrap().status, PtyResizeStatus::Resized);
        assert_eq!(first.state.size, size);
        let count = first.calls.len();
        assert_eq!(
            first.resize(size).unwrap().status,
            PtyResizeStatus::Unchanged
        );
        assert_eq!(first.calls.len(), count);
    }
    let previous = first.state.size;
    let calls = first.calls.len();
    for (rows, columns) in [
        (0, 80),
        (24, 0),
        (1, 32768),
        (32768, 1),
        (129, 256),
        (u16::MAX, u16::MAX),
    ] {
        assert_eq!(
            first
                .resize(PtySize { rows, columns })
                .unwrap_err()
                .error
                .kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(first.state.size, previous);
        assert_eq!(first.calls.len(), calls);
    }
    first.alive = false;
    assert_eq!(
        first.resize(previous).unwrap_err().error.kind(),
        io::ErrorKind::NotConnected
    );
    assert_eq!(
        first.resize(initial).unwrap_err().error.kind(),
        io::ErrorKind::NotConnected
    );
    assert_eq!(first.calls.len(), calls);
    assert!(
        resize_conpty(
            &mut first.state,
            first.tab,
            initial,
            || Err(io::ErrorKind::PermissionDenied.into()),
            |_| panic!("failed wait must not resize")
        )
        .is_err()
    );
    first.alive = true;
    first.resize(initial).unwrap();
    first.calls.clear();
    first.fail = true;
    let mut tabs = TabRegistry::with_scrollback(0).unwrap();
    for id in 1..=2 {
        tabs.insert(TabId(id), 24, 80).unwrap();
    }
    tabs.attach_pty(first).ok().unwrap();
    tabs.attach_pty(Fake {
        tab: TabId(2),
        state: ResizeState { size: initial },
        alive: true,
        fail: false,
        calls: vec![],
    })
    .ok()
    .unwrap();
    tabs.activate(TabId(2));
    // Physical terminal area already excludes chrome; scaled font cells produce the same grid.
    for (content, cell) in [((900, 600), (10, 20)), ((1800, 1200), (20, 40))] {
        tabs.resize_all(content.1 / cell.1, content.0 / cell.0)
            .unwrap();
        let error = tabs.sync_pty_size(TabId(1)).unwrap_err();
        assert_eq!(error.tab, TabId(1));
        assert_eq!(
            tabs.get_mut(TabId(1))
                .unwrap()
                .pty_mut()
                .unwrap()
                .state
                .size,
            initial
        );
        assert_eq!(
            tabs.sync_pty_size(TabId(2)).unwrap().size,
            PtySize {
                rows: 30,
                columns: 90
            }
        );
    }
    let second = tabs.get_mut(TabId(2)).unwrap().pty_mut().unwrap();
    assert_eq!(second.calls.len(), 1);
    assert!(tabs.resize_all(1000, 1000).is_err());
    assert_eq!(
        tabs.sync_pty_size(TabId(2)).unwrap().status,
        PtyResizeStatus::Unchanged
    );
    tabs.get_mut(TabId(1)).unwrap().pty_mut().unwrap().fail = false;
    assert_eq!(
        tabs.sync_pty_size(TabId(1)).unwrap().status,
        PtyResizeStatus::Resized
    );
    assert_eq!(tabs.active(), Some(TabId(2)));
    tabs.close(TabId(1));
    assert!(tabs.sync_pty_size(TabId(1)).is_err());
    // Even a faulty adapter cannot receive another Tab's resize.
    tabs.get_mut(TabId(2)).unwrap().pty_mut().unwrap().tab = TabId(99);
    assert!(tabs.sync_pty_size(TabId(2)).is_err());
}
