use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

struct KeyboardState([u8; 256]);
impl KeyboardState {
    fn save() -> Self {
        let mut state = [0; 256];
        // SAFETY: snapshot/restoration affects only the fixture thread, never other apps or LED state.
        assert_ne!(unsafe { GetKeyboardState(state.as_mut_ptr()) }, 0);
        Self(state)
    }
}
impl Drop for KeyboardState {
    fn drop(&mut self) {
        unsafe {
            SetKeyboardState(self.0.as_ptr());
        }
    }
}

fn press(app: &mut Runtime, vk: u16, modifiers: u8) {
    let hwnd = app.window.native_window().live_hwnd().unwrap();
    let mut state = [0u8; 256];
    state[usize::from(vk)] = 0x80;
    for (mask, generic, left) in [
        (1, VK_SHIFT, VK_LSHIFT),
        (2, VK_CONTROL, VK_LCONTROL),
        (4, VK_MENU, VK_LMENU),
    ] {
        if modifiers & mask != 0 {
            state[usize::from(generic)] = 0x80;
            state[usize::from(left)] = 0x80;
        }
    }
    // SAFETY: fixture-owned hidden HWND and thread-local state; synchronous dispatch avoids queue resynchronization of synthetic modifiers.
    unsafe {
        assert_ne!(SetKeyboardState(state.as_ptr()), 0);
        let scan = MapVirtualKeyExW(u32::from(vk), MAPVK_VK_TO_VSC_EX, GetKeyboardLayout(0));
        let extended = scan & 0xff00 != 0
            || matches!(
                vk,
                VK_LEFT
                    | VK_RIGHT
                    | VK_UP
                    | VK_DOWN
                    | VK_HOME
                    | VK_END
                    | VK_PRIOR
                    | VK_NEXT
                    | VK_INSERT
                    | VK_DELETE
            );
        let lp = 1 | ((scan & 0xff) << 16) | (u32::from(extended) << 24);
        let system = modifiers & 4 != 0;
        SendMessageW(
            hwnd,
            if system { WM_SYSKEYDOWN } else { WM_KEYDOWN },
            usize::from(vk),
            lp as isize,
        );
        state[usize::from(vk)] = 0;
        assert_ne!(SetKeyboardState(state.as_ptr()), 0);
        SendMessageW(
            hwnd,
            if system { WM_SYSKEYUP } else { WM_KEYUP },
            usize::from(vk),
            (lp | 0xc0000000) as isize,
        );
    }
    app.pump().unwrap();
}

fn type_keys(app: &mut Runtime, value: &str) {
    for ch in value.chars() {
        // SAFETY: read-only mapping for this thread's installed layout; ASCII fixture commands only.
        let mapped = unsafe { VkKeyScanExW(ch as u16, GetKeyboardLayout(0)) };
        assert_ne!(mapped, -1);
        press(app, (mapped as u16) & 0xff, (mapped as u16 >> 8) as u8);
    }
}

fn prompt_after(app: &Runtime, id: TabId, marker: &str, prompt: &str) -> bool {
    let screen = text(app, id);
    screen
        .rfind(prompt)
        .zip(screen.rfind(marker))
        .is_some_and(|(prompt, marker)| prompt > marker)
}

#[test]
fn windows_zoom_preserves_other_tabs_and_ui() {
    let _keyboard = KeyboardState::save();
    let mut app = Runtime::new(Config::default()).unwrap();
    let first = app.new_tab().unwrap();
    let hwnd = app.window.native_window().live_hwnd().unwrap();
    // 測試只同步通知自己擁有嘅隱藏視窗，唔改互動桌面焦點。
    unsafe {
        SendMessageW(hwnd, WM_SETFOCUS, 0, 0);
    }
    app.pump().unwrap();
    let bar = app.layout().height;
    let original = app.tabs.get(first).unwrap().pty().unwrap().current_size();
    for _ in 0..4 {
        press(&mut app, VK_ADD, 2);
    }
    app.draw().unwrap();
    let bigger = app.tabs.get(first).unwrap().pty().unwrap().current_size();
    assert!(bigger.rows < original.rows);
    assert_eq!(app.layout().height, bar);
    let second = app.new_tab().unwrap();
    assert_eq!(
        app.tabs.get(second).unwrap().pty().unwrap().current_size(),
        original
    );
    press(&mut app, VK_TAB, 2);
    assert_eq!(app.tabs.active(), Some(first));
    app.draw().unwrap();
    assert_eq!(
        app.tabs.get(first).unwrap().pty().unwrap().current_size(),
        bigger
    );
    press(&mut app, VK_0, 2);
    assert_eq!(
        app.tabs.get(first).unwrap().pty().unwrap().current_size(),
        original
    );
    press(&mut app, VK_TAB, 3);
    assert_eq!(app.tabs.active(), Some(second));
    app.close_all();
    app.finish_shutdown().unwrap();
}

#[test]
fn windows_keyboard_native_cmd_and_powershell() {
    let _keyboard = KeyboardState::save();
    let (cmd, _) = crate::pty::default_shell().unwrap();
    let powershell = cmd
        .parent()
        .unwrap()
        .join("WindowsPowerShell/v1.0/powershell.exe");
    for (program, args, command, marker, ready) in [
        (
            cmd,
            vec!["/d".into(), "/q".into()],
            "echo ptyra-cmd-^ok",
            "ptyra-cmd-ok",
            ">",
        ),
        (
            powershell,
            vec!["-NoLogo".into(), "-NoProfile".into()],
            "Write-Output ('ptyra-ps-' + 'ok')",
            "ptyra-ps-ok",
            "PS ",
        ),
    ] {
        let mut app = Runtime::new(Config::default()).unwrap();
        let id = app.spawn(program.as_os_str(), &args).unwrap();
        let hwnd = app.window.native_window().live_hwnd().unwrap();
        eprintln!("keyboard fixture {ready}: waiting for prompt");
        until(&mut app, |app| text(app, id).contains(ready));
        // SAFETY: direct messages go only to this hidden fixture window, without taking desktop focus.
        unsafe {
            SendMessageW(hwnd, WM_SETFOCUS, 0, 0);
        }
        app.pump().unwrap();
        assert_eq!(
            app.window
                .native_window()
                .keyboard_focus()
                .target()
                .unwrap()
                .tab,
            id
        );
        eprintln!("keyboard fixture {ready}: editing command");
        type_keys(&mut app, command);
        type_keys(&mut app, "X");
        press(&mut app, VK_LEFT, 0);
        press(&mut app, VK_DELETE, 0);
        press(&mut app, VK_RETURN, 0);
        until(&mut app, |app| prompt_after(app, id, marker, ready));
        eprintln!("keyboard fixture {ready}: interrupting command");
        type_keys(
            &mut app,
            if ready == ">" {
                "set /p task234=ptyra-^waiting"
            } else {
                "Write-Output ('ptyra-' + 'waiting'); Start-Sleep -Seconds 30"
            },
        );
        press(&mut app, VK_RETURN, 0);
        until(&mut app, |app| text(app, id).contains("ptyra-waiting"));
        eprintln!("keyboard fixture {ready}: sending cancellation");
        press(&mut app, b'C' as u16, 2);
        // Console cancellation may discard queued input; wait for the new prompt before another command.
        until(&mut app, |app| {
            prompt_after(app, id, "ptyra-waiting", ready)
        });
        eprintln!("keyboard fixture {ready}: cancellation completed");
        type_keys(
            &mut app,
            if ready == ">" {
                "echo ptyra-ctrl-^ok"
            } else {
                "Write-Output ('ptyra-ctrl-' + 'ok')"
            },
        );
        press(&mut app, VK_RETURN, 0);
        until(&mut app, |app| text(app, id).contains("ptyra-ctrl-ok"));
        eprintln!("keyboard fixture {ready}: post-cancellation command completed");

        if ready == ">" {
            eprintln!("keyboard fixture {ready}: unicode input");
            type_keys(&mut app, "echo ptyra-unicode-^");
            // SAFETY: only this fixture HWND receives these known UTF-16 code units.
            for unit in "繁😀".encode_utf16() {
                unsafe {
                    SendMessageW(hwnd, WM_CHAR, usize::from(unit), 1);
                }
            }
            app.pump().unwrap();
            press(&mut app, VK_RETURN, 0);
            until(&mut app, |app| text(app, id).contains("ptyra-unicode-繁😀"));
        }
        eprintln!("keyboard fixture {ready}: shortcuts");

        // Busy Paste is consumed without reading the user's real Clipboard.
        app.tabs
            .get_mut(id)
            .unwrap()
            .pty_mut()
            .unwrap()
            .reserve_paste()
            .unwrap();
        press(&mut app, b'V' as u16, 3);
        assert_eq!(app.notice, Some(notice::Notice::Busy));
        app.notice = None;
        press(&mut app, VK_INSERT, 1);
        assert_eq!(app.notice, Some(notice::Notice::Busy));
        app.tabs
            .get_mut(id)
            .unwrap()
            .pty_mut()
            .unwrap()
            .cancel_paste();
        press(&mut app, b'T' as u16, 3);
        let second = app.tabs.active().unwrap();
        assert_ne!(id, second);
        press(&mut app, VK_PRIOR, 2);
        assert_eq!(app.tabs.active(), Some(id));
        press(&mut app, VK_NEXT, 2);
        assert_eq!(app.tabs.active(), Some(second));
        press(&mut app, b'W' as u16, 3);
        assert_eq!(app.tabs.active(), Some(second));
        app.draw().unwrap();
        press(&mut app, VK_RETURN, 0);
        assert_eq!(app.tabs.active(), Some(id));
        assert_eq!(app.tabs.ids().count(), 1);
        assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
        app.close_all();
        app.finish_shutdown().unwrap();
    }
}

#[test]
#[ignore = "需要 MSYS2 Fish，設定 PTYRA_TEST_FISH 指向 fish.exe"]
fn windows_keyboard_native_msys_fish() {
    let _keyboard = KeyboardState::save();
    let fish = std::env::var_os("PTYRA_TEST_FISH").unwrap();
    // 分開驗證預設協商，以及重現 Ctrl+E 問題嘅 Kitty 模式。
    for prefix in ["", r"\e[>1u"] {
        let mut app = Runtime::new(Config::default()).unwrap();
        let id = app
        .spawn(
            &fish,
            &[
                "--no-config".into(),
                "--interactive".into(),
                "-C".into(),
                format!("set -g fish_history ''; function fish_prompt; printf '{prefix}ptyra-ready'; end")
                    .into(),
            ],
        )
        .unwrap();
        let hwnd = app.window.native_window().live_hwnd().unwrap();
        // 只向本測試擁有嘅隱藏視窗同步傳送合成焦點事件。
        unsafe {
            SendMessageW(hwnd, WM_SETFOCUS, 0, 0);
        }
        until(&mut app, |app| text(app, id).contains("ptyra-ready"));
        if !prefix.is_empty() {
            assert!(
                !app.tabs
                    .get(id)
                    .unwrap()
                    .terminal()
                    .keyboard_flags()
                    .unwrap()
                    .is_empty()
            );
        }
        type_keys(&mut app, "echo ptyra-fish-");
        press(&mut app, VK_LEFT, 0);
        press(&mut app, VK_E, 2);
        type_keys(&mut app, "ok");
        until(&mut app, |app| {
            text(app, id).contains("ptyra-fish-ok") || text(app, id).contains("[101;5u")
        });
        let correct = text(&app, id).contains("ptyra-fish-ok");
        app.close_all();
        app.finish_shutdown().unwrap();
        assert!(correct, "Ctrl+E 未移到行尾");
    }
}

#[test]
#[ignore = "需要 MSYS2 Bash，設定 PTYRA_TEST_BASH 指向 bash.exe"]
fn windows_keyboard_native_msys_probe() {
    let mut app = Runtime::new(Config::default()).unwrap();
    let bash = std::env::var_os("PTYRA_TEST_BASH").unwrap();
    let probe = r#"/usr/bin/stty raw -echo
        printf '\033[>1uREADY'
        IFS= read -r -d Z -t 3 sample
        printf %s "$sample" | /usr/bin/od -An -tx1
        printf FINISHED
        /usr/bin/sleep 3"#;
    let id = app
        .spawn(
            &bash,
            &[
                "--noprofile".into(),
                "--norc".into(),
                "-c".into(),
                probe.into(),
            ],
        )
        .unwrap();
    until(&mut app, |app| text(app, id).contains("READY"));
    assert!(
        !app.tabs
            .get(id)
            .unwrap()
            .terminal()
            .keyboard_flags()
            .unwrap()
            .is_empty()
    );
    let _keyboard = KeyboardState::save();
    let hwnd = app.window.native_window().live_hwnd().unwrap();
    // 只向本測試擁有嘅隱藏視窗傳送焦點事件。
    unsafe {
        SendMessageW(hwnd, WM_SETFOCUS, 0, 0);
    }
    app.pump().unwrap();
    press(&mut app, VK_E, 2);
    app.tabs
        .get_mut(id)
        .unwrap()
        .pty_mut()
        .unwrap()
        .enqueue_write(b"Z")
        .unwrap();
    until(&mut app, |app| text(app, id).contains("FINISHED"));
    assert!(text(&app, id).contains("1b 5b 31 30 31 3b 35 75"));
    app.close_all();
    app.finish_shutdown().unwrap();
}

#[test]
#[ignore = "requires installed MSYS2 Bash; set PTYRA_TEST_BASH to its absolute path"]
fn windows_keyboard_native_msys_bash() {
    let _keyboard = KeyboardState::save();
    let bash = std::env::var_os("PTYRA_TEST_BASH").expect("PTYRA_TEST_BASH is required");
    let mut app = Runtime::new(Config::default()).unwrap();
    let id = app.spawn(&bash, &["--login".into()]).unwrap();
    let hwnd = app.window.native_window().live_hwnd().unwrap();
    until(&mut app, |app| {
        text(app, id).chars().any(|ch| !ch.is_whitespace())
    });
    // SAFETY: fixture-owned hidden window; no foreground input is injected.
    unsafe {
        SendMessageW(hwnd, WM_SETFOCUS, 0, 0);
    }
    app.pump().unwrap();
    type_keys(&mut app, "printf '%s%s\\n' ptyra-bash- okX");
    press(&mut app, VK_BACK, 0);
    press(&mut app, VK_RETURN, 0);
    until(&mut app, |app| text(app, id).contains("ptyra-bash-ok"));
    app.close_all();
    app.finish_shutdown().unwrap();
    assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
}

#[test]
fn windows_keyboard_background_exit_preserves_held_key() {
    use crate::{
        ime::key::KeyOwner,
        input::windows::{Event, Key, Kind},
        keymap::KeyState,
    };
    let mut app = Runtime::new(Config::default()).unwrap();
    let foreground = app.new_tab().unwrap();
    let background = app.new_tab().unwrap();
    app.activate_tab(foreground);
    let hwnd = app.window.native_window().live_hwnd().unwrap();
    // SAFETY: synthetic focus only affects this fixture-owned hidden window model.
    unsafe {
        SendMessageW(hwnd, WM_SETFOCUS, 0, 0);
    }
    app.pump().unwrap();
    let input = |app: &Runtime, state| {
        Event::new(
            &app.window.native_window().keyboard_focus(),
            Kind::Key(Key {
                code: 30,
                symbol: b'a' as u32,
                base: b'a' as u32,
                modifiers: Default::default(),
                num_lock: false,
                state,
                repeats: 1,
                text: Some(vec![b'a' as u16]),
                owner: KeyOwner::Terminal,
            }),
        )
        .unwrap()
    };
    app.keyboard_event(input(&app, KeyState::Pressed));
    let pending = app
        .tabs
        .get(foreground)
        .unwrap()
        .pty()
        .unwrap()
        .pending_write_bytes();
    assert_eq!(pending, 1);
    app.close_tab(background);
    app.keyboard_event(input(&app, KeyState::Repeated));
    assert_eq!(
        app.tabs
            .get(foreground)
            .unwrap()
            .pty()
            .unwrap()
            .pending_write_bytes(),
        pending + 1
    );
    app.close_all();
    app.finish_shutdown().unwrap();
}

#[test]
fn pane_close_prompt_native_last_shell() {
    let _keyboard = KeyboardState::save();
    let mut app = Runtime::new(Config::default()).unwrap();
    let id = app.new_tab().unwrap();
    let hwnd = app.window.native_window().live_hwnd().unwrap();
    // 安全邊界只限測試執行緒建立嘅隱藏 HWND。
    unsafe {
        SendMessageW(hwnd, WM_SETFOCUS, 0, 0);
    }
    app.pump().unwrap();
    press(&mut app, VK_W, 3);
    press(&mut app, VK_RETURN, 0);
    assert!(app.close_prompt.is_some());
    press(&mut app, VK_ESCAPE, 0);
    assert!(app.close_prompt.is_none());
    assert_eq!(app.tabs.active(), Some(id));
    press(&mut app, VK_W, 3);
    app.draw().unwrap();
    press(&mut app, VK_W, 3);
    press(&mut app, VK_T, 3);
    assert_eq!(app.tabs.ids().count(), 1);
    press(&mut app, VK_RETURN, 0);
    assert!(app.tabs.active().is_none());
    app.finish_shutdown().unwrap();
}

#[test]
fn pane_split_native_conpty_keyboard_and_geometry() {
    let _keyboard = KeyboardState::save();
    let mut config = Config::default();
    let fish = std::env::var("PTYRA_TEST_FISH").ok();
    if let Some(program) = fish.clone() {
        config.windows_pty = crate::config::WindowsPty::Conpty;
        config.shell = Some(crate::config::shell::Shell {
            program,
            args: vec![
                "--no-config".into(),
                "--interactive".into(),
                "-C".into(),
                "set -g fish_history ''; function fish_prompt; printf 'ptyra-ready'; end".into(),
            ],
            cwd: None,
        });
    }
    let mut app = Runtime::new(config).unwrap();
    let first = app.new_tab().unwrap();
    let hwnd = app.window.native_window().live_hwnd().unwrap();
    // 同步合成訊息只發到測試執行緒擁有嘅隱藏視窗。
    unsafe {
        SendMessageW(hwnd, WM_SETFOCUS, 0, 0);
    }
    app.pump().unwrap();
    let size = |app: &Runtime, id| app.tabs.get(id).unwrap().pty().unwrap().current_size();
    let full = size(&app, first);
    press(&mut app, VK_H, 5);
    let right = app.tabs.active().unwrap();
    assert_ne!(right, first);
    assert!(size(&app, first).columns < full.columns);
    assert!(size(&app, right).columns < full.columns);
    press(&mut app, VK_V, 5);
    let bottom = app.tabs.active().unwrap();
    assert_ne!(bottom, right);
    assert_eq!(app.tabs.ids().count(), 3);
    assert_eq!(app.tabs.tab_ids().count(), 1);
    assert!(size(&app, right).rows < full.rows);
    assert!(size(&app, bottom).rows < full.rows);
    if fish.is_some() {
        until(&mut app, |app| {
            [first, right, bottom]
                .iter()
                .all(|id| text(app, *id).contains("ptyra-ready"))
        });
    }
    app.draw().unwrap();
    // 直接向 adapter 派送事件，唔會移動系統滑鼠或攔截其他視窗。
    use crate::runtime::pointer_tests::send;
    let layout = app.layout();
    let divider = ((layout.content.0 - 1) / 2) as i32;
    let y = layout.height as i32 + 10;
    let old_width = size(&app, first).columns;
    send(&mut app, WM_LBUTTONDOWN, 0, divider, y);
    send(&mut app, WM_MOUSEMOVE, 0, divider + 64, y);
    send(&mut app, WM_LBUTTONUP, 0, divider + 64, y);
    app.pump().unwrap();
    assert!(app.tabs.divider_drag.is_none());
    assert!(size(&app, first).columns > old_width);
    assert_eq!(size(&app, right).columns, size(&app, bottom).columns);
    assert_eq!(app.tabs.active(), Some(bottom));
    app.draw().unwrap();
    if fish.is_some() {
        type_keys(&mut app, "echo pane-(math 12+34)");
        press(&mut app, VK_RETURN, 0);
    }
    // 扣除一像素分隔線後，餘數撥畀下格。重疊相同先揀上格。
    let adjacent = if app.layout().content.1.is_multiple_of(2) {
        bottom
    } else {
        right
    };
    for (key, mods, id) in [
        (VK_UP, 4, right),
        (VK_DOWN, 4, bottom),
        (VK_LEFT, 4, first),
        (VK_RIGHT, 5, adjacent),
        (VK_DOWN, 4, bottom),
    ] {
        press(&mut app, key, mods);
        assert_eq!(app.tabs.active(), Some(id), "合成方向鍵 {key}");
        assert!(app.menu.is_none());
    }
    if fish.is_some() {
        press(&mut app, VK_UP, 4);
        until(&mut app, |app| text(app, bottom).contains("pane-46"));
        assert!(!text(&app, right).contains("pane-46"));
        press(&mut app, VK_DOWN, 4);
    }
    press(&mut app, VK_W, 3);
    app.draw().unwrap();
    press(&mut app, VK_RETURN, 0);
    assert_eq!(app.tabs.ids().count(), 2);
    assert!(app.tabs.get(bottom).is_none());
    assert_eq!(size(&app, right).rows, full.rows);
    let active = app.tabs.active();
    app.shell = Some(crate::config::shell::Shell {
        program: std::env::current_exe()
            .unwrap()
            .join("invalid.exe")
            .to_string_lossy()
            .into_owned(),
        args: vec![],
        cwd: None,
    });
    press(&mut app, VK_H, 5);
    assert_eq!(app.notice, Some(notice::Notice::SplitRejected));
    assert_eq!(app.tabs.active(), active);
    assert_eq!(app.tabs.ids().count(), 2);
    // 測試期間無顯示或切換至互動桌面。
    assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
    app.close_all();
    app.finish_shutdown().unwrap();
}

#[test]
#[ignore = "需要本機 MSYS2 Fish"]
fn windows_pty_selection_native_menu_and_split() {
    use crate::config::WindowsPty::*;
    use crate::runtime::pointer_tests::send;
    let _keyboard = KeyboardState::save();
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("測試 目錄");
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = Runtime::new(Config {
        msys2: Some(crate::config::shell::Shell {
            program: std::env::var("PTYRA_TEST_FISH").unwrap(),
            args: vec![
                "--no-config".into(),
                "-c".into(),
                "pwd; read -l wait".into(),
            ],
            cwd: Some(dir.to_str().unwrap().to_owned()),
        }),
        ..Default::default()
    })
    .unwrap();
    let first = app.new_tab().unwrap();
    send(&mut app, WM_SETFOCUS, 0, 0, 0);
    app.draw().unwrap();
    let y = app.layout().height as i32 + 4;
    let h = app.raster.ui_cell().1 as i32;
    send(&mut app, WM_RBUTTONDOWN, 2, 4, y);
    send(&mut app, WM_RBUTTONUP, 0, 4, y);
    assert!(app.menu.is_some());
    send(&mut app, WM_LBUTTONDOWN, 1, 8, y + 5 * h + 1);
    assert_eq!(app.active_backend(), Msys2, "{:?}", app.notice);
    let fish = app.tabs.active().unwrap();
    until(&mut app, |app| text(app, fish).contains("測試 目錄"));
    press(&mut app, VK_H, 5);
    assert_ne!(app.tabs.active(), Some(fish));
    assert_eq!(app.active_backend(), Msys2);
    press(&mut app, VK_T, 3);
    assert_eq!(app.active_backend(), Conpty);
    assert_eq!(app.tabs.tab_ids().count(), 3);
    assert!(!app.tabs.get(first).unwrap().pty().unwrap().is_msys());
    app.close_all();
    app.finish_shutdown().unwrap();
    std::fs::remove_dir(dir).unwrap();
}
