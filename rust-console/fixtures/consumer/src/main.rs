#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use rust_console::probe;

fn main() -> std::io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--probe-client") {
        std::process::exit(if probe::client().is_ok() { 0 } else { 1 });
    }
    let report = probe::run(&["--probe-client"])?;
    report.verify(std::process::id())?;
    println!("{report:?}");
    Ok(())
}
