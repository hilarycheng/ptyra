#[cfg(target_os = "linux")]
fn main() -> Result<(), &'static str> {
    ptyra::runtime::renderer_probe::main()
}

#[cfg(not(target_os = "linux"))]
fn main() -> Result<(), &'static str> {
    Err("renderer_probe requires the Linux Wayland/EGL runtime")
}
