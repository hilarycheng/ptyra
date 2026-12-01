//! Windows ConPTY ownership and bounded asynchronous byte transport.
#[cfg(target_os = "windows")]
#[path = "exit.rs"]
mod exit;
#[cfg(target_os = "windows")]
#[path = "read.rs"]
mod read;
#[cfg(target_os = "windows")]
pub use exit::PtyExitError;
#[cfg(target_os = "windows")]
#[path = "resize.rs"]
mod resize;
use resize::ResizeState;
pub use resize::{PtyResizeError, PtyResizeResult, PtyResizeStatus, PtySize};
#[cfg(target_os = "windows")]
#[path = "write.rs"]
mod write;
#[cfg(target_os = "linux")]
use super::{read, resize, write};
#[cfg(target_os = "windows")]
pub use read::{
    MAX_PTY_READ_ATTEMPTS, MAX_PTY_READ_BYTES, PtyReadError, PtyReadResult, PtyReadStatus,
};
#[cfg(target_os = "windows")]
pub use write::{
    MAX_PTY_PENDING_BYTES, MAX_PTY_WRITE_ATTEMPTS, MAX_PTY_WRITE_BYTES, PtyEnqueueResult,
    PtyWriteError, PtyWriteFailure, PtyWriteResult, PtyWriteStatus,
};
#[cfg(target_os = "windows")]
#[path = "windows_native.rs"]
mod native;
#[path = "windows_shutdown.rs"]
mod shutdown;
#[path = "windows_io.rs"]
mod transport;
#[cfg(target_os = "windows")]
pub use native::{PtySession, PtySpawnRequest, default_shell};
#[cfg(target_os = "windows")]
pub use shutdown::ShutdownStatus;

use crate::{
    TabId,
    error::{AppError, Component},
};
use std::{cmp::Ordering, io};

const MAX_COMMAND_UNITS: usize = 32767;
const MAX_ENV_UNITS: usize = 32767;
const MAX_ARGS: usize = 256;

fn valid_size(size: PtySize) -> bool {
    size.rows != 0
        && size.columns != 0
        && size.rows <= i16::MAX as u16
        && size.columns <= i16::MAX as u16
        && usize::from(size.rows) * usize::from(size.columns) <= crate::terminal::MAX_GRID_CELLS
}

fn resize_conpty(
    state: &mut ResizeState,
    tab: TabId,
    size: PtySize,
    alive: impl FnOnce() -> io::Result<bool>,
    apply: impl FnOnce(PtySize) -> io::Result<()>,
) -> Result<PtyResizeResult, PtyResizeError> {
    let error = |e| PtyResizeError {
        tab,
        error: AppError::from_io(Component::Pty, e),
    };
    if !valid_size(size) {
        return Err(error(io::ErrorKind::InvalidInput.into()));
    }
    state.resize(tab, size, alive().map_err(error)?.then_some(apply))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnStage {
    Validate,
    Pipe,
    Console,
    Attributes,
    Spawn,
    #[cfg(target_os = "windows")]
    Io,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtySpawnError {
    pub tab: TabId,
    pub stage: SpawnStage,
    pub error: AppError,
    pub raw_os_error: Option<i32>,
}
fn failure(tab: TabId, stage: SpawnStage, error: io::Error) -> PtySpawnError {
    PtySpawnError {
        tab,
        stage,
        raw_os_error: error.raw_os_error(),
        error: AppError::from_io(Component::Pty, error),
    }
}

impl std::fmt::Display for PtySpawnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "stage {:?}: {}", self.stage, self.error)?;
        if let Some(code) = self.raw_os_error {
            write!(f, "; OS error {code} (0x{:08X})", code as u32)?;
        }
        Ok(())
    }
}

// UTF-16 stays intact, including unpaired surrogates accepted by Windows paths.
struct Request {
    tab: TabId,
    program: Vec<u16>,
    args: Vec<Vec<u16>>,
    cwd: Vec<u16>,
    environment: Vec<(Vec<u16>, Vec<u16>)>,
    size: PtySize,
}
struct Plan {
    tab: TabId,
    program: Vec<u16>,
    command_line: Vec<u16>,
    cwd: Vec<u16>,
    environment: Vec<u16>,
    size: PtySize,
}
fn absolute(path: &[u16]) -> bool {
    let slash = |c| c == 92 || c == 47;
    (path.len() >= 3 && matches!(path[0], 65..=90 | 97..=122) && path[1] == 58 && slash(path[2]))
        || (path.len() > 4 && path[0] == 92 && path[1] == 92)
}
fn ascii_eq(value: &[u16], expected: &[u8]) -> bool {
    value.len() == expected.len()
        && value
            .iter()
            .zip(expected)
            .all(|(&a, &b)| a <= 127 && (a as u8).eq_ignore_ascii_case(&b))
}
fn prepare(
    mut input: Request,
    compare: impl Fn(&[u16], &[u16]) -> Ordering,
) -> Result<Plan, PtySpawnError> {
    let invalid = || {
        failure(
            input.tab,
            SpawnStage::Validate,
            io::ErrorKind::InvalidInput.into(),
        )
    };
    if !valid_size(input.size)
        || !absolute(&input.program)
        || !absolute(&input.cwd)
        || input.args.len() > MAX_ARGS
        || input.program.contains(&34)
        || input.cwd.contains(&34)
        || !input
            .program
            .get(input.program.len().saturating_sub(4)..)
            .is_some_and(|s| ascii_eq(s, b".exe"))
    {
        return Err(invalid());
    }
    let mut total = 0;
    for text in [&input.program, &input.cwd].into_iter().chain(&input.args) {
        if text.contains(&0) || text.len() >= MAX_COMMAND_UNITS {
            return Err(invalid());
        }
        total += text.len() + 1;
        if total > MAX_COMMAND_UNITS {
            return Err(invalid());
        }
    }
    let mut environment_units = 1;
    for (key, value) in &input.environment {
        // Preserve Windows hidden entries (=C:, =::); '=' is only valid at index 0.
        if key.is_empty()
            || key == &[61]
            || key.contains(&0)
            || key[1..].contains(&61)
            || value.contains(&0)
        {
            return Err(invalid());
        }
        environment_units += key.len() + value.len() + 2;
        if environment_units > MAX_ENV_UNITS {
            return Err(invalid());
        }
    }
    input.environment.sort_by(|a, b| compare(&a.0, &b.0));
    let mut environment = Vec::new();
    for (key, value) in input.environment {
        environment.extend(key);
        environment.push(61);
        environment.extend(value);
        environment.push(0);
    }
    if environment.is_empty() {
        environment.push(0);
    }
    environment.push(0);
    let mut command_line = vec![34];
    command_line.extend(&input.program);
    command_line.push(34);
    for arg in &input.args {
        if !arg.is_empty() && !arg.iter().any(|unit| matches!(unit, 9 | 32 | 34)) {
            command_line.push(32);
            command_line.extend(arg);
            continue;
        }
        command_line.extend([32, 34]);
        let mut slashes = 0;
        for &unit in arg {
            if unit == 92 {
                slashes += 1;
                continue;
            }
            command_line.extend(std::iter::repeat_n(
                92,
                if unit == 34 { slashes * 2 + 1 } else { slashes },
            ));
            command_line.push(unit);
            slashes = 0;
        }
        command_line.extend(std::iter::repeat_n(92, slashes * 2));
        command_line.push(34);
    }
    command_line.push(0);
    if command_line.len() > MAX_COMMAND_UNITS {
        return Err(invalid());
    }
    input.program.push(0);
    input.cwd.push(0);
    Ok(Plan {
        tab: input.tab,
        program: input.program,
        command_line,
        cwd: input.cwd,
        environment,
        size: input.size,
    })
}

trait Backend {
    type Handle;
    type Console;
    type Attributes;
    type Child;
    fn pipe(&mut self, read_async: bool) -> io::Result<(Self::Handle, Self::Handle)>;
    fn console(
        &mut self,
        size: PtySize,
        input: &Self::Handle,
        output: &Self::Handle,
    ) -> io::Result<Self::Console>;
    fn attributes(&mut self, console: &Self::Console) -> io::Result<Self::Attributes>;
    fn spawn(&mut self, plan: &mut Plan, attributes: &Self::Attributes) -> io::Result<Self::Child>;
}
// Close pipes, stop the direct child, then close ConPTY, including partial failure:
// neither a final frame nor a child still starting may hold teardown open.
struct Spawned<B: Backend> {
    input: Option<B::Handle>,
    output: Option<B::Handle>,
    console_input: Option<B::Handle>,
    console_output: Option<B::Handle>,
    child: Option<B::Child>,
    console: Option<B::Console>,
    tab: TabId,
}
fn spawn_with_backend<B: Backend>(
    mut plan: Plan,
    backend: &mut B,
) -> Result<Spawned<B>, PtySpawnError> {
    let mut owned = Spawned {
        input: None,
        output: None,
        console_input: None,
        console_output: None,
        console: None,
        child: None,
        tab: plan.tab,
    };
    let (read, write) = backend
        .pipe(false)
        .map_err(|e| failure(plan.tab, SpawnStage::Pipe, e))?;
    owned.console_input = Some(read);
    owned.input = Some(write);
    let (read, write) = backend
        .pipe(true)
        .map_err(|e| failure(plan.tab, SpawnStage::Pipe, e))?;
    owned.output = Some(read);
    owned.console_output = Some(write);
    owned.console = Some(
        backend
            .console(
                plan.size,
                owned.console_input.as_ref().unwrap(),
                owned.console_output.as_ref().unwrap(),
            )
            .map_err(|e| failure(plan.tab, SpawnStage::Console, e))?,
    );
    let attributes = backend
        .attributes(owned.console.as_ref().unwrap())
        .map_err(|e| failure(plan.tab, SpawnStage::Attributes, e))?;
    owned.child = Some(
        backend
            .spawn(&mut plan, &attributes)
            .map_err(|e| failure(plan.tab, SpawnStage::Spawn, e))?,
    );
    owned.console_input.take();
    owned.console_output.take();
    Ok(owned)
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "windows_resize_tests.rs"]
mod resize_tests;
