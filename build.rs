use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=assets/ptyra.ico");
    println!("cargo:rerun-if-changed=assets/ptyra.rc");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut command;
    let resource;
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        resource = out.join("ptyra.res");
        let bin = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
            .join("Windows Kits/10/bin");
        let rc = fs::read_dir(bin)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path().join("x64/rc.exe"))
            .filter(|path| path.is_file())
            .max()
            .unwrap_or_else(|| "rc.exe".into());
        command = Command::new(rc);
        command.args(["/nologo", "/fo"]).arg(&resource);
    } else {
        resource = out.join("ptyra.o");
        command = Command::new("windres");
        command.arg("-o").arg(&resource);
    }
    let status = command
        .current_dir("assets")
        .arg("ptyra.rc")
        .status()
        .expect("找不到 Windows 資源編譯器，請檢查 Windows SDK 或 MinGW");
    assert!(status.success(), "Windows 圖示編譯失敗");
    println!("cargo:rustc-link-arg={}", resource.display());
}
