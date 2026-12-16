use super::*;

#[test]
fn pane_tree_preserves_leaf_identity() {
    use panes::{Axis::*, MAX_DEPTH, MAX_PANES, PaneTree};
    let mut tabs = TabRegistry::<FakePty>::default();
    let a = tabs.new_tab(2, 8).unwrap().tab;
    let b = tabs.new_tab(2, 8).unwrap().tab;
    let first = tabs.tree(a).unwrap().first().unwrap();
    let other = tabs.tree(b).unwrap().first().unwrap();
    assert_ne!(first, other);
    let mut tree = PaneTree::new(a);
    let right = tree.split(first, Horizontal).unwrap();
    let bottom = tree.split(right, Vertical).unwrap();
    let before = tree.clone();
    assert_eq!(tree.split(other, Horizontal), None);
    assert_eq!(tree.remove(other), None);
    assert_eq!(tree, before);
    assert_eq!(tree.remove(right), Some(false));
    assert!(tree.contains(bottom));
    assert_eq!(tree.remove(right), None);
    let next = tree.split(bottom, Horizontal).unwrap();
    assert_ne!(right, next);
    assert_eq!(tree.remove(first), Some(false));
    assert_eq!(tree.first(), Some(bottom));
    assert_eq!(tree.remove(bottom), Some(false));
    assert_eq!(tree.remove(next), Some(true));
    assert_eq!(tree.first(), None);

    let mut deep = PaneTree::new(a);
    for _ in 0..MAX_DEPTH {
        deep.split(first, Vertical).unwrap();
    }
    let before = deep.clone();
    assert_eq!(deep.split(first, Horizontal), None);
    assert_eq!(deep, before);
    let mut wide = PaneTree::new(a);
    let mut ids = vec![first];
    for i in 0..MAX_PANES - 1 {
        ids.push(wide.split(ids[i / 2], Horizontal).unwrap());
    }
    let before = wide.clone();
    assert_eq!(wide.split(first, Horizontal), None);
    assert_eq!(wide, before);
}

#[test]
fn platform_boundaries_preserve_shared_core() {
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt;
    #[cfg(windows)]
    use std::os::windows::process::ExitStatusExt;

    let mut tabs = TabRegistry::<FakePty>::default();
    for id in [TabId(1), TabId(2)] {
        tabs.insert(id, 2, 8).unwrap();
        tabs.attach_pty(FakePty(id)).unwrap();
    }
    let hidden = tabs.get_mut(TabId(2)).unwrap().terminal_mut();
    hidden.feed(TabId(2), "中".as_bytes()).unwrap();
    assert!(hidden.feed(TabId(1), b"wrong target").is_err());
    assert_eq!(hidden.grid().unwrap().cursor.point.column.0, 2);
    assert_eq!(
        tabs.get(TabId(1))
            .unwrap()
            .terminal()
            .grid()
            .unwrap()
            .cursor
            .point
            .column
            .0,
        0
    );
    let status = std::process::ExitStatus::from_raw(0);
    let effect = crate::reduce(&crate::AppEvent::PtyExited {
        tab: TabId(2),
        status,
    });
    assert!(tabs.apply_effect(&effect));
    assert_eq!(tabs.get(TabId(2)).unwrap().exit_status(), Some(status));
    assert!(tabs.get(TabId(1)).unwrap().exit_status().is_none());
    assert_eq!(tabs.active(), Some(TabId(1)));
    assert!(!tabs.apply_effect(&effect));
    tabs.close(TabId(2)).unwrap();
    assert!(!tabs.apply_effect(&effect));
    assert_eq!(tabs.get(TabId(1)).unwrap().pty().unwrap().tab(), TabId(1));
}

#[test]
fn tab_budget_rejects_overallocation() {
    let mut tabs = TabRegistry::<FakePty>::default();
    let per_tab = (2 * 2 + 5_000 + 1_000) * 300;
    for _ in 0..4 {
        tabs.new_tab(2, 300).unwrap();
    }
    assert_eq!(tabs.reserved_cells(), 4 * per_tab);
    assert!(tabs.new_tab(2, 300).is_err());
    assert_eq!(tabs.ids().count(), 4);
    assert_eq!(tabs.reserved_cells(), 4 * per_tab);
    tabs.close(TabId(2)).unwrap();
    assert_eq!(tabs.reserved_cells(), 3 * per_tab);
    assert_eq!(tabs.new_tab(2, 300).unwrap().tab, TabId(5));
    assert!(tabs.new_tab(u16::MAX, u16::MAX).is_err());
    assert_eq!(tabs.reserved_cells(), 4 * per_tab);
    for id in [1, 3, 4, 5] {
        tabs.close(TabId(id)).unwrap();
    }
    assert_eq!(tabs.reserved_cells(), 0);
    let mut no_history = TabRegistry::<FakePty>::with_scrollback(0).unwrap();
    no_history.new_tab(2, 300).unwrap();
    assert_eq!(no_history.reserved_cells(), 1200);
}

#[cfg(unix)]
#[test]
fn unexpected_exit_is_per_tab() {
    use std::{os::unix::process::ExitStatusExt, process::ExitStatus};
    let mut tabs = TabRegistry::<FakePty>::default();
    for id in [1, 2] {
        tabs.insert(TabId(id), 2, 8).unwrap();
        tabs.attach_pty(FakePty(TabId(id))).unwrap();
        tabs.get_mut(TabId(id)).unwrap().dirty = false;
    }
    let effect = crate::reduce(&crate::AppEvent::PtyExited {
        tab: TabId(2),
        status: ExitStatus::from_raw(9),
    });
    assert!(tabs.apply_effect(&effect));
    assert_eq!(
        tabs.get(TabId(2)).unwrap().exit_status().unwrap().signal(),
        Some(9)
    );
    assert!(tabs.get(TabId(2)).unwrap().dirty);
    assert!(tabs.get(TabId(1)).unwrap().exit_status().is_none());
    assert!(!tabs.get(TabId(1)).unwrap().dirty);
    assert_eq!(tabs.active(), Some(TabId(1)));
    assert!(tabs.get(TabId(2)).unwrap().pty().is_some());
    tabs.get_mut(TabId(2))
        .unwrap()
        .terminal_mut()
        .feed(TabId(2), b"last")
        .unwrap();
    assert!(!tabs.apply_effect(&effect));
    tabs.close(TabId(2));
    assert!(!tabs.apply_effect(&effect));
    assert!(!tabs.apply_effect(&crate::AppEffect::Route(crate::EventSource::Pty)));
}

#[derive(Debug)]
pub(super) struct FakePty(TabId);
impl TabPty for FakePty {
    fn tab(&self) -> TabId {
        self.0
    }
}

#[test]
fn close_tab_does_not_kill_other_pty() {
    use std::{cell::RefCell, rc::Rc};
    #[derive(Debug)]
    struct OwnedPty(TabId, Rc<RefCell<Vec<TabId>>>);
    impl TabPty for OwnedPty {
        fn tab(&self) -> TabId {
            self.0
        }
    }
    impl Drop for OwnedPty {
        fn drop(&mut self) {
            self.1.borrow_mut().push(self.0);
        }
    }
    let stopped = Rc::new(RefCell::new(Vec::new()));
    let mut tabs = TabRegistry::default();
    for id in 1..=3 {
        tabs.insert(TabId(id), 2, 8).unwrap();
        tabs.attach_pty(OwnedPty(TabId(id), stopped.clone()))
            .unwrap();
    }
    let closed = tabs.close(TabId(2)).unwrap();
    assert_eq!(closed.tab, TabId(2));
    assert!(
        stopped.borrow().is_empty(),
        "the reducer returns ownership for adapter cleanup"
    );
    drop(closed);
    assert_eq!(*stopped.borrow(), [TabId(2)]);
    assert_eq!(tabs.active(), Some(TabId(1)));
    assert!(tabs.close(TabId(2)).is_none());
    assert!(tabs.insert(TabId(2), 2, 8).is_err());
    drop(tabs.close(TabId(1)).unwrap());
    assert_eq!(tabs.active(), Some(TabId(3)));
    assert_eq!(tabs.get(TabId(3)).unwrap().pty().unwrap().tab(), TabId(3));
    drop(tabs.close(TabId(3)).unwrap());
    assert_eq!(tabs.active(), None);
    assert_eq!(*stopped.borrow(), [TabId(2), TabId(1), TabId(3)]);
    let pending = tabs.new_tab(2, 8).unwrap();
    assert_eq!(pending.tab, TabId(4));
    assert!(tabs.close(pending.tab).unwrap().pty.is_none());
    let late = tabs
        .attach_pty(OwnedPty(pending.tab, stopped.clone()))
        .unwrap_err();
    assert_eq!(late.tab(), pending.tab);
}

#[test]
fn tab_cycle_wraps_at_ends() {
    let mut tabs = TabRegistry::<FakePty>::default();
    assert_eq!(tabs.cycle(TabDirection::Next), None);
    assert_eq!(tabs.cycle(TabDirection::Previous), None);
    tabs.insert(TabId(2), 2, 8).unwrap();
    assert_eq!(tabs.cycle(TabDirection::Next), Some(TabId(2)));
    assert_eq!(tabs.cycle(TabDirection::Previous), Some(TabId(2)));
    tabs.insert(TabId(4), 2, 8).unwrap();
    tabs.insert(TabId(9), 2, 8).unwrap();
    for id in [4, 9, 2, 4] {
        assert_eq!(tabs.cycle(TabDirection::Next), Some(TabId(id)));
    }
    for id in [2, 9, 4, 2] {
        assert_eq!(tabs.cycle(TabDirection::Previous), Some(TabId(id)));
    }
    assert_eq!(
        tabs.ids().collect::<Vec<_>>(),
        [TabId(2), TabId(4), TabId(9)]
    );
}

#[test]
fn tab_switch_updates_active_id() {
    let mut tabs = TabRegistry::<FakePty>::default();
    assert_eq!(tabs.active(), None);
    assert!(!tabs.activate(TabId(1)));
    tabs.insert(TabId(1), 2, 8).unwrap();
    tabs.insert(TabId(2), 2, 8).unwrap();
    assert_eq!(tabs.active(), Some(TabId(1)));
    tabs.get_mut(TabId(1))
        .unwrap()
        .terminal_mut()
        .feed(TabId(1), b"first")
        .unwrap();
    assert!(tabs.activate(TabId(2)));
    assert!(!tabs.activate(TabId(2)));
    assert!(!tabs.activate(TabId(99)));
    assert_eq!(tabs.active(), Some(TabId(2)));
    assert!(tabs.activate(TabId(1)));
    assert_eq!(
        tabs.get(TabId(1))
            .unwrap()
            .terminal()
            .grid()
            .unwrap()
            .cursor
            .point
            .column
            .0,
        5
    );
    assert_eq!(
        tabs.get(TabId(2))
            .unwrap()
            .terminal()
            .grid()
            .unwrap()
            .cursor
            .point
            .column
            .0,
        0
    );
}

#[test]
fn new_tab_emits_single_spawn() {
    let mut tabs = TabRegistry::<FakePty>::default();
    assert!(tabs.new_tab(0, 8).is_err());
    assert_eq!(tabs.ids().count(), 0);
    let effect = tabs.new_tab(2, 8).unwrap();
    assert_eq!(effect.tab, TabId(1));
    assert_eq!((effect.rows, effect.columns), (2, 8));
    let mut spawns = Vec::new();
    let mut spawn = |effect: SpawnTab| {
        spawns.push(effect.tab);
        FakePty(effect.tab)
    };
    tabs.attach_pty(spawn(effect)).unwrap();
    assert_eq!(tabs.ids().count(), 1);
    assert_eq!(spawns, [TabId(1)]);
    assert_eq!(tabs.new_tab(2, 8).unwrap().tab, TabId(2));
    let mut exhausted = TabRegistry::<FakePty>::default();
    exhausted.insert(TabId(u64::MAX), 2, 8).unwrap();
    assert!(exhausted.new_tab(2, 8).is_err());
    assert_eq!(exhausted.ids().count(), 1);
}

#[test]
fn tab_registry_keeps_unique_entries() {
    use crate::selection::Screen;
    use alacritty_terminal::index::{Column, Line, Point};
    let mut tabs = TabRegistry::<FakePty>::default();
    tabs.insert(TabId(1), 2, 8).unwrap();
    tabs.insert(TabId(2), 2, 8).unwrap();
    tabs.attach_pty(FakePty(TabId(1))).unwrap();
    tabs.attach_pty(FakePty(TabId(2))).unwrap();
    assert!(tabs.insert(TabId(1), 2, 8).is_err());
    assert!(tabs.attach_pty(FakePty(TabId(1))).is_err());
    assert!(tabs.attach_pty(FakePty(TabId(99))).is_err());
    assert!(tabs.insert(TabId(3), 0, 8).is_err());
    assert_eq!(tabs.ids().collect::<Vec<_>>(), [TabId(1), TabId(2)]);
    let first = tabs.get_mut(TabId(1)).unwrap();
    first.terminal_mut().feed(TabId(1), b"A").unwrap();
    first
        .selections_mut()
        .selection_mut(TabId(1), Screen::Main)
        .unwrap()
        .press(TabId(1), Point::new(Line(0), Column(0)));
    assert_eq!(
        tabs.get(TabId(2))
            .unwrap()
            .terminal()
            .grid()
            .unwrap()
            .cursor
            .point
            .column
            .0,
        0
    );
    assert!(
        tabs.get(TabId(2))
            .unwrap()
            .selections()
            .range(TabId(2), Screen::Main)
            .is_none()
    );
    assert_eq!(tabs.get(TabId(1)).unwrap().pty().unwrap().tab(), TabId(1));
    assert_eq!(tabs.get(TabId(2)).unwrap().pty().unwrap().tab(), TabId(2));
    for id in 3..=MAX_TABS as u64 {
        tabs.insert(TabId(id), 2, 8).unwrap();
    }
    assert!(tabs.insert(TabId(MAX_TABS as u64 + 1), 2, 8).is_err());
    assert_eq!(tabs.ids().count(), MAX_TABS);
}

#[test]
fn pane_layout_tiles_content_without_overlap() {
    use panes::{Axis::*, PaneTree};
    let mut tree = PaneTree::new(TabId(1));
    let a = tree.first().unwrap();
    let b = tree.split(a, Horizontal).unwrap();
    tree.split(b, Vertical).unwrap();
    let mut boxes = vec![];
    assert!(tree.layout((102, 81), (8, 16), |id, r| boxes.push((id, r))));
    assert_eq!(boxes.len(), 5);
    assert_eq!(boxes[0].1.width, 50);
    assert_eq!(boxes[4].1.width, 51);
    let mut area = 0;
    for (i, (_, r)) in boxes.iter().enumerate() {
        assert!(boxes[..i].iter().all(|(_, prev)| !prev.intersects(*r)));
        area += r.width * r.height;
    }
    assert_eq!(area, 102 * 81);
    for size in [(1, 1), (32, 33), (33, 32), (u32::MAX, 1)] {
        assert!(!tree.layout(size, (8, 16), |_, _| panic!()));
    }
    assert!(tree.layout((33, 33), (8, 16), |_, _| {}));
}

#[test]
fn pane_focus_selects_adjacent_leaf() {
    use panes::{Axis::*, Direction::*};
    let mut tabs = TabRegistry::<FakePty>::default();
    let t = tabs.new_tab(2, 8).unwrap().tab;
    let other = tabs.new_tab(2, 8).unwrap().tab;
    let tree = &mut tabs.groups[0];
    let a = tree.focus().unwrap();
    let b = tree.split(a, Horizontal).unwrap();
    let c = tree.split(b, Vertical).unwrap();
    let adjacent = |id, d| tree.neighbor(id, d, (101, 81), (8, 16));
    assert_eq!(adjacent(a, Right), Some(b));
    assert_eq!(adjacent(b, Down), Some(c));
    assert_eq!(adjacent(c, Up), Some(b));
    assert_eq!(adjacent(c, Left), Some(a));
    assert_eq!(adjacent(a, Left), None);
    assert!(tree.select(b));
    tabs.activate(other);
    assert_eq!(tabs.tree(t).unwrap().focus(), Some(b));
    let tree = &mut tabs.groups[0];
    assert_eq!(tree.focus(), Some(b));
    tree.remove(b);
    assert_eq!(tree.focus(), Some(c));
    assert!(!tree.select(b));
}

#[test]
fn pane_sessions_keep_terminal_state_separate() {
    let mut tabs = TabRegistry::default();
    let first = tabs.new_tab(3, 10).unwrap().tab;
    tabs.attach_pty(FakePty(first)).unwrap();
    let second = tabs.new_tab(3, 10).unwrap().tab;
    tabs.attach_pty(FakePty(second)).unwrap();
    let cells = tabs.reserved_cells();
    let leaf = tabs
        .join_pane(first, second, panes::Axis::Horizontal)
        .unwrap();
    assert_eq!(tabs.tab_ids().collect::<Vec<_>>(), vec![first]);
    assert_eq!(tabs.session(leaf), Some(second));
    assert_eq!(tabs.reserved_cells(), cells);
    tabs.get_mut(second)
        .unwrap()
        .terminal_mut()
        .feed(second, b"xyz\x1b[?2004h")
        .unwrap();
    assert_eq!(
        tabs.get(first)
            .unwrap()
            .terminal()
            .grid()
            .unwrap()
            .cursor
            .point
            .column
            .0,
        0
    );
    assert_eq!(
        tabs.get(second)
            .unwrap()
            .terminal()
            .grid()
            .unwrap()
            .cursor
            .point
            .column
            .0,
        3
    );
    assert_eq!(tabs.get(first).unwrap().pty().unwrap().tab(), first);
    tabs.activate(second);
    assert_eq!(tabs.tab_ids().collect::<Vec<_>>(), vec![second]);
    assert_eq!(tabs.tree(second).unwrap().focus(), Some(leaf));
}

#[test]
fn pane_spawn_rolls_back_failed_session() {
    use panes::Axis::*;
    let mut tabs = TabRegistry::<FakePty>::default();
    let a = tabs.new_tab(4, 20).unwrap().tab;
    tabs.attach_pty(FakePty(a)).unwrap();
    let before = tabs.reserved_cells();
    let original = tabs.tree(a).unwrap().clone();
    let cell = (8, 16);
    let size = (161, 64);
    assert!(
        tabs.spawn_pane(a, Horizontal, (32, 64), cell, |_| unreachable!())
            .is_err()
    );
    assert!(
        tabs.spawn_pane(a, Horizontal, size, cell, |_| Err("no PTY"))
            .is_err()
    );
    assert!(
        tabs.spawn_pane(a, Horizontal, size, cell, |_| Ok(FakePty(a)))
            .is_err()
    );
    assert_eq!(tabs.tree(a).unwrap(), &original);
    assert_eq!(tabs.active(), Some(a));
    assert_eq!(tabs.reserved_cells(), before);
    assert_eq!(tabs.ids().count(), 1);
    let b = tabs
        .spawn_pane(a, Horizontal, size, cell, |req| {
            assert_eq!((req.rows, req.columns), (4, 10));
            Ok(FakePty(req.tab))
        })
        .unwrap();
    assert!(tabs.get(b).unwrap().pty().is_some());
    assert!(tabs.tree(a).unwrap().is_split());
    assert!(
        tabs.spawn_pane(b, Vertical, size, cell, |_| unreachable!())
            .is_err()
    );
}

#[test]
fn pane_resize_syncs_grid_pty_and_budget() {
    use crate::{
        config::Config,
        pty::{PtyResizeError, PtyResizeResult, PtyResizeStatus, PtySize},
        renderer::raster::Raster,
    };
    struct Pty(TabId, Option<PtySize>, bool);
    impl TabPty for Pty {
        fn tab(&self) -> TabId {
            self.0
        }
    }
    impl TabPtyResize for Pty {
        fn resize(&mut self, size: PtySize) -> Result<PtyResizeResult, PtyResizeError> {
            if self.2 {
                return Err(PtyResizeError {
                    tab: self.0,
                    error: AppError::new(Component::Pty, ErrorKind::BrokenPipe),
                });
            }
            let old = self.1.replace(size);
            Ok(PtyResizeResult {
                tab: self.0,
                size,
                status: if old == Some(size) {
                    PtyResizeStatus::Unchanged
                } else {
                    PtyResizeStatus::Resized
                },
            })
        }
    }
    let font = ab_glyph::FontVec::try_from_vec(
        include_bytes!("../../tests/fixtures/fallback-primary.ttf").to_vec(),
    )
    .unwrap();
    let raster = Raster::new(vec![font], &Config::default()).unwrap();
    let cell = raster.ui_cell();
    let size = (cell.0 * 20 + 1, cell.1 * 5);
    let mut tabs = TabRegistry::default();
    let a = tabs.new_tab(4, 20).unwrap().tab;
    tabs.attach_pty(Pty(a, None, false)).ok().unwrap();
    let b = tabs
        .spawn_pane(a, panes::Axis::Horizontal, size, cell, |r| {
            Ok(Pty(r.tab, None, true))
        })
        .unwrap();
    tabs.resize_view(&raster, size).unwrap();
    assert_eq!(
        tabs.sync_pty_size(a).unwrap().size,
        PtySize {
            rows: 5,
            columns: 10
        }
    );
    assert!(tabs.sync_pty_size(b).is_err());
    assert_eq!(
        tabs.sync_pty_size(a).unwrap().status,
        PtyResizeStatus::Unchanged
    );
    let budget = tabs.reserved_cells();
    assert!(tabs.resize_view(&raster, (1, 1)).is_err());
    assert_eq!(budget, tabs.reserved_cells());
    assert_eq!(
        tabs.get(b).unwrap().terminal().snapshot().unwrap().columns,
        10
    );
}

#[test]
fn pane_divider_drag_respects_subtree_minima() {
    use panes::{Axis::*, PaneTree};
    let mut tree = PaneTree::new(TabId(1));
    let a = tree.first().unwrap();
    let b = tree.split(a, Horizontal).unwrap();
    tree.split(a, Horizontal).unwrap();
    let size = (121, 90);
    let cell = (8, 16);
    let drag = tree.divider(size, cell, (60, 45)).unwrap();
    assert!(tree.divider(size, cell, (18, 45)).is_none());
    assert!(tree.drag(drag, (-90, 40)));
    assert_eq!(tree.rect(b, size, cell).unwrap().x, 34);
    assert!(tree.drag(drag, (450, 40)));
    assert_eq!(tree.rect(b, size, cell).unwrap().width, 16);
    assert!(!tree.drag(drag, (410, 42)));
    tree.remove(b);
    assert!(!tree.drag(drag, (41, 44)));
}

#[test]
fn pane_close_reaps_only_owned_session() {
    let mut tabs = TabRegistry::<FakePty>::default();
    let a = tabs.new_tab(2, 10).unwrap().tab;
    tabs.attach_pty(FakePty(a)).unwrap();
    let other = tabs.new_tab(3, 12).unwrap().tab;
    let b = tabs
        .spawn_pane(a, panes::Axis::Horizontal, (81, 33), (8, 16), |r| {
            Ok(FakePty(r.tab))
        })
        .unwrap();
    let c = tabs
        .spawn_pane(a, panes::Axis::Vertical, (81, 33), (8, 16), |r| {
            Ok(FakePty(r.tab))
        })
        .unwrap();
    assert_eq!(tabs.pane_sessions(a), vec![a, b, c]);
    let before = tabs.reserved_cells();
    assert_eq!(tabs.close(a).unwrap().pty.unwrap().tab(), a);
    assert!(tabs.close(a).is_none());
    assert_eq!(tabs.active(), Some(c));
    assert_eq!(tabs.tab_ids().collect::<Vec<_>>(), [c, other]);
    assert!(tabs.reserved_cells() < before);
    for id in tabs.pane_sessions(c) {
        assert_eq!(tabs.close(id).unwrap().pty.unwrap().tab(), id)
    }
    assert_eq!(tabs.active(), Some(other));
    assert_eq!(tabs.ids().count(), 1);
}
