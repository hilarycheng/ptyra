//! HWND and HGLOBAL ownership stay on the window thread; payload is never logged.
use super::{Adapter, Error};
#[cfg(test)]
mod tests;
use crate::window::windows::native::NativeWindow;
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{GetLastError, GlobalFree, HGLOBAL, SetLastError},
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardOwner,
            GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
            SetClipboardData,
        },
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
    },
};

pub struct Memory(HGLOBAL);
impl Drop for Memory {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: only unpublished, unlocked allocations remain owned here.
            unsafe {
                GlobalFree(self.0);
            }
        }
    }
}

impl super::read::Reader for Clipboard<'_> {
    fn identity(&self) -> (usize, u32) {
        // SAFETY: scalar metadata only, no payload or borrowed memory escapes.
        unsafe { (GetClipboardOwner() as usize, GetClipboardSequenceNumber()) }
    }
    fn open(&mut self) -> Result<(), Error> {
        Adapter::open(self)
    }
    fn close(&mut self) -> Result<(), Error> {
        Adapter::close(self)
    }
    fn unicode(&mut self, limit: usize) -> Result<String, Error> {
        // SAFETY: Clipboard remains open throughout; borrowed HGLOBAL is never freed.
        unsafe {
            if IsClipboardFormatAvailable(13) == 0 {
                return Err(Error::Unavailable);
            }
            // shortcut: delayed-render owners can stall this synchronous API; use a bounded worker if desktop testing exposes stalls.
            let handle = GetClipboardData(13);
            if handle.is_null() {
                return Err(Error::Failed);
            }
            let size = GlobalSize(handle);
            if size < 2 || !size.is_multiple_of(2) {
                return Err(Error::InvalidText);
            }
            if limit > crate::clipboard::read::MAX_PASTE_BYTES {
                return Err(Error::TooLarge);
            }
            let pointer = GlobalLock(handle).cast::<u16>();
            if pointer.is_null() {
                return Err(Error::Failed);
            }
            // GlobalSize may include allocator padding; scan at most limit + NUL units.
            let units = std::slice::from_raw_parts(pointer, (size / 2).min(limit + 1));
            let result = super::read::decode(units, limit);
            SetLastError(0);
            let unlocked = GlobalUnlock(handle) != 0 || GetLastError() == 0;
            result.and_then(|text| {
                if unlocked {
                    Ok(text)
                } else {
                    Err(Error::Failed)
                }
            })
        }
    }
}
pub struct Clipboard<'a> {
    window: &'a NativeWindow,
    opened: bool,
}
impl<'a> Clipboard<'a> {
    pub fn new(window: &'a NativeWindow) -> Self {
        Self {
            window,
            opened: false,
        }
    }
}
impl Drop for Clipboard<'_> {
    fn drop(&mut self) {
        if self.opened {
            // SAFETY: bounded retry on the same thread after a failed close.
            unsafe {
                CloseClipboard();
            }
        }
    }
}
impl Adapter for Clipboard<'_> {
    type Memory = Memory;
    fn allocate(&mut self, units: &[u16]) -> Result<Memory, Error> {
        // SAFETY: checked slice size, movable allocation, matching lock/unlock, no aliases.
        unsafe {
            let memory = Memory(GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of_val(units)));
            if memory.0.is_null() {
                return Err(Error::Failed);
            }
            let pointer = GlobalLock(memory.0).cast::<u16>();
            if pointer.is_null() {
                return Err(Error::Failed);
            }
            std::ptr::copy_nonoverlapping(units.as_ptr(), pointer, units.len());
            SetLastError(0);
            if GlobalUnlock(memory.0) == 0 && GetLastError() != 0 {
                return Err(Error::Failed);
            }
            Ok(memory)
        }
    }
    fn open(&mut self) -> Result<(), Error> {
        let hwnd = self.window.live_hwnd().map_err(|_| Error::Failed)?;
        // SAFETY: borrowed live HWND on its owning thread; never use a NULL owner.
        if unsafe { OpenClipboard(hwnd) } == 0 {
            return Err(Error::Busy);
        }
        self.opened = true;
        Ok(())
    }
    fn empty(&mut self) -> Result<(), Error> {
        // SAFETY: publication calls this only after successful OpenClipboard.
        if unsafe { EmptyClipboard() } == 0 {
            Err(Error::Failed)
        } else {
            Ok(())
        }
    }
    fn set(&mut self, memory: &mut Memory) -> Result<(), Error> {
        // SAFETY: CF_UNICODETEXT (13), bounded NUL-terminated unlocked movable memory.
        if unsafe { SetClipboardData(13, memory.0) }.is_null() {
            return Err(Error::Failed);
        }
        memory.0 = null_mut();
        Ok(())
    }
    fn close(&mut self) -> Result<(), Error> {
        // SAFETY: paired on the opening thread, including failed publication paths.
        if unsafe { CloseClipboard() } == 0 {
            return Err(Error::Failed);
        }
        self.opened = false;
        Ok(())
    }
}
