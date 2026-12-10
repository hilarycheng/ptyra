#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use rust_console::probe;
use std::{
    fs::OpenOptions,
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{
        DUPLICATE_SAME_ACCESS, DuplicateHandle, ERROR_ACCESS_DENIED, ERROR_INVALID_HANDLE,
        ERROR_INVALID_PARAMETER, ERROR_SHARING_VIOLATION, GENERIC_READ, GENERIC_WRITE, HANDLE,
        INVALID_HANDLE_VALUE,
    },
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::{
        Console::{
            CONSOLE_TEXTMODE_BUFFER, CreateConsoleScreenBuffer, GetConsoleMode, GetStdHandle,
            STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleActiveScreenBuffer,
        },
        Threading::GetCurrentProcess,
    },
};

fn require(condition: bool, stage: &str) -> io::Result<()> {
    if condition {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::InvalidData, stage))
    }
}

fn succeeded(result: i32, stage: &str) -> io::Result<()> {
    if result != 0 {
        Ok(())
    } else {
        let error = io::Error::last_os_error();
        Err(io::Error::new(error.kind(), format!("{stage}: {error}")))
    }
}

fn fails_with(result: i32, expected: u32, stage: &str) -> io::Result<()> {
    let error = io::Error::last_os_error();
    require(
        result == 0 && error.raw_os_error() == Some(expected as i32),
        &format!("{stage}: result={result}, error={error}, expected={expected}"),
    )
}

// SAFETY: caller 只傳入剛建立、未轉移 ownership 嘅可關閉 handle。
unsafe fn owned(handle: HANDLE, stage: &str) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        let error = io::Error::last_os_error();
        return Err(io::Error::new(error.kind(), format!("{stage}: {error}")));
    }
    // SAFETY: 成功後由 OwnedHandle 獨佔關閉責任。
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn create_screen(access: u32, share: u32) -> io::Result<OwnedHandle> {
    // SAFETY: 固定 text-mode 參數，無借用外部 buffer；新 handle 即時接管。
    unsafe {
        owned(
            CreateConsoleScreenBuffer(access, share, null(), CONSOLE_TEXTMODE_BUFFER, null()),
            "create screen buffer",
        )
    }
}

fn open_active(access: u32) -> io::Result<OwnedHandle> {
    let name: Vec<_> = "CONOUT$".encode_utf16().chain(Some(0)).collect();
    // SAFETY: 固定 NUL 結尾名稱；新 handle 即時交 OwnedHandle。
    unsafe {
        owned(
            CreateFileW(
                name.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            ),
            "open active output",
        )
    }
}

fn sharing_denied(access: u32, stage: &str) -> io::Result<()> {
    let name: Vec<_> = "CONOUT$".encode_utf16().chain(Some(0)).collect();
    // SAFETY: 固定名稱；成功時仍接管 handle，失敗則只檢查 OS metadata。
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    if handle != INVALID_HANDLE_VALUE && !handle.is_null() {
        // SAFETY: 此 handle 剛建立，未轉移 ownership。
        drop(unsafe { owned(handle, stage)? });
        return Err(io::Error::new(io::ErrorKind::InvalidData, stage));
    }
    fails_with(0, ERROR_SHARING_VIOLATION, stage)
}

fn duplicate(handle: HANDLE) -> io::Result<OwnedHandle> {
    let mut copy = null_mut();
    // SAFETY: 同 process 複製 live handle；新 handle 即時接管。
    unsafe {
        let process = GetCurrentProcess();
        succeeded(
            DuplicateHandle(
                process,
                handle,
                process,
                &mut copy,
                0,
                0,
                DUPLICATE_SAME_ACCESS,
            ),
            "duplicate screen buffer",
        )?;
        owned(copy, "adopt screen duplicate")
    }
}

fn exercise_buffers() -> io::Result<()> {
    probe::client()?;
    // SAFETY: 只借用受控 child 已繼承嘅標準 handles，唔改 process 標準串流。
    let original = unsafe {
        [
            GetStdHandle(STD_INPUT_HANDLE),
            GetStdHandle(STD_OUTPUT_HANDLE),
            GetStdHandle(STD_ERROR_HANDLE),
        ]
    };

    let readonly = create_screen(GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE)?;
    // SAFETY: readonly handle 維持 live；驗證切換所需寫入權限。
    fails_with(
        unsafe { SetConsoleActiveScreenBuffer(readonly.as_raw_handle()) },
        ERROR_ACCESS_DENIED,
        "readonly screen cannot activate",
    )?;
    drop(readonly);
    // SAFETY: input handle 只借用；預期 API 拒絕錯誤 object kind。
    fails_with(
        unsafe { SetConsoleActiveScreenBuffer(original[0]) },
        ERROR_INVALID_HANDLE,
        "input cannot activate",
    )?;
    let closed = create_screen(GENERIC_READ | GENERIC_WRITE, 0)?;
    let stale = closed.as_raw_handle();
    drop(closed);
    // SAFETY: 刻意傳入剛關閉嘅 handle 值；唔解參考，亦無建立其他 handle。
    fails_with(
        unsafe { SetConsoleActiveScreenBuffer(stale) },
        ERROR_INVALID_HANDLE,
        "closed screen cannot activate",
    )?;

    // flags=2／NULL 在 Microsoft ConPTY 亦 AV；用實測回 OS87 嘅 flags=4 驗原生拒絕。
    // SAFETY: 固定非 text-mode flag；如 API 意外成功仍即時接管 handle。
    let invalid =
        unsafe { CreateConsoleScreenBuffer(GENERIC_READ | GENERIC_WRITE, 0, null(), 4, null()) };
    if invalid != INVALID_HANDLE_VALUE && !invalid.is_null() {
        // SAFETY: API 剛建立嘅唯一 owned handle。
        drop(unsafe { owned(invalid, "invalid screen flags")? });
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid screen flags accepted",
        ));
    }
    fails_with(0, ERROR_INVALID_PARAMETER, "invalid screen flags")?;

    let first = create_screen(GENERIC_READ | GENERIC_WRITE, 0)?;
    drop(open_active(GENERIC_READ | GENERIC_WRITE)?);
    // SAFETY: live output handle；只改隔離 Console 嘅 active buffer。
    succeeded(
        unsafe { SetConsoleActiveScreenBuffer(first.as_raw_handle()) },
        "activate first screen",
    )?;
    sharing_denied(GENERIC_READ, "first screen must be active")?;
    let copy = duplicate(first.as_raw_handle())?;
    drop(first);
    sharing_denied(GENERIC_READ, "duplicate keeps active screen alive")?;
    let mut mode = 0;
    // SAFETY: duplicate 仍由 OwnedHandle 持有，本地 DWORD 可寫。
    succeeded(
        unsafe { GetConsoleMode(copy.as_raw_handle(), &mut mode) },
        "duplicate screen mode",
    )?;
    require(mode == 3, "screen output mode")?;

    let second = create_screen(GENERIC_WRITE, FILE_SHARE_READ)?;
    sharing_denied(
        GENERIC_READ,
        "creating another screen preserves active screen",
    )?;
    drop(copy);
    // upstream 將新 buffer 插到列表開頭；active 最後 handle 關閉後選列表首項。
    drop(open_active(GENERIC_READ)?);
    sharing_denied(
        GENERIC_READ | GENERIC_WRITE,
        "closing active screen selects remaining screen",
    )?;
    drop(second);
    drop(open_active(GENERIC_READ | GENERIC_WRITE)?);

    for (index, standard) in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
        .into_iter()
        .enumerate()
    {
        // SAFETY: 只借用標準 handles，確認 active buffer 切換無改標準串流值。
        require(
            unsafe { GetStdHandle(standard) } == original[index],
            "screen selection changed standard handle",
        )?;
    }
    probe::client()
}

#[test]
fn windows_rust_console_screen_buffer_lifecycle() {
    let report = probe::run(&[
        "--exact",
        "windows_rust_console_screen_buffer_child",
        "--ignored",
        "--nocapture",
        "--color",
        "never",
    ])
    .unwrap();
    let diagnostic =
        std::env::temp_dir().join(format!("ptyra-task257-error-{}.txt", report.client_pid));
    report.verify(std::process::id()).unwrap_or_else(|error| {
        panic!(
            "{error}; {report:?}; {}",
            std::fs::read_to_string(diagnostic).unwrap_or_default()
        )
    });
}

#[test]
#[ignore = "只由 controller 在隔離 Console child 執行"]
fn windows_rust_console_screen_buffer_child() {
    if let Err(error) = exercise_buffers() {
        use std::io::Write;
        let path =
            std::env::temp_dir().join(format!("ptyra-task257-error-{}.txt", std::process::id()));
        // 只保存固定 fixture 錯誤 metadata；create_new 避免覆寫其他檔案。
        if let Ok(mut file) = OpenOptions::new().write(true).create_new(true).open(path) {
            let _ = writeln!(file, "{error}");
        }
        panic!("{error}");
    }
}
