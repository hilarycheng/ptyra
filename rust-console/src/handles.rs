//! Windows handle 建立及 ownership 邊界；釋放沿用標準庫 OwnedHandle。
use std::{
    ffi::c_void,
    io,
    mem::size_of,
    os::windows::io::{AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE},
    System::Threading::CreateEventW,
};

// ABI 來源：Microsoft Terminal f88b209f1e57e1d8ca35977260c3cddacccaeb31，dep/Console/condrv.h。
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct IoStatus {
    pub(crate) status: usize,
    pub(crate) information: usize,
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
    assert!(size_of::<IoStatus>() == 16);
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

/// 接管新建立嘅 handle；null／INVALID_HANDLE_VALUE 只回傳錯誤。
///
/// # Safety
/// 有效 handle 必須由 caller 獨佔、可用 CloseHandle 釋放，且未曾轉移或借出 ownership。
pub(crate) unsafe fn adopt(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: caller 保證係新建立、有效且獨佔嘅 handle。
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

pub(crate) fn open(
    name: &str,
    parent: Option<BorrowedHandle<'_>>,
    inherit: bool,
) -> io::Result<OwnedHandle> {
    let mut text: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let mut unicode = UnicodeString {
        length: ((text.len() - 1) * 2) as u16,
        maximum_length: (text.len() * 2) as u16,
        buffer: text.as_mut_ptr(),
    };
    let attributes = ObjectAttributes {
        length: size_of::<ObjectAttributes>() as u32,
        root: parent.map_or(null_mut(), |handle| handle.as_raw_handle()),
        name: &mut unicode,
        attributes: 0x40 | if inherit { 2 } else { 0 },
        security: null_mut(),
        qos: null_mut(),
    };
    let mut handle = null_mut();
    let mut status = IoStatus::default();
    // SAFETY: caller 使用固定有界名稱；結構、UTF-16 及 parent 借用維持至 NtOpenFile 返回。
    let result = unsafe {
        NtOpenFile(
            &mut handle,
            if parent.is_none() {
                0x10000000
            } else {
                0xc0100000
            },
            &attributes,
            &mut status,
            7,
            if parent.is_none() { 0 } else { 0x20 },
        )
    };
    if result < 0 {
        // SAFETY: 純 NTSTATUS 轉換，唔持有任何 pointer。
        return Err(io::Error::from_raw_os_error(
            unsafe { RtlNtStatusToDosError(result) } as i32,
        ));
    }
    // SAFETY: NtOpenFile 成功建立新 handle，尚未轉移 ownership。
    unsafe { adopt(handle) }
}

pub(crate) fn event() -> io::Result<OwnedHandle> {
    // SAFETY: 無名 manual-reset event，無繼承／外部 pointer；新 handle 即時轉移至 OwnedHandle。
    unsafe { adopt(CreateEventW(null(), 1, 0, null())) }
}

pub(crate) enum ServerSlot {
    Server,
    Event,
    InputAvailable,
}

pub(crate) struct ServerHandles<H> {
    pub(crate) server: H,
    pub(crate) event: H,
    pub(crate) input_available: H,
}

impl<H> ServerHandles<H> {
    pub(crate) fn acquire(mut create: impl FnMut(ServerSlot) -> io::Result<H>) -> io::Result<Self> {
        Ok(Self {
            server: create(ServerSlot::Server)?,
            event: create(ServerSlot::Event)?,
            input_available: create(ServerSlot::InputAvailable)?,
        })
    }
}

pub(crate) enum StartupSlot {
    Reference,
    Input,
    Output,
}

pub(crate) struct StartupHandles<H> {
    pub(crate) reference: H,
    pub(crate) input: H,
    pub(crate) output: H,
}

impl<H> StartupHandles<H> {
    pub(crate) fn acquire(
        mut create: impl FnMut(StartupSlot) -> io::Result<H>,
    ) -> io::Result<Self> {
        Ok(Self {
            reference: create(StartupSlot::Reference)?,
            input: create(StartupSlot::Input)?,
            output: create(StartupSlot::Output)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, io, rc::Rc};

    #[derive(Default)]
    struct Ledger {
        attempted: Vec<usize>,
        acquired: Vec<usize>,
        closed: Vec<usize>,
    }

    struct FakeHandle {
        id: usize,
        ledger: Rc<RefCell<Ledger>>,
    }

    impl Drop for FakeHandle {
        fn drop(&mut self) {
            self.ledger.borrow_mut().closed.push(self.id);
        }
    }

    fn acquire_fake(
        id: usize,
        fail_at: usize,
        ledger: &Rc<RefCell<Ledger>>,
    ) -> io::Result<FakeHandle> {
        let mut state = ledger.borrow_mut();
        assert_eq!(id, state.attempted.len());
        state.attempted.push(id);
        if id == fail_at {
            return Err(io::Error::other("注入 handle 建立失敗"));
        }
        state.acquired.push(id);
        Ok(FakeHandle {
            id,
            ledger: Rc::clone(ledger),
        })
    }

    fn check_transfer(handles: [FakeHandle; 3], ledger: &Rc<RefCell<Ledger>>) {
        {
            let borrowed = &handles[0];
            assert_eq!(borrowed.id, 0);
            assert!(ledger.borrow().closed.is_empty());
        }
        let [transferred, second, third] = handles;
        drop(second);
        drop(third);
        assert!(!ledger.borrow().closed.contains(&transferred.id));
        drop(transferred);
    }

    fn check_closed(ledger: &Rc<RefCell<Ledger>>, fail_at: usize) {
        let state = ledger.borrow();
        assert_eq!(
            state.attempted,
            (0..(fail_at + 1).min(3)).collect::<Vec<_>>()
        );
        assert_eq!(state.acquired, (0..fail_at.min(3)).collect::<Vec<_>>());
        let mut closed = state.closed.clone();
        closed.sort_unstable();
        assert_eq!(closed, state.acquired);
    }

    #[test]
    fn rust_console_handles_close_once_on_failure() {
        for fail_at in 0..=3 {
            let ledger = Rc::new(RefCell::new(Ledger::default()));
            let result = ServerHandles::acquire(|slot| {
                let id = match slot {
                    ServerSlot::Server => 0,
                    ServerSlot::Event => 1,
                    ServerSlot::InputAvailable => 2,
                };
                acquire_fake(id, fail_at, &ledger)
            });
            assert_eq!(result.is_ok(), fail_at == 3);
            if let Ok(handles) = result {
                check_transfer(
                    [handles.server, handles.event, handles.input_available],
                    &ledger,
                );
            }
            check_closed(&ledger, fail_at);

            let ledger = Rc::new(RefCell::new(Ledger::default()));
            let result = StartupHandles::acquire(|slot| {
                let id = match slot {
                    StartupSlot::Reference => 0,
                    StartupSlot::Input => 1,
                    StartupSlot::Output => 2,
                };
                acquire_fake(id, fail_at, &ledger)
            });
            assert_eq!(result.is_ok(), fail_at == 3);
            if let Ok(handles) = result {
                check_transfer([handles.reference, handles.input, handles.output], &ledger);
            }
            check_closed(&ledger, fail_at);
        }
    }

    #[test]
    fn rust_console_native_handle_borrow_duplicate_and_transfer() {
        use std::os::windows::io::{AsHandle, AsRawHandle};
        use windows_sys::Win32::{
            Foundation::{INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT},
            System::Threading::{SetEvent, WaitForSingleObject},
        };

        let original = event().unwrap();
        let duplicate = {
            let borrowed = original.as_handle();
            borrowed.try_clone_to_owned().unwrap()
        };
        // SAFETY: 本測試擁有有效 event，零 timeout 唔會阻塞。
        assert_eq!(
            unsafe { WaitForSingleObject(original.as_raw_handle(), 0) },
            WAIT_TIMEOUT
        );
        let transferred = duplicate;
        drop(original);
        // SAFETY: duplicate 擁有獨立 handle；原 owner 釋放後仍然有效。
        assert_ne!(unsafe { SetEvent(transferred.as_raw_handle()) }, 0);
        // SAFETY: 同上，只查詢本測試建立嘅 event。
        assert_eq!(
            unsafe { WaitForSingleObject(transferred.as_raw_handle(), 0) },
            WAIT_OBJECT_0
        );
        drop(transferred);

        // SAFETY: invalid sentinel 必須被拒絕；無任何真實 handle ownership 轉移。
        assert!(unsafe { adopt(std::ptr::null_mut()) }.is_err());
        // SAFETY: 同上。
        assert!(unsafe { adopt(INVALID_HANDLE_VALUE) }.is_err());
    }
}
