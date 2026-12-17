use super::*;
use super::{
    exit::ExitState,
    read::ReadState,
    shutdown::{Shutdown, ShutdownBackend},
    transport::{Reader, Writer},
    write::WriteQueue,
};
#[path = "embedded.rs"]
mod embedded;
#[path = "msys.rs"]
mod msys;
#[path = "windows_pipe.rs"]
mod pipe;
use std::{
    ffi::{OsStr, OsString, c_void},
    os::windows::{
        ffi::OsStrExt,
        io::{AsHandle, AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle},
        process::ExitStatusExt,
    },
    path::{Path, PathBuf},
    process::ExitStatus,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::HANDLE,
    Globalization::CompareStringOrdinal,
    System::{
        Console::{COORD, HPCON},
        LibraryLoader::{GetModuleHandleW, GetProcAddress},
        SystemInformation::GetSystemDirectoryW,
        Threading::{
            CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
            EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList,
            LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION,
            STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
            WaitForSingleObject,
        },
    },
};

/// 完整環境快照；保留所有名稱和值，由 Windows 處理重複名稱。
/// Args follow MS C runtime quoting. Interpreter switches such as /c and -Command
/// still evaluate code: only callers may explicitly supply trusted scripts.
/// Only absolute .exe programs are accepted, never implicit cmd /c or batch files.
pub struct PtySpawnRequest<'a> {
    pub tab: TabId,
    pub program: &'a OsStr,
    pub args: &'a [OsString],
    pub cwd: &'a Path,
    pub environment: &'a [(OsString, OsString)],
    pub size: PtySize,
}

/// System cmd.exe /d, independent of SHELL, COMSPEC, PATH and Unix terminfo.
pub fn default_shell() -> io::Result<(PathBuf, Vec<OsString>)> {
    use std::os::windows::ffi::OsStringExt;
    let mut path = vec![0u16; 32768];
    // SAFETY: writable UTF-16 buffer with the supplied capacity; no retained pointer.
    let length = unsafe { GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
    if length == 0 {
        return Err(io::Error::last_os_error());
    }
    if length >= path.len() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((
        PathBuf::from(OsString::from_wide(&path[..length])).join("cmd.exe"),
        vec!["/d".into()],
    ))
}

pub struct PtySession {
    reader: Option<Reader<pipe::Operation>>,
    writer: Option<Writer<pipe::Operation>>,
    write_queue: WriteQueue,
    read_state: ReadState,
    owned: Spawned<Native>,
    msys: Option<msys::Session>,
    resize_state: ResizeState,
    exit_state: ExitState,
    exit_status: Option<ExitStatus>,
    shutdown: Shutdown,
    clock: Instant,
    child_id: u32,
    pub(crate) msys_profile: bool,
    pub(crate) fish_shell: bool,
}
impl PtySession {
    pub fn spawn(request: PtySpawnRequest<'_>) -> Result<Self, PtySpawnError> {
        Self::spawn_with_helper(request, false)
    }
    pub fn is_msys(&self) -> bool {
        self.msys.is_some()
    }
    pub(crate) fn spawn_with_helper(
        request: PtySpawnRequest<'_>,
        msys: bool,
    ) -> Result<Self, PtySpawnError> {
        let invalid = || {
            failure(
                request.tab,
                SpawnStage::Validate,
                io::ErrorKind::InvalidInput.into(),
            )
        };
        if request.args.len() > MAX_ARGS || request.environment.len() > MAX_ENV_UNITS / 2 {
            return Err(invalid());
        }
        let mut budget = MAX_COMMAND_UNITS;
        let mut encode = |text: &OsStr| -> Result<Vec<u16>, PtySpawnError> {
            let units: Vec<_> = text.encode_wide().take(budget + 1).collect();
            if units.len() >= budget {
                return Err(invalid());
            }
            budget -= units.len() + 1;
            Ok(units)
        };
        let program = encode(request.program)?;
        let cwd = encode(request.cwd.as_os_str())?;
        let args = request
            .args
            .iter()
            .map(|arg| encode(arg))
            .collect::<Result<_, _>>()?;
        let mut environment = Vec::new();
        let mut budget = MAX_ENV_UNITS - 1;
        for (key, value) in request.environment {
            let key: Vec<_> = key.encode_wide().take(budget + 1).collect();
            if key.len() + 2 > budget {
                return Err(invalid());
            }
            budget -= key.len() + 2;
            let value: Vec<_> = value.encode_wide().take(budget + 1).collect();
            if value.len() > budget {
                return Err(invalid());
            }
            budget -= value.len();
            environment.push((key, value));
        }
        let plan = prepare(
            Request {
                tab: request.tab,
                program,
                args,
                cwd,
                environment,
                size: request.size,
            },
            |a, b| {
                // SAFETY: bounded, readable UTF-16 slices, lengths fit i32. Windows
                // ordinal case folding matches environment lookup, without locale state.
                match unsafe {
                    CompareStringOrdinal(a.as_ptr(), a.len() as i32, b.as_ptr(), b.len() as i32, 1)
                } {
                    1 => Ordering::Less,
                    2 => Ordering::Equal,
                    3 => Ordering::Greater,
                    _ => unreachable!("validated CompareStringOrdinal arguments"),
                }
            },
        )?;
        let (mut owned, msys) = if msys {
            let (owned, session) = msys::connect(plan, &request)
                .map_err(|e| failure(request.tab, SpawnStage::Spawn, e))?;
            (owned, Some(session))
        } else {
            let mut backend =
                Native::load().map_err(|e| failure(request.tab, SpawnStage::Console, e))?;
            (spawn_with_backend(plan, &mut backend)?, None)
        };
        let io_error = |error| failure(request.tab, SpawnStage::Io, error);
        let mut reader =
            Reader::new(pipe::Operation::new(owned.output.take().unwrap()).map_err(io_error)?);
        let writer =
            Writer::new(pipe::Operation::new(owned.input.take().unwrap()).map_err(io_error)?);
        reader.prime().map_err(io_error)?;
        let child_id = owned.child.as_ref().unwrap().id;
        Ok(Self {
            reader: Some(reader),
            writer: Some(writer),
            write_queue: WriteQueue::default(),
            read_state: ReadState::default(),
            owned,
            msys,
            resize_state: ResizeState { size: request.size },
            exit_state: ExitState::default(),
            exit_status: None,
            shutdown: Shutdown::default(),
            clock: Instant::now(),
            child_id,
            msys_profile: false,
            fish_shell: Path::new(request.program)
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("fish.exe")),
        })
    }
    pub fn tab(&self) -> TabId {
        self.owned.tab
    }
    pub fn child_id(&self) -> u32 {
        self.child_id
    }
    pub fn current_size(&self) -> PtySize {
        self.resize_state.size
    }
    /// Uses validated cell counts, never window pixels. Failure preserves the last size.
    /// Child liveness is checked even for duplicate sizes; exit can still race the API.
    pub fn resize(&mut self, size: PtySize) -> Result<PtyResizeResult, PtyResizeError> {
        resize_conpty(
            &mut self.resize_state,
            self.owned.tab,
            size,
            || {
                if !self.writer.as_ref().is_some_and(Writer::open) {
                    return Ok(false);
                }
                let Some(child) = self.owned.child.as_ref() else {
                    return Ok(false);
                };
                // SAFETY: owned process handle, zero-time probe; no PID lookup or waiting.
                match unsafe { WaitForSingleObject(child._handle.as_raw_handle(), 0) } {
                    windows_sys::Win32::Foundation::WAIT_TIMEOUT => Ok(true),
                    windows_sys::Win32::Foundation::WAIT_OBJECT_0 => Ok(false),
                    _ => Err(io::Error::last_os_error()),
                }
            },
            |size| {
                if let Some(session) = &mut self.msys {
                    return session.resize(size);
                }
                let console = self
                    .owned
                    .console
                    .as_ref()
                    .ok_or(io::ErrorKind::NotConnected)?;
                // SAFETY: owned live HPCON; positive, bounded COORD in character cells.
                hresult(unsafe {
                    (console.resize)(
                        console.handle,
                        COORD {
                            X: size.columns as i16,
                            Y: size.rows as i16,
                        },
                    )
                })
            },
        )
    }
    /// Register this manual-reset completion event while Some; drain through read_chunk.
    /// Buffered bytes keep it ready. EOF/errors remove the stream from the wait set.
    pub fn read_event(&self) -> Option<BorrowedHandle<'_>> {
        self.reader
            .as_ref()
            .filter(|reader| reader.open())
            .map(|reader| reader.pipe.event())
    }
    /// Only wait while an asynchronous write is pending; enqueue/initial flush is explicit.
    pub fn write_event(&self) -> Option<BorrowedHandle<'_>> {
        self.writer
            .as_ref()
            .filter(|writer| writer.pending())
            .map(|writer| writer.pipe.event())
    }
    pub fn read_chunk(&mut self, buffer: &mut [u8]) -> Result<PtyReadResult, PtyReadError> {
        self.read_state
            .read(self.owned.tab, self.reader.as_mut(), buffer)
    }
    pub fn enqueue_write(&mut self, bytes: &[u8]) -> Result<PtyEnqueueResult, PtyWriteError> {
        self.write_queue.enqueue(
            self.owned.tab,
            self.writer.as_ref().is_some_and(Writer::open),
            bytes,
        )
    }
    pub fn flush_write(&mut self) -> Result<PtyWriteResult, PtyWriteError> {
        super::transport::flush(&mut self.write_queue, self.writer.as_mut(), self.owned.tab)
    }
    pub(crate) fn reserve_paste(&mut self) -> Result<(), PtyWriteError> {
        self.write_queue.reserve_paste(
            self.owned.tab,
            self.writer.as_ref().is_some_and(Writer::open),
        )
    }
    pub(crate) fn enqueue_paste(
        &mut self,
        bytes: &mut Vec<u8>,
        bracketed: bool,
    ) -> Result<PtyEnqueueResult, PtyWriteError> {
        self.write_queue.enqueue_paste(
            self.owned.tab,
            self.writer.as_ref().is_some_and(Writer::open),
            bytes,
            bracketed,
        )
    }
    pub(crate) fn cancel_paste(&mut self) {
        super::transport::cancel_paste(&mut self.write_queue, self.writer.as_mut());
    }
    pub(crate) fn has_paste(&self) -> bool {
        self.write_queue.has_paste()
    }
    pub fn pending_write_bytes(&self) -> usize {
        self.write_queue.pending()
    }
    /// Irreversible, nonblocking I/O cancellation; never retries potentially delivered bytes.
    /// Pending input remains accounted until session drop; both directions stop accepting work.
    pub fn cancel_io(&mut self) -> Result<(), AppError> {
        let read = self.reader.as_mut().map_or(Ok(()), Reader::cancel);
        let write = self.writer.as_mut().map_or(Ok(()), Writer::cancel);
        read.and(write)
            .map_err(|error| AppError::from_io(Component::Pty, error))
    }
    /// Exit is independent of EOF: retain output and drain it before explicit shutdown.
    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>, AppError> {
        if self.exit_status.is_none() {
            self.exit_status = self
                .owned
                .child
                .as_ref()
                .map(Child::try_wait)
                .transpose()
                .map_err(|e| AppError::from_io(Component::Pty, e))?
                .flatten();
        }
        Ok(self.exit_status)
    }
    pub fn take_exit_event(&mut self) -> Result<Option<crate::AppEvent>, PtyExitError> {
        let status = self.try_wait().map_err(|error| PtyExitError {
            tab: self.owned.tab,
            error,
        })?;
        self.exit_state.take_event(self.owned.tab, || Ok(status))
    }
    pub fn process_event(&self) -> Option<BorrowedHandle<'_>> {
        self.owned
            .child
            .as_ref()
            .filter(|_| self.exit_status.is_none())
            .map(|child| child._handle.as_handle())
    }
    /// Explicit close/app shutdown cancels queued I/O; no input is replayed.
    pub fn begin_shutdown(&mut self) -> Result<(), AppError> {
        let mut state = std::mem::take(&mut self.shutdown);
        let result = state.begin(self.clock.elapsed(), self);
        self.shutdown = state;
        result.map_err(|e| AppError::from_io(Component::Pty, e))
    }
    /// At most one probe per pending resource. Timeout retains ownership for retry.
    pub fn poll_shutdown(&mut self) -> Result<ShutdownStatus, AppError> {
        let mut state = std::mem::take(&mut self.shutdown);
        let result = state.poll(self.clock.elapsed(), self);
        self.shutdown = state;
        result.map_err(|e| AppError::from_io(Component::Pty, e))
    }
    pub fn shutdown_events(&self) -> Vec<BorrowedHandle<'_>> {
        self.reader
            .iter()
            .filter_map(|r| r.pipe.pending_event())
            .chain(self.writer.iter().filter_map(|w| w.pipe.pending_event()))
            .chain(self.process_event())
            .collect()
    }
}
impl ShutdownBackend for PtySession {
    fn cancel(&mut self) -> io::Result<()> {
        self.cancel_io().map_err(|e| e.kind().into())
    }
    fn terminate(&mut self) -> io::Result<()> {
        if let Some(session) = &mut self.msys {
            session.terminate();
            return Ok(());
        }
        self.owned.child.as_ref().map_or(Ok(()), Child::terminate)
    }
    fn io_done(&mut self) -> io::Result<bool> {
        let read = self
            .reader
            .as_mut()
            .map_or(Ok(true), |r| r.pipe.cancellation_done());
        let write = self
            .writer
            .as_mut()
            .map_or(Ok(true), |w| w.pipe.cancellation_done());
        let read = read?;
        let write = write?;
        Ok(read && write)
    }
    fn exited(&mut self) -> io::Result<bool> {
        self.try_wait()
            .map(|status| status.is_some())
            .map_err(|e| e.kind().into())
    }
    fn release(&mut self) {
        // Both I/O completions and child exit were acknowledged; Drop cannot wait on pipe I/O.
        self.reader.take();
        self.writer.take();
        self.owned.child.take();
        self.owned.console.take();
        self.msys.take();
    }
}
impl crate::tabs::TabPty for PtySession {
    fn tab(&self) -> TabId {
        self.tab()
    }
}

type CreateConsole = unsafe extern "system" fn(COORD, HANDLE, HANDLE, u32, *mut HPCON) -> i32;
type CloseConsole = unsafe extern "system" fn(HPCON);
type ResizeConsole = unsafe extern "system" fn(HPCON, COORD) -> i32;
fn hresult(result: i32) -> io::Result<()> {
    if result >= 0 {
        return Ok(());
    }
    Err(if (result as u32 & 0xffff0000) == 0x80070000 {
        io::Error::from_raw_os_error(result & 0xffff)
    } else {
        io::Error::from_raw_os_error(result)
    })
}
struct Console {
    handle: HPCON,
    close: CloseConsole,
    resize: ResizeConsole,
}
impl Drop for Console {
    fn drop(&mut self) {
        // SAFETY: unique HPCON from CreatePseudoConsole; all pipe owners drop first.
        unsafe { (self.close)(self.handle) };
    }
}
struct Child {
    _handle: OwnedHandle,
    id: u32,
}
impl Child {
    fn try_wait(&self) -> io::Result<Option<ExitStatus>> {
        // SAFETY: owned process handle; zero timeout distinguishes a real exit code 259.
        unsafe {
            match WaitForSingleObject(self._handle.as_raw_handle(), 0) {
                windows_sys::Win32::Foundation::WAIT_TIMEOUT => Ok(None),
                windows_sys::Win32::Foundation::WAIT_OBJECT_0 => {
                    let mut code = 0;
                    if windows_sys::Win32::System::Threading::GetExitCodeProcess(
                        self._handle.as_raw_handle(),
                        &mut code,
                    ) == 0
                    {
                        Err(io::Error::last_os_error())
                    } else {
                        Ok(Some(ExitStatus::from_raw(code)))
                    }
                }
                _ => Err(io::Error::last_os_error()),
            }
        }
    }
    fn terminate(&self) -> io::Result<()> {
        if self.try_wait()?.is_none() {
            // SAFETY: owned direct-child handle, no process lookup or unrelated descendants.
            if unsafe { TerminateProcess(self._handle.as_raw_handle(), 1) } == 0 {
                let error = io::Error::last_os_error();
                if self.try_wait()?.is_none() {
                    return Err(error);
                }
            }
        }
        Ok(())
    }
}
impl Drop for Child {
    fn drop(&mut self) {
        // SAFETY: owned process handle, never a reusable PID. A child still starting
        // can miss ConPTY's asynchronous close event; terminate that direct child too.
        let _ = self.terminate();
    }
}
struct Attributes {
    storage: Vec<usize>,
}
impl Attributes {
    fn pointer(&self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.storage.as_ptr().cast_mut().cast()
    }
}
impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: initialized list, pointer-aligned storage stays live through deletion.
        unsafe { DeleteProcThreadAttributeList(self.pointer()) };
    }
}
struct Native {
    create: CreateConsole,
    close: CloseConsole,
    resize: ResizeConsole,
}
impl Native {
    fn load() -> io::Result<Self> {
        // SAFETY: kernel32 is loaded for this process lifetime; exact documented
        // system ABI signatures. Missing exports return Unsupported, never stub success.
        unsafe {
            let module = GetModuleHandleW(windows_sys::w!("kernel32.dll"));
            if module.is_null() {
                return Err(io::Error::last_os_error());
            }
            let create = GetProcAddress(module, c"CreatePseudoConsole".as_ptr().cast())
                .ok_or(io::ErrorKind::Unsupported)?;
            let close = GetProcAddress(module, c"ClosePseudoConsole".as_ptr().cast())
                .ok_or(io::ErrorKind::Unsupported)?;
            let resize = GetProcAddress(module, c"ResizePseudoConsole".as_ptr().cast())
                .ok_or(io::ErrorKind::Unsupported)?;
            Ok(Self {
                create: std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateConsole>(
                    create,
                ),
                close: std::mem::transmute::<unsafe extern "system" fn() -> isize, CloseConsole>(
                    close,
                ),
                resize: std::mem::transmute::<unsafe extern "system" fn() -> isize, ResizeConsole>(
                    resize,
                ),
            })
        }
    }
}
impl Backend for Native {
    type Handle = OwnedHandle;
    type Console = Console;
    type Attributes = Attributes;
    type Child = Child;
    fn pipe(&mut self, read_async: bool) -> io::Result<(OwnedHandle, OwnedHandle)> {
        pipe::pair(read_async)
    }
    fn console(
        &mut self,
        size: PtySize,
        input: &OwnedHandle,
        output: &OwnedHandle,
    ) -> io::Result<Console> {
        let mut handle = 0;
        // SAFETY: borrowed synchronous pipe handles stay open until child creation;
        // dimensions validated to positive i16; flags 0 never request cursor replies.
        let result = unsafe {
            (self.create)(
                COORD {
                    X: size.columns as i16,
                    Y: size.rows as i16,
                },
                input.as_raw_handle(),
                output.as_raw_handle(),
                0,
                &mut handle,
            )
        };
        hresult(result)?;
        Ok(Console {
            handle,
            close: self.close,
            resize: self.resize,
        })
    }
    fn attributes(&mut self, console: &Console) -> io::Result<Attributes> {
        let mut bytes = 0;
        // SAFETY: first call sizes the opaque list. The second initializes aligned
        // backing storage; only initialized lists are owned/deleted by Attributes.
        unsafe {
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut bytes);
            if bytes == 0 || bytes > 65536 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
            if InitializeProcThreadAttributeList(storage.as_mut_ptr().cast(), 1, 0, &mut bytes) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let attributes = Attributes { storage };
            // PSEUDOCONSOLE takes the handle value, not the address of the handle.
            if UpdateProcThreadAttribute(
                attributes.pointer(),
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                console.handle as *const c_void,
                size_of::<HPCON>(),
                null_mut(),
                null(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(attributes)
        }
    }
    fn spawn(&mut self, plan: &mut Plan, attributes: &Attributes) -> io::Result<Child> {
        let mut startup = STARTUPINFOEXW::default();
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        // Null stdio with this flag makes ConPTY assign console handles even when
        // the parent's stdout is redirected (Microsoft Terminal uses the same rule).
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.lpAttributeList = attributes.pointer();
        let mut process = PROCESS_INFORMATION::default();
        // SAFETY: explicit NUL-terminated application/cwd and mutable command line;
        // sorted double-NUL UTF-16 environment. All backing buffers and the ConPTY
        // attribute remain live. bInheritHandles=FALSE prevents unrelated handle leaks;
        // ConPTY supplies console stdio from the null startup handles, without a window.
        unsafe {
            if CreateProcessW(
                plan.program.as_ptr(),
                plan.command_line.as_mut_ptr(),
                null(),
                null(),
                0,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                plan.environment.as_ptr().cast(),
                plan.cwd.as_ptr(),
                &startup.StartupInfo,
                &mut process,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let handle = OwnedHandle::from_raw_handle(process.hProcess);
            drop(OwnedHandle::from_raw_handle(process.hThread));
            Ok(Child {
                _handle: handle,
                id: process.dwProcessId,
            })
        }
    }
}

#[cfg(test)]
#[path = "windows_shutdown_native_tests.rs"]
mod shutdown_tests;
#[cfg(test)]
#[path = "windows_native_tests.rs"]
mod tests;
