#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

#[path = "../rust-console/probe.rs"]
mod evidence;
#[path = "../rust-console/probe/native.rs"]
mod native;
use evidence::Report;

#[test]
fn rust_console_native_attach_probe_reports_real_backend() {
    let verified = Report {
        host_pid: 100,
        client_pid: 200,
        connected: true,
        mode_calls: 2,
        disconnected: true,
        client_exit: 0,
    };
    verified.verify(100).unwrap();
    for incomplete in [
        Report {
            host_pid: 300,
            ..verified
        },
        Report {
            client_pid: 100,
            ..verified
        },
        Report {
            client_pid: 0,
            ..verified
        },
        Report {
            connected: false,
            ..verified
        },
        Report {
            mode_calls: 0,
            ..verified
        },
        Report {
            mode_calls: 1,
            ..verified
        },
        Report {
            disconnected: false,
            ..verified
        },
        Report {
            client_exit: 1,
            ..verified
        },
    ] {
        assert!(incomplete.verify(100).is_err(), "{incomplete:?}");
    }
}

#[test]
fn windows_rust_console_native_attach() {
    let report = native::run(&[
        "--exact",
        "windows_rust_console_probe_child",
        "--ignored",
        "--nocapture",
        "--color",
        "never",
    ])
    .unwrap();
    report.verify(std::process::id()).unwrap();
}

#[test]
#[ignore = "由 windows_rust_console_native_attach 在隔離 Console 中執行"]
fn windows_rust_console_probe_child() {
    native::client().unwrap();
}
