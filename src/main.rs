use std::path::PathBuf;
use std::process::ExitCode;

#[cfg(target_os = "windows")]
fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let path = match args.next() {
        Some(flag) if flag == "--config" => match args.next().filter(|_| args.next().is_none()) {
            Some(path) => Some(PathBuf::from(path)),
            None => {
                eprintln!("Usage: ptyra [--config PATH]");
                return ExitCode::FAILURE;
            }
        },
        Some(_) => {
            eprintln!("Usage: ptyra [--config PATH]");
            return ExitCode::FAILURE;
        }
        None => std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("ptyra/config.toml")),
    };
    let result = path
        .map(|p| ptyra::config::load::load_config(&p))
        .transpose()
        .map_err(|e| e.to_string())
        .and_then(|config| ptyra::runtime::run(config.unwrap_or_default()).map_err(str::to_owned));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Ptyra: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "linux")]
fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let path = match args.next() {
        Some(flag) if flag == "--install" && args.next().is_none() => {
            return install();
        }
        Some(flag) if flag == "--config" => {
            let Some(path) = args.next().filter(|_| args.next().is_none()) else {
                eprintln!("Usage: ptyra [--config PATH | --install]");
                return ExitCode::FAILURE;
            };
            Some(PathBuf::from(path))
        }
        Some(_) => {
            eprintln!("Usage: ptyra [--config PATH | --install]");
            return ExitCode::FAILURE;
        }
        None => std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .map(|base| base.join("ptyra/config.toml")),
    };
    let (config, file) = if let Some(path) = path {
        let path = match std::path::absolute(&path) {
            Ok(path) => path,
            Err(_) => {
                eprintln!("Ptyra: cannot resolve config path");
                return ExitCode::FAILURE;
            }
        };
        match ptyra::config::load::load_with_source(&path) {
            Ok((config, source)) => (config, Some((path, source))),
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        (ptyra::config::Config::default(), None)
    };
    match ptyra::runtime::run_with_config_file(config, file) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Ptyra: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "linux")]
fn install() -> ExitCode {
    let result = (|| {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| "HOME is not set".to_owned())?;
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"));
        let plan = ptyra::install::InstallPlan::user_local_xdg(&home, &data)
            .map_err(|error| error.to_string())?;
        let receipt = if plan.files()[0]
            .try_exists()
            .map_err(|error| error.to_string())?
        {
            let receipt = plan
                .install_launcher()
                .map_err(|error| format!("{error:?}"))?;
            println!("Using existing {}", plan.files()[0].display());
            receipt
        } else {
            let binary = std::env::current_exe().map_err(|error| error.to_string())?;
            plan.install(&binary)
                .map_err(|error| format!("{error:?}"))?
        };
        for file in receipt.files() {
            println!("Installed {}", file.path().display());
        }
        Ok::<_, String>(())
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Ptyra install: {error}");
            ExitCode::FAILURE
        }
    }
}
