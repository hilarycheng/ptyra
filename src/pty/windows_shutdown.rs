use std::{io, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShutdownStatus {
    Pending,
    Closed,
}

pub(super) trait ShutdownBackend {
    fn cancel(&mut self) -> io::Result<()>;
    fn terminate(&mut self) -> io::Result<()>;
    fn io_done(&mut self) -> io::Result<bool>;
    fn exited(&mut self) -> io::Result<bool>;
    fn release(&mut self);
}
#[derive(Default)]
pub(super) struct Shutdown {
    started: Option<Duration>,
    closed: bool,
    requested: bool,
}
impl Shutdown {
    pub(super) fn begin(
        &mut self,
        now: Duration,
        backend: &mut impl ShutdownBackend,
    ) -> io::Result<()> {
        if self.closed || self.requested {
            return Ok(());
        }
        self.started.get_or_insert(now);
        let cancel = backend.cancel();
        let terminate = backend.terminate();
        cancel.and(terminate)?;
        self.requested = true;
        Ok(())
    }
    pub(super) fn poll(
        &mut self,
        now: Duration,
        backend: &mut impl ShutdownBackend,
    ) -> io::Result<ShutdownStatus> {
        if self.closed {
            return Ok(ShutdownStatus::Closed);
        }
        let started = self.started.ok_or(io::ErrorKind::InvalidInput)?;
        let io_done = backend.io_done();
        let exited = backend.exited();
        let io_done = io_done?;
        let exited = exited?;
        if io_done && exited {
            backend.release();
            self.closed = true;
            Ok(ShutdownStatus::Closed)
        } else if now.saturating_sub(started) >= Duration::from_secs(2) {
            Err(io::ErrorKind::TimedOut.into())
        } else {
            Ok(ShutdownStatus::Pending)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io, time::Duration};
    #[derive(Default)]
    struct Fake {
        io_done: bool,
        exited: bool,
        fail: bool,
        calls: Vec<&'static str>,
    }
    impl ShutdownBackend for Fake {
        fn cancel(&mut self) -> io::Result<()> {
            self.calls.push("cancel");
            Ok(())
        }
        fn terminate(&mut self) -> io::Result<()> {
            self.calls.push("terminate");
            if self.fail {
                Err(io::ErrorKind::PermissionDenied.into())
            } else {
                Ok(())
            }
        }
        fn io_done(&mut self) -> io::Result<bool> {
            self.calls.push("io");
            Ok(self.io_done)
        }
        fn exited(&mut self) -> io::Result<bool> {
            self.calls.push("exit");
            Ok(self.exited)
        }
        fn release(&mut self) {
            assert!(self.io_done && self.exited);
            self.calls.push("release");
        }
    }
    #[test]
    fn msys_shutdown_reaps_owned_processes_once() {
        for (io_done, exited) in [(true, false), (false, true)] {
            let mut fake = Fake {
                io_done,
                exited,
                ..Default::default()
            };
            let mut state = Shutdown::default();
            state.begin(Duration::ZERO, &mut fake).unwrap();
            state.begin(Duration::from_millis(100), &mut fake).unwrap();
            assert_eq!(fake.calls, ["cancel", "terminate"]);
            assert_eq!(
                state.poll(Duration::from_millis(1500), &mut fake).unwrap(),
                ShutdownStatus::Pending
            );
            assert!(state.poll(Duration::from_secs(2), &mut fake).is_err());
            fake.io_done = true;
            fake.exited = true;
            for _ in 0..2 {
                assert_eq!(
                    state.poll(Duration::from_secs(3), &mut fake).unwrap(),
                    ShutdownStatus::Closed
                );
            }
            assert_eq!(fake.calls.iter().filter(|s| **s == "release").count(), 1);
        }
    }
    #[test]
    fn windows_conpty_shutdown_is_bounded_and_tab_isolated() {
        for (io_done, exited) in [(false, true), (true, false), (false, false)] {
            let mut state = Shutdown::default();
            let mut first = Fake {
                io_done,
                exited,
                ..Fake::default()
            };
            let second = Fake::default();
            assert!(state.poll(Duration::ZERO, &mut first).is_err());
            state.begin(Duration::ZERO, &mut first).unwrap();
            assert_eq!(first.calls, ["cancel", "terminate"]);
            assert_eq!(
                state.poll(Duration::from_millis(1), &mut first).unwrap(),
                ShutdownStatus::Pending
            );
            assert_eq!(first.calls.len(), 4, "one probe per resource, no busy loop");
            assert_eq!(
                state
                    .poll(Duration::from_secs(2), &mut first)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::TimedOut
            );
            assert!(!first.calls.contains(&"release"));
            first.io_done = true;
            first.exited = true;
            assert_eq!(
                state.poll(Duration::from_secs(3), &mut first).unwrap(),
                ShutdownStatus::Closed
            );
            let calls = first.calls.len();
            state.begin(Duration::from_secs(4), &mut first).unwrap();
            assert_eq!(
                state.poll(Duration::from_secs(4), &mut first).unwrap(),
                ShutdownStatus::Closed
            );
            assert_eq!(first.calls.len(), calls);
            assert!(second.calls.is_empty());
        }
        let mut state = Shutdown::default();
        let mut fake = Fake {
            fail: true,
            ..Fake::default()
        };
        assert!(state.begin(Duration::ZERO, &mut fake).is_err());
        assert_eq!(fake.calls, ["cancel", "terminate"]);
        fake.fail = false;
        state.begin(Duration::from_millis(1), &mut fake).unwrap();
        fake.io_done = true;
        fake.exited = true;
        assert_eq!(
            state.poll(Duration::from_millis(2), &mut fake).unwrap(),
            ShutdownStatus::Closed
        );
    }
}
