#![cfg(target_os = "linux")]

use nix::{
    errno::Errno,
    fcntl::{FcntlArg, FdFlag, OFlag, fcntl},
    sys::wait::{WaitPidFlag, waitpid},
    unistd::{Pid, read},
};
use ptyra::{
    TabId,
    pty::{
        PtyReadResult, PtyReadStatus, PtyResizeStatus, PtySession, PtySize, PtySpawnRequest,
        PtyWriteFailure, PtyWriteStatus, SpawnStage,
    },
};
use std::{
    ffi::{OsStr, OsString},
    fs, io,
    os::unix::ffi::OsStringExt,
    path::Path,
    process::ExitStatus,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

// Serialize process-FD accounting; test children inherit the runner's CPU affinity.
static FIXTURE_LOCK: Mutex<()> = Mutex::new(());
const DEADLINE: Duration = Duration::from_secs(5);

fn request(args: &[OsString]) -> PtySpawnRequest<'_> {
    PtySpawnRequest {
        palette: Default::default(),
        tab: TabId(42),
        program: OsStr::new("/bin/sh"),
        args,
        cwd: Path::new("/tmp"),
        size: PtySize {
            rows: 31,
            columns: 97,
        },
    }
}

fn spawn_script(script: &str) -> PtySession {
    let args = [
        OsString::from("-c"),
        OsString::from(script),
        OsString::from("ptyra-fixture"),
    ];
    PtySession::spawn(request(&args)).expect("Linux PTY fixture spawn")
}

fn collect(session: &mut PtySession) -> (Vec<u8>, ExitStatus) {
    collect_before(session, DEADLINE)
}

fn collect_before(session: &mut PtySession, timeout: Duration) -> (Vec<u8>, ExitStatus) {
    let start = Instant::now();
    let mut output = Vec::new();
    let mut status = None;
    loop {
        let mut buffer = [0; 1024];
        let eof = match read(session.master_fd().unwrap(), &mut buffer) {
            Ok(0) | Err(Errno::EIO) => true, // Linux PTY slave closure.
            Ok(n) => {
                output.extend_from_slice(&buffer[..n]);
                false
            }
            Err(Errno::EAGAIN) | Err(Errno::EINTR) => false,
            Err(e) => panic!("fixture read failed: {e}"),
        };
        assert!(output.len() <= 16 * 1024, "fixture output bound");
        if status.is_none() {
            status = session.try_wait().unwrap();
        }
        if eof && let Some(status) = status {
            return (output, status);
        }
        if start.elapsed() >= timeout {
            session.terminate().unwrap();
            panic!("PTY fixture exceeded {timeout:?}");
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn wait_for_ready(session: &mut PtySession) {
    let start = Instant::now();
    loop {
        let mut byte = [0];
        match read(session.master_fd().unwrap(), &mut byte) {
            Ok(1) => {
                assert_eq!(byte, [b'R']);
                return;
            }
            Err(Errno::EAGAIN) | Err(Errno::EINTR) => {}
            other => panic!("fixture readiness failed: {other:?}"),
        }
        if start.elapsed() >= DEADLINE {
            session.terminate().unwrap();
            panic!("PTY readiness exceeded five seconds");
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn pty_fd_count() -> usize {
    fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(|entry| fs::read_link(entry.ok()?.path()).ok())
        .filter(|path| path.starts_with("/dev/pts") || path == Path::new("/dev/ptmx"))
        .count()
}

#[test]
fn linux_pty_exit_event_is_once_and_preserves_other_child_and_output() {
    use ptyra::{AppEffect, AppEvent, reduce};

    let _lock = FIXTURE_LOCK.lock().unwrap();
    let baseline = pty_fd_count();
    let mut first = spawn_script("printf tail; exit 23");
    let args = [OsString::from("-c"), OsString::from("printf R; read line")];
    let mut second_request = request(&args);
    second_request.tab = TabId(43);
    let mut second = PtySession::spawn(second_request).unwrap();
    wait_for_ready(&mut second);
    assert!(second.take_exit_event().unwrap().is_none());
    let start = Instant::now();
    let event = loop {
        if let Some(event) = first.take_exit_event().unwrap() {
            break event;
        }
        assert!(start.elapsed() < DEADLINE, "exit fixture exceeded deadline");
        thread::sleep(Duration::from_millis(5));
    };
    let AppEvent::PtyExited { tab, status } = event else {
        panic!("expected child exit");
    };
    assert_eq!(tab, TabId(42));
    assert_eq!(status.code(), Some(23));
    assert_eq!(reduce(&event), AppEffect::PtyExited { tab, status });
    assert!(first.take_exit_event().unwrap().is_none());
    assert_eq!(first.try_wait().unwrap(), Some(status));
    assert!(first.master_fd().is_some());
    assert_eq!(collect(&mut first), (b"tail".to_vec(), status));
    assert!(first.take_exit_event().unwrap().is_none());
    assert!(second.try_wait().unwrap().is_none());
    assert!(second.take_exit_event().unwrap().is_none());
    second.terminate().unwrap();
    let status = second.try_wait().unwrap().unwrap();
    assert!(!status.success());
    let event = second.take_exit_event().unwrap().unwrap();
    assert_eq!(
        reduce(&event),
        AppEffect::PtyExited {
            tab: TabId(43),
            status
        }
    );
    assert!(second.take_exit_event().unwrap().is_none());
    drop(first);
    drop(second);
    assert_eq!(pty_fd_count(), baseline);
}

#[test]
fn linux_pty_preserves_spawn_contract() {
    let _lock = FIXTURE_LOCK.lock().unwrap();
    // Fixed trusted fixture; all test values are separate positional arguments.
    let script = r#"set -eu
        [ -t 0 ] && [ -t 1 ] && [ -t 2 ]
        : </dev/tty
        [ "$TERM" = ptyra ]
        [ -f "$TERMINFO/p/ptyra" ] && [ "$COLORTERM" = truecolor ] && [ "$COLORFGBG" = "15;0" ]
        [ "$PWD" = /tmp ] && [ "$#" = 3 ]
        [ "$(/usr/bin/stty size)" = '31 97' ]
        /usr/bin/stty -onlcr
        printf 'OK|%s|%s|%s' "$1" "$2" "$3"
    "#;
    let literal = "spaces ; $(echo BAD) `echo BAD`\n繁體中文";
    let raw = vec![0xff, b'x'];
    let args = [
        OsString::from("-c"),
        OsString::from(script),
        OsString::from("ptyra-fixture"),
        OsString::from(literal),
        OsString::new(),
        OsString::from_vec(raw.clone()),
    ];
    let baseline = pty_fd_count();
    let mut session = PtySession::spawn(request(&args)).expect("PTY spawn");
    assert_eq!(session.tab(), TabId(42));
    assert_eq!(
        pty_fd_count(),
        baseline + 1,
        "only the master remains in parent"
    );
    let fd = session.master_fd().unwrap();
    assert!(
        FdFlag::from_bits_retain(fcntl(fd, FcntlArg::F_GETFD).unwrap())
            .contains(FdFlag::FD_CLOEXEC)
    );
    assert!(
        OFlag::from_bits_retain(fcntl(fd, FcntlArg::F_GETFL).unwrap()).contains(OFlag::O_NONBLOCK)
    );
    let (output, status) = collect(&mut session);
    assert!(status.success(), "fixture rejected PTY/env/cwd/size");
    let mut expected = format!("OK|{literal}||").into_bytes();
    expected.extend(raw);
    assert_eq!(output, expected);
    let pid = Pid::from_raw(session.child_id().try_into().unwrap());
    session.terminate().unwrap(); // Repeated cleanup must not signal a reused PID.
    session.terminate().unwrap();
    drop(session);
    assert_eq!(waitpid(pid, Some(WaitPidFlag::WNOHANG)), Err(Errno::ECHILD));
    assert_eq!(pty_fd_count(), baseline);
}

#[test]
fn linux_pty_spawn_failure_leaves_other_child_alive() {
    let _lock = FIXTURE_LOCK.lock().unwrap();
    let baseline = pty_fd_count();
    let mut first = spawn_script("printf R; read line");
    wait_for_ready(&mut first);
    for i in 0..12 {
        let mut r = request(&[]);
        r.tab = TabId(99);
        match i % 3 {
            0 => r.program = OsStr::new("/proc/self/ptyra-no-such-program"),
            1 => r.cwd = Path::new("/proc/self/ptyra-no-such-directory"),
            _ => r.program = OsStr::new("/"),
        }
        let error = PtySession::spawn(r)
            .err()
            .expect("invalid executable or cwd must fail");
        assert_eq!(error.tab, TabId(99));
        assert_eq!(error.stage, SpawnStage::Spawn);
        assert!(matches!(
            error.error.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
        ));
        assert_eq!(first.try_wait().unwrap(), None);
        assert_eq!(
            pty_fd_count(),
            baseline + 1,
            "failed spawn leaked PTY descriptors"
        );
    }
    let pid = Pid::from_raw(first.child_id().try_into().unwrap());
    first.terminate().unwrap();
    assert!(first.master_fd().is_none());
    assert!(first.try_wait().unwrap().is_some());
    assert_eq!(waitpid(pid, Some(WaitPidFlag::WNOHANG)), Err(Errno::ECHILD));
    drop(first);
    assert_eq!(pty_fd_count(), baseline);
}

#[test]
fn linux_pty_drop_reaps_only_owned_child() {
    let _lock = FIXTURE_LOCK.lock().unwrap();
    let baseline = pty_fd_count();
    let mut first = spawn_script("printf R; read line");
    let mut second = spawn_script("printf R; read line");
    wait_for_ready(&mut first);
    wait_for_ready(&mut second);
    let pid = Pid::from_raw(first.child_id().try_into().unwrap());
    // A session leader owns the controlling tty and is its foreground group.
    let stat = fs::read_to_string(format!("/proc/{}/stat", first.child_id())).unwrap();
    let fields: Vec<_> = stat
        .rsplit_once(") ")
        .unwrap()
        .1
        .split_whitespace()
        .collect();
    assert_eq!(fields[2], first.child_id().to_string()); // pgrp (field 5)
    assert_eq!(fields[3], first.child_id().to_string()); // session (field 6)
    assert_ne!(fields[4], "0"); // tty_nr
    assert_eq!(fields[5], first.child_id().to_string()); // foreground pgrp
    drop(first);
    assert_eq!(waitpid(pid, Some(WaitPidFlag::WNOHANG)), Err(Errno::ECHILD));
    assert_eq!(second.try_wait().unwrap(), None);
    assert_eq!(pty_fd_count(), baseline + 1);
    second.terminate().unwrap();
    drop(second);
    assert_eq!(pty_fd_count(), baseline);
}

#[test]
fn linux_pty_read_preserves_bytes_after_child_exit() {
    let _lock = FIXTURE_LOCK.lock().unwrap();
    let baseline = pty_fd_count();
    // Fixed output is small enough to finish before the parent starts draining.
    // Disable only this fixture PTY's output processing so LF stays literal LF.
    let mut session = spawn_script(
        "set -eu; /usr/bin/stty -opost; printf '\\000\\377'; printf '\\347\\271\\201\\033[31m\\n  tail'",
    );
    let start = Instant::now();
    loop {
        if let Some(status) = session.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        if start.elapsed() >= DEADLINE {
            session.terminate().unwrap();
            panic!("read fixture child exceeded five seconds");
        }
        thread::sleep(Duration::from_millis(5));
    }
    let mut output = Vec::new();
    let mut terminal = ptyra::terminal::Terminal::new(TabId(42), 31, 97).unwrap();
    let mut buffer = [0; 2]; // Forces UTF-8 and ANSI sequences across chunks.
    let mut eof = false;
    for _ in 0..100 {
        let result = session.read_chunk(&mut buffer).unwrap();
        assert_eq!(result.tab, TabId(42));
        match result.status {
            PtyReadStatus::Data(n) => {
                terminal.feed(result.tab, &buffer[..n]).unwrap();
                output.extend_from_slice(&buffer[..n]);
            }
            PtyReadStatus::Eof => {
                eof = true;
                break;
            }
            PtyReadStatus::WouldBlock | PtyReadStatus::Interrupted => {
                thread::sleep(Duration::from_millis(5));
            }
        }
        assert!(output.len() <= 1024);
    }
    assert!(eof);
    assert_eq!(output, b"\0\xff\xe7\xb9\x81\x1b[31m\n  tail");
    use alacritty_terminal::{
        index::{Column, Line},
        vte::ansi::{Color, NamedColor},
    };
    let grid = terminal.grid().unwrap();
    assert_eq!(grid[Line(0)][Column(0)].c, '\u{fffd}');
    assert_eq!(grid[Line(0)][Column(1)].c, '繁');
    assert_eq!(grid[Line(1)][Column(5)].c, 't');
    assert_eq!(grid[Line(1)][Column(5)].fg, Color::Named(NamedColor::Red));
    assert_eq!(
        session.read_chunk(&mut buffer).unwrap().status,
        PtyReadStatus::Eof
    );
    assert!(
        session.master_fd().is_some(),
        "read EOF does not close ownership"
    );
    drop(session);
    assert_eq!(pty_fd_count(), baseline);
}

#[test]
fn linux_pty_read_waits_and_isolates_sessions() {
    let _lock = FIXTURE_LOCK.lock().unwrap();
    let baseline = pty_fd_count();
    let mut first = spawn_script("printf R; read line");
    wait_for_ready(&mut first); // All emitted bytes consumed; child is waiting.
    let args = [
        OsString::from("-c"),
        OsString::from("printf second"),
        OsString::from("ptyra-fixture"),
    ];
    let mut second_request = request(&args);
    second_request.tab = TabId(43);
    let mut second = PtySession::spawn(second_request).unwrap();
    let mut buffer = [0; 3];
    assert_eq!(
        first.read_chunk(&mut buffer).unwrap(),
        PtyReadResult {
            tab: TabId(42),
            status: PtyReadStatus::WouldBlock
        }
    );
    assert!(
        first.try_wait().unwrap().is_none(),
        "empty read is not child exit"
    );
    first.terminate().unwrap();
    assert_eq!(
        first.read_chunk(&mut buffer).unwrap().status,
        PtyReadStatus::Eof
    );
    let start = Instant::now();
    let mut output = Vec::new();
    loop {
        let result = second.read_chunk(&mut buffer).unwrap();
        assert_eq!(result.tab, TabId(43));
        match result.status {
            PtyReadStatus::Data(n) => output.extend_from_slice(&buffer[..n]),
            PtyReadStatus::Eof => break,
            PtyReadStatus::WouldBlock | PtyReadStatus::Interrupted => {
                thread::sleep(Duration::from_millis(5));
            }
        }
        assert!(output.len() <= 1024);
        if start.elapsed() >= DEADLINE {
            second.terminate().unwrap();
            panic!("isolated read fixture exceeded five seconds");
        }
    }
    assert_eq!(output, b"second");
    drop(first);
    drop(second);
    assert_eq!(pty_fd_count(), baseline);
}

fn spawn_write_fixture(tab: TabId) -> PtySession {
    let args = [
        OsString::from("-c"),
        OsString::from("set -eu; /usr/bin/stty raw -echo; printf R; exec /usr/bin/head -c 1024"),
        OsString::from("ptyra-fixture"),
    ];
    let mut r = request(&args);
    r.tab = tab;
    PtySession::spawn(r).unwrap()
}

#[test]
fn linux_pty_write_queue_delivers_exact_bytes_per_session() {
    let _lock = FIXTURE_LOCK.lock().unwrap();
    let baseline = pty_fd_count();
    let mut sessions = [
        spawn_write_fixture(TabId(51)),
        spawn_write_fixture(TabId(52)),
    ];
    let payloads: [Vec<u8>; 2] = [
        (0..1024).map(|i| (i % 256) as u8).collect(),
        (0..1024).map(|i| ((i % 256) as u8) ^ 0x5a).collect(),
    ];
    for (session, payload) in sessions.iter_mut().zip(&payloads) {
        wait_for_ready(session); // Child-local raw mode established before input.
        assert_eq!(session.enqueue_write(&payload[..13]).unwrap().pending, 13);
        let result = session.enqueue_write(&payload[13..]).unwrap();
        assert_eq!(result.tab, session.tab());
        assert_eq!(result.pending, 1024);
    }
    let start = Instant::now();
    let mut output = [Vec::new(), Vec::new()];
    let mut eof = [false; 2];
    let mut exited = [false; 2];
    loop {
        for (i, session) in sessions.iter_mut().enumerate() {
            if session.pending_write_bytes() > 0 {
                let result = session.flush_write().unwrap();
                assert_eq!(result.tab, session.tab());
                assert!(matches!(
                    result.status,
                    PtyWriteStatus::Written(_)
                        | PtyWriteStatus::WouldBlock
                        | PtyWriteStatus::Interrupted
                ));
            }
            if !eof[i] {
                let mut buffer = [0; 31];
                let result = session.read_chunk(&mut buffer).unwrap();
                assert_eq!(result.tab, session.tab());
                match result.status {
                    PtyReadStatus::Data(n) => output[i].extend_from_slice(&buffer[..n]),
                    PtyReadStatus::Eof => eof[i] = true,
                    PtyReadStatus::WouldBlock | PtyReadStatus::Interrupted => {}
                }
                assert!(output[i].len() <= 1024, "fixture output bound");
            }
            if let Some(status) = session.try_wait().unwrap() {
                assert!(status.success());
                exited[i] = true;
            }
        }
        if eof.iter().all(|v| *v) && exited.iter().all(|v| *v) {
            break;
        }
        if start.elapsed() >= DEADLINE {
            for session in &mut sessions {
                session.terminate().unwrap();
            }
            panic!("PTY write fixtures exceeded five seconds");
        }
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(output, payloads);
    for session in &mut sessions {
        assert_eq!(session.pending_write_bytes(), 0);
        assert_eq!(session.flush_write().unwrap().status, PtyWriteStatus::Empty);
    }
    drop(sessions);
    assert_eq!(pty_fd_count(), baseline);
}

#[test]
fn linux_pty_closed_write_retains_owned_pending_bytes() {
    let _lock = FIXTURE_LOCK.lock().unwrap();
    let baseline = pty_fd_count();
    let mut session = spawn_script("printf R; read line");
    wait_for_ready(&mut session);
    session.enqueue_write(b"unsent").unwrap();
    session.terminate().unwrap();
    let error = session.flush_write().unwrap_err();
    assert_eq!(error.tab, TabId(42));
    assert_eq!(error.reason, PtyWriteFailure::Closed);
    assert_eq!(error.pending, 6);
    assert_eq!(
        session.enqueue_write(b"more").unwrap_err().reason,
        PtyWriteFailure::Closed
    );
    assert_eq!(session.pending_write_bytes(), 6);
    drop(session);
    assert_eq!(pty_fd_count(), baseline);
}

fn spawn_resize_fixture(tab: TabId) -> PtySession {
    let args = [
        OsString::from("-c"),
        OsString::from(
            "set -eu; /usr/bin/stty -echo -onlcr; trap '/usr/bin/stty size; exit 0' WINCH; printf R; while :; do read line || :; done",
        ),
        OsString::from("ptyra-fixture"),
    ];
    let mut r = request(&args);
    r.tab = tab;
    PtySession::spawn(r).unwrap()
}

#[test]
fn linux_pty_resize_updates_size_and_signals_owned_session() {
    let _lock = FIXTURE_LOCK.lock().unwrap();
    let baseline = pty_fd_count();
    let mut first = spawn_resize_fixture(TabId(61));
    let mut second = spawn_resize_fixture(TabId(62));
    wait_for_ready(&mut first);
    wait_for_ready(&mut second); // Traps installed before readiness.
    let initial = PtySize {
        rows: 31,
        columns: 97,
    };
    assert_eq!(first.current_size(), initial);
    assert_eq!(second.current_size(), initial);
    assert_eq!(
        first.resize(initial).unwrap().status,
        PtyResizeStatus::Unchanged
    );
    assert_eq!(
        first
            .resize(PtySize {
                rows: 0,
                columns: 97
            })
            .unwrap_err()
            .error
            .kind(),
        io::ErrorKind::InvalidInput
    );
    assert!(first.try_wait().unwrap().is_none());
    let next = PtySize {
        rows: 42,
        columns: 109,
    };
    let result = first.resize(next).unwrap();
    assert_eq!(result.tab, TabId(61));
    assert_eq!(result.status, PtyResizeStatus::Resized);
    assert_eq!(result.size, next);
    assert_eq!(first.current_size(), next);
    let (output, status) = collect(&mut first);
    assert!(status.success());
    assert_eq!(
        output, b"42 109\n",
        "SIGWINCH handler must observe new dimensions"
    );
    assert_eq!(second.current_size(), initial);
    assert!(
        second.try_wait().unwrap().is_none(),
        "other session must not receive SIGWINCH"
    );
    assert_eq!(
        second.read_chunk(&mut [0; 16]).unwrap().status,
        PtyReadStatus::WouldBlock
    );
    let other = PtySize {
        rows: 17,
        columns: 53,
    };
    assert_eq!(second.resize(other).unwrap().tab, TabId(62));
    let (output, status) = collect(&mut second);
    assert!(status.success());
    assert_eq!(output, b"17 53\n");
    first.terminate().unwrap();
    assert_eq!(
        first.resize(next).unwrap_err().error.kind(),
        io::ErrorKind::NotConnected
    );
    assert_eq!(first.current_size(), next);
    drop(first);
    drop(second);
    assert_eq!(pty_fd_count(), baseline);
}

#[test]
#[ignore = "requires /usr/bin/fish; run explicitly for native prompt regression"]
fn fish_multiline_prompt_redraw_keeps_one_character() {
    use alacritty_terminal::grid::Dimensions;
    let _lock = FIXTURE_LOCK.lock().unwrap();
    let args = ["--no-config", "--private", "--interactive", "--init-command",
        "function fish_prompt; printf 'top\\n> '; end; function fish_right_prompt; end; set -g fish_greeting; set -g fish_autosuggestion_enabled 0"]
        .map(OsString::from);
    let mut req = request(&args);
    req.program = OsStr::new("/usr/bin/fish");
    let mut session = PtySession::spawn(req).unwrap();
    let mut terminal = ptyra::terminal::Terminal::new(TabId(42), 31, 97).unwrap();
    let drain = |session: &mut PtySession, terminal: &mut ptyra::terminal::Terminal| {
        let start = Instant::now();
        let mut last = start;
        loop {
            let mut bytes = [0; 1024];
            match session.read_chunk(&mut bytes).unwrap().status {
                PtyReadStatus::Data(n) => {
                    terminal.feed(TabId(42), &bytes[..n]).unwrap();
                    last = Instant::now();
                }
                PtyReadStatus::WouldBlock | PtyReadStatus::Interrupted => {
                    if last.elapsed() > Duration::from_millis(200) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                _ => panic!("fish exited before input"),
            }
            assert!(start.elapsed() < DEADLINE);
        }
    };
    drain(&mut session, &mut terminal);
    let before = terminal.grid().unwrap().cursor.point;
    assert_eq!(before.line.0, 1, "two-line prompt is ready");
    session.enqueue_write(b"Q").unwrap();
    while session.pending_write_bytes() > 0 {
        session.flush_write().unwrap();
    }
    drain(&mut session, &mut terminal);
    let grid = terminal.grid().unwrap();
    assert_eq!(
        grid.cursor.point.line, before.line,
        "redraw must not create new prompt lines"
    );
    assert_eq!(grid.cursor.point.column.0, before.column.0 + 1);
    assert_eq!(
        grid.display_iter()
            .filter(|cell| cell.cell.c == 'Q')
            .count(),
        1
    );
    assert_eq!(grid.screen_lines(), 31);
}

#[test]
fn reset_utility_uses_embedded_terminfo_and_clears_history() {
    use alacritty_terminal::grid::{Dimensions, Scroll};
    let _lock = FIXTURE_LOCK.lock().unwrap();
    let mut session = spawn_script("reset");
    let (bytes, status) = collect(&mut session);
    assert!(status.success());
    assert!(
        bytes.windows(2).any(|part| part == b"\x1bc"),
        "reset must emit RIS"
    );
    let mut terminal = ptyra::terminal::Terminal::with_scrollback(TabId(42), 31, 97, 100).unwrap();
    terminal.feed(TabId(42), &b"old\r\n".repeat(60)).unwrap();
    terminal.scroll_viewport(Scroll::Top).unwrap();
    assert!(terminal.grid().unwrap().history_size() > 0);
    terminal.feed(TabId(42), &bytes).unwrap();
    let grid = terminal.grid().unwrap();
    assert_eq!(grid.history_size(), 0);
    assert_eq!(grid.display_offset(), 0);
    assert!(grid.display_iter().all(|cell| cell.c == ' '));
    assert!(!terminal.scroll_viewport(Scroll::Top).unwrap());
}

#[test]
fn terminal_color_profile_vim_and_ls() {
    let _lock = FIXTURE_LOCK.lock().unwrap();
    for background in [0x181818, 0xffffff] {
        let args = [
            OsString::from("-c"),
            OsString::from(include_str!("fixtures/color_profile.py")),
        ];
        let mut req = request(&args);
        req.program = OsStr::new("/usr/bin/python3");
        req.palette.background = background;
        let mut session = PtySession::spawn(req).unwrap();
        let (output, status) = collect_before(&mut session, Duration::from_secs(16));
        assert!(status.success(), "{}", String::from_utf8_lossy(&output));
        assert!(output.windows(18).any(|s| s == b"color profile PASS"));
    }
}

#[test]
fn less_uses_embedded_terminfo_without_warning() {
    use alacritty_terminal::index::{Column, Line};
    let _lock = FIXTURE_LOCK.lock().unwrap();
    let mut session = spawn_script(
        "test \"$(tput ri)\" = \"$(printf '\\033M')\" && \
         test \"$(tput il1)\" = \"$(printf '\\033[L')\" || exit 1; \
         unset LESS LESSOPEN LESSCLOSE; export LESSKEY=/dev/null LESSKEYIN=/dev/null; \
         seq -f 'row%03g' 1 80 | less -P PTYRA_READY",
    );
    let tab = TabId(42);
    let mut terminal = ptyra::terminal::Terminal::new(tab, 31, 97).unwrap();
    for (input, expected) in [
        (b"".as_slice(), "row001"),
        (b"j", "row002"),
        (b"k", "row001"),
    ] {
        session.enqueue_write(input).unwrap();
        let start = Instant::now();
        let mut output = Vec::new();
        loop {
            session.flush_write().unwrap();
            let mut buffer = [0; 4096];
            match read(session.master_fd().unwrap(), &mut buffer) {
                Ok(n) if n > 0 => {
                    output.extend_from_slice(&buffer[..n]);
                    terminal.feed(tab, &buffer[..n]).unwrap();
                }
                Err(Errno::EAGAIN | Errno::EINTR) => {}
                other => panic!("less exited before prompt: {other:?}"),
            }
            assert!(output.len() < 64 * 1024);
            assert!(!output.windows(7).any(|s| s == b"WARNING"));
            if output.windows(11).any(|s| s == b"PTYRA_READY") {
                let grid = terminal.grid().unwrap();
                let first: String = (0..6).map(|col| grid[Line(0)][Column(col)].c).collect();
                assert_eq!(first, expected);
                break;
            }
            assert!(start.elapsed() < DEADLINE, "less prompt timeout");
            thread::sleep(Duration::from_millis(5));
        }
    }
    session.enqueue_write(b"q").unwrap();
    session.flush_write().unwrap();
    let (_, status) = collect(&mut session);
    assert!(status.success());
}

#[test]
fn terminfo_ncurses_keypad_decodes_compiled_keys() {
    let _lock = FIXTURE_LOCK.lock().unwrap();
    let args = [
        OsString::from("-c"),
        OsString::from(include_str!("fixtures/terminfo_keys.py")),
    ];
    let mut req = request(&args);
    req.program = OsStr::new("/usr/bin/python3");
    let mut session = PtySession::spawn(req).unwrap();
    let (output, status) = collect(&mut session);
    assert!(status.success(), "{}", String::from_utf8_lossy(&output));
    assert!(output.windows(18).any(|s| s == b"terminfo keys PASS"));
}

#[test]
fn terminfo_compiled_operations_match_ncurses() {
    let _lock = FIXTURE_LOCK.lock().unwrap();
    let args = [
        OsString::from("-c"),
        OsString::from(include_str!("fixtures/terminfo_operations.py")),
    ];
    let mut req = request(&args);
    req.program = OsStr::new("/usr/bin/python3");
    let mut session = PtySession::spawn(req).unwrap();
    let (output, status) = collect(&mut session);
    assert!(status.success(), "{}", String::from_utf8_lossy(&output));
    assert!(output.windows(24).any(|s| s == b"terminfo operations PASS"));
}
