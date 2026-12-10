#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
#[path = "../rust-console/probe.rs"]
mod evidence;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
#[path = "../rust-console/probe/native.rs"]
mod native;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
use evidence::Report;

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn main() -> std::process::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--client") {
        // child 不寫 Console，避免錯誤報告額外觸發待驗證 API。
        return if native::client().is_ok() {
            std::process::ExitCode::SUCCESS
        } else {
            std::process::ExitCode::FAILURE
        };
    }
    let result = native::run(&["--client"]).and_then(|report| {
        report.verify(std::process::id())?;
        println!("{report:?}");
        Ok(())
    });
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Rust Console probe: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
fn main() -> std::process::ExitCode {
    eprintln!("Rust Console probe 只支援 Windows x64");
    std::process::ExitCode::FAILURE
}
