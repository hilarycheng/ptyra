use super::{TabPty, TabRegistry};
use crate::{
    TabId,
    error::{AppError, Component},
    pty::{PtyReadError, PtyReadResult, PtyReadStatus, PtySession},
    terminal::MAX_FEED_BYTES,
};
use std::io::ErrorKind;

pub const MAX_READS_PER_TICK: usize = 4;

pub trait TabPtyRead: TabPty {
    fn read_chunk(&mut self, buffer: &mut [u8]) -> Result<PtyReadResult, PtyReadError>;
}

impl TabPtyRead for PtySession {
    fn read_chunk(&mut self, buffer: &mut [u8]) -> Result<PtyReadResult, PtyReadError> {
        self.read_chunk(buffer)
    }
}

/// Every producer uses the session's existing bounded FIFO, including paste barriers.
pub trait TabPtyWrite: TabPty {
    fn enqueue_write(&mut self, bytes: &[u8]) -> Result<(), crate::pty::PtyWriteError>;
}
impl TabPtyWrite for PtySession {
    fn enqueue_write(&mut self, bytes: &[u8]) -> Result<(), crate::pty::PtyWriteError> {
        self.enqueue_write(bytes).map(|_| ())
    }
}
impl<P: TabPtyWrite> TabRegistry<P> {
    // 鍵盤輸入只交畀仍然係前景嘅原目標，協議回覆則跟來源。
    pub(crate) fn enqueue_active_input(&mut self, id: TabId, bytes: &[u8]) -> bool {
        self.active == Some(id)
            && self
                .get_mut(id)
                .and_then(|tab| tab.pty_mut())
                .filter(|pty| pty.tab() == id)
                .is_some_and(|pty| pty.enqueue_write(bytes).is_ok())
    }

    /// Source-bound, not focus-bound. Rejected replies are reported, never retried or rerouted.
    pub fn enqueue_terminal_replies(&mut self, id: TabId) -> Result<(), AppError> {
        let rejected = || AppError::new(Component::Pty, ErrorKind::WouldBlock);
        let tab = self.get_mut(id).ok_or_else(rejected)?;
        let (bytes, overflow) = tab.terminal.take_core_replies();
        if !bytes.is_empty() {
            let pty = tab
                .pty
                .as_mut()
                .filter(|pty| pty.tab() == id)
                .ok_or_else(rejected)?;
            pty.enqueue_write(&bytes).map_err(|_| rejected())?;
        }
        if overflow { Err(rejected()) } else { Ok(()) }
    }
}

impl<P: TabPtyRead> TabRegistry<P> {
    // 前景用一個名額，背景游標跨輪保留，切換 Tab 唔會重設輪轉。
    pub(crate) fn read_batch(&mut self, ready: &[TabId]) -> Vec<TabId> {
        let mut batch = Vec::new();
        if ready.is_empty() {
            return batch;
        }
        if let Some(id) = self.active
            && ready.contains(&id)
            && self.get(id).is_some_and(|tab| tab.pty.is_some())
        {
            batch.push(id);
        }
        for _ in 0..self.entries.len() {
            self.output_cursor %= self.entries.len();
            let tab = &self.entries[self.output_cursor];
            self.output_cursor += 1;
            if Some(tab.id) != self.active && tab.pty.is_some() && ready.contains(&tab.id) {
                batch.push(tab.id);
                if batch.len() == MAX_READS_PER_TICK {
                    break;
                }
            }
        }
        batch
    }

    /// Service at most four ready sessions once each, then return to input dispatch.
    /// Keep readable sessions registered; Interrupted must be retried on a later tick.
    pub fn drain_ready(
        &mut self,
        ready: &[TabId],
        buffer: &mut [u8],
        mut report: impl FnMut(TabId, Result<PtyReadResult, AppError>),
    ) -> Result<usize, AppError> {
        self.drain_ready_observed(ready, buffer, |id, result, _| report(id, result))
    }

    /// Expose only bytes already accepted by the originating terminal, before buffer reuse.
    pub(crate) fn drain_ready_observed(
        &mut self,
        ready: &[TabId],
        buffer: &mut [u8],
        mut report: impl FnMut(TabId, Result<PtyReadResult, AppError>, &[u8]),
    ) -> Result<usize, AppError> {
        if ready.len() > super::MAX_TABS || buffer.is_empty() {
            return Err(AppError::new(Component::Pty, ErrorKind::InvalidInput));
        }
        let batch = self.read_batch(ready);
        for &id in &batch {
            let result = self.drain_output(id, buffer);
            if let Err(error) = result {
                self.stop_session(id, super::SessionFailure::from_error(error));
            }
            let data = match result {
                Ok(PtyReadResult {
                    status: PtyReadStatus::Data(n),
                    ..
                }) => &buffer[..n],
                _ => &[],
            };
            report(id, result, data);
        }
        Ok(batch.len())
    }

    /// One bounded read per readiness dispatch, for active and hidden Tabs alike.
    /// Wait for readiness after WouldBlock; reschedule Interrupted without spinning.
    pub fn drain_output(
        &mut self,
        id: TabId,
        buffer: &mut [u8],
    ) -> Result<PtyReadResult, AppError> {
        if buffer.is_empty() {
            return Err(AppError::new(Component::Pty, ErrorKind::InvalidInput));
        }
        let tab = self
            .get_mut(id)
            .ok_or_else(|| AppError::new(Component::Pty, ErrorKind::NotFound))?;
        let pty = tab
            .pty
            .as_mut()
            .ok_or_else(|| AppError::new(Component::Pty, ErrorKind::NotConnected))?;
        let limit = buffer.len().min(MAX_FEED_BYTES);
        let result = pty
            .read_chunk(&mut buffer[..limit])
            .map_err(|error| error.error)?;
        if result.tab != id {
            return Err(AppError::new(Component::Pty, ErrorKind::InvalidData));
        }
        if let PtyReadStatus::Data(length) = result.status {
            if length == 0 || length > limit {
                return Err(AppError::new(Component::Pty, ErrorKind::InvalidData));
            }
            tab.dirty = true;
            tab.terminal
                .feed_with_replies(id, &buffer[..length])
                .map_err(|error| error.error)?;
            tab.sync_reset();
            tab.refresh_title()?;
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    #[test]
    fn runtime_multi_pty_poll_is_fair() {
        struct Flood(TabId);
        impl TabPty for Flood {
            fn tab(&self) -> TabId {
                self.0
            }
        }
        impl TabPtyRead for Flood {
            fn read_chunk(&mut self, buffer: &mut [u8]) -> Result<PtyReadResult, PtyReadError> {
                buffer.fill(b'x');
                Ok(PtyReadResult {
                    tab: self.0,
                    status: PtyReadStatus::Data(buffer.len()),
                })
            }
        }
        let mut tabs = TabRegistry::with_scrollback(0).unwrap();
        let ready: Vec<_> = (1..=10).map(TabId).collect();
        for &id in &ready {
            tabs.insert(id, 2, 16).unwrap();
            tabs.attach_pty(Flood(id)).ok().unwrap();
        }
        let mut buffer = vec![0; MAX_FEED_BYTES * 2];
        let mut visited = Vec::new();
        for _ in 0..3 {
            let mut bytes = 0;
            let count = tabs
                .drain_ready(&ready, &mut buffer, |id, result| {
                    visited.push(id);
                    if let PtyReadStatus::Data(n) = result.unwrap().status {
                        bytes += n;
                    }
                })
                .unwrap();
            assert_eq!(count, 4);
            assert_eq!(bytes, 4 * MAX_FEED_BYTES);
            // Returning here lets the dispatcher service input between batches.
        }
        let background: Vec<_> = visited
            .chunks_exact(4)
            .flat_map(|batch| {
                assert_eq!(batch[0], ready[0]);
                batch[1..].iter().copied()
            })
            .collect();
        assert_eq!(background, ready[1..]);
        assert_eq!(
            tabs.drain_ready(&[], &mut buffer, |_, _| panic!("not ready"))
                .unwrap(),
            0
        );
        assert!(
            tabs.drain_ready(&vec![TabId(1); 65], &mut buffer, |_, _| {})
                .is_err()
        );
    }
    #[derive(Debug)]
    struct FakePty {
        tab: TabId,
        steps: VecDeque<Option<Vec<u8>>>,
    }
    #[test]
    fn active_tab_io_precedes_fair_background_progress() {
        let mut tabs = TabRegistry::with_scrollback(0).unwrap();
        let ready: Vec<_> = (1..=8).map(TabId).collect();
        for &tab in &ready {
            tabs.insert(tab, 2, 16).unwrap();
            tabs.attach_pty(FakePty {
                tab,
                steps: vec![None; 4].into(),
            })
            .unwrap();
        }
        let mut drain = |active, ready: &[TabId]| {
            tabs.activate(TabId(active));
            let mut seen = Vec::new();
            tabs.drain_ready(ready, &mut [0; 8], |id, result| {
                assert_eq!(result.unwrap().status, PtyReadStatus::WouldBlock);
                seen.push(id.0);
            })
            .unwrap();
            seen
        };
        assert_eq!(drain(8, &ready), [8, 1, 2, 3]);
        assert_eq!(drain(2, &ready), [2, 4, 5, 6]);
        assert_eq!(drain(2, &ready[2..]), [7, 8, 3, 4]);
        assert!(drain(3, &[]).is_empty());
    }
    impl TabPty for FakePty {
        fn tab(&self) -> TabId {
            self.tab
        }
    }
    impl TabPtyRead for FakePty {
        fn read_chunk(&mut self, buffer: &mut [u8]) -> Result<PtyReadResult, PtyReadError> {
            assert!(buffer.len() <= MAX_FEED_BYTES);
            let status = match self.steps.pop_front() {
                Some(Some(bytes)) => {
                    buffer[..bytes.len()].copy_from_slice(&bytes);
                    PtyReadStatus::Data(bytes.len())
                }
                Some(None) => PtyReadStatus::WouldBlock,
                None => PtyReadStatus::Eof,
            };
            Ok(PtyReadResult {
                tab: self.tab,
                status,
            })
        }
    }

    #[test]
    fn ready_output_observer_sees_only_each_tabs_fresh_bytes() {
        let ids = [TabId(1), TabId(2)];
        let mut tabs = TabRegistry::with_scrollback(0).unwrap();
        for (id, bytes) in ids.into_iter().zip([b"abcd".as_slice(), b"x"]) {
            tabs.insert(id, 2, 16).unwrap();
            tabs.attach_pty(FakePty {
                tab: id,
                steps: [Some(bytes.to_vec()), None].into(),
            })
            .unwrap();
        }
        let mut buffer = [0xff; 32];
        let mut observed = vec![];
        for _ in 0..3 {
            tabs.drain_ready_observed(&ids, &mut buffer, |id, result, data| {
                result.unwrap();
                observed.push((id, data.to_vec()));
            })
            .unwrap();
        }
        assert_eq!(
            observed,
            [
                (ids[0], b"abcd".to_vec()),
                (ids[1], b"x".to_vec()),
                (ids[0], vec![]),
                (ids[1], vec![]),
                (ids[0], vec![]),
                (ids[1], vec![])
            ]
        );
    }

    #[test]
    fn background_ansi_flood_preserves_tab_isolation_and_input_progress() {
        use crate::clock::{Clock, FakeClock};
        use std::time::Duration;
        struct Flood {
            id: TabId,
            reads: usize,
            input: Vec<u8>,
        }
        impl TabPty for Flood {
            fn tab(&self) -> TabId {
                self.id
            }
        }
        impl TabPtyRead for Flood {
            fn read_chunk(&mut self, buffer: &mut [u8]) -> Result<PtyReadResult, PtyReadError> {
                self.reads += 1;
                let bytes = if self.reads % 2 == 1 {
                    let mut bytes = b"\x1b[H\x1b[2K".repeat(256);
                    bytes.extend(format!("{}\x1b[=", self.id.0).bytes());
                    bytes
                } else {
                    format!("{}u\x1b[?u", self.id.0 % 2).into_bytes()
                };
                buffer[..bytes.len()].copy_from_slice(&bytes);
                Ok(PtyReadResult {
                    tab: self.id,
                    status: PtyReadStatus::Data(bytes.len()),
                })
            }
        }
        impl TabPtyWrite for Flood {
            fn enqueue_write(&mut self, bytes: &[u8]) -> Result<(), crate::pty::PtyWriteError> {
                self.input.extend_from_slice(bytes);
                assert!(self.input.len() <= crate::pty::MAX_PTY_PENDING_BYTES);
                Ok(())
            }
        }
        let clock = FakeClock::default();
        let mut tabs = TabRegistry::with_scrollback(0).unwrap();
        let ids: Vec<_> = (1..=8).map(TabId).collect();
        for &id in &ids {
            tabs.insert(id, 3, 24).unwrap();
            tabs.attach_pty(Flood {
                id,
                reads: 0,
                input: Vec::new(),
            })
            .ok()
            .unwrap();
        }
        let mut last = [Duration::ZERO; 8];
        let mut buffer = [0; MAX_FEED_BYTES];
        for tick in 0..64 {
            if tick == 12 {
                tabs.activate(TabId(8));
            }
            if tick == 31 {
                tabs.close(TabId(8)).unwrap();
            }
            let active = tabs.active().unwrap();
            let key = [b'a' + tick % 26];
            assert!(tabs.enqueue_active_input(active, &key));
            let stale = if active == TabId(8) {
                TabId(1)
            } else {
                TabId(8)
            };
            assert!(!tabs.enqueue_active_input(stale, &key));
            let mut seen = Vec::new();
            tabs.drain_ready(&ids, &mut buffer, |id, result| {
                result.unwrap();
                seen.push(id);
            })
            .unwrap();
            assert_eq!(seen[0], active);
            assert_eq!(seen.len(), MAX_READS_PER_TICK);
            for id in seen {
                last[id.0 as usize - 1] = clock.now();
                tabs.enqueue_terminal_replies(id).unwrap();
                let tab = tabs.get_mut(id).unwrap();
                let pty = tab.pty_mut().unwrap();
                let mode = id.0 % 2;
                let received = std::mem::take(&mut pty.input);
                let reply = if id == active {
                    received.strip_prefix(&key).expect("同輪先收到前景鍵盤輸入")
                } else {
                    &received[..]
                };
                if pty.reads.is_multiple_of(2) {
                    assert_eq!(reply, format!("\x1b[?{mode}u").as_bytes());
                    assert_eq!(tab.terminal().keyboard_flags().unwrap().bits(), mode as u8);
                } else {
                    assert!(reply.is_empty());
                }
                assert_eq!(
                    tab.terminal()
                        .snapshot()
                        .unwrap()
                        .content
                        .display_iter
                        .next()
                        .unwrap()
                        .c,
                    char::from(b'0' + id.0 as u8)
                );
            }
            for id in tabs.ids() {
                assert!(clock.now() - last[id.0 as usize - 1] < Duration::from_millis(4));
            }
            clock.advance(Duration::from_millis(1)).unwrap();
        }
    }

    #[test]
    fn inactive_tab_drains_output() {
        let mut tabs = TabRegistry::default();
        for id in [1, 2] {
            tabs.insert(TabId(id), 2, 16).unwrap();
        }
        tabs.attach_pty(FakePty {
            tab: TabId(2),
            steps: [
                Some(vec![0xe4]),
                None,
                Some(vec![0xb8, 0xad]),
                Some(b"\x1b]2;hidden\x07".to_vec()),
            ]
            .into(),
        })
        .unwrap();
        assert_eq!(tabs.active(), Some(TabId(1)));
        let mut buffer = vec![0; MAX_FEED_BYTES * 2];
        assert_eq!(
            tabs.drain_output(TabId(2), &mut buffer).unwrap().status,
            PtyReadStatus::Data(1)
        );
        assert_eq!(
            tabs.drain_output(TabId(2), &mut buffer).unwrap().status,
            PtyReadStatus::WouldBlock
        );
        assert_eq!(
            tabs.drain_output(TabId(2), &mut buffer).unwrap().status,
            PtyReadStatus::Data(2)
        );
        tabs.drain_output(TabId(2), &mut buffer).unwrap();
        assert_eq!(
            tabs.drain_output(TabId(2), &mut buffer).unwrap().status,
            PtyReadStatus::Eof
        );
        assert_eq!(tabs.get(TabId(2)).unwrap().title(), "hidden");
        assert_eq!(
            tabs.get(TabId(2))
                .unwrap()
                .terminal()
                .snapshot()
                .unwrap()
                .content
                .display_iter
                .next()
                .unwrap()
                .c,
            '中'
        );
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
        assert!(tabs.drain_output(TabId(1), &mut buffer).is_err());
        assert!(tabs.drain_output(TabId(99), &mut buffer).is_err());
        assert!(tabs.drain_output(TabId(2), &mut []).is_err());
        tabs.get_mut(TabId(2))
            .unwrap()
            .pty
            .as_mut()
            .unwrap()
            .steps
            .push_back(Some(Vec::new()));
        assert!(tabs.drain_output(TabId(2), &mut buffer).is_err());
        tabs.get_mut(TabId(2)).unwrap().pty.as_mut().unwrap().tab = TabId(1);
        assert!(tabs.drain_output(TabId(2), &mut buffer).is_err());
    }
}

#[cfg(test)]
mod failure_tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    struct Source {
        id: TabId,
        bad: bool,
        calls: Rc<RefCell<Vec<TabId>>>,
        dropped: Rc<RefCell<Vec<TabId>>>,
    }
    impl TabPty for Source {
        fn tab(&self) -> TabId {
            self.id
        }
    }
    impl Drop for Source {
        fn drop(&mut self) {
            self.dropped.borrow_mut().push(self.id);
        }
    }
    impl TabPtyRead for Source {
        fn read_chunk(&mut self, buffer: &mut [u8]) -> Result<PtyReadResult, PtyReadError> {
            self.calls.borrow_mut().push(self.id);
            let bytes = if self.bad {
                let mut bytes = b"prefix\x1b]2;".to_vec();
                bytes.extend(std::iter::repeat_n(
                    b'x',
                    crate::terminal::MAX_OSC_BYTES + 1,
                ));
                bytes.extend_from_slice(b"\x07never replay\x1b[6n");
                bytes
            } else {
                b"ok".to_vec()
            };
            buffer[..bytes.len()].copy_from_slice(&bytes);
            Ok(PtyReadResult {
                tab: self.id,
                status: PtyReadStatus::Data(bytes.len()),
            })
        }
    }
    #[test]
    fn runtime_bad_stream_does_not_stop_other_tabs() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let dropped = Rc::new(RefCell::new(Vec::new()));
        let mut tabs = TabRegistry::with_scrollback(10).unwrap();
        for id in 1..=6 {
            tabs.insert(TabId(id), 3, 80).unwrap();
            tabs.attach_pty(Source {
                id: TabId(id),
                bad: id == 1 || id == 4,
                calls: calls.clone(),
                dropped: dropped.clone(),
            })
            .ok()
            .unwrap();
        }
        let ready: Vec<_> = (1..=6).map(TabId).collect();
        let mut buffer = [0; MAX_FEED_BYTES];
        let mut results = Vec::new();
        assert_eq!(
            tabs.drain_ready(&ready, &mut buffer, |id, result| results.push((id, result)))
                .unwrap(),
            4
        );
        assert!(results[0].1.is_err());
        assert!(results[1].1.is_ok());
        assert!(
            tabs.get(TabId(1)).unwrap().pty().is_none(),
            "failed source must release its PTY"
        );
        assert!(
            tabs.get(TabId(1)).unwrap().terminal().snapshot().is_some(),
            "failed active Tab stays drawable"
        );
        assert_eq!(*dropped.borrow(), [TabId(1), TabId(4)]);
        for _ in 0..4 {
            tabs.drain_ready(&ready, &mut buffer, |_, _| {}).unwrap();
        }
        assert_eq!(
            calls.borrow().iter().filter(|id| **id == TabId(1)).count(),
            1
        );
        assert_eq!(
            calls.borrow().iter().filter(|id| **id == TabId(4)).count(),
            1
        );
        assert!(
            calls.borrow().contains(&TabId(6)),
            "healthy sources remain fair"
        );
        assert!(tabs.resize_all(4, 60).unwrap());
        assert_eq!(tabs.active(), Some(TabId(1)));
        for id in ready {
            tabs.close(id);
        }
        assert_eq!(tabs.reserved_cells(), 0);
        assert_eq!(tabs.allocated_cells(), 0);
        assert_eq!(dropped.borrow().len(), 6);
    }
}
