use super::*;
use std::{
    os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::null,
    time::Instant,
};
use windows_sys::Win32::{System::Threading::*, UI::WindowsAndMessaging::*};

#[path = "windows_keyboard_tests.rs"]
mod keyboard;

fn until(app: &mut Runtime, mut done: impl FnMut(&Runtime) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !done(app) {
        assert!(Instant::now() < deadline, "native runtime fixture deadline");
        app.pump().unwrap();
        sync::refresh(&mut app.tabs, &app.clock);
        app.draw().unwrap();
        if !done(app) {
            app.wait(50).unwrap();
        }
    }
}
fn text(app: &Runtime, id: TabId) -> String {
    app.tabs
        .get(id)
        .unwrap_or_else(|| panic!("fixture Tab {id:?} exited: {:?}", app.history.0))
        .terminal()
        .snapshot()
        .unwrap()
        .content
        .display_iter
        .filter(|c| {
            !c.cell.flags.intersects(
                alacritty_terminal::term::cell::Flags::WIDE_CHAR_SPACER
                    | alacritty_terminal::term::cell::Flags::LEADING_WIDE_CHAR_SPACER,
            )
        })
        .map(|c| c.cell.c)
        .collect()
}

#[test]
fn windows_shell_config_starts_tabs_and_reports_spawn_errors() {
    let (cmd, _) = crate::pty::default_shell().unwrap();
    let config = Config::from_toml(Some(&format!(
        "[shell]\nprogram='{}'\ncwd='{}'\nargs=['/d', '/c', 'echo configured-shell-marker&cd&pause >nul']",
        cmd.display(), cmd.parent().unwrap().display()
    )))
    .unwrap();
    let mut app = Runtime::new(config).unwrap();
    let hwnd = app.window.native_window().live_hwnd().unwrap();
    let first = app.new_tab().unwrap();
    let second = app.new_tab().unwrap();
    until(&mut app, |app| {
        [first, second].iter().all(|id| {
            let output = text(app, *id);
            output.contains("configured-shell-marker")
                && output
                    .to_lowercase()
                    .contains(&cmd.parent().unwrap().to_string_lossy().to_lowercase())
        })
    });
    assert_ne!(
        app.tabs.get(first).unwrap().pty().unwrap().child_id(),
        app.tabs.get(second).unwrap().pty().unwrap().child_id()
    );
    let shell = app.shell.as_mut().unwrap();
    let cwd = shell.cwd.take();
    shell.cwd = Some(cmd.to_string_lossy().into_owned());
    assert!(app.new_tab().unwrap_err().contains("shell.cwd"));
    app.shell.as_mut().unwrap().cwd = cwd;
    app.shell.as_mut().unwrap().program = cmd
        .parent()
        .unwrap()
        .join("ptyra-missing-SECRET-shell.exe")
        .to_string_lossy()
        .into_owned();
    let error = app.new_tab().unwrap_err();
    assert!(error.contains("stage Spawn"), "{error}");
    assert!(error.contains("OS error 2"), "{error}");
    assert!(!error.contains("SECRET"));
    assert_eq!(app.tabs.ids().count(), 2);
    assert_eq!(app.tabs.active(), Some(second));
    app.close_all();
    app.finish_shutdown().unwrap();
    app.shell = None;
    let default = app.new_tab().unwrap();
    assert!(app.tabs.get(default).unwrap().pty().is_some());
    app.close_all();
    app.finish_shutdown().unwrap();
    // SAFETY: the fixture owns this hidden HWND throughout the query.
    assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
}

#[test]
#[ignore = "requires installed MSYS2 Bash; set PTYRA_TEST_BASH to its absolute path"]
fn windows_msys_bash_login_uses_configured_shell() {
    let bash = std::env::var("PTYRA_TEST_BASH").expect("PTYRA_TEST_BASH is required");
    let config = Config::from_toml(Some(&format!(
        "[shell]\nprogram='{bash}'\nargs=['--login']"
    )))
    .unwrap();
    let mut app = Runtime::new(config).unwrap();
    let first = app.new_tab().unwrap();
    let second = app.new_tab().unwrap();
    for id in [first, second] {
        app.tabs.get_mut(id).unwrap().pty_mut().unwrap().enqueue_write(
            b"printf '\\160\\164\\171\\162\\141\\055\\142\\141\\163\\150\\055\\157\\153\\012'; read -r more\r"
        ).unwrap();
    }
    until(&mut app, |app| {
        [first, second]
            .iter()
            .all(|id| text(app, *id).contains("ptyra-bash-ok"))
    });
    app.close_all();
    app.finish_shutdown().unwrap();
}

fn visible_state(app: &Runtime) -> impl PartialEq + use<> {
    (
        app.tabs.active(),
        app.tabs
            .active()
            .and_then(|id| app.tabs.get(id)?.terminal().content_epoch()),
        app.tabs
            .ids()
            .map(|id| app.tabs.get(id).unwrap().title().to_owned())
            .collect::<Vec<_>>(),
        app.window.geometry(),
        app.focus.target(),
        app.notice,
    )
}

#[test]
fn windows_runtime_headless_shell_tabs_render_and_shutdown() {
    let config = Config {
        scrollback_lines: 100,
        ..Default::default()
    };
    let mut app = Runtime::new(config).unwrap();
    let hwnd = app.window.native_window().live_hwnd().unwrap();
    // SAFETY: owned hidden HWND on this test's UI thread; queries never publish content.
    assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
    let (shell, _) = crate::pty::default_shell().unwrap();
    let mut ids = Vec::new();
    for i in 0..5 {
        let script = format!(
            "title runtime-{i}&echo runtime-marker-{i}&set /p more=continue:&echo hidden-marker-{i}&pause >nul"
        );
        ids.push(
            app.spawn(
                shell.as_os_str(),
                &["/d".into(), "/c".into(), script.into()],
            )
            .unwrap(),
        );
    }
    app.geometry();
    until(&mut app, |app| {
        ids.iter()
            .enumerate()
            .all(|(i, &id)| text(app, id).contains(&format!("runtime-marker-{i}")))
    });
    for (i, &id) in ids.iter().enumerate() {
        assert!(app.activate_tab(id));
        assert!(app.draw().unwrap());
        assert!(!app.draw().unwrap(), "idle must not redraw");
        let tab = app.tabs.get(id).unwrap();
        assert_eq!(tab.title(), format!("runtime-{i}"));
        let actual = tab.pty().unwrap().current_size();
        let snapshot = tab.terminal().snapshot().unwrap();
        assert_eq!(
            (actual.rows as usize, actual.columns as usize),
            (snapshot.rows, snapshot.columns)
        );
        for j in 0..5 {
            if j != i {
                assert!(!text(&app, id).contains(&format!("runtime-marker-{j}")));
            }
        }
        let mut title = [0u16; 257];
        let n = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
        assert_eq!(
            String::from_utf16(&title[..n as usize]).unwrap(),
            format!("runtime-{i}")
        );
    }
    // Real hidden ConPTY output must not redraw the active terminal.
    app.activate_tab(ids[0]);
    app.draw().unwrap();
    app.tabs
        .get_mut(ids[1])
        .unwrap()
        .pty_mut()
        .unwrap()
        .enqueue_write(b"x\r")
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !text(&app, ids[1]).contains("hidden-marker-1") {
        assert!(Instant::now() < deadline);
        let before = visible_state(&app);
        app.pump().unwrap();
        let unchanged = before == visible_state(&app);
        let drawn = app.draw().unwrap();
        // Other ConPTYs can finish startup in this same batch; active output must redraw.
        if unchanged {
            assert!(!drawn, "hidden output scheduled a visible frame");
        }
        if !text(&app, ids[1]).contains("hidden-marker-1") {
            app.wait(50).unwrap();
        }
    }
    app.activate_tab(ids[1]);
    assert!(app.draw().unwrap());
    app.stop(ids[2], SessionFailure::Io);
    app.activate_tab(ids[2]);
    assert!(app.draw().unwrap());
    assert!(app.tabs.get(ids[3]).unwrap().pty().is_some());
    let survivor = ids[4];
    for &id in &ids[..4] {
        app.close_tab(id);
    }
    until(&mut app, |app| app.closing.is_empty());
    assert_eq!(app.tabs.ids().collect::<Vec<_>>(), [survivor]);
    assert!(
        app.tabs
            .get_mut(survivor)
            .unwrap()
            .pty_mut()
            .unwrap()
            .try_wait()
            .unwrap()
            .is_none()
    );
    let exited = app
        .spawn(
            shell.as_os_str(),
            &[
                "/d".into(),
                "/c".into(),
                "echo final-runtime-marker&exit /b 7".into(),
            ],
        )
        .unwrap();
    until(&mut app, |app| {
        text(app, exited).contains("final-runtime-marker")
    });
    until(&mut app, |app| app.tabs.get(exited).is_none());
    assert!(
        app.history
            .0
            .iter()
            .any(|&(id, status)| id == exited && status.unwrap().code() == Some(7))
    );
    app.activate_tab(survivor);
    app.focus.enter(WindowId(1), survivor);
    app.tabs
        .get_mut(survivor)
        .unwrap()
        .terminal_mut()
        .feed(survivor, b"\x1b[1 q")
        .unwrap();
    app.cursor.refresh(&app.tabs, &app.focus, true, &app.clock);
    assert!(app.cursor.deadline().is_some());
    app.close_all();
    assert!(
        app.timeout(None) > 1000,
        "stale cursor deadline must not poll shutdown"
    );
    app.finish_shutdown().unwrap();
    let last = app
        .spawn(
            shell.as_os_str(),
            &["/d".into(), "/c".into(), "echo last-tab&exit /b 9".into()],
        )
        .unwrap();
    app.event_loop().unwrap();
    app.finish_shutdown().unwrap();
    assert!(app.tabs.active().is_none());
    assert!(
        app.history
            .0
            .iter()
            .any(|&(id, status)| id == last && status.unwrap().code() == Some(9))
    );
    assert!(app.closing.is_empty());
    assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
    drop(app);
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
}

#[test]
fn windows_runtime_waits_cover_all_tabs_without_idle_polling() {
    let mut window =
        NativeWindow::new(WindowId(90), TabId(1), WindowSize::new(80, 80).unwrap()).unwrap();
    idle(&mut window);
    let events: Vec<OwnedHandle> = (0..crate::tabs::MAX_TABS * 3)
        .map(|_| {
            // SAFETY: each non-null event transfers ownership once and outlives the wait registration.
            let handle = unsafe { CreateEventW(null(), 1, 0, null()) };
            assert!(!handle.is_null());
            unsafe { OwnedHandle::from_raw_handle(handle) }
        })
        .collect();
    let waits =
        wait::Waits::new(events.iter().map(AsHandle::as_handle), window.wake_handle()).unwrap();
    assert!(!wait::ready(Some(events[191].as_handle())).unwrap());
    let signaled = Instant::now();
    assert_ne!(unsafe { SetEvent(events[191].as_raw_handle()) }, 0);
    assert_eq!(
        window.wait_event_timeout(2000).unwrap().kind,
        EventKind::Wake
    );
    assert!(
        signaled.elapsed() < Duration::from_secs(1),
        "callback must wake before timeout"
    );
    drop(waits);
    assert_ne!(unsafe { ResetEvent(events[191].as_raw_handle()) }, 0);
    assert!(
        wait::Waits::new(
            events.iter().chain(events.first()).map(AsHandle::as_handle),
            window.wake_handle()
        )
        .is_err()
    );
    idle(&mut window);
    assert!(window.set_title("bad\0title").is_err());
    assert!(window.set_title(&"x".repeat(257)).is_err());
}

fn idle(window: &mut NativeWindow) {
    // Native messages and the callback can both wake the same wait. Unregister has
    // joined the callback; drain residual wakes before requiring a blocking interval.
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut wakes = 0;
    loop {
        let start = Instant::now();
        let event = window.wait_event_timeout(30).unwrap();
        let elapsed = start.elapsed();
        eprintln!("idle wait: {:?}, {elapsed:?}", event.kind);
        if elapsed >= Duration::from_millis(20) {
            break;
        }
        wakes += 1;
        assert!(
            wakes < 128 && Instant::now() < deadline,
            "idle wait must eventually block"
        );
    }
}

#[test]
#[ignore = "需要本機 MSYS2 Fish"]
fn windows_mixed_pty_tabs_route_io_by_owner_native() {
    let fish = std::env::var_os("PTYRA_TEST_FISH").unwrap();
    let mut app = Runtime::new(Config::default()).unwrap();
    let ps = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let first = app
        .spawn(
            ps.as_os_str(),
            &[
                "-NoProfile".into(),
                "-Command".into(),
                "'ps-ready'; Read-Host".into(),
            ],
        )
        .unwrap();
    let other = app
        .spawn_in(
            &fish,
            &[
                "--no-config".into(),
                "-c".into(),
                "echo fish-ready; read -l value; echo received-$value; read -l wait".into(),
            ],
            None,
            true,
            false,
        )
        .unwrap();
    until(&mut app, |app| {
        text(app, other).contains("fish-ready") && text(app, first).contains("ps-ready")
    });
    assert!(app.tabs.get(other).unwrap().pty().unwrap().is_msys());
    assert!(!app.tabs.get(first).unwrap().pty().unwrap().is_msys());
    let pty = app.tabs.get_mut(other).unwrap().pty_mut().unwrap();
    let size = crate::pty::PtySize {
        rows: 31,
        columns: 97,
    };
    pty.resize(size).unwrap();
    assert_eq!(pty.current_size(), size);
    assert!(app.tabs.enqueue_active_input(other, b"abc\r"));
    app.activate_tab(first);
    until(&mut app, |app| text(app, other).contains("received-abc"));
    assert!(!text(&app, first).contains("received-abc"));
    app.close_tab(other);
    assert_eq!(app.tabs.active(), Some(first));
    let fast = app
        .spawn_in(
            &fish,
            &[
                "--no-config".into(),
                "-c".into(),
                "echo tail; exit 37".into(),
            ],
            None,
            true,
            false,
        )
        .unwrap();
    until(&mut app, |app| app.tabs.get(fast).is_none());
    assert_eq!(
        app.history
            .0
            .iter()
            .find(|(id, _)| *id == fast)
            .unwrap()
            .1
            .unwrap()
            .code(),
        Some(37)
    );
    app.close_all();
    app.finish_shutdown().unwrap();
}

#[test]
fn windows_pty_selection_is_explicit_and_session_local() {
    use crate::config::WindowsPty::*;
    let old = Config::from_toml(Some(
        r"[shell]
program='C:\msys64\usr\bin\fish.exe'",
    ))
    .unwrap();
    assert_eq!(old.windows_pty, Auto);
    let new = Config::from_toml(Some(
        r"windows_pty='msys2'
[msys2]
program='C:\使用者 工具\bin\fish.exe'
args=['--login']
cwd='C:\工作 目錄'",
    ))
    .unwrap();
    assert_eq!(new.windows_pty, Msys2);
    assert_eq!(new.msys2.unwrap().cwd.as_deref(), Some(r"C:\工作 目錄"));
    assert_eq!(
        Config::from_toml(Some("windows_pty='auto'"))
            .unwrap()
            .windows_pty,
        Auto
    );
    assert_eq!(
        Config::from_toml(Some("windows_pty='conpty'"))
            .unwrap()
            .windows_pty,
        Conpty
    );
    assert!(Config::from_toml(Some("windows_pty='unknown'")).is_err());
    assert!(Config::from_toml(Some("windows_pty='msys2'")).is_err());
    let mut app = Runtime::new(Config::default()).unwrap();
    let first = app.new_tab().unwrap();
    app.open_backend(Msys2);
    assert_eq!(app.tabs.active(), Some(first));
    assert_eq!(app.notice, Some(notice::Notice::MsysUnavailable));
    assert!(!app.tabs.get(first).unwrap().pty().unwrap().is_msys());
    app.close_all();
    app.finish_shutdown().unwrap();
}

#[test]
#[ignore = "需要本機 MSYS2 Bash 同 Fish"]
fn auto_pty_native_fish_bash_and_overrides() {
    use crate::config::{WindowsPty::*, bindings::BindingAction, shell::Shell};
    let fish = std::env::var("PTYRA_TEST_FISH").unwrap();
    let bash = std::path::Path::new(&fish).with_file_name("bash.exe");
    let (cmd, _) = crate::pty::default_shell().unwrap();
    assert_eq!(super::detect::resolve(Auto, &cmd), Conpty);
    assert_eq!(super::detect::resolve(Auto, &bash), Msys2);
    let mut app = Runtime::new(Config {
        shell: Some(Shell {
            program: fish,
            args: vec![
                "--no-config".into(),
                "-c".into(),
                "echo auto-fish; read -l hold".into(),
            ],
            cwd: None,
        }),
        msys2: Some(Shell {
            program: bash.to_str().unwrap().into(),
            args: vec![
                "--noprofile".into(),
                "--norc".into(),
                "-c".into(),
                // 直接執行系統 ipconfig，唔將輸出寫入測試紀錄。
                r#""$1" && echo alt-bash; read hold"#.into(),
                "bash".into(),
                cmd.with_file_name("ipconfig.exe")
                    .to_str()
                    .unwrap()
                    .replace('\\', "/"),
            ],
            cwd: None,
        }),
        ..Default::default()
    })
    .unwrap();
    let first = app.new_tab().unwrap();
    assert_eq!(app.active_backend(), Msys2);
    until(&mut app, |app| text(app, first).contains("auto-fish"));
    let split = app
        .new_session(app.active_backend(), Some(BindingAction::SplitHorizontal))
        .unwrap();
    assert_eq!(app.active_backend(), Msys2);
    until(&mut app, |app| text(app, split).contains("auto-fish"));
    app.new_session(Conpty, None).unwrap();
    assert_eq!(app.active_backend(), Conpty);
    let alt = app.new_session(Msys2, None).unwrap();
    assert_eq!(app.active_backend(), Msys2);
    until(&mut app, |app| text(app, alt).contains("alt-bash"));
    assert_eq!(app.active_backend(), Msys2);
    app.close_all();
    app.finish_shutdown().unwrap();
}
