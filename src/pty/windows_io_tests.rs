use super::super::write::{MAX_PTY_PENDING_BYTES, PtyWriteFailure, PtyWriteStatus, WriteQueue};
use super::*;
use std::{
    collections::VecDeque,
    io::{Read, Write},
};

enum Step {
    Done(usize),
    Pending,
    Error(io::ErrorKind),
}
struct Fake {
    steps: VecDeque<Step>,
    data: Vec<u8>,
    submitted: Vec<Vec<u8>>,
    calls: usize,
    cancelled: bool,
}
impl Fake {
    fn result(&mut self) -> io::Result<Option<usize>> {
        self.calls += 1;
        match self.steps.pop_front().unwrap_or(Step::Pending) {
            Step::Done(n) => Ok(Some(n)),
            Step::Pending => Ok(None),
            Step::Error(e) => Err(e.into()),
        }
    }
}
impl PipeIo for Fake {
    fn start(&mut self, input: Option<&[u8]>) -> io::Result<Option<usize>> {
        if let Some(bytes) = input {
            self.submitted.push(bytes.to_vec());
            self.data = bytes.to_vec();
        }
        self.result()
    }
    fn complete(&mut self) -> io::Result<Option<usize>> {
        self.result()
    }
    fn data(&self) -> &[u8] {
        &self.data
    }
    fn cancel(&mut self) -> io::Result<()> {
        self.cancelled = true;
        Ok(())
    }
}
fn fake(data: &[u8], steps: impl IntoIterator<Item = Step>) -> Fake {
    Fake {
        steps: steps.into_iter().collect(),
        data: data.to_vec(),
        submitted: vec![],
        calls: 0,
        cancelled: false,
    }
}

#[test]
fn windows_paste_cancel_waits_for_inflight_prefix() {
    let tab = crate::TabId(237);
    let mut queue = WriteQueue::default();
    let mut payload = b"\x1b[200~".to_vec();
    payload.extend(vec![b'x'; 20000]);
    payload.extend_from_slice(b"\x1b[201~");
    queue.reserve_paste(tab, true).unwrap();
    queue.enqueue_paste(tab, true, &mut payload, true).unwrap();
    let mut writer = Writer::new(fake(
        &[],
        [Step::Pending, Step::Done(3), Step::Pending, Step::Done(9)],
    ));
    flush(&mut queue, Some(&mut writer), tab).unwrap();
    let size = queue.pending();
    cancel_paste(&mut queue, Some(&mut writer));
    assert_eq!(queue.pending(), size);
    flush(&mut queue, Some(&mut writer), tab).unwrap();
    assert_eq!(writer.pipe.submitted.len(), 2);
    assert_eq!(writer.pipe.submitted[1], b"00~\x1b[201~");
    flush(&mut queue, Some(&mut writer), tab).unwrap();
    assert!(!queue.has_paste());
    assert_eq!(queue.pending(), 0);
}

#[test]
fn windows_conpty_io_handles_partial_progress_and_backpressure() {
    let mut reader = Reader::new(fake(
        "繁體".as_bytes(),
        [Step::Pending, Step::Pending, Step::Done(6), Step::Done(0)],
    ));
    reader.prime().unwrap();
    assert!(reader.open());
    let mut buffer = [0; 2];
    assert_eq!(
        reader.read(&mut buffer).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    let mut actual = vec![];
    for _ in 0..3 {
        assert_eq!(reader.read(&mut buffer).unwrap(), 2);
        actual.extend(buffer);
    }
    assert_eq!(actual, "繁體".as_bytes());
    assert_eq!(reader.read(&mut buffer).unwrap(), 0);
    let calls = reader.pipe.calls;
    assert_eq!(reader.read(&mut buffer).unwrap(), 0);
    assert_eq!(reader.pipe.calls, calls);
    assert!(!reader.open());

    let mut queue = WriteQueue::default();
    let tab = crate::TabId(230);
    queue.enqueue(tab, true, b"abcdef").unwrap();
    let mut writer = Writer::new(fake(
        &[],
        [Step::Pending, Step::Pending, Step::Done(2), Step::Done(4)],
    ));
    for _ in 0..2 {
        assert_eq!(
            queue.flush(tab, Some(&mut writer)).unwrap().status,
            PtyWriteStatus::WouldBlock
        );
        assert_eq!(queue.pending(), 6);
    }
    assert_eq!(
        queue.flush(tab, Some(&mut writer)).unwrap().status,
        PtyWriteStatus::Written(2)
    );
    assert_eq!(
        queue.flush(tab, Some(&mut writer)).unwrap().status,
        PtyWriteStatus::Written(4)
    );
    assert_eq!(
        writer.pipe.submitted,
        [b"abcdef".to_vec(), b"cdef".to_vec()]
    );
    queue.enqueue(tab, true, b"abc").unwrap();
    let mut writer = Writer::new(fake(&[], [Step::Pending, Step::Done(3), Step::Done(3)]));
    assert_eq!(
        queue.flush(tab, Some(&mut writer)).unwrap().status,
        PtyWriteStatus::WouldBlock
    );
    queue.enqueue(tab, true, b"def").unwrap();
    for remaining in [3, 0] {
        assert_eq!(
            queue.flush(tab, Some(&mut writer)).unwrap().pending,
            remaining
        );
    }
    assert_eq!(writer.pipe.submitted, [b"abc".to_vec(), b"def".to_vec()]);
    queue
        .enqueue(tab, true, &vec![1; MAX_PTY_PENDING_BYTES])
        .unwrap();
    assert_eq!(
        queue.enqueue(tab, true, b"x").unwrap_err().reason,
        PtyWriteFailure::QueueFull
    );
    let mut stalled = Writer::new(fake(&[], [Step::Pending]));
    assert!(stalled.open());
    assert_eq!(
        queue.flush(tab, Some(&mut stalled)).unwrap().status,
        PtyWriteStatus::WouldBlock
    );
    assert_eq!(stalled.pipe.submitted[0].len(), MAX_PTY_WRITE_BYTES);
    assert!(stalled.pending());
    stalled.cancel().unwrap();
    assert!(stalled.pipe.cancelled);
    assert!(!stalled.open());
    assert!(!stalled.pending());
    assert!(queue.flush(tab, Some(&mut stalled)).is_err());
    assert_eq!(queue.pending(), MAX_PTY_PENDING_BYTES);
    assert_eq!(stalled.pipe.submitted.len(), 1);

    let mut reader = Reader::new(fake(&[], [Step::Error(io::ErrorKind::BrokenPipe)]));
    assert_eq!(reader.read(&mut buffer).unwrap(), 0);
    let mut reader = Reader::new(fake(&[], [Step::Pending]));
    reader.prime().unwrap();
    reader.cancel().unwrap();
    assert!(reader.read(&mut buffer).is_err());
    assert_eq!(reader.pipe.calls, 1);
    for result in [
        Step::Done(0),
        Step::Done(99),
        Step::Error(io::ErrorKind::BrokenPipe),
        Step::Error(io::ErrorKind::PermissionDenied),
    ] {
        let mut writer = Writer::new(fake(&[], [result]));
        assert!(writer.write(b"x").is_err());
        assert!(writer.write(b"x").is_err());
        assert_eq!(writer.pipe.calls, 1);
    }
    let mut reader = Reader::new(fake(&[1], [Step::Done(2)]));
    assert!(reader.read(&mut buffer).is_err());
}

#[test]
fn windows_conpty_split_output_routes_to_hidden_tab() {
    use super::super::read::{PtyReadError, PtyReadResult, ReadState};
    use crate::{
        TabId,
        tabs::{TabPty, TabRegistry, output::TabPtyRead},
    };
    struct Source {
        tab: TabId,
        reader: Reader<Fake>,
        state: ReadState,
    }
    impl TabPty for Source {
        fn tab(&self) -> TabId {
            self.tab
        }
    }
    impl TabPtyRead for Source {
        fn read_chunk(&mut self, buffer: &mut [u8]) -> Result<PtyReadResult, PtyReadError> {
            self.state.read(self.tab, Some(&mut self.reader), buffer)
        }
    }
    let mut tabs = TabRegistry::with_scrollback(0).unwrap();
    for id in 1..=6 {
        let tab = TabId(id);
        tabs.insert(tab, 2, 20).unwrap();
        tabs.attach_pty(Source {
            tab,
            state: ReadState::default(),
            reader: Reader::new(fake("中".as_bytes(), [Step::Done(3), Step::Pending])),
        })
        .ok()
        .unwrap();
    }
    let mut buffer = [0; 1];
    let ready: Vec<_> = (1..=6).map(TabId).collect();
    for _ in 0..6 {
        assert_eq!(
            tabs.drain_ready(&ready, &mut buffer, |id, result| assert_eq!(
                id,
                result.unwrap().tab
            ))
            .unwrap(),
            4
        );
        tabs.activate(TabId(6)); // input dispatch runs between bounded batches
        assert_eq!(tabs.active(), Some(TabId(6)));
    }
    assert_eq!(tabs.active(), Some(TabId(6)));
    for id in ready {
        assert_eq!(
            tabs.get(id)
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
    }
    let mut reader = Reader::new(fake(
        &[],
        (0..9).map(|_| Step::Error(io::ErrorKind::Interrupted)),
    ));
    let mut state = ReadState::default();
    assert_eq!(
        state
            .read(TabId(1), Some(&mut reader), &mut buffer)
            .unwrap()
            .status,
        super::super::read::PtyReadStatus::Interrupted
    );
    assert_eq!(reader.pipe.calls, 4);
}
