//! TASK-251：只驗證固定 x64 ConDrv ABI；唔提供完整 Console 行為。
//! ABI 來源：Microsoft Terminal f88b209f1e57e1d8ca35977260c3cddacccaeb31，授權見 ../../LICENSE.upstream。
use std::{
    cell::Cell,
    ffi::c_void,
    io,
    mem::{size_of, size_of_val},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_IO_PENDING, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    System::{
        Console::{GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
        IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED},
        Threading::{
            CREATE_SUSPENDED, CreateEventW, CreateProcessW, DeleteProcThreadAttributeList,
            EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcessId, GetExitCodeProcess,
            InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
            PROCESS_INFORMATION, ResetEvent, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW,
            TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
        },
    },
};

const READ_IO: u32 = 0x500006;
const COMPLETE_IO: u32 = 0x50000b;
const READ_INPUT: u32 = 0x50000f;
const SET_SERVER_INFO: u32 = 0x50001f;
const PROCESS_TOKEN: usize = 1;
const INPUT_TOKEN: usize = 2;
const OUTPUT_TOKEN: usize = 3;
const INPUT_MODE: u32 = 7;
const OUTPUT_MODE: u32 = 3;
const MAX_PAYLOAD: u32 = 65536;

// ABI 來自固定上游 dep/Console/condrv.h；所有 token 都係整數，唔係 client pointers。
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct IoStatus {
    status: usize,
    information: usize,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Descriptor {
    id: u64,
    process: usize,
    object: usize,
    function: u32,
    input: u32,
    output: u32,
    reserved: u32,
}
#[repr(C)]
#[derive(Default)]
struct Buffer {
    data: *mut c_void,
    size: u32,
    offset: u32,
}
#[repr(C)]
#[derive(Default)]
struct Complete {
    id: u64,
    status: IoStatus,
    write: Buffer,
}
#[repr(C)]
struct Operation {
    id: u64,
    buffer: Buffer,
}
#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *mut u16,
}
#[repr(C)]
struct ObjectAttributes {
    length: u32,
    root: HANDLE,
    name: *mut UnicodeString,
    attributes: u32,
    security: *mut c_void,
    qos: *mut c_void,
}
const _: () = {
    assert!(size_of::<Descriptor>() == 40);
    assert!(size_of::<IoStatus>() == 16);
    assert!(size_of::<Buffer>() == 16);
    assert!(size_of::<Complete>() == 40);
    assert!(size_of::<Operation>() == 24);
    assert!(size_of::<ObjectAttributes>() == 48);
};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtOpenFile(
        handle: *mut HANDLE,
        access: u32,
        attributes: *const ObjectAttributes,
        status: *mut IoStatus,
        share: u32,
        options: u32,
    ) -> i32;
    fn RtlNtStatusToDosError(status: i32) -> u32;
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
fn context(error: io::Error, stage: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        error.kind(),
        format!("{stage}: {error}; raw_os_error={:?}", error.raw_os_error()),
    )
}
fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: 只接收成功建立、尚未轉移 ownership 嘅新 handle。
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}
fn open(name: &str, parent: HANDLE, inherit: bool) -> io::Result<OwnedHandle> {
    let mut text: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let mut unicode = UnicodeString {
        length: ((text.len() - 1) * 2) as u16,
        maximum_length: (text.len() * 2) as u16,
        buffer: text.as_mut_ptr(),
    };
    let attributes = ObjectAttributes {
        length: size_of::<ObjectAttributes>() as u32,
        root: parent,
        name: &mut unicode,
        attributes: 0x40 | if inherit { 2 } else { 0 },
        security: null_mut(),
        qos: null_mut(),
    };
    let mut handle = null_mut();
    let mut status = IoStatus::default();
    // SAFETY: 固定有界 UTF-16 名稱及 ABI 結構有效至同步 NtOpenFile 返回。
    let result = unsafe {
        NtOpenFile(
            &mut handle,
            if parent.is_null() {
                0x10000000
            } else {
                0xc0100000
            },
            &attributes,
            &mut status,
            7,
            if parent.is_null() { 0 } else { 0x20 },
        )
    };
    if result < 0 {
        // SAFETY: 純 NTSTATUS 轉換，唔持有任何 pointer。
        return Err(io::Error::from_raw_os_error(
            unsafe { RtlNtStatusToDosError(result) } as i32,
        ));
    }
    owned(handle)
}

struct Driver {
    server: OwnedHandle,
    event: OwnedHandle,
    input_available: OwnedHandle,
    child: Cell<HANDLE>,
    deadline: Instant,
}
impl Driver {
    fn new() -> io::Result<Self> {
        let server = open(r"\Device\ConDrv\Server", null_mut(), false)?;
        // SAFETY: 無名 manual-reset events，無繼承／外部 pointer。
        let event = owned(unsafe { CreateEventW(null(), 1, 0, null()) })?;
        // SAFETY: 同上；保持至 server 關閉之後。
        let input_available = owned(unsafe { CreateEventW(null(), 1, 0, null()) })?;
        let driver = Self {
            server,
            event,
            input_available,
            child: Cell::new(null_mut()),
            deadline: Instant::now() + Duration::from_secs(10),
        };
        let input = driver.input_available.as_raw_handle();
        // SAFETY: CD_IO_SERVER_INFORMATION 只包含一個有效、長存 HANDLE。
        unsafe {
            driver.ioctl(
                SET_SERVER_INFO,
                &input as *const _ as _,
                size_of::<HANDLE>(),
                &mut [],
            )?;
        }
        Ok(driver)
    }

    // SAFETY: caller 保持 input 同其內嵌 buffer 有效至返回；本函數確保 pending IO 已完結。
    unsafe fn ioctl(
        &self,
        code: u32,
        input: *const c_void,
        input_size: usize,
        output: &mut [u8],
    ) -> io::Result<usize> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let handle = self.server.as_raw_handle();
        let event = self.event.as_raw_handle();
        let mut overlapped = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        let mut written = 0;
        // SAFETY: event 屬本次 session；無上一次未完成 IO。
        if unsafe { ResetEvent(event) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: 所有 buffer 大小有界；stack OVERLAPPED 同 buffers 維持至完成／取消確認。
        let result = unsafe {
            DeviceIoControl(
                handle,
                code,
                input,
                input_size as u32,
                output.as_mut_ptr().cast(),
                output.len() as u32,
                &mut written,
                &mut overlapped,
            )
        };
        if result == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                return Err(context(
                    error,
                    format_args!("ConDrv IOCTL {code:#x} submit"),
                ));
            }
            // SAFETY: 等待本次 IO 專用 event，timeout 受 session deadline 限制。
            if unsafe { WaitForSingleObject(event, remaining.as_millis().max(1) as u32) }
                != WAIT_OBJECT_0
            {
                // SAFETY: 取消同一 live handle／OVERLAPPED；仍保留全部 buffer。
                unsafe {
                    CancelIoEx(handle, &overlapped);
                }
                // SAFETY: 有界等取消確認，避免釋放 kernel 仍持有嘅 pointer。
                if unsafe { WaitForSingleObject(event, 2000) } != WAIT_OBJECT_0 {
                    if !self.child.get().is_null() {
                        // SAFETY: 只終止本 probe 擁有嘅 child handle。
                        unsafe {
                            TerminateProcess(self.child.get(), 124);
                        }
                    }
                    // Driver 無法取消時終止隔離 probe，唔帶住 dangling FFI pointers 返回。
                    std::process::abort();
                }
                // SAFETY: event 已完成；取出取消結果後先釋放 stack buffer。
                unsafe {
                    GetOverlappedResult(handle, &overlapped, &mut written, 0);
                }
                return Err(io::ErrorKind::TimedOut.into());
            }
            // SAFETY: event 已完成；所有 pointers 仍有效。
            if unsafe { GetOverlappedResult(handle, &overlapped, &mut written, 0) } == 0 {
                return Err(context(
                    io::Error::last_os_error(),
                    format_args!("ConDrv IOCTL {code:#x} completion"),
                ));
            }
        }
        // METHOD_NEITHER 嘅 byte count 可指向內嵌 buffer；只有 READ_IO 使用頂層 output。
        if code == READ_IO && written as usize > output.len() {
            return Err(invalid(format!(
                "ConDrv IOCTL {code:#x}: written={written}, output={}",
                output.len()
            )));
        }
        Ok(written as usize)
    }

    fn input(&self, descriptor: Descriptor, offset: u32, data: &mut [u8]) -> io::Result<()> {
        let end = offset
            .checked_add(data.len() as u32)
            .ok_or_else(|| invalid("input overflow"))?;
        if end > descriptor.input {
            return Err(invalid("input outside request"));
        }
        let operation = Operation {
            id: descriptor.id,
            buffer: Buffer {
                data: data.as_mut_ptr().cast(),
                size: data.len() as u32,
                offset,
            },
        };
        // SAFETY: operation 只引用已驗證、仍 live 嘅本地 output buffer。
        unsafe {
            self.ioctl(
                READ_INPUT,
                &operation as *const _ as _,
                size_of::<Operation>(),
                &mut [],
            )
        }
        .map_err(|error| {
            context(
                error,
                format_args!(
                    "input function={} id={} offset={} size={}",
                    descriptor.function,
                    descriptor.id,
                    offset,
                    data.len()
                ),
            )
        })?;
        Ok(())
    }

    fn complete(
        &self,
        descriptor: Descriptor,
        status: u32,
        information: usize,
        data: &[u8],
    ) -> io::Result<()> {
        if data.len() > descriptor.output as usize {
            return Err(invalid("reply outside request"));
        }
        let completion = Complete {
            id: descriptor.id,
            status: IoStatus {
                status: status as usize,
                information,
            },
            write: Buffer {
                data: data.as_ptr() as *mut c_void,
                size: data.len() as u32,
                offset: 0,
            },
        };
        // SAFETY: driver 只讀 reply；completion 同 data 維持至完成。
        unsafe {
            self.ioctl(
                COMPLETE_IO,
                &completion as *const _ as _,
                size_of::<Complete>(),
                &mut [],
            )
        }
        .map_err(|error| {
            context(
                error,
                format_args!(
                    "reply function={} id={} status={status:#x} size={}",
                    descriptor.function,
                    descriptor.id,
                    data.len()
                ),
            )
        })?;
        Ok(())
    }
}

struct Attributes(Vec<usize>);
impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: 只會為成功初始化、仍有 backing storage 嘅 attribute list 執行一次。
        unsafe {
            DeleteProcThreadAttributeList(self.0.as_mut_ptr().cast());
        }
    }
}
struct Child {
    process: OwnedHandle,
    thread: OwnedHandle,
    // 上游 winconpty.h：Reference 保持 server pipe 存活，直至 DISCONNECT 已完成。
    _reference: OwnedHandle,
    pid: u32,
    tid: u32,
}
impl Drop for Child {
    fn drop(&mut self) {
        // SAFETY: handles 都由本 probe 嘅 CreateProcessW 返回；唔接觸其他 process。
        unsafe {
            if WaitForSingleObject(self.process.as_raw_handle(), 0) != WAIT_OBJECT_0 {
                TerminateProcess(self.process.as_raw_handle(), 124);
                WaitForSingleObject(self.process.as_raw_handle(), 2000);
            }
        }
    }
}
fn spawn(driver: &Driver, child_args: &[&str]) -> io::Result<Child> {
    let reference = open(r"\Reference", driver.server.as_raw_handle(), false)?;
    let input = open(r"\Input", driver.server.as_raw_handle(), true)?;
    let output = open(r"\Output", driver.server.as_raw_handle(), true)?;
    let handles = [input.as_raw_handle(), output.as_raw_handle()];
    let reference_handle = reference.as_raw_handle();
    let path: Vec<u16> = std::env::current_exe()?
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    if path
        .iter()
        .take(path.len() - 1)
        .any(|&c| c == 0 || c == b'"' as u16)
    {
        return Err(invalid("invalid probe executable path"));
    }
    let mut command = vec![b'"' as u16];
    command.extend_from_slice(&path[..path.len() - 1]);
    command.push(b'"' as u16);
    for arg in child_args {
        if arg.is_empty()
            || !arg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(invalid("probe accepts only internal child arguments"));
        }
        command.push(b' ' as u16);
        command.extend(arg.encode_utf16());
    }
    command.push(0);
    if command.len() > 32767 {
        return Err(invalid("probe command too long"));
    }
    let mut bytes = 0;
    // SAFETY: 第一次只查詢所需大小，唔使用 null list。
    unsafe {
        InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut bytes);
    }
    if bytes == 0 || bytes > 4096 {
        return Err(invalid("attribute list size"));
    }
    let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
    // SAFETY: storage 有足夠大小及 pointer alignment。
    if unsafe { InitializeProcThreadAttributeList(storage.as_mut_ptr().cast(), 2, 0, &mut bytes) }
        == 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut attributes = Attributes(storage);
    let list = attributes.0.as_mut_ptr().cast();
    // SAFETY: list 已初始化；reference 同限定繼承 handles 維持至 CreateProcess 返回。
    unsafe {
        if UpdateProcThreadAttribute(
            list,
            0,
            0x2000a,
            &reference_handle as *const _ as _,
            size_of::<HANDLE>(),
            null_mut(),
            null_mut(),
        ) == 0
            || UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                handles.as_ptr().cast(),
                size_of_val(&handles),
                null_mut(),
                null_mut(),
            ) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = handles[0];
    startup.StartupInfo.hStdOutput = handles[1];
    startup.StartupInfo.hStdError = handles[1];
    startup.lpAttributeList = list;
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: 明確 executable；所有 UTF-16 strings／attributes 有效且 handles 限定繼承。
    if unsafe {
        CreateProcessW(
            path.as_ptr(),
            command.as_mut_ptr(),
            null(),
            null(),
            1,
            CREATE_SUSPENDED | EXTENDED_STARTUPINFO_PRESENT,
            null(),
            null(),
            &startup.StartupInfo,
            &mut process,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreateProcess 成功保證兩個有效、獨立 ownership 嘅 handles。
    let child = unsafe {
        Child {
            process: OwnedHandle::from_raw_handle(process.hProcess),
            thread: OwnedHandle::from_raw_handle(process.hThread),
            _reference: reference,
            pid: process.dwProcessId,
            tid: process.dwThreadId,
        }
    };
    driver.child.set(child.process.as_raw_handle());
    // SAFETY: 只 resume 本 probe 建立嘅 suspended child。
    if unsafe { ResumeThread(child.thread.as_raw_handle()) } == u32::MAX {
        return Err(io::Error::last_os_error());
    }
    Ok(child)
}

pub fn client() -> io::Result<()> {
    for (standard, expected) in [
        (STD_INPUT_HANDLE, INPUT_MODE),
        (STD_OUTPUT_HANDLE, OUTPUT_MODE),
    ] {
        let mut mode = 0;
        // SAFETY: 借用標準 handle；GetConsoleMode 只寫本地 DWORD，唔接管 ownership。
        if unsafe { GetConsoleMode(GetStdHandle(standard), &mut mode) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if mode != expected {
            return Err(invalid("client received unexpected console mode"));
        }
    }
    Ok(())
}

fn validate_request(descriptor: Descriptor, connected: bool) -> io::Result<()> {
    if descriptor.input > MAX_PAYLOAD || descriptor.output > MAX_PAYLOAD || descriptor.reserved != 0
    {
        return Err(invalid("unsupported ConDrv request bounds"));
    }
    if descriptor.function != 1 && (!connected || descriptor.process != PROCESS_TOKEN) {
        return Err(invalid("request has no matching client"));
    }
    Ok(())
}

fn validate_api(descriptor: Descriptor, api: u32, size: u32) -> io::Result<()> {
    match api {
        0x01000000
            if size == 8
                && descriptor.input == 16
                && descriptor.output == 8
                && descriptor.object == 0 =>
        {
            Ok(())
        }
        0x01000001
            if size == 4
                && descriptor.input == 12
                && descriptor.output == 4
                && [INPUT_TOKEN, OUTPUT_TOKEN].contains(&descriptor.object) =>
        {
            Ok(())
        }
        0x01000006
            if size == 8
                && descriptor.input >= 16
                && descriptor.output == 8
                && descriptor.object == OUTPUT_TOKEN =>
        {
            Ok(())
        }
        0x01000008
            if size == 2
                && descriptor.input == 10
                && descriptor.output == 2
                && descriptor.object == 0 =>
        {
            Ok(())
        }
        0x02000007
            if size == 92
                && descriptor.input == 100
                && descriptor.output == 92
                && descriptor.object == OUTPUT_TOKEN =>
        {
            Ok(())
        }
        _ => Err(invalid(format!(
            "unsupported console API/ABI {api:#010x}: size={size}, input={}, output={}, object={}",
            descriptor.input, descriptor.output, descriptor.object
        ))),
    }
}

pub fn run(child_args: &[&str]) -> io::Result<super::Report> {
    let driver = Driver::new()?;
    let child = spawn(&driver, child_args)?;
    let mut report = super::Report {
        // SAFETY: 無參數純 process identity 查詢。
        host_pid: unsafe { GetCurrentProcessId() },
        client_pid: child.pid,
        connected: false,
        mode_calls: 0,
        disconnected: false,
        client_exit: u32::MAX,
    };
    let mut modes_seen = 0u8;
    let mut packet = [0u8; 4096];
    for _ in 0..256 {
        // SAFETY: 固定有界 packet，無輸入／內嵌 pointers。
        let received = unsafe { driver.ioctl(READ_IO, null(), 0, &mut packet) }?;
        if received < size_of::<Descriptor>() {
            return Err(invalid("truncated ConDrv descriptor"));
        }
        // SAFETY: 長度已驗證；Descriptor 只包含整數，允許任意 bit pattern／unaligned source。
        let descriptor = unsafe { std::ptr::read_unaligned(packet.as_ptr().cast::<Descriptor>()) };
        validate_request(descriptor, report.connected)?;
        match descriptor.function {
            1 => {
                if report.connected
                    || descriptor.process != child.pid as usize
                    || descriptor.object != child.tid as usize
                    || descriptor.input != 1340
                    || descriptor.output != 24
                {
                    return Err(invalid("connect identity or ABI mismatch"));
                }
                let mut connect = [0u8; 1340];
                driver.input(descriptor, 0, &mut connect)?;
                for (offset, capacity) in [(34, 522), (558, 256), (816, 522)] {
                    let length =
                        u16::from_le_bytes([connect[offset], connect[offset + 1]]) as usize;
                    if !length.is_multiple_of(2)
                        || length > capacity - 2
                        || connect[offset + 2 + length..offset + 4 + length] != [0, 0]
                    {
                        return Err(invalid("invalid connect string bounds"));
                    }
                }
                let mut reply = [0u8; 24];
                for (chunk, token) in
                    reply
                        .chunks_exact_mut(8)
                        .zip([PROCESS_TOKEN, INPUT_TOKEN, OUTPUT_TOKEN])
                {
                    chunk.copy_from_slice(&token.to_ne_bytes());
                }
                driver.complete(descriptor, 0, reply.len(), &reply)?;
                report.connected = true;
            }
            2 => {
                if descriptor.input != 0 || descriptor.output != 0 {
                    return Err(invalid("disconnect bounds"));
                }
                driver.complete(descriptor, 0, 0, &[])?;
                report.disconnected = true;
                break;
            }
            4 => {
                if ![INPUT_TOKEN, OUTPUT_TOKEN].contains(&descriptor.object)
                    || descriptor.input != 0
                    || descriptor.output != 0
                {
                    return Err(invalid("close object mismatch"));
                }
                driver.complete(descriptor, 0, 0, &[])?;
            }
            5 => {
                if descriptor.object != OUTPUT_TOKEN || descriptor.output != 0 {
                    return Err(invalid("raw write object mismatch"));
                }
                let mut data = vec![0; descriptor.input as usize];
                driver.input(descriptor, 0, &mut data)?;
                driver.complete(descriptor, 0, data.len(), &[])?;
            }
            7 => {
                let mut header = [0u8; 8];
                driver.input(descriptor, 0, &mut header)?;
                let api = u32::from_le_bytes(header[..4].try_into().unwrap());
                let size = u32::from_le_bytes(header[4..].try_into().unwrap());
                if let Err(error) = validate_api(descriptor, api, size) {
                    driver.complete(descriptor, 0xc00000bb, 0, &[])?;
                    return Err(error);
                }
                match api {
                    0x01000000 => {
                        let mut arguments = [0u8; 8];
                        driver.input(descriptor, 8, &mut arguments)?;
                        if arguments[4] > 1 {
                            return Err(invalid("GetConsoleCP direction"));
                        }
                        // shortcut: probe 固定 UTF-8；可變 codepage／轉碼留待 TASK-262。
                        arguments[..4].copy_from_slice(&65001u32.to_le_bytes());
                        driver.complete(descriptor, 0, 0, &arguments)?;
                    }
                    0x01000001 => {
                        let mode = match descriptor.object {
                            INPUT_TOKEN => {
                                modes_seen |= 1;
                                INPUT_MODE
                            }
                            OUTPUT_TOKEN => {
                                modes_seen |= 2;
                                OUTPUT_MODE
                            }
                            _ => return Err(invalid("GetMode object mismatch")),
                        };
                        driver.complete(descriptor, 0, 0, &mode.to_le_bytes())?;
                        report.mode_calls += 1;
                    }
                    0x01000006 => {
                        let mut arguments = [0u8; 8];
                        driver.input(descriptor, 8, &mut arguments)?;
                        let mut data = vec![0; (descriptor.input - 16) as usize];
                        if arguments[4] > 1 || (arguments[4] == 1 && !data.len().is_multiple_of(2))
                        {
                            return Err(invalid("WriteConsole encoding bounds"));
                        }
                        driver.input(descriptor, 16, &mut data)?;
                        arguments[..4].copy_from_slice(&(data.len() as u32).to_le_bytes());
                        // 固定測試輸出只進有界 sink；唔記錄內容、唔冒充 screen／VT 實作。
                        driver.complete(descriptor, 0, data.len(), &arguments)?;
                    }
                    0x01000008 => {
                        // shortcut: probe 未有 codepage state；完整 LANGID 行為留待編碼 TASK。
                        // 上游 srvinit.cpp GetConsoleLangId 證明 loader 接受 STATUS_NOT_SUPPORTED。
                        driver.complete(descriptor, 0xc00000bb, 0, &[])?;
                    }
                    0x02000007 => {
                        // libtest 查終端能力；probe 無 screen buffer，明確回 unsupported。
                        driver.complete(descriptor, 0xc00000bb, 0, &[])?;
                    }
                    _ => {
                        driver.complete(descriptor, 0xc00000bb, 0, &[])?;
                        return Err(invalid(format!("unsupported console API {api:#010x}")));
                    }
                }
            }
            function => {
                driver.complete(descriptor, 0xc00000bb, 0, &[])?;
                return Err(invalid(format!("unsupported ConDrv function {function}")));
            }
        }
    }
    if !report.disconnected || modes_seen != 3 {
        return Err(invalid("incomplete native attach evidence"));
    }
    let remaining = driver.deadline.saturating_duration_since(Instant::now());
    // SAFETY: 等待自己建立嘅 child，仍受同一 deadline 限制。
    if unsafe { WaitForSingleObject(child.process.as_raw_handle(), remaining.as_millis() as u32) }
        != WAIT_OBJECT_0
    {
        return Err(io::ErrorKind::TimedOut.into());
    }
    // SAFETY: 有效 process handle；只寫本地 DWORD。
    if unsafe { GetExitCodeProcess(child.process.as_raw_handle(), &mut report.client_exit) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_rejects_bad_bounds_client_tokens_and_unknown_api() {
        let valid = Descriptor {
            process: PROCESS_TOKEN,
            object: OUTPUT_TOKEN,
            function: 7,
            input: 12,
            output: 4,
            ..Default::default()
        };
        assert!(validate_request(valid, true).is_ok());
        assert!(validate_api(valid, 0x01000001, 4).is_ok());
        for bad in [
            Descriptor {
                input: MAX_PAYLOAD + 1,
                ..valid
            },
            Descriptor {
                process: PROCESS_TOKEN + 10,
                ..valid
            },
            Descriptor {
                reserved: 1,
                ..valid
            },
        ] {
            assert!(validate_request(bad, true).is_err());
        }
        assert!(validate_request(valid, false).is_err());
        for bad in [
            Descriptor { input: 11, ..valid },
            Descriptor { output: 3, ..valid },
            Descriptor {
                object: usize::MAX,
                ..valid
            },
        ] {
            assert!(validate_api(bad, 0x01000001, 4).is_err());
        }
        assert!(validate_api(valid, 0x01000001, u32::MAX).is_err());
        assert!(validate_api(valid, 0xffffffff, 4).is_err());
        let codepage = Descriptor {
            object: 0,
            input: 16,
            output: 8,
            ..valid
        };
        assert!(validate_api(codepage, 0x01000000, 8).is_ok());
        assert!(
            validate_api(
                Descriptor {
                    input: 15,
                    ..codepage
                },
                0x01000000,
                8
            )
            .is_err()
        );
        assert!(
            validate_api(
                Descriptor {
                    object: OUTPUT_TOKEN,
                    ..codepage
                },
                0x01000000,
                8
            )
            .is_err()
        );
        let write = Descriptor {
            input: 16,
            output: 8,
            ..valid
        };
        assert!(validate_api(write, 0x01000006, 8).is_ok());
        assert!(validate_api(Descriptor { input: 15, ..write }, 0x01000006, 8).is_err());
        let language = Descriptor {
            input: 10,
            output: 2,
            object: 0,
            ..valid
        };
        assert!(validate_api(language, 0x01000008, 2).is_ok());
        assert!(
            validate_api(
                Descriptor {
                    input: 9,
                    ..language
                },
                0x01000008,
                2
            )
            .is_err()
        );
        assert!(
            validate_api(
                Descriptor {
                    object: OUTPUT_TOKEN,
                    ..language
                },
                0x01000008,
                2
            )
            .is_err()
        );
        let screen = Descriptor {
            input: 100,
            output: 92,
            ..valid
        };
        assert!(validate_api(screen, 0x02000007, 92).is_ok());
        assert!(
            validate_api(
                Descriptor {
                    input: 99,
                    ..screen
                },
                0x02000007,
                92
            )
            .is_err()
        );
        assert!(
            validate_api(
                Descriptor {
                    object: INPUT_TOKEN,
                    ..screen
                },
                0x02000007,
                92
            )
            .is_err()
        );
    }
}
