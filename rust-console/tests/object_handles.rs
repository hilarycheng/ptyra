#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use rust_console::probe;
use std::{
    fs::OpenOptions,
    io::{self, Read, Seek, SeekFrom},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{
        DUPLICATE_SAME_ACCESS, DuplicateHandle, ERROR_ACCESS_DENIED, ERROR_INVALID_FUNCTION,
        ERROR_INVALID_HANDLE, GENERIC_READ, GENERIC_WRITE, GetHandleInformation, HANDLE,
        HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
    },
    Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_TEMPORARY, FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType, OPEN_EXISTING, ReadFile,
        WriteFile,
    },
    System::{
        Console::{
            GetConsoleMode, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
            SetStdHandle, WriteConsoleW,
        },
        Pipes::CreatePipe,
        Threading::GetCurrentProcess,
    },
};

const MARKER: &[u8] = b"TASK-256 redirect\r\n";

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

// SAFETY: caller 只傳入剛建立、未轉移 ownership、可 CloseHandle 嘅 handle。
unsafe fn owned(handle: HANDLE, stage: &str) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        let error = io::Error::last_os_error();
        return Err(io::Error::new(error.kind(), format!("{stage}: {error}")));
    }
    // SAFETY: ownership 由 caller 保證；成功後只由 OwnedHandle 關閉。
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn open_console(name: &str, access: u32) -> io::Result<OwnedHandle> {
    let name: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: 固定 console 名稱以 NUL 結尾；新 handle 即時交 OwnedHandle。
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
            "open console object",
        )
    }
}

fn mode(handle: HANDLE, expected: u32, stage: &str) -> io::Result<()> {
    let mut actual = 0;
    // SAFETY: handle 只借用；API 只寫本地 DWORD，無轉移 ownership。
    succeeded(unsafe { GetConsoleMode(handle, &mut actual) }, stage)?;
    require(actual == expected, &format!("{stage}: mode={actual}"))
}

fn duplicate(handle: HANDLE, access: u32, options: u32) -> io::Result<OwnedHandle> {
    let mut copy = null_mut();
    // SAFETY: 只複製本 fixture process 嘅 live handle，新 handle 即時接管。
    unsafe {
        let process = GetCurrentProcess();
        succeeded(
            DuplicateHandle(process, handle, process, &mut copy, access, 0, options),
            "duplicate console object",
        )?;
        owned(copy, "adopt duplicate")
    }
}

fn deny_write(handle: HANDLE, expected: u32, stage: &str) -> io::Result<()> {
    let text = [b'X' as u16];
    let mut written = 0;
    // SAFETY: 同步 API 只讀本地 UTF-16 buffer，輸出 DWORD 仍 live。
    fails_with(
        unsafe { WriteConsoleW(handle, text.as_ptr().cast(), 1, &mut written, null()) },
        expected,
        stage,
    )
}

struct RestoreStdout(Option<HANDLE>);
impl RestoreStdout {
    fn restore(&mut self) -> io::Result<()> {
        if let Some(original) = self.0 {
            // SAFETY: 還原同一受控 child 嘅借用標準 handle。
            succeeded(
                unsafe { SetStdHandle(STD_OUTPUT_HANDLE, original) },
                "restore stdout",
            )?;
            self.0 = None;
        }
        Ok(())
    }
}
impl Drop for RestoreStdout {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

fn redirect_stdout(handle: HANDLE, kind: u32) -> io::Result<()> {
    // SAFETY: 只改本次隔離 child 嘅 stdout；guard 保證錯誤路徑亦嘗試還原。
    let mut restore = unsafe { RestoreStdout(Some(GetStdHandle(STD_OUTPUT_HANDLE))) };
    succeeded(
        unsafe { SetStdHandle(STD_OUTPUT_HANDLE, handle) },
        "redirect stdout",
    )?;
    // SAFETY: 被借用 handle 喺本函數返回前維持 live。
    let standard = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    require(
        standard == handle,
        "redirect must preserve standard handle identity",
    )?;
    require(
        unsafe { GetFileType(standard) } == kind,
        "redirect file type",
    )?;
    let mut value = 0;
    fails_with(
        unsafe { GetConsoleMode(standard, &mut value) },
        ERROR_INVALID_HANDLE,
        "redirect GetConsoleMode",
    )?;
    deny_write(
        standard,
        if kind == FILE_TYPE_PIPE {
            ERROR_INVALID_FUNCTION
        } else {
            ERROR_INVALID_HANDLE
        },
        "redirect WriteConsoleW",
    )?;
    let mut written = 0;
    // SAFETY: 同步寫入固定細 buffer；唔輸出到使用者 terminal。
    succeeded(
        unsafe {
            WriteFile(
                standard,
                MARKER.as_ptr(),
                MARKER.len() as u32,
                &mut written,
                null_mut(),
            )
        },
        "redirect WriteFile",
    )?;
    require(written as usize == MARKER.len(), "redirect short write")?;
    let console = open_console("CONOUT$", GENERIC_READ | GENERIC_WRITE)?;
    mode(
        console.as_raw_handle(),
        3,
        "CONOUT$ while stdout redirected",
    )?;
    // SAFETY: 只借用其餘兩個標準 handles，確認 stdout 重導無影響佢哋。
    mode(
        unsafe { GetStdHandle(STD_INPUT_HANDLE) },
        7,
        "stdin after stdout redirect",
    )?;
    mode(
        unsafe { GetStdHandle(STD_ERROR_HANDLE) },
        3,
        "stderr after stdout redirect",
    )?;
    restore.restore()
}

fn exercise_objects() -> io::Result<()> {
    probe::client()?;
    for standard in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        let mut flags = 0;
        // SAFETY: 借用由受控 parent 顯式繼承嘅標準 handle。
        succeeded(
            unsafe { GetHandleInformation(GetStdHandle(standard), &mut flags) },
            "inherited standard handle flags",
        )?;
        require(
            flags & HANDLE_FLAG_INHERIT != 0,
            "standard handle lost inheritance flag",
        )?;
    }

    let input = open_console("CONIN$", GENERIC_READ | GENERIC_WRITE)?;
    mode(input.as_raw_handle(), 7, "CONIN$ mode")?;
    deny_write(
        input.as_raw_handle(),
        ERROR_INVALID_HANDLE,
        "input is not output",
    )?;
    let output = open_console("CONOUT$", GENERIC_READ | GENERIC_WRITE)?;
    mode(output.as_raw_handle(), 3, "CONOUT$ mode")?;
    let same = duplicate(output.as_raw_handle(), 0, DUPLICATE_SAME_ACCESS)?;
    let read = duplicate(output.as_raw_handle(), GENERIC_READ, 0)?;
    drop(output);
    mode(same.as_raw_handle(), 3, "duplicate survives original close")?;
    mode(read.as_raw_handle(), 3, "duplicate requested read access")?;
    let text = [b'X' as u16];
    let mut written = 0;
    // Microsoft ConPTY 實測：duplicate 共用原 Console object 嘅存取權。
    // SAFETY: 同步 API 只讀本地 UTF-16 buffer；duplicate 仍由 OwnedHandle 持有。
    succeeded(
        unsafe {
            WriteConsoleW(
                read.as_raw_handle(),
                text.as_ptr().cast(),
                1,
                &mut written,
                null(),
            )
        },
        "duplicate preserves console object write access",
    )?;
    require(written == 1, "duplicate short write")?;

    let readonly = open_console("CONOUT$", GENERIC_READ)?;
    mode(readonly.as_raw_handle(), 3, "readonly output mode")?;
    deny_write(
        readonly.as_raw_handle(),
        ERROR_ACCESS_DENIED,
        "readonly output write",
    )?;
    let readonly_copy = duplicate(readonly.as_raw_handle(), 0, DUPLICATE_SAME_ACCESS)?;
    drop(readonly);
    mode(
        readonly_copy.as_raw_handle(),
        3,
        "readonly duplicate survives close",
    )?;
    deny_write(
        readonly_copy.as_raw_handle(),
        ERROR_ACCESS_DENIED,
        "readonly duplicate preserves denied write",
    )?;
    let writeonly = open_console("CONOUT$", GENERIC_WRITE)?;
    let mut value = 0;
    // SAFETY: 借用 live write-only handle，確認 access boundary。
    fails_with(
        unsafe { GetConsoleMode(writeonly.as_raw_handle(), &mut value) },
        ERROR_ACCESS_DENIED,
        "writeonly output GetConsoleMode",
    )?;

    let name: Vec<_> = "CONOUT$".encode_utf16().chain(Some(0)).collect();
    // Microsoft ConPTY 實測 share=0 仍可開啟；ConDrv 傳給 host 嘅 share 為 3。
    // SAFETY: 固定 NUL 結尾名稱；成功 handle 即時交 OwnedHandle。
    let shared = unsafe {
        owned(
            CreateFileW(
                name.as_ptr(),
                GENERIC_READ,
                0,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            ),
            "console open with share zero",
        )?
    };
    mode(shared.as_raw_handle(), 3, "console share zero mode")?;

    let closed = open_console("CONOUT$", GENERIC_READ)?;
    let stale = closed.as_raw_handle();
    drop(closed);
    // SAFETY: 故意使用已關閉嘅值；GetConsoleMode 只應返回無效 handle，唔作解參考。
    fails_with(
        unsafe { GetConsoleMode(stale, &mut value) },
        ERROR_INVALID_HANDLE,
        "closed console handle",
    )?;

    let (mut pipe_read, mut pipe_write) = (null_mut(), null_mut());
    // SAFETY: 建立非繼承匿名 pipe；成功後兩端立即各自交 OwnedHandle。
    succeeded(
        unsafe { CreatePipe(&mut pipe_read, &mut pipe_write, null(), 0) },
        "create redirect pipe",
    )?;
    let pipe_read = unsafe { owned(pipe_read, "adopt pipe read")? };
    let pipe_write = unsafe { owned(pipe_write, "adopt pipe write")? };
    redirect_stdout(pipe_write.as_raw_handle(), FILE_TYPE_PIPE)?;
    let mut bytes = [0; MARKER.len()];
    let mut count = 0;
    // SAFETY: 上一步已同步寫入固定大小；只讀同一 owned pipe 至有界本地 buffer。
    succeeded(
        unsafe {
            ReadFile(
                pipe_read.as_raw_handle(),
                bytes.as_mut_ptr(),
                bytes.len() as u32,
                &mut count,
                null_mut(),
            )
        },
        "read redirected pipe",
    )?;
    require(
        count as usize == MARKER.len() && bytes == MARKER,
        "redirect pipe bytes",
    )?;

    let path = std::env::temp_dir().join(format!("ptyra-task-256-{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .custom_flags(FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_DELETE_ON_CLOSE)
        .open(path)
        .map_err(|error| io::Error::new(error.kind(), format!("create redirect file: {error}")))?;
    redirect_stdout(file.as_raw_handle(), FILE_TYPE_DISK)?;
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut bytes)?;
    require(bytes == MARKER, "redirect file bytes")?;
    probe::client()
}

#[test]
fn windows_rust_console_object_handles_and_redirects() {
    let report = probe::run(&[
        "--exact",
        "windows_rust_console_object_child",
        "--ignored",
        "--nocapture",
        "--color",
        "never",
    ])
    .unwrap();
    let diagnostic =
        std::env::temp_dir().join(format!("ptyra-task256-error-{}.txt", report.client_pid));
    report.verify(std::process::id()).unwrap_or_else(|error| {
        panic!(
            "{error}; {report:?}; {}",
            std::fs::read_to_string(diagnostic).unwrap_or_default()
        )
    });
}

#[test]
#[ignore = "只由 controller 在隔離 Console child 執行"]
fn windows_rust_console_object_child() {
    if let Err(error) = exercise_objects() {
        use std::io::Write;
        let path =
            std::env::temp_dir().join(format!("ptyra-task256-error-{}.txt", std::process::id()));
        // 只保存固定 fixture 嘅錯誤 metadata；create_new 避免覆寫其他檔案。
        if let Ok(mut file) = OpenOptions::new().write(true).create_new(true).open(path) {
            let _ = writeln!(file, "{error}");
        }
        panic!("{error}");
    }
}
