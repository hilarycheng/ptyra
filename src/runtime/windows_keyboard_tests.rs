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
        assert_eq!(app.tabs.active(), Some(id));
        assert_eq!(app.tabs.ids().count(), 1);
        assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
        app.close_all();
        app.finish_shutdown().unwrap();
    }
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
