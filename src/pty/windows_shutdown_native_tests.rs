use super::*;
use std::{fs, time::Duration};
use windows_sys::Win32::{Foundation::*, System::Threading::*};

fn finish(child: &mut PtySession) {
    child.begin_shutdown().unwrap();
    while child.poll_shutdown().unwrap() == ShutdownStatus::Pending {
        let events: Vec<_> = child
            .shutdown_events()
            .iter()
            .map(AsRawHandle::as_raw_handle)
            .collect();
        assert!(!events.is_empty());
        // SAFETY: session owns each handle for this finite wait.
        assert_ne!(
            unsafe { WaitForMultipleObjects(events.len() as u32, events.as_ptr(), 0, 100) },
            WAIT_FAILED
        );
    }
    child.begin_shutdown().unwrap();
    assert_eq!(child.poll_shutdown().unwrap(), ShutdownStatus::Closed);
    assert!(child.shutdown_events().is_empty());
    assert!(child.enqueue_write(b"closed").is_err());
}
fn handles() -> u32 {
    let mut count = 0;
    // SAFETY: current-process pseudo handle, one writable scalar.
    assert_ne!(
        unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) },
        0
    );
    count
}
fn spawn(tab: u64, program: &Path, args: &[OsString]) -> PtySession {
    PtySession::spawn(PtySpawnRequest {
        tab: TabId(tab),
        program: program.as_os_str(),
        args,
        cwd: &std::env::current_dir().unwrap(),
        environment: &std::env::vars_os().collect::<Vec<_>>(),
        size: PtySize {
            rows: 24,
            columns: 80,
        },
    })
    .unwrap()
}
#[test]
fn windows_conpty_shutdown_headless() {
    let (cmd, args) = default_shell().unwrap();
    let powershell = cmd
        .parent()
        .unwrap()
        .join("WindowsPowerShell/v1.0/powershell.exe");
    let mut other = spawn(900, &cmd, &args);
    let mut child = spawn(
        232,
        &powershell,
        &[
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-Command".into(),
            "[Console]::Write('PTYRA232'); exit 259".into(),
        ],
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut output = Vec::new();
    let mut buffer = [0; MAX_PTY_READ_BYTES];
    while child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline);
        // SAFETY: child is owned; wait before reading to prove post-exit drain remains possible.
        unsafe {
            WaitForSingleObject(child.process_event().unwrap().as_raw_handle(), 20);
        }
    }
    while !output.windows(8).any(|w| w == b"PTYRA232") {
        assert!(Instant::now() < deadline);
        if let PtyReadStatus::Data(n) = child.read_chunk(&mut buffer).unwrap().status {
            output.extend_from_slice(&buffer[..n]);
            assert!(output.len() <= 64 * 1024);
        }
        if let Some(event) = child.read_event() {
            // SAFETY: live completion event, finite test wait only.
            unsafe {
                WaitForSingleObject(event.as_raw_handle(), 10);
            }
        }
    }
    assert_eq!(child.try_wait().unwrap().unwrap().code(), Some(259));
    assert!(
        matches!(child.take_exit_event().unwrap(), Some(crate::AppEvent::PtyExited { tab: TabId(232), status }) if status.code() == Some(259))
    );
    assert!(child.take_exit_event().unwrap().is_none());
    let child_id = child.child_id();
    finish(&mut child);
    assert_eq!(child.try_wait().unwrap().unwrap().code(), Some(259));
    assert_eq!(child.child_id(), child_id);
    drop(child);
    let baseline = handles();
    for round in 0..6 {
        let mut child = spawn(
            233 + round,
            &powershell,
            &[
                "-NoLogo".into(),
                "-NoProfile".into(),
                "-NonInteractive".into(),
                "-Command".into(),
                "while ($true) { [Console]::Write(('x'*4096)) }".into(),
            ],
        );
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            assert!(Instant::now() < deadline);
            if let PtyReadStatus::Data(n) = child.read_chunk(&mut buffer).unwrap().status
                && buffer[..n]
                    .windows(128)
                    .any(|part| part.iter().all(|byte| *byte == b'x'))
            {
                break;
            }
            // SAFETY: live completion event; only the test waits.
            unsafe {
                WaitForSingleObject(child.read_event().unwrap().as_raw_handle(), 20);
            }
        }
        // A real stalled host-write pipe guarantees pending cancellation independent of shell timing.
        let (consumer, write) = pipe::pair(false).unwrap();
        let consumer = fs::File::from(consumer);
        let original_writer = child
            .writer
            .replace(Writer::new(pipe::Operation::new(write).unwrap()));
        child
            .enqueue_write(&vec![b'x'; MAX_PTY_PENDING_BYTES])
            .unwrap();
        for _ in 0..8 {
            if child.flush_write().unwrap().status == PtyWriteStatus::WouldBlock {
                break;
            }
        }
        assert!(child.write_event().is_some());
        let observed = child
            .owned
            .child
            .as_ref()
            .unwrap()
            ._handle
            .try_clone()
            .unwrap();
        finish(&mut child);
        assert_eq!(child.try_wait().unwrap().unwrap().code(), Some(1));
        // SAFETY: independent owned process handle proves actual exit before success.
        assert_eq!(
            unsafe { WaitForSingleObject(observed.as_raw_handle(), 0) },
            WAIT_OBJECT_0
        );
        assert!(other.try_wait().unwrap().is_none());
        drop((child, consumer, observed, original_writer));
        assert_eq!(handles(), baseline);
    }
    finish(&mut other);
}
