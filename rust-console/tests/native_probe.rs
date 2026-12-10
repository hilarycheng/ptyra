#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use rust_console::probe::{self as native, Report};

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
fn windows_rust_console_two_clients_detach_independently() {
    let report = native::run_pair(&[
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
fn rust_console_pair_report_requires_disconnect_isolation_evidence() {
    let client = Report {
        host_pid: 100,
        client_pid: 200,
        connected: true,
        mode_calls: 2,
        disconnected: true,
        client_exit: 0,
    };
    let report = native::PairReport {
        clients: vec![
            client,
            Report {
                client_pid: 201,
                ..client
            },
        ],
        overlapped: true,
        pending_survived: true,
        new_request_after_disconnect: true,
    };
    report.verify(100).unwrap();
    let mut incomplete = report.clone();
    incomplete.clients.pop();
    assert!(incomplete.verify(100).is_err());
    incomplete = report.clone();
    incomplete.clients[1].client_pid = client.client_pid;
    assert!(incomplete.verify(100).is_err());
    incomplete = report.clone();
    incomplete.clients[1].client_exit = 1;
    assert!(incomplete.verify(100).is_err());
    incomplete = report.clone();
    incomplete.overlapped = false;
    assert!(incomplete.verify(100).is_err());
    incomplete = report.clone();
    incomplete.pending_survived = false;
    assert!(incomplete.verify(100).is_err());
    incomplete = report;
    incomplete.new_request_after_disconnect = false;
    assert!(incomplete.verify(100).is_err());
}

#[test]
#[ignore = "由單／雙 client controllers 在隔離 Console 中執行"]
fn windows_rust_console_probe_child() {
    native::client().unwrap();
}
