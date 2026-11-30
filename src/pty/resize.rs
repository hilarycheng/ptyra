use crate::{
    TabId,
    error::{AppError, Component},
};
use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtySize {
    pub rows: u16,
    pub columns: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PtyResizeStatus {
    Unchanged,
    Resized,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtyResizeResult {
    pub tab: TabId,
    pub size: PtySize,
    pub status: PtyResizeStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtyResizeError {
    pub tab: TabId,
    pub error: AppError,
}

pub(super) struct ResizeState {
    pub(super) size: PtySize,
}
impl ResizeState {
    pub(super) fn resize<F: FnOnce(PtySize) -> io::Result<()>>(
        &mut self,
        tab: TabId,
        size: PtySize,
        apply: Option<F>,
    ) -> Result<PtyResizeResult, PtyResizeError> {
        let error = |e| PtyResizeError {
            tab,
            error: AppError::from_io(Component::Pty, e),
        };
        if size.rows == 0 || size.columns == 0 {
            return Err(error(io::ErrorKind::InvalidInput.into()));
        }
        let Some(apply) = apply else {
            return Err(error(io::ErrorKind::NotConnected.into()));
        };
        if self.size == size {
            return Ok(PtyResizeResult {
                tab,
                size,
                status: PtyResizeStatus::Unchanged,
            });
        }
        apply(size).map_err(error)?;
        self.size = size;
        Ok(PtyResizeResult {
            tab,
            size,
            status: PtyResizeStatus::Resized,
        })
    }
}
