use crate::{
    AppEvent, TabId,
    error::{AppError, Component},
};
use std::{io, process::ExitStatus};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtyExitError {
    pub tab: TabId,
    pub error: AppError,
}

#[derive(Default)]
pub(super) struct ExitState {
    delivered: bool,
}

impl ExitState {
    pub(super) fn take_event(
        &mut self,
        tab: TabId,
        wait: impl FnOnce() -> io::Result<Option<ExitStatus>>,
    ) -> Result<Option<AppEvent>, PtyExitError> {
        if self.delivered {
            return Ok(None);
        }
        let status = wait().map_err(|e| PtyExitError {
            tab,
            error: AppError::from_io(Component::Pty, e),
        })?;
        Ok(status.map(|status| {
            self.delivered = true;
            AppEvent::PtyExited { tab, status }
        }))
    }
}
