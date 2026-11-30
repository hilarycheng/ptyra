//! Up to 64 Tabs exceed MsgWait's 63-handle limit. OS waits only signal the UI event.
use crate::window::windows::native::WindowWake;
use std::{
    ffi::c_void,
    marker::PhantomData,
    os::windows::io::{AsRawHandle, BorrowedHandle},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_FAILED, WAIT_OBJECT_0},
    System::Threading::*,
};

pub(super) fn ready(handle: Option<BorrowedHandle<'_>>) -> super::Result<bool> {
    let Some(handle) = handle else {
        return Ok(false);
    };
    // SAFETY: a borrowed live process/event, zero-time probe, no handle ownership transfer.
    match unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) } {
        WAIT_OBJECT_0 => Ok(true),
        WAIT_FAILED => Err("Windows PTY readiness failed"),
        _ => Ok(false),
    }
}

pub(super) struct Waits<'a> {
    entries: Vec<(HANDLE, Box<WindowWake>)>,
    _handles: PhantomData<BorrowedHandle<'a>>,
}
impl<'a> Waits<'a> {
    pub fn new(
        handles: impl IntoIterator<Item = BorrowedHandle<'a>>,
        wake: WindowWake,
    ) -> super::Result<Self> {
        let mut waits = Self {
            entries: Vec::new(),
            _handles: PhantomData,
        };
        for handle in handles {
            if waits.entries.len() == crate::tabs::MAX_TABS * 3 {
                return Err("Windows PTY wait limit");
            }
            let mut context = Box::new(wake.clone());
            let mut registration = null_mut();
            // SAFETY: boxed callback context is stable; the lifetime keeps each source handle
            // borrowed until Drop unregisters and joins every callback before freeing context.
            if unsafe {
                RegisterWaitForSingleObject(
                    &mut registration,
                    handle.as_raw_handle(),
                    Some(signal),
                    (&mut *context as *mut WindowWake).cast(),
                    INFINITE,
                    WT_EXECUTEONLYONCE | WT_EXECUTEINWAITTHREAD,
                )
            } == 0
            {
                return Err("Windows PTY wait registration failed");
            }
            waits.entries.push((registration, context));
        }
        Ok(waits)
    }
}
unsafe extern "system" fn signal(context: *mut c_void, _: bool) {
    // SAFETY: registration owns this WindowWake until synchronous unregister completes.
    let _ = unsafe { &*context.cast::<WindowWake>() }.wake();
}
impl Drop for Waits<'_> {
    fn drop(&mut self) {
        for (registration, _) in &self.entries {
            // SAFETY: called only by the UI owner, never from the callback. That callback
            // does only SetEvent, cannot hold a UI lock or wait for this thread.
            if unsafe { UnregisterWaitEx(*registration, INVALID_HANDLE_VALUE) } == 0 {
                // A failed join cannot safely release borrowed handles or callback memory.
                std::process::abort();
            }
        }
    }
}
