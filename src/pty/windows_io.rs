use super::read::MAX_PTY_READ_BYTES;
use super::write::MAX_PTY_WRITE_BYTES;
use std::{io, ops::Range};

/// One owned, fixed-buffer operation; None means completion will signal its event.
pub(super) trait PipeIo {
    fn start(&mut self, input: Option<&[u8]>) -> io::Result<Option<usize>>;
    fn complete(&mut self) -> io::Result<Option<usize>>;
    fn data(&self) -> &[u8];
    fn cancel(&mut self) -> io::Result<()>;
}
pub(super) struct Reader<P> {
    pub(super) pipe: P,
    ready: Range<usize>,
    pending: bool,
    eof: bool,
    closed: bool,
}
impl<P: PipeIo> Reader<P> {
    pub(super) fn new(pipe: P) -> Self {
        Self {
            pipe,
            ready: 0..0,
            pending: false,
            eof: false,
            closed: false,
        }
    }
    pub(super) fn prime(&mut self) -> io::Result<()> {
        if self.closed {
            return Err(io::ErrorKind::NotConnected.into());
        }
        if !self.ready.is_empty() || self.eof {
            return Ok(());
        }
        let result = if self.pending {
            self.pipe.complete()
        } else {
            self.pipe.start(None)
        };
        match result {
            Ok(None) => {
                self.pending = true;
                Ok(())
            }
            Ok(Some(n)) if n <= MAX_PTY_READ_BYTES && n <= self.pipe.data().len() => {
                self.pending = false;
                self.ready = 0..n;
                self.eof = n == 0;
                Ok(())
            }
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => {
                self.pending = false;
                self.eof = true;
                Ok(())
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                ) =>
            {
                Err(e)
            }
            result => {
                self.closed = true;
                Err(result
                    .err()
                    .unwrap_or_else(|| io::ErrorKind::InvalidData.into()))
            }
        }
    }
    pub(super) fn cancel(&mut self) -> io::Result<()> {
        self.closed = true;
        self.pipe.cancel()
    }
    pub(super) fn open(&self) -> bool {
        !self.closed && !self.eof
    }
}
impl<P: PipeIo> io::Read for Reader<P> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        self.prime()?;
        if self.eof {
            return Ok(0);
        }
        if self.ready.is_empty() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let length = buffer.len().min(self.ready.len());
        buffer[..length]
            .copy_from_slice(&self.pipe.data()[self.ready.start..self.ready.start + length]);
        self.ready.start += length;
        Ok(length)
    }
}
// Pending completion acknowledges the unchanged queue prefix; only append while pending.
pub(super) struct Writer<P> {
    pub(super) pipe: P,
    pending: usize,
    closed: bool,
}
impl<P: PipeIo> Writer<P> {
    pub(super) fn new(pipe: P) -> Self {
        Self {
            pipe,
            pending: 0,
            closed: false,
        }
    }
    pub(super) fn cancel(&mut self) -> io::Result<()> {
        self.closed = true;
        self.pipe.cancel()
    }
    pub(super) fn open(&self) -> bool {
        !self.closed
    }
    pub(super) fn pending(&self) -> bool {
        self.pending != 0 && !self.closed
    }
}
impl<P: PipeIo> io::Write for Writer<P> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.closed {
            return Err(io::ErrorKind::NotConnected.into());
        }
        if bytes.is_empty() {
            return Ok(0);
        }
        let count = bytes.len().min(MAX_PTY_WRITE_BYTES);
        let result = if self.pending != 0 {
            self.pipe.complete()
        } else {
            self.pipe.start(Some(&bytes[..count]))
        };
        let submitted = if self.pending == 0 {
            count
        } else {
            self.pending
        };
        match result {
            Ok(None) => {
                self.pending = submitted;
                Err(io::ErrorKind::WouldBlock.into())
            }
            Ok(Some(n)) if n != 0 && n <= submitted && n <= bytes.len() => {
                self.pending = 0;
                Ok(n)
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                ) =>
            {
                Err(e)
            }
            result => {
                self.closed = true;
                Err(match result {
                    Ok(Some(0)) => io::ErrorKind::WriteZero.into(),
                    Err(e) => e,
                    _ => io::ErrorKind::InvalidData.into(),
                })
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
#[path = "windows_io_tests.rs"]
mod tests;
