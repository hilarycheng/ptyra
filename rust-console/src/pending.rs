use std::{io, time::Duration};

pub(crate) trait PendingIo {
    fn wait(&mut self, timeout: Duration) -> io::Result<bool>;
    fn cancel(&mut self);
    // Some 包括已確認終止嘅錯誤；未確認 kernel 已釋放所有 buffer 時只能回傳 None。
    fn completion(&mut self) -> Option<io::Result<u32>>;
    // 原生實作不得 unwind，否則 pending I/O 仍可引用已釋放嘅資源。
    fn abort(&mut self) -> !;
}

pub(crate) fn finish_pending(operation: &mut impl PendingIo, timeout: Duration) -> io::Result<u32> {
    let error = match operation.wait(timeout) {
        Ok(true) => match operation.completion() {
            Some(result) => return result,
            None => io::Error::new(io::ErrorKind::InvalidData, "I/O event 已觸發但仍未完成"),
        },
        Ok(false) => io::ErrorKind::TimedOut.into(),
        Err(error) => error,
    };
    operation.cancel();
    // cancel 成功／ERROR_NOT_FOUND 都唔代表 kernel 已經放開 buffer。
    let _ = operation.wait(Duration::from_secs(2));
    if operation.completion().is_none() {
        operation.abort();
    }
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::{PendingIo, finish_pending};
    use std::{
        cell::Cell, collections::VecDeque, io, panic::AssertUnwindSafe, rc::Rc, time::Duration,
    };

    const TIMEOUT: Duration = Duration::from_millis(17);
    const CANCEL_WAIT: Duration = Duration::from_secs(2);

    enum Step {
        Wait(Duration, io::Result<bool>),
        Cancel(Option<i32>),
        Completion(Option<io::Result<u32>>),
        Abort,
    }

    struct FakeIo {
        steps: VecDeque<Step>,
        closed: Rc<Cell<u32>>,
        cancel_error: Option<i32>,
    }

    impl FakeIo {
        fn new(steps: impl IntoIterator<Item = Step>) -> Self {
            Self {
                steps: steps.into_iter().collect(),
                closed: Rc::new(Cell::new(0)),
                cancel_error: None,
            }
        }

        fn next(&mut self) -> Step {
            assert_eq!(self.closed.get(), 0, "確認完成前資源必須仍然有效");
            self.steps.pop_front().expect("多餘嘅 I/O 操作")
        }

        fn assert_closed_once(self) {
            assert!(self.steps.is_empty());
            let closed = Rc::clone(&self.closed);
            assert_eq!(closed.get(), 0);
            drop(self);
            assert_eq!(closed.get(), 1);
        }
    }

    impl Drop for FakeIo {
        fn drop(&mut self) {
            self.closed.set(self.closed.get() + 1);
        }
    }

    impl PendingIo for FakeIo {
        fn wait(&mut self, timeout: Duration) -> io::Result<bool> {
            let Step::Wait(expected, result) = self.next() else {
                panic!("等待次序錯誤")
            };
            assert_eq!(timeout, expected);
            result
        }

        fn cancel(&mut self) {
            let Step::Cancel(error) = self.next() else {
                panic!("取消次序錯誤")
            };
            self.cancel_error = error;
        }

        fn completion(&mut self) -> Option<io::Result<u32>> {
            let Step::Completion(result) = self.next() else {
                panic!("完成確認次序錯誤")
            };
            result
        }

        fn abort(&mut self) -> ! {
            assert!(matches!(self.next(), Step::Abort));
            // fake panic 只觀察控制流；原生 adapter 必須 abort，不能 unwind。
            panic!("fake abort")
        }
    }

    #[test]
    fn rust_console_pending_retains_resources_until_completion() {
        let mut operation = FakeIo::new([
            Step::Wait(TIMEOUT, Ok(true)),
            Step::Completion(Some(Ok(24))),
        ]);
        assert_eq!(finish_pending(&mut operation, TIMEOUT).unwrap(), 24);
        operation.assert_closed_once();

        let mut operation = FakeIo::new([
            Step::Wait(TIMEOUT, Ok(true)),
            Step::Completion(Some(Err(io::Error::from_raw_os_error(995)))),
        ]);
        assert_eq!(
            finish_pending(&mut operation, TIMEOUT)
                .unwrap_err()
                .raw_os_error(),
            Some(995)
        );
        operation.assert_closed_once();
    }

    #[test]
    fn rust_console_pending_cancel_not_found_still_confirms_completion() {
        // ERROR_NOT_FOUND：完成可能贏過取消，唔代表已確認。
        for (cancel_error, completion) in [
            (None, Err(io::Error::from_raw_os_error(995))),
            (Some(1168), Ok(24)),
        ] {
            let mut operation = FakeIo::new([
                Step::Wait(TIMEOUT, Ok(false)),
                Step::Cancel(cancel_error),
                Step::Wait(CANCEL_WAIT, Ok(true)),
                Step::Completion(Some(completion)),
            ]);
            assert_eq!(
                finish_pending(&mut operation, TIMEOUT).unwrap_err().kind(),
                io::ErrorKind::TimedOut
            );
            assert_eq!(operation.cancel_error, cancel_error);
            operation.assert_closed_once();
        }
    }

    #[test]
    fn rust_console_pending_preserves_wait_failure_after_cancel() {
        let mut operation = FakeIo::new([
            Step::Wait(TIMEOUT, Err(io::Error::from_raw_os_error(6))),
            Step::Cancel(None),
            Step::Wait(CANCEL_WAIT, Err(io::Error::from_raw_os_error(6))),
            Step::Completion(Some(Err(io::Error::from_raw_os_error(995)))),
        ]);
        assert_eq!(
            finish_pending(&mut operation, TIMEOUT)
                .unwrap_err()
                .raw_os_error(),
            Some(6)
        );
        operation.assert_closed_once();
    }

    #[test]
    fn rust_console_pending_signaled_event_does_not_prove_completion() {
        let mut operation = FakeIo::new([
            Step::Wait(TIMEOUT, Ok(true)),
            Step::Completion(None),
            Step::Cancel(None),
            Step::Wait(CANCEL_WAIT, Ok(true)),
            Step::Completion(Some(Err(io::Error::from_raw_os_error(995)))),
        ]);
        assert_eq!(
            finish_pending(&mut operation, TIMEOUT).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        operation.assert_closed_once();
    }

    #[test]
    fn rust_console_pending_unconfirmed_cancel_aborts_without_returning() {
        for confirmation in [Ok(true), Ok(false), Err(io::Error::from_raw_os_error(6))] {
            let mut operation = FakeIo::new([
                Step::Wait(TIMEOUT, Ok(false)),
                Step::Cancel(None),
                Step::Wait(CANCEL_WAIT, confirmation),
                Step::Completion(None),
                Step::Abort,
            ]);
            let abort = std::panic::catch_unwind(AssertUnwindSafe(|| {
                let _ = finish_pending(&mut operation, TIMEOUT);
            }))
            .expect_err("未確認完成必須 abort");
            assert_eq!(abort.downcast_ref::<&str>(), Some(&"fake abort"));
            operation.assert_closed_once();
        }
    }
}
