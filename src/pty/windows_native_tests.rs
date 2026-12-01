use super::*;
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering as AtomicOrdering},
};
use std::{
    io::{Read, Write},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_BROKEN_PIPE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Security::SECURITY_ATTRIBUTES,
    System::{
        Console::{GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE},
        Pipes::{CreatePipe, PeekNamedPipe},
        Threading::{GetExitCodeProcess, WaitForSingleObject},
    },
};

const LITERALS: &[&str] = &[
    "",
    "繁體中文 folder",
    "quote\"tail\\",
    "& | ; $(no) %PATH% ^ !",
    "line\nnext",
    "\\\\",
];
struct Fixture(PathBuf);

#[test]
fn windows_conpty_resize_headless() {
    use crate::tabs::TabRegistry;
    let fixture = Fixture::new();
    let (cmd, _) = default_shell().unwrap();
    let powershell = cmd
        .parent()
        .unwrap()
        .join("WindowsPowerShell/v1.0/powershell.exe");
    let script = fixture.0.join("resize.ps1");
    fs::write(&script, b"while (($line=[Console]::ReadLine()) -ne 'quit') { [IO.File]::WriteAllText($env:PTYRA_231_RESULT, ($line+'='+[Console]::WindowHeight+','+[Console]::WindowWidth)) }; exit 0\r\n").unwrap();
    let mut tabs = TabRegistry::with_scrollback(0).unwrap();
    let initial = PtySize {
        rows: 24,
        columns: 80,
    };
    for id in 1..=2 {
        let mut env: Vec<_> = std::env::vars_os()
            .filter(|(key, _)| {
                !key.to_string_lossy()
                    .eq_ignore_ascii_case("PTYRA_231_RESULT")
            })
            .collect();
        env.push((
            "PTYRA_231_RESULT".into(),
            fixture.0.join(format!("size-{id}")).into_os_string(),
        ));
        tabs.insert(TabId(id), 24, 80).unwrap();
        tabs.attach_pty(spawn(
            id,
            &powershell,
            &[
                "-NoLogo".into(),
                "-NoProfile".into(),
                "-NonInteractive".into(),
                "-File".into(),
                script.clone().into_os_string(),
            ],
            &fixture.0,
            &env,
        ))
        .ok()
        .unwrap();
        query_size(
            tabs.get_mut(TabId(id)).unwrap().pty_mut().unwrap(),
            &fixture.0.join(format!("size-{id}")),
            "initial",
            initial,
        );
    }
    tabs.activate(TabId(2));
    tabs.resize_all(30, 90).unwrap();
    let child = tabs.get_mut(TabId(1)).unwrap().pty_mut().unwrap();
    let resize = child.owned.console.as_ref().unwrap().resize;
    unsafe extern "system" fn denied(_: HPCON, _: COORD) -> i32 {
        0x80070005u32 as i32
    }
    child.owned.console.as_mut().unwrap().resize = denied;
    assert_eq!(
        child
            .resize(PtySize {
                rows: 30,
                columns: 90
            })
            .unwrap_err()
            .error
            .kind(),
        io::ErrorKind::PermissionDenied
    );
    assert_eq!(child.current_size(), initial);
    child.owned.console.as_mut().unwrap().resize = resize;
    assert_eq!(
        tabs.sync_pty_size(TabId(1)).unwrap().status,
        PtyResizeStatus::Resized
    );
    for (id, size) in [
        (
            1,
            PtySize {
                rows: 30,
                columns: 90,
            },
        ),
        (2, initial),
    ] {
        query_size(
            tabs.get_mut(TabId(id)).unwrap().pty_mut().unwrap(),
            &fixture.0.join(format!("size-{id}")),
            "isolated",
            size,
        );
    }
    assert_eq!(
        tabs.sync_pty_size(TabId(2)).unwrap().status,
        PtyResizeStatus::Resized
    );
    tabs.resize_all(12, 60).unwrap();
    let next = PtySize {
        rows: 12,
        columns: 60,
    };
    for id in 1..=2 {
        assert_eq!(
            tabs.sync_pty_size(TabId(id)).unwrap().status,
            PtyResizeStatus::Resized
        );
        assert_eq!(
            tabs.sync_pty_size(TabId(id)).unwrap().status,
            PtyResizeStatus::Unchanged
        );
        let child = tabs.get_mut(TabId(id)).unwrap().pty_mut().unwrap();
        assert!(
            child
                .resize(PtySize {
                    rows: 32768,
                    columns: 1
                })
                .is_err()
        );
        query_size(child, &fixture.0.join(format!("size-{id}")), "shrink", next);
    }
    assert_eq!(tabs.active(), Some(TabId(2)));
    for id in 1..=2 {
        let child = tabs.get_mut(TabId(id)).unwrap().pty_mut().unwrap();
        child.enqueue_write(b"quit\r").unwrap();
        child.flush_write().unwrap();
        wait(child, 0);
        assert_eq!(
            child.resize(next).unwrap_err().error.kind(),
            io::ErrorKind::NotConnected
        );
        assert_eq!(
            child.resize(initial).unwrap_err().error.kind(),
            io::ErrorKind::NotConnected
        );
        assert_eq!(child.current_size(), next);
        if id == 1 {
            query_size(
                tabs.get_mut(TabId(2)).unwrap().pty_mut().unwrap(),
                &fixture.0.join("size-2"),
                "other-exited",
                next,
            );
        }
    }
}

fn query_size(child: &mut PtySession, path: &Path, token: &str, size: PtySize) {
    child
        .enqueue_write(format!("{token}\r").as_bytes())
        .unwrap();
    let expected = format!("{token}={},{}", size.rows, size.columns);
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut buffer = [0; MAX_PTY_READ_BYTES];
    loop {
        assert!(Instant::now() < deadline, "console size query timed out");
        child.flush_write().unwrap();
        child.read_chunk(&mut buffer).unwrap();
        if fs::read_to_string(path).is_ok_and(|text| text == expected) {
            break;
        }
        // Test-only bounded wait; drain ConPTY output so the child cannot stall on echo.
        if let Some(event) = child.read_event() {
            // SAFETY: borrowed live completion event; at most 20 ms per test iteration.
            unsafe {
                WaitForSingleObject(event.as_raw_handle(), 20);
            }
        }
    }
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "ptyra-229-{}-{} 工作 folder",
            std::process::id(),
            NEXT.fetch_add(1, AtomicOrdering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}

#[test]
fn windows_conpty_overlapped_headless() {
    let (read, write) = pipe::pair(true).unwrap();
    let mut reader = Reader::new(pipe::Operation::new(read).unwrap());
    let mut producer = fs::File::from(write);
    reader.prime().unwrap();
    // SAFETY: live manual-reset completion event; bounded waits only in the test.
    assert_eq!(
        unsafe { WaitForSingleObject(reader.pipe.event().as_raw_handle(), 0) },
        WAIT_TIMEOUT
    );
    let message = "繁體 UTF-8".as_bytes();
    producer.write_all(message).unwrap();
    assert_eq!(
        unsafe { WaitForSingleObject(reader.pipe.event().as_raw_handle(), 2000) },
        WAIT_OBJECT_0
    );
    let mut result = vec![];
    let mut part = [0; 2];
    while result.len() < message.len() {
        let n = reader.read(&mut part).unwrap();
        result.extend_from_slice(&part[..n]);
    }
    assert_eq!(result, message);
    assert_eq!(
        reader.read(&mut part).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(producer);
    assert_eq!(
        unsafe { WaitForSingleObject(reader.pipe.event().as_raw_handle(), 2000) },
        WAIT_OBJECT_0
    );
    assert_eq!(reader.read(&mut part).unwrap(), 0);

    let (consumer, write) = pipe::pair(false).unwrap();
    let mut consumer = fs::File::from(consumer);
    let mut writer = Writer::new(pipe::Operation::new(write).unwrap());
    let mut queue = WriteQueue::default();
    let payload: Vec<_> = (0..MAX_PTY_PENDING_BYTES)
        .map(|n| (n % 251) as u8)
        .collect();
    queue.enqueue(TabId(230), true, &payload).unwrap();
    let mut received = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while queue.pending() != 0 || received.len() != payload.len() {
        assert!(Instant::now() < deadline);
        queue.flush(TabId(230), Some(&mut writer)).unwrap();
        let mut available = 0;
        // SAFETY: one test reader; only read bytes already reported available, so
        // the synchronous ConPTY-side fixture never blocks this test thread.
        assert_ne!(
            unsafe {
                PeekNamedPipe(
                    consumer.as_raw_handle(),
                    null_mut(),
                    0,
                    null_mut(),
                    &mut available,
                    null_mut(),
                )
            },
            0
        );
        if available != 0 {
            let mut buffer = [0; 1024];
            let length = buffer.len().min(available as usize);
            let n = consumer.read(&mut buffer[..length]).unwrap();
            assert_ne!(n, 0);
            received.extend_from_slice(&buffer[..n]);
        } else if writer.pending() {
            assert_eq!(
                unsafe { WaitForSingleObject(writer.pipe.event().as_raw_handle(), 2000) },
                WAIT_OBJECT_0
            );
        }
    }
    assert_eq!(received, payload);
    queue
        .enqueue(TabId(230), true, &vec![b'x'; MAX_PTY_PENDING_BYTES])
        .unwrap();
    let started = Instant::now();
    for _ in 0..8 {
        if queue.flush(TabId(230), Some(&mut writer)).unwrap().status == PtyWriteStatus::WouldBlock
        {
            break;
        }
    }
    assert!(writer.pending());
    assert!(started.elapsed() < Duration::from_secs(2));
    writer.cancel().unwrap();
    assert_eq!(
        unsafe { WaitForSingleObject(writer.pipe.event().as_raw_handle(), 2000) },
        WAIT_OBJECT_0
    );
    assert!(queue.flush(TabId(230), Some(&mut writer)).is_err());
    drop(writer); // cancellation is acknowledged before freeing either buffer
    assert!(started.elapsed() < Duration::from_secs(4));
    drop(consumer);
}

#[test]
fn windows_conpty_roundtrip_headless() {
    use crate::tabs::TabRegistry;
    let fixture = Fixture::new();
    let root = &fixture.0;
    let (cmd, _) = default_shell().unwrap();
    let powershell = cmd
        .parent()
        .unwrap()
        .join("WindowsPowerShell/v1.0/powershell.exe");
    let script = root.join("transport.ps1");
    fs::write(&script, b"[Console]::InputEncoding=[Text.UTF8Encoding]::new($false); [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); $line=[Console]::ReadLine(); [Console]::Write('PTYRA230='+$line); exit 0\r\n").unwrap();
    let env: Vec<_> = std::env::vars_os().collect();
    let child = spawn(
        230,
        &powershell,
        &[
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-File".into(),
            script.into_os_string(),
        ],
        root,
        &env,
    );
    let mut tabs = TabRegistry::with_scrollback(0).unwrap();
    tabs.insert(TabId(1), 24, 80).unwrap();
    tabs.insert(TabId(230), 24, 80).unwrap();
    tabs.attach_pty(child).ok().unwrap();
    tabs.get_mut(TabId(230))
        .unwrap()
        .pty_mut()
        .unwrap()
        .enqueue_write("繁體中文\r".as_bytes())
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut received = Vec::new();
    let mut buffer = [0; 3];
    while !received
        .windows("PTYRA230=繁體中文".len())
        .any(|part| part == "PTYRA230=繁體中文".as_bytes())
    {
        assert!(Instant::now() < deadline, "ConPTY roundtrip timeout");
        assert!(received.len() < 64 * 1024);
        let child = tabs.get_mut(TabId(230)).unwrap().pty_mut().unwrap();
        child.flush_write().unwrap();
        let events: Vec<_> = [child.read_event(), child.write_event()]
            .into_iter()
            .flatten()
            .map(|event| event.as_raw_handle())
            .collect();
        assert!(!events.is_empty());
        // SAFETY: session stays borrowed/live throughout the finite test wait.
        let status = unsafe {
            windows_sys::Win32::System::Threading::WaitForMultipleObjects(
                events.len() as u32,
                events.as_ptr(),
                0,
                2000,
            )
        };
        assert_ne!(status, windows_sys::Win32::Foundation::WAIT_FAILED);
        tabs.drain_ready_observed(&[TabId(230)], &mut buffer, |id, result, bytes| {
            assert_eq!(id, TabId(230));
            result.unwrap();
            received.extend_from_slice(bytes);
        })
        .unwrap();
        tabs.activate(TabId(1));
    }
    assert_eq!(tabs.active(), Some(TabId(1)));
    assert!(
        tabs.get(TabId(1))
            .unwrap()
            .terminal()
            .snapshot()
            .unwrap()
            .content
            .display_iter
            .all(|cell| cell.c == ' ')
    );
    let child = tabs.get_mut(TabId(230)).unwrap().pty_mut().unwrap();
    assert_eq!(child.pending_write_bytes(), 0);
    wait(child, 0);
    child.cancel_io().unwrap();
    assert!(child.read_event().is_none());
    assert!(child.write_event().is_none());
    assert_eq!(
        child.enqueue_write(b"x").unwrap_err().reason,
        PtyWriteFailure::Closed
    );
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let result = fs::remove_dir_all(&self.0);
        if !std::thread::panicking() {
            result.unwrap();
        }
    }
}
fn spawn(
    tab: u64,
    program: &Path,
    args: &[OsString],
    cwd: &Path,
    env: &[(OsString, OsString)],
) -> PtySession {
    PtySession::spawn(PtySpawnRequest {
        tab: TabId(tab),
        program: program.as_os_str(),
        args,
        cwd,
        environment: env,
        size: PtySize {
            rows: 24,
            columns: 80,
        },
    })
    .unwrap()
}
fn wait(child: &PtySession, expected: u32) {
    // SAFETY: borrowed owned process handle, finite wait and writable status slot.
    unsafe {
        let handle = child.owned.child.as_ref().unwrap()._handle.as_raw_handle();
        assert_eq!(
            WaitForSingleObject(handle, 15000),
            WAIT_OBJECT_0,
            "child timed out"
        );
        let mut code = 0;
        assert_ne!(GetExitCodeProcess(handle, &mut code), 0);
        assert_eq!(code, expected);
    }
}

#[test]
fn windows_conpty_child_fixture() {
    let Some(result) = std::env::var_os("PTYRA_229_RESULT") else {
        return;
    };
    let args: Vec<_> = std::env::args_os().collect();
    let received: Vec<_> = args
        .windows(2)
        .filter(|pair| pair[0] == "--skip")
        .map(|pair| pair[1].clone())
        .collect();
    assert_eq!(
        received,
        LITERALS.iter().map(OsString::from).collect::<Vec<_>>()
    );
    assert_eq!(
        std::env::current_dir().unwrap(),
        Path::new(&result).parent().unwrap()
    );
    assert_eq!(
        std::env::var("PTYRA_229_VALUE").unwrap(),
        "繁體中文 = spaced"
    );
    assert_eq!(std::env::var("測試").unwrap(), "Unicode key");
    for (key, value) in [
        ("TERM", "xterm-kitty"),
        ("COLORTERM", "truecolor"),
        ("TERMINFO", "/unix"),
        ("TERMINFO_DIRS", "/unix"),
    ] {
        assert_eq!(std::env::var(key).unwrap(), value);
    }
    assert!(std::env::var_os("PTYRA_246_DUPLICATE").is_some());
    let mut mode = 0;
    // SAFETY: borrowed console handle; writes one initialized mode slot.
    assert_ne!(
        unsafe { GetConsoleMode(GetStdHandle(STD_OUTPUT_HANDLE), &mut mode) },
        0
    );
    fs::write(result, b"verified").unwrap();
}

#[test]
fn windows_conpty_headless_shells_and_cleanup() {
    let fixture = Fixture::new();
    let root = &fixture.0;
    let (cmd, default_args) = default_shell().unwrap();
    assert_eq!(default_args, [OsString::from("/d")]);
    let mut env: Vec<_> = std::env::vars_os()
        .filter(|(key, _)| {
            ![
                "TERM",
                "COLORTERM",
                "TERMINFO",
                "TERMINFO_DIRS",
                "PTYRA_229_RESULT",
                "PTYRA_229_VALUE",
                "PTYRA_246_DUPLICATE",
                "測試",
            ]
            .iter()
            .any(|name| key.to_string_lossy().eq_ignore_ascii_case(name))
        })
        .collect();
    env.extend([
        ("TERM".into(), "xterm-kitty".into()),
        ("COLORTERM".into(), "truecolor".into()),
        ("TERMINFO".into(), "/unix".into()),
        ("TERMINFO_DIRS".into(), "/unix".into()),
        ("PTYRA_246_DUPLICATE".into(), "upper".into()),
        ("ptyra_246_duplicate".into(), "lower".into()),
        (
            "PTYRA_229_RESULT".into(),
            root.join("result").into_os_string(),
        ),
        ("PTYRA_229_VALUE".into(), "繁體中文 = spaced".into()),
        ("測試".into(), "Unicode key".into()),
    ]);
    let executable = root.join("child 繁體.exe");
    fs::copy(std::env::current_exe().unwrap(), &executable).unwrap();
    let mut args: Vec<OsString> = [
        "--exact",
        "pty::native::tests::windows_conpty_child_fixture",
        "--nocapture",
        "--test-threads=1",
    ]
    .into_iter()
    .map(Into::into)
    .collect();
    for literal in LITERALS {
        args.push("--skip".into());
        args.push(literal.into());
    }
    let child = spawn(101, &executable, &args, root, &env);
    wait(&child, 0);
    assert_eq!(fs::read(root.join("result")).unwrap(), b"verified");
    drop(child);

    // Explicit, fixed test scripts only; no user/PTY data is interpolated as code.
    let child = spawn(
        102,
        &cmd,
        &["/d".into(), "/c".into(), "exit".into(), "23".into()],
        root,
        &env,
    );
    wait(&child, 23);
    drop(child);
    let powershell = cmd
        .parent()
        .unwrap()
        .join("WindowsPowerShell/v1.0/powershell.exe");
    let script = root.join("probe 繁體.ps1");
    fs::write(
        &script,
        b"if (-not $env:PTYRA_229_VALUE) { exit 9 }; exit 24\r\n",
    )
    .unwrap();
    let child = spawn(
        103,
        &powershell,
        &[
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-File".into(),
            script.into_os_string(),
        ],
        root,
        &env,
    );
    wait(&child, 24);
    drop(child);

    // An unrelated inheritable pipe must not leak into either child or ConHost.
    let mut read = null_mut();
    let mut write = null_mut();
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    };
    // SAFETY: valid output slots and security structure; ownership moves immediately.
    let (read, write) = unsafe {
        assert_ne!(CreatePipe(&mut read, &mut write, &attributes, 0), 0);
        (
            OwnedHandle::from_raw_handle(read),
            OwnedHandle::from_raw_handle(write),
        )
    };
    let first = spawn(104, &cmd, &default_args, root, &env);
    let second = spawn(105, &cmd, &default_args, root, &env);
    assert_eq!(first.tab(), TabId(104));
    assert_eq!(second.tab(), TabId(105));
    assert_ne!(first.child_id(), second.child_id());
    assert_ne!(
        first.owned.console.as_ref().unwrap().handle,
        second.owned.console.as_ref().unwrap().handle
    );
    drop(write);
    // SAFETY: live read handle; null optional output pointers permitted by PeekNamedPipe.
    assert_eq!(
        unsafe {
            PeekNamedPipe(
                read.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                null_mut(),
            )
        },
        0
    );
    assert_eq!(
        io::Error::last_os_error().raw_os_error(),
        Some(ERROR_BROKEN_PIPE as i32)
    );
    let observed = first
        .owned
        .child
        .as_ref()
        .unwrap()
        ._handle
        .try_clone()
        .unwrap();
    let observed_second = second
        .owned
        .child
        .as_ref()
        .unwrap()
        ._handle
        .try_clone()
        .unwrap();
    drop(first);
    // SAFETY: both process handles remain owned, waits are finite.
    unsafe {
        assert_eq!(
            WaitForSingleObject(observed.as_raw_handle(), 15000),
            WAIT_OBJECT_0
        );
        assert_eq!(
            WaitForSingleObject(
                second.owned.child.as_ref().unwrap()._handle.as_raw_handle(),
                0
            ),
            WAIT_TIMEOUT
        );
    }
    drop(second);
    // SAFETY: duplicate process handle stays live beyond session drop.
    assert_eq!(
        unsafe { WaitForSingleObject(observed_second.as_raw_handle(), 15000) },
        WAIT_OBJECT_0
    );
    for (program, cwd) in [
        (root.join("missing.exe"), root.clone()),
        (cmd.clone(), root.join("missing")),
    ] {
        let error = PtySession::spawn(PtySpawnRequest {
            tab: TabId(106),
            program: program.as_os_str(),
            args: &[],
            cwd: &cwd,
            environment: &env,
            size: PtySize {
                rows: 24,
                columns: 80,
            },
        })
        .err()
        .unwrap();
        assert_eq!(error.tab, TabId(106));
        assert_eq!(error.stage, SpawnStage::Spawn);
    }
}
