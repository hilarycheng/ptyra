use super::{ConfigError, error};
use std::{ffi::OsString, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shell {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
}

impl Shell {
    pub(super) fn from_value(value: &toml::Value) -> Result<Self, ConfigError> {
        let table = value
            .as_table()
            .ok_or_else(|| error("shell", "expected table"))?;
        if table
            .keys()
            .any(|key| !matches!(key.as_str(), "program" | "args" | "cwd"))
        {
            return Err(error("shell", "unknown field"));
        }
        let program = table
            .get("program")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| error("shell.program", "expected executable path string"))?
            .to_owned();
        let args = match table.get("args") {
            None => Vec::new(),
            Some(value) => value
                .as_array()
                .ok_or_else(|| error("shell.args", "expected array of strings"))?
                .iter()
                .map(|arg| {
                    arg.as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| error("shell.args", "expected array of strings"))
                })
                .collect::<Result<_, _>>()?,
        };
        let cwd = table
            .get("cwd")
            .map(|value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| error("shell.cwd", "expected directory path string"))
            })
            .transpose()?;
        let shell = Self { program, args, cwd };
        shell.validate()?;
        Ok(shell)
    }

    pub(super) fn validate(&self) -> Result<(), ConfigError> {
        if !Path::new(&self.program).is_absolute() || self.program.contains('\0') {
            return Err(error(
                "shell.program",
                "expected absolute executable path without NUL",
            ));
        }
        #[cfg(windows)]
        if self.program.contains('"')
            || !Path::new(&self.program)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        {
            return Err(error(
                "shell.program",
                "expected absolute .exe path without quotes",
            ));
        }
        if self.args.len() > 256 || self.args.iter().any(|arg| arg.contains('\0')) {
            return Err(error(
                "shell.args",
                "expected at most 256 arguments without NUL",
            ));
        }
        let units: usize = std::iter::once(&self.program)
            .chain(&self.args)
            .map(|value| value.encode_utf16().count() + 1)
            .sum();
        if let Some(cwd) = &self.cwd {
            #[cfg(windows)]
            let invalid = cwd.contains('"') || units + cwd.encode_utf16().count() + 1 > 32767;
            #[cfg(target_os = "linux")]
            let invalid = cwd.len() > crate::pty::MAX_CWD_BYTES;
            if invalid || !Path::new(cwd).is_absolute() || cwd.contains('\0') {
                return Err(error(
                    "shell.cwd",
                    "expected absolute directory within path limits",
                ));
            }
        }
        if units > 32767 {
            return Err(error(
                "shell",
                "program and arguments exceed 32767 UTF-16 units",
            ));
        }
        Ok(())
    }

    pub(crate) fn command(&self) -> (OsString, Vec<OsString>) {
        (
            self.program.clone().into(),
            self.args.iter().map(OsString::from).collect(),
        )
    }
}

pub(crate) fn working_directory(shell: Option<&Shell>) -> Result<std::path::PathBuf, &'static str> {
    match shell.and_then(|s| s.cwd.as_deref()) {
        Some(path) if Path::new(path).is_dir() => Ok(path.into()),
        Some(_) => Err("shell.cwd: directory missing or inaccessible"),
        None => std::env::current_dir().map_err(|_| "Shell working directory unavailable"),
    }
}
