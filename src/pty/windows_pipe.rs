//! Local byte pipes: ConPTY owns synchronous ends; the host owns overlapped ends.
use super::super::{read::MAX_PTY_READ_BYTES, transport::PipeIo};
use std::{
    cell::UnsafeCell,
    io,
    os::windows::io::{AsHandle, AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_BROKEN_PIPE, ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_NOT_FOUND,
        ERROR_OPERATION_ABORTED, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE,
        INVALID_HANDLE_VALUE,
    },
    Storage::FileSystem::{
        CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
        PIPE_ACCESS_INBOUND, PIPE_ACCESS_OUTBOUND, ReadFile, SECURITY_ANONYMOUS,
        SECURITY_SQOS_PRESENT, WriteFile,
    },
    System::{
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId,
            PIPE_REJECT_REMOTE_CLIENTS,
        },
        Threading::{CreateEventW, ResetEvent},
    },
};

fn last_error() -> io::Error {
    let error = io::Error::last_os_error();
    match error.raw_os_error().map(|n| n as u32) {
        Some(ERROR_BROKEN_PIPE | ERROR_NO_DATA) => io::ErrorKind::BrokenPipe.into(),
        Some(ERROR_OPERATION_ABORTED) => io::ErrorKind::NotConnected.into(),
        _ => error,
    }
}

pub(super) fn pair(read_async: bool) -> io::Result<(OwnedHandle, OwnedHandle)> {
    connect(read_async, false)
}

pub(super) fn control_pair() -> io::Result<(OwnedHandle, OwnedHandle)> {
    connect(true, true)
}

fn connect(read_async: bool, duplex: bool) -> io::Result<(OwnedHandle, OwnedHandle)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name: Vec<u16> = format!(
        r"\\.\pipe\ptyra-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
    .encode_utf16()
    .chain([0])
    .collect();
    // SAFETY: terminated name, one local first-instance byte pipe, non-inheritable
    // handles. Each successful handle is immediately given a unique RAII owner.
    unsafe {
        let server = CreateNamedPipeW(
            name.as_ptr(),
            FILE_FLAG_FIRST_PIPE_INSTANCE
                | FILE_FLAG_OVERLAPPED
                | if duplex {
                    PIPE_ACCESS_INBOUND | PIPE_ACCESS_OUTBOUND
                } else if read_async {
                    PIPE_ACCESS_INBOUND
                } else {
                    PIPE_ACCESS_OUTBOUND
                },
            PIPE_REJECT_REMOTE_CLIENTS,
            1,
            if duplex {
                64
            } else {
                MAX_PTY_READ_BYTES as u32
            },
            if duplex {
                64
            } else {
                MAX_PTY_READ_BYTES as u32
            },
            0,
            null(),
        );
        if server == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let server = OwnedHandle::from_raw_handle(server);
        let client = CreateFileW(
            name.as_ptr(),
            if duplex {
                GENERIC_READ | GENERIC_WRITE
            } else if read_async {
                GENERIC_WRITE
            } else {
                GENERIC_READ
            },
            0,
            null(),
            OPEN_EXISTING,
            SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS,
            null_mut(),
        );
        if client == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let client = OwnedHandle::from_raw_handle(client);
        let mut connection = Buffer::<1>::new(server)?;
        if ConnectNamedPipe(
            connection.handle.as_raw_handle(),
            connection.overlapped.get(),
        ) == 0
        {
            let error = io::Error::last_os_error();
            match error.raw_os_error().map(|n| n as u32) {
                Some(ERROR_PIPE_CONNECTED) => {}
                // Unexpected after our own client connected; Drop cancels/acknowledges
                // before freeing the OVERLAPPED, even on this setup failure path.
                Some(ERROR_IO_PENDING) => {
                    connection.pending = true;
                    return Err(io::ErrorKind::WouldBlock.into());
                }
                _ => return Err(error),
            }
        }
        let mut client_pid = 0;
        if GetNamedPipeClientProcessId(connection.handle.as_raw_handle(), &mut client_pid) == 0 {
            return Err(io::Error::last_os_error());
        }
        if client_pid != std::process::id() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // Return an independent handle owner; the idle setup guard then drops.
        let server = connection.handle.try_clone()?;
        if read_async {
            Ok((server, client))
        } else {
            Ok((client, server))
        }
    }
}

pub(super) type Operation = Buffer<MAX_PTY_READ_BYTES>;
pub(super) struct Buffer<const N: usize> {
    handle: OwnedHandle,
    event: OwnedHandle,
    // Kernel writes while pending; the addresses stay stable when the session moves.
    overlapped: Box<UnsafeCell<OVERLAPPED>>,
    buffer: Box<UnsafeCell<[u8; N]>>,
    pending: bool,
}
impl<const N: usize> Buffer<N> {
    pub(super) fn new(handle: OwnedHandle) -> io::Result<Self> {
        // SAFETY: unnamed, non-inheritable manual-reset event; no external pointers.
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful CreateEventW transfers its unique owned handle.
        let event = unsafe { OwnedHandle::from_raw_handle(event) };
        let overlapped = OVERLAPPED {
            hEvent: event.as_raw_handle(),
            ..Default::default()
        };
        Ok(Self {
            handle,
            event,
            overlapped: Box::new(UnsafeCell::new(overlapped)),
            buffer: Box::new(UnsafeCell::new([0; N])),
            pending: false,
        })
    }
    pub(super) fn event(&self) -> BorrowedHandle<'_> {
        self.event.as_handle()
    }
    pub(super) fn pending_event(&self) -> Option<BorrowedHandle<'_>> {
        self.pending.then(|| self.event())
    }
    pub(super) fn cancellation_done(&mut self) -> io::Result<bool> {
        if !self.pending {
            return Ok(true);
        }
        match self.complete() {
            Ok(result) => Ok(result.is_some()),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotConnected | io::ErrorKind::BrokenPipe
                ) =>
            {
                Ok(true)
            }
            Err(error) => Err(error),
        }
    }
}
impl<const N: usize> PipeIo for Buffer<N> {
    fn start(&mut self, input: Option<&[u8]>) -> io::Result<Option<usize>> {
        assert!(!self.pending);
        let buffer = self.buffer.get_mut();
        let count = input.map_or(buffer.len(), |bytes| bytes.len());
        if count > buffer.len() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if let Some(bytes) = input {
            buffer[..count].copy_from_slice(bytes);
        }
        // SAFETY: no previous request is pending. Buffer and OVERLAPPED are unique,
        // stable heap allocations kept alive until completion (also during Drop).
        unsafe {
            *self.overlapped.get() = OVERLAPPED {
                hEvent: self.event.as_raw_handle(),
                ..Default::default()
            };
            if ResetEvent(self.event.as_raw_handle()) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut transferred = 0;
            let result = if input.is_some() {
                WriteFile(
                    self.handle.as_raw_handle(),
                    buffer.as_ptr(),
                    count as u32,
                    &mut transferred,
                    self.overlapped.get(),
                )
            } else {
                ReadFile(
                    self.handle.as_raw_handle(),
                    buffer.as_mut_ptr(),
                    count as u32,
                    &mut transferred,
                    self.overlapped.get(),
                )
            };
            if result != 0 {
                return Ok(Some(transferred as usize));
            }
            if io::Error::last_os_error().raw_os_error() == Some(ERROR_IO_PENDING as i32) {
                self.pending = true;
                Ok(None)
            } else {
                Err(last_error())
            }
        }
    }
    fn complete(&mut self) -> io::Result<Option<usize>> {
        assert!(self.pending);
        let mut transferred = 0;
        // SAFETY: matching live handle/OVERLAPPED; FALSE never waits on child I/O.
        let result = unsafe {
            GetOverlappedResult(
                self.handle.as_raw_handle(),
                self.overlapped.get(),
                &mut transferred,
                0,
            )
        };
        if result != 0 {
            self.pending = false;
            return Ok(Some(transferred as usize));
        }
        if io::Error::last_os_error().raw_os_error() == Some(ERROR_IO_INCOMPLETE as i32) {
            return Ok(None);
        }
        self.pending = false;
        Err(last_error())
    }
    fn data(&self) -> &[u8] {
        assert!(!self.pending);
        // SAFETY: completion was acknowledged; the kernel no longer writes this buffer.
        unsafe { &*self.buffer.get() }
    }
    fn cancel(&mut self) -> io::Result<()> {
        if self.pending {
            // SAFETY: cancellation targets exactly this live operation. It does not
            // free/reuse its memory and never means that cancellation already completed.
            if unsafe { CancelIoEx(self.handle.as_raw_handle(), self.overlapped.get()) } == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(ERROR_NOT_FOUND as i32) {
                    return Err(error);
                }
            }
        }
        Ok(())
    }
}
impl<const N: usize> Drop for Buffer<N> {
    fn drop(&mut self) {
        if self.pending {
            let _ = self.cancel();
            let mut transferred = 0;
            // SAFETY: local NPFS cancellation must be acknowledged before either
            // allocation is freed. This waits for kernel completion, never a reader
            // draining the pipe. A broken kernel driver can still stall teardown.
            unsafe {
                GetOverlappedResult(
                    self.handle.as_raw_handle(),
                    self.overlapped.get(),
                    &mut transferred,
                    1,
                );
            }
        }
    }
}
