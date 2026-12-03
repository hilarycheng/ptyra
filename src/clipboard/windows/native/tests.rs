use super::*;
use crate::{TabId, WindowId, window::WindowSize};
use std::ptr::null;
use windows_sys::Win32::System::{
    DataExchange::GetClipboardData, StationsAndDesktops::*, Threading::GetCurrentThreadId,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    WINSTA_ACCESSCLIPBOARD, WINSTA_ACCESSGLOBALATOMS, WINSTA_CREATEDESKTOP, WINSTA_READATTRIBUTES,
};

#[test]
fn windows_clipboard_native_headless() {
    const CHILD: &str = "PTYRA_CLIPBOARD_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "clipboard::windows::native::tests::windows_clipboard_native_headless",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    // SAFETY: isolated child process and private station/desktop. Never touches
    // WinSta0's clipboard; process exit also reclaims handles after test panic.
    unsafe {
        let previous_station = GetProcessWindowStation();
        let previous_desktop = GetThreadDesktop(GetCurrentThreadId());
        let name: Vec<u16> = format!("Ptyra.Clipboard.{}\0", std::process::id())
            .encode_utf16()
            .collect();
        let station = CreateWindowStationW(
            name.as_ptr(),
            0,
            (WINSTA_ACCESSCLIPBOARD
                | WINSTA_ACCESSGLOBALATOMS
                | WINSTA_CREATEDESKTOP
                | WINSTA_READATTRIBUTES) as u32,
            null(),
        );
        assert!(!station.is_null(), "{}", std::io::Error::last_os_error());
        assert_ne!(SetProcessWindowStation(station), 0);
        let desktop = CreateDesktopW(
            name.as_ptr(),
            null(),
            null(),
            0,
            DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS,
            null(),
        );
        assert!(!desktop.is_null());
        assert_ne!(SetThreadDesktop(desktop), 0);
        {
            let window =
                NativeWindow::new(WindowId(1), TabId(1), WindowSize::new(80, 60).unwrap()).unwrap();
            let mut clipboard = Clipboard::new(&window);
            let text = " 繁體\t😀\r\n原有\n ";
            assert_eq!(
                super::super::publish(Some(text), 1024, &mut clipboard),
                Ok(true)
            );
            assert_eq!(
                super::super::read::receive(1024, &mut clipboard).unwrap(),
                text
            );
            assert_eq!(super::super::publish(None, 1024, &mut clipboard), Ok(false));
            assert_eq!(
                super::super::publish(Some("a\0b"), 1024, &mut clipboard),
                Err(Error::InvalidText)
            );
            clipboard.open().unwrap();
            let handle = GetClipboardData(13);
            assert!(!handle.is_null());
            let pointer = GlobalLock(handle).cast::<u16>();
            assert!(!pointer.is_null());
            let expected: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
            assert_eq!(
                std::slice::from_raw_parts(pointer, expected.len()),
                expected
            );
            GlobalUnlock(handle);
            clipboard.close().unwrap();
            let mut bad = clipboard.allocate(&[0xd800, 0]).unwrap();
            clipboard.open().unwrap();
            clipboard.empty().unwrap();
            clipboard.set(&mut bad).unwrap();
            clipboard.close().unwrap();
            assert_eq!(
                super::super::read::receive(1024, &mut clipboard),
                Err(Error::InvalidText)
            );
        }
        assert_ne!(SetThreadDesktop(previous_desktop), 0);
        assert_ne!(SetProcessWindowStation(previous_station), 0);
        assert_ne!(CloseDesktop(desktop), 0);
        assert_ne!(CloseWindowStation(station), 0);
    }
}
