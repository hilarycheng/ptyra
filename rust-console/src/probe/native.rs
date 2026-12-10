//! TASK-251：只驗證固定 x64 ConDrv ABI；唔提供完整 Console 行為。
//! ABI 來源：Microsoft Terminal f88b209f1e57e1d8ca35977260c3cddacccaeb31，授權見 ../../LICENSE.upstream。
use crate::{
    clients::{Registry, Ticket},
    handles::{self, IoStatus, ServerHandles, ServerSlot, StartupHandles, StartupSlot},
    objects::{self, Kind, Table},
    pending::{PendingIo, finish_pending},
    protocol::{Command, Descriptor, Reply, Tokens},
};
use std::{
    ffi::c_void,
    io,
    mem::{offset_of, size_of, size_of_val},
    os::windows::{
        ffi::OsStrExt,
        io::{AsHandle, AsRawHandle, BorrowedHandle, OwnedHandle},
    },
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, HANDLE, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    System::{
        Console::{GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
        IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED},
        Threading::{
            CREATE_SUSPENDED, CreateProcessW, DeleteProcThreadAttributeList,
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
const INPUT_MODE: u32 = 7;
const OUTPUT_MODE: u32 = 3;

// ABI 來自固定上游 dep/Console/condrv.h；所有 pointers 只引用已驗證嘅本地 buffers。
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
const _: () = {
    assert!(size_of::<IoStatus>() == 16);
    assert!(size_of::<Buffer>() == 16);
    assert!(size_of::<Complete>() == 40);
    assert!(size_of::<Operation>() == 24);
    assert!(offset_of!(Buffer, data) == 0);
    assert!(offset_of!(Buffer, size) == 8);
    assert!(offset_of!(Buffer, offset) == 12);
    assert!(offset_of!(Complete, status) == 8);
    assert!(offset_of!(Complete, write) == 24);
    assert!(offset_of!(Operation, buffer) == 8);
};

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
fn context(error: io::Error, stage: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        error.kind(),
        format!("{stage}: {error}; raw_os_error={:?}", error.raw_os_error()),
    )
}

struct Driver {
    handles: ServerHandles<OwnedHandle>,
    children: Vec<OwnedHandle>,
    deadline: Instant,
}
impl Driver {
    fn new() -> io::Result<Self> {
        let handles = ServerHandles::acquire(|slot| match slot {
            ServerSlot::Server => handles::open(r"\Device\ConDrv\Server", None, false),
            ServerSlot::Event | ServerSlot::InputAvailable => handles::event(),
        })?;
        let mut driver = Self {
            handles,
            children: Vec::new(),
            deadline: Instant::now() + Duration::from_secs(10),
        };
        let input = driver.handles.input_available.as_raw_handle();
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
        &mut self,
        code: u32,
        input: *const c_void,
        input_size: usize,
        output: &mut [u8],
    ) -> io::Result<usize> {
        let input_size =
            u32::try_from(input_size).map_err(|_| invalid("IOCTL input size overflow"))?;
        let output_size =
            u32::try_from(output.len()).map_err(|_| invalid("IOCTL output size overflow"))?;
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let handle = self.handles.server.as_raw_handle();
        let event = self.handles.event.as_raw_handle();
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
                input_size,
                output.as_mut_ptr().cast(),
                output_size,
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
            written = finish_pending(
                &mut NativePending {
                    server: self.handles.server.as_handle(),
                    event: self.handles.event.as_handle(),
                    children: &self.children,
                    overlapped: &mut overlapped,
                },
                remaining,
            )
            .map_err(|error| context(error, format_args!("ConDrv IOCTL {code:#x} completion")))?;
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

    fn input(&mut self, descriptor: Descriptor, offset: u32, data: &mut [u8]) -> io::Result<()> {
        let length = descriptor.input_range(offset, data.len())?;
        let operation = Operation {
            id: descriptor.id,
            buffer: Buffer {
                data: data.as_mut_ptr().cast(),
                size: length,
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

    fn complete(&mut self, reply: Reply<'_>) -> io::Result<()> {
        let completion = Complete {
            id: reply.id,
            status: IoStatus {
                status: reply.status as usize,
                information: reply.information,
            },
            write: Buffer {
                data: reply.data.as_ptr() as *mut c_void,
                size: reply.data.len() as u32,
                offset: 0,
            },
        };
        // SAFETY: Reply 已驗證長度／information；driver 只讀本地 data，維持至完成。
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
                    "reply id={} status={:#x} size={}",
                    reply.id,
                    reply.status,
                    reply.data.len()
                ),
            )
        })?;
        Ok(())
    }

    fn reply(
        &mut self,
        registry: &mut Registry,
        ticket: Ticket,
        reply: Reply<'_>,
    ) -> io::Result<()> {
        registry.check(ticket, reply.id)?;
        self.complete(reply)?;
        registry.finish(ticket)
    }
}

struct NativePending<'a> {
    server: BorrowedHandle<'a>,
    event: BorrowedHandle<'a>,
    children: &'a [OwnedHandle],
    overlapped: &'a mut OVERLAPPED,
}
impl PendingIo for NativePending<'_> {
    fn wait(&mut self, timeout: Duration) -> io::Result<bool> {
        let millis = timeout.as_millis().clamp(1, u128::from(u32::MAX - 1)) as u32;
        // SAFETY: 借用有效 event；Driver 獨佔本次 IO，等待有界。
        match unsafe { WaitForSingleObject(self.event.as_raw_handle(), millis) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            WAIT_FAILED => Err(io::Error::last_os_error()),
            _ => Err(io::ErrorKind::Other.into()),
        }
    }

    fn cancel(&mut self) {
        // SAFETY: 同一次 pending IO 嘅 live handle／OVERLAPPED，全部 buffer 仍有效。
        unsafe { CancelIoEx(self.server.as_raw_handle(), self.overlapped) };
    }

    fn completion(&mut self) -> Option<io::Result<u32>> {
        let mut written = 0;
        // SAFETY: 同一有效 handle／OVERLAPPED；只查結果，唔以 CancelIoEx 返回值當完成。
        if unsafe {
            GetOverlappedResult(
                self.server.as_raw_handle(),
                self.overlapped,
                &mut written,
                0,
            )
        } != 0
        {
            return Some(Ok(written));
        }
        let error = io::Error::last_os_error();
        // 有效 handle 上 ERROR_IO_INCOMPLETE 表示仍 pending；其餘係已完成 IO 嘅錯誤結果。
        (error.raw_os_error() != Some(ERROR_IO_INCOMPLETE as i32)).then_some(Err(error))
    }

    fn abort(&mut self) -> ! {
        for child in self.children {
            // SAFETY: 獨立 owned duplicate 保持本 probe child 有效，唔使用已關閉嘅裸 handle。
            unsafe { TerminateProcess(child.as_raw_handle(), 124) };
        }
        // 唔 unwind 或返回 kernel 仍持有嘅 stack pointers。
        std::process::abort()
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
fn spawn(driver: &mut Driver, child_args: &[&str]) -> io::Result<Child> {
    if driver.children.len() >= 2 {
        return Err(invalid("probe client limit"));
    }
    let StartupHandles {
        reference,
        input,
        output,
    } = StartupHandles::acquire(|slot| {
        let (name, inherit) = match slot {
            StartupSlot::Reference => (r"\Reference", false),
            StartupSlot::Input => (r"\Input", true),
            StartupSlot::Output => (r"\Output", true),
        };
        handles::open(name, Some(driver.handles.server.as_handle()), inherit)
    })?;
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
            process: handles::adopt(process.hProcess)?,
            thread: handles::adopt(process.hThread)?,
            _reference: reference,
            pid: process.dwProcessId,
            tid: process.dwThreadId,
        }
    };
    driver
        .children
        .push(child.process.as_handle().try_clone_to_owned()?);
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

struct DeferredMode {
    descriptor: Descriptor,
    ticket: Ticket,
    payload: Vec<u8>,
}

struct ClientState {
    child: Child,
    tokens: Tokens,
    report: super::Report,
    modes_seen: u8,
    held: Option<DeferredMode>,
}

fn reply_mode(
    driver: &mut Driver,
    registry: &mut Registry,
    objects: &Table,
    state: &mut ClientState,
) -> io::Result<()> {
    let held = state
        .held
        .take()
        .ok_or_else(|| invalid("missing deferred mode"))?;
    let request = held.descriptor.request(&held.payload)?;
    if !matches!(request.command, Command::GetMode) {
        return Err(invalid("deferred command mismatch"));
    }
    let (bit, mode) = match objects
        .get(held.descriptor.object, objects::READ, None)
        .map_err(|status| invalid(format!("GetMode object status={status:#x}")))?
    {
        Kind::Input => (1, INPUT_MODE),
        Kind::Output => (2, OUTPUT_MODE),
    };
    driver.reply(
        registry,
        held.ticket,
        request.reply(0, 0, &mode.to_le_bytes())?,
    )?;
    state.modes_seen |= bit;
    state.report.mode_calls += 1;
    Ok(())
}

pub fn run(child_args: &[&str]) -> io::Result<super::Report> {
    run_clients(child_args, false)?
        .clients
        .pop()
        .ok_or_else(|| invalid("missing client report"))
}

pub fn run_pair(child_args: &[&str]) -> io::Result<super::PairReport> {
    run_clients(child_args, true)
}

fn run_clients(child_args: &[&str], pair: bool) -> io::Result<super::PairReport> {
    let mut driver = Driver::new()?;
    let mut registry = Registry::new();
    let mut objects =
        Table::new().map_err(|status| invalid(format!("screen allocation status={status:#x}")))?;
    let mut clients = Vec::new();
    for _ in 0..if pair { 2 } else { 1 } {
        let child = spawn(&mut driver, child_args)?;
        let tokens = registry.expect(child.pid, child.tid)?;
        clients.push(ClientState {
            report: super::Report {
                // SAFETY: 無參數純 process identity 查詢。
                host_pid: unsafe { GetCurrentProcessId() },
                client_pid: child.pid,
                connected: false,
                mode_calls: 0,
                disconnected: false,
                client_exit: u32::MAX,
            },
            child,
            tokens,
            modes_seen: 0,
            held: None,
        });
    }
    let mut evidence = super::PairReport {
        clients: Vec::new(),
        overlapped: false,
        pending_survived: false,
        new_request_after_disconnect: false,
    };
    let mut packet = [0u8; 4096];
    for _ in 0..256 {
        // SAFETY: 固定有界 packet，無輸入／內嵌 pointers。
        let received = unsafe { driver.ioctl(READ_IO, null(), 0, &mut packet) }?;
        let descriptor = Descriptor::decode(&packet[..received])?;
        if descriptor.function == 4 {
            let ticket = registry.begin_close(descriptor)?;
            let request = descriptor.request(&[])?;
            let status = objects.close(descriptor.object).err().unwrap_or(0);
            driver.reply(&mut registry, ticket, request.reply(status, 0, &[])?)?;
            continue;
        }
        let (tokens, ticket) = registry.begin(descriptor)?;
        let index = clients
            .iter()
            .position(|client| client.tokens.process == ticket.owner())
            .ok_or_else(|| invalid("unknown client owner"))?;
        let mut payload = vec![0; descriptor.input as usize];
        if !payload.is_empty() {
            // ConDrv 係 packet IO；READ_INPUT 按 request id／絕對 offset 讀取，唔係串流短讀。
            driver.input(descriptor, 0, &mut payload)?;
        }
        let request = match descriptor.request(&payload) {
            Ok(request) => request,
            Err(error) => {
                let status = if error.kind() == io::ErrorKind::Unsupported {
                    0xc00000bb // STATUS_NOT_SUPPORTED
                } else {
                    0xc000000d // STATUS_INVALID_PARAMETER
                };
                driver.reply(&mut registry, ticket, descriptor.error_reply(status)?)?;
                return Err(error);
            }
        };
        let access = match request.command {
            Command::RawWrite(_) | Command::WriteConsole { .. } => objects
                .get(descriptor.object, objects::WRITE, Some(Kind::Output))
                .map(|_| ()),
            Command::GetMode => objects
                .get(descriptor.object, objects::READ, None)
                .map(|_| ()),
            Command::Unsupported if descriptor.object != 0 => objects
                .get(descriptor.object, objects::READ, Some(Kind::Output))
                .map(|_| ()),
            _ => Ok(()),
        };
        if let Err(status) = access {
            driver.reply(&mut registry, ticket, request.reply(status, 0, &[])?)?;
            continue;
        }
        match &request.command {
            Command::Connect => {
                if let Err(status) = objects.connect(tokens) {
                    driver.reply(&mut registry, ticket, request.reply(status, 0, &[])?)?;
                    return Err(invalid(format!("connect objects status={status:#x}")));
                }
                let mut data = [0u8; 24];
                for (chunk, token) in
                    data.chunks_exact_mut(8)
                        .zip([tokens.process, tokens.input, tokens.output])
                {
                    chunk.copy_from_slice(&token.to_le_bytes());
                }
                driver.reply(&mut registry, ticket, request.reply(0, data.len(), &data)?)?;
                clients[index].report.connected = true;
            }
            Command::Disconnect => {
                for cancelled in registry.disconnect(ticket)? {
                    // 上游 WaitBlock 同樣容許已斷線 pipe 嘅 completion 失敗；ownership 已撤銷。
                    let _ = driver.complete(cancelled.error_reply(0xc000004b)?); // STATUS_THREAD_IS_TERMINATING
                }
                objects.disconnect(tokens);
                driver.reply(&mut registry, ticket, request.reply(0, 0, &[])?)?;
                clients[index].held = None;
                clients[index].report.disconnected = true;
                if pair && index == 0 {
                    reply_mode(&mut driver, &mut registry, &objects, &mut clients[1])?;
                    evidence.pending_survived = true;
                }
            }
            Command::Create {
                object_type,
                share,
                access,
                flags,
            } => match objects.create(*object_type, *access, *share, *flags) {
                Ok(token) => {
                    if let Err(error) = driver.reply(
                        &mut registry,
                        ticket,
                        request.reply(0, token as usize, &[])?,
                    ) {
                        let _ = objects.close(token);
                        return Err(error);
                    }
                }
                Err(status) => {
                    driver.reply(&mut registry, ticket, request.reply(status, 0, &[])?)?
                }
            },
            Command::SetActive => {
                let status = objects.select(descriptor.object).err().unwrap_or(0);
                driver.reply(&mut registry, ticket, request.reply(status, 0, &[])?)?;
            }
            Command::Close => return Err(invalid("close bypassed driver ownership gate")),
            Command::RawWrite(data) => {
                driver.reply(&mut registry, ticket, request.reply(0, data.len(), &[])?)?;
            }
            Command::GetCodePage { arguments } => {
                let mut arguments = *arguments;
                // shortcut: probe 固定 UTF-8；可變 codepage／轉碼留待 TASK-262。
                arguments[..4].copy_from_slice(&65001u32.to_le_bytes());
                driver.reply(&mut registry, ticket, request.reply(0, 0, &arguments)?)?;
            }
            Command::GetMode => {
                if clients[index].held.is_some() {
                    return Err(invalid("duplicate deferred mode"));
                }
                if pair && index == 1 && clients[0].report.disconnected {
                    evidence.new_request_after_disconnect = true;
                }
                clients[index].held = Some(DeferredMode {
                    descriptor,
                    ticket,
                    payload,
                });
                // 雙 client probe 用 request barrier，令 B 嘅首個 mode 等到 A 斷線。
                if !pair || clients[index].report.mode_calls > 0 {
                    reply_mode(&mut driver, &mut registry, &objects, &mut clients[index])?;
                } else if clients[0].held.is_some() && clients[1].held.is_some() {
                    evidence.overlapped = clients.iter().all(|client| client.report.connected);
                    reply_mode(&mut driver, &mut registry, &objects, &mut clients[0])?;
                }
            }
            Command::WriteConsole { arguments, data } => {
                let mut arguments = *arguments;
                arguments[..4].copy_from_slice(&(data.len() as u32).to_le_bytes());
                // shortcut: 固定測試輸出只進有界 sink；畫面／VT 留待對應 TASK。
                driver.reply(
                    &mut registry,
                    ticket,
                    request.reply(0, data.len(), &arguments)?,
                )?;
            }
            Command::Unsupported => {
                // 已知 LANGID／screen capability 查詢可失敗後繼續；未知 API 於 decode 時拒絕。
                driver.reply(&mut registry, ticket, request.reply(0xc00000bb, 0, &[])?)?;
            }
        }
        if clients.iter().all(|client| client.report.disconnected) {
            break;
        }
    }
    for mut client in clients {
        if !client.report.disconnected || client.modes_seen != 3 {
            return Err(invalid("incomplete native attach evidence"));
        }
        let remaining = driver.deadline.saturating_duration_since(Instant::now());
        // SAFETY: 等待自己建立嘅 child，仍受同一 deadline 限制。
        if unsafe {
            WaitForSingleObject(
                client.child.process.as_raw_handle(),
                remaining.as_millis() as u32,
            )
        } != WAIT_OBJECT_0
        {
            return Err(io::ErrorKind::TimedOut.into());
        }
        // SAFETY: 有效 process handle；只寫本地 DWORD。
        if unsafe {
            GetExitCodeProcess(
                client.child.process.as_raw_handle(),
                &mut client.report.client_exit,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        evidence.clients.push(client.report);
    }
    Ok(evidence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_console_native_cancel_completes_before_reusing_buffers() {
        let driver = Driver::new().unwrap();
        let reference = handles::open(
            r"\Reference",
            Some(driver.handles.server.as_handle()),
            false,
        )
        .unwrap();
        let mut packet = [0u8; 64];
        // 無 client 會提交 request；每次必須取消完成後先重用同一 event／buffer。
        for _ in 0..2 {
            let mut overlapped = OVERLAPPED {
                hEvent: driver.handles.event.as_raw_handle(),
                ..Default::default()
            };
            let mut written = 0;
            // SAFETY: 前次 IO 已確認完成；本地 packet／OVERLAPPED 保持至 finish_pending 返回。
            let result = unsafe {
                DeviceIoControl(
                    driver.handles.server.as_raw_handle(),
                    READ_IO,
                    null(),
                    0,
                    packet.as_mut_ptr().cast(),
                    packet.len() as u32,
                    &mut written,
                    &mut overlapped,
                )
            };
            assert_eq!(result, 0);
            assert_eq!(
                io::Error::last_os_error().raw_os_error(),
                Some(ERROR_IO_PENDING as i32)
            );
            let mut operation = NativePending {
                server: driver.handles.server.as_handle(),
                event: driver.handles.event.as_handle(),
                children: &[],
                overlapped: &mut overlapped,
            };
            assert_eq!(
                finish_pending(&mut operation, Duration::from_millis(25))
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::TimedOut
            );
            assert_eq!(
                operation.completion().unwrap().unwrap_err().raw_os_error(),
                Some(995)
            );
        }
        drop(reference);
    }
}
