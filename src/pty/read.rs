use crate::{
    TabId,
    error::{AppError, Component},
};
use std::io;

/// Maximum bytes returned by one read, even with a larger caller buffer.
pub const MAX_PTY_READ_BYTES: usize = 16 * 1024;
/// Interrupted syscalls yield back to the caller after this many attempts.
pub const MAX_PTY_READ_ATTEMPTS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PtyReadStatus {
    /// Only buffer[..length] contains valid new bytes; no decoding is performed.
    Data(usize),
    /// Wait for readability; do not busy-poll.
    WouldBlock,
    /// Retry budget exhausted; reschedule without a tight retry loop.
    Interrupted,
    /// Permanent end of this read stream, independent of child exit status.
    Eof,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtyReadResult {
    pub tab: TabId,
    pub status: PtyReadStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtyReadError {
    pub tab: TabId,
    pub error: AppError,
}

#[derive(Default)]
pub(super) struct ReadState {
    pub(super) eof: bool,
}

impl ReadState {
    pub(super) fn read<R: io::Read>(
        &mut self,
        tab: TabId,
        reader: Option<&mut R>,
        buffer: &mut [u8],
    ) -> Result<PtyReadResult, PtyReadError> {
        let result = |status| Ok(PtyReadResult { tab, status });
        let error = |error| PtyReadError {
            tab,
            error: AppError::from_io(Component::Pty, error),
        };
        if buffer.is_empty() {
            return Err(error(io::ErrorKind::InvalidInput.into()));
        }
        if self.eof || reader.is_none() {
            self.eof = true;
            return result(PtyReadStatus::Eof);
        }
        let reader = reader.expect("checked reader presence");
        let limit = buffer.len().min(MAX_PTY_READ_BYTES);
        for _ in 0..MAX_PTY_READ_ATTEMPTS {
            match reader.read(&mut buffer[..limit]) {
                Ok(0) => {
                    self.eof = true;
                    return result(PtyReadStatus::Eof);
                }
                Ok(n) if n <= limit => return result(PtyReadStatus::Data(n)),
                Ok(_) => return Err(error(io::ErrorKind::InvalidData.into())),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    return result(PtyReadStatus::WouldBlock);
                }
                // Linux masters report EIO after slave closure; Windows pipes
                // translate their own broken-pipe error before reaching this layer.
                #[cfg(target_os = "linux")]
                Err(e) if e.raw_os_error() == Some(nix::libc::EIO) => {
                    self.eof = true;
                    return result(PtyReadStatus::Eof);
                }
                Err(e) => return Err(error(e)),
            }
        }
        result(PtyReadStatus::Interrupted)
    }
}
