use super::*;
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering as AtomicOrdering},
};
use windows_sys::Win32::{
    Foundation::{ERROR_BROKEN_PIPE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Security::SECURITY_ATTRIBUTES,
    System::{
        Console::{GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE},
        Pipes::PeekNamedPipe,
        Threading::{GetExitCodeProcess, WaitForSingleObject},
    },
};

const LITERALS: &[&str] = &[
    "",
    "繁體中文 folder",
    "quote\"tail\\",
    "& | ; $(no) %PATH% ^ !",
    "line\nnext",
    "\\\\",
];
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "ptyra-229-{}-{} 工作 folder",
            std::process::id(),
            NEXT.fetch_add(1, AtomicOrdering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let result = fs::remove_dir_all(&self.0);
        if !std::thread::panicking() {
            result.unwrap();
        }
    }
}
fn spawn(
    tab: u64,
    program: &Path,
    args: &[OsString],
    cwd: &Path,
    env: &[(OsString, OsString)],
) -> PtySession {
    PtySession::spawn(PtySpawnRequest {
        tab: TabId(tab),
        program: program.as_os_str(),
        args,
        cwd,
        environment: env,
        size: PtySize {
            rows: 24,
            columns: 80,
        },
    })
    .unwrap()
}
fn wait(child: &PtySession, expected: u32) {
    // SAFETY: borrowed owned process handle, finite wait and writable status slot.
    unsafe {
        let handle = child.owned.child.as_ref().unwrap()._handle.as_raw_handle();
        assert_eq!(
            WaitForSingleObject(handle, 15000),
            WAIT_OBJECT_0,
            "child timed out"
        );
        let mut code = 0;
        assert_ne!(GetExitCodeProcess(handle, &mut code), 0);
        assert_eq!(code, expected);
    }
}

#[test]
fn windows_conpty_child_fixture() {
    let Some(result) = std::env::var_os("PTYRA_229_RESULT") else {
        return;
    };
    let args: Vec<_> = std::env::args_os().collect();
    let received: Vec<_> = args
        .windows(2)
        .filter(|pair| pair[0] == "--skip")
        .map(|pair| pair[1].clone())
        .collect();
    assert_eq!(
        received,
        LITERALS.iter().map(OsString::from).collect::<Vec<_>>()
    );
    assert_eq!(
        std::env::current_dir().unwrap(),
        Path::new(&result).parent().unwrap()
    );
    assert_eq!(
        std::env::var("PTYRA_229_VALUE").unwrap(),
        "繁體中文 = spaced"
    );
    assert_eq!(std::env::var("測試").unwrap(), "Unicode key");
    for key in ["TERM", "COLORTERM", "TERMINFO", "TERMINFO_DIRS"] {
        assert!(std::env::var_os(key).is_none());
    }
    let mut mode = 0;
    // SAFETY: borrowed console handle; writes one initialized mode slot.
    assert_ne!(
        unsafe { GetConsoleMode(GetStdHandle(STD_OUTPUT_HANDLE), &mut mode) },
        0
    );
    fs::write(result, b"verified").unwrap();
}

#[test]
fn windows_conpty_headless_shells_and_cleanup() {
    let fixture = Fixture::new();
    let root = &fixture.0;
    let (cmd, default_args) = default_shell().unwrap();
    assert_eq!(default_args, [OsString::from("/d")]);
    let mut env: Vec<_> = std::env::vars_os()
        .filter(|(key, _)| {
            ![
                "TERM",
                "COLORTERM",
                "TERMINFO",
                "TERMINFO_DIRS",
                "PTYRA_229_RESULT",
                "PTYRA_229_VALUE",
                "測試",
            ]
            .iter()
            .any(|name| key.to_string_lossy().eq_ignore_ascii_case(name))
        })
        .collect();
    env.extend([
        ("TERM".into(), "xterm-kitty".into()),
        ("COLORTERM".into(), "truecolor".into()),
        ("TERMINFO".into(), "/unix".into()),
        ("TERMINFO_DIRS".into(), "/unix".into()),
        (
            "PTYRA_229_RESULT".into(),
            root.join("result").into_os_string(),
        ),
        ("PTYRA_229_VALUE".into(), "繁體中文 = spaced".into()),
        ("測試".into(), "Unicode key".into()),
    ]);
    let executable = root.join("child 繁體.exe");
    fs::copy(std::env::current_exe().unwrap(), &executable).unwrap();
    let mut args: Vec<OsString> = [
        "--exact",
        "pty::native::tests::windows_conpty_child_fixture",
        "--nocapture",
        "--test-threads=1",
    ]
    .into_iter()
    .map(Into::into)
    .collect();
    for literal in LITERALS {
        args.push("--skip".into());
        args.push(literal.into());
    }
    let child = spawn(101, &executable, &args, root, &env);
    wait(&child, 0);
    assert_eq!(fs::read(root.join("result")).unwrap(), b"verified");
    drop(child);

    // Explicit, fixed test scripts only; no user/PTY data is interpolated as code.
    let child = spawn(
        102,
        &cmd,
        &["/d".into(), "/c".into(), "exit".into(), "23".into()],
        root,
        &env,
    );
    wait(&child, 23);
    drop(child);
    let powershell = cmd
        .parent()
        .unwrap()
        .join("WindowsPowerShell/v1.0/powershell.exe");
    let script = root.join("probe 繁體.ps1");
    fs::write(
        &script,
        b"if (-not $env:PTYRA_229_VALUE) { exit 9 }; exit 24\r\n",
    )
    .unwrap();
    let child = spawn(
        103,
        &powershell,
        &[
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-File".into(),
            script.into_os_string(),
        ],
        root,
        &env,
    );
    wait(&child, 24);
    drop(child);

    // An unrelated inheritable pipe must not leak into either child or ConHost.
    let mut read = null_mut();
    let mut write = null_mut();
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    };
    // SAFETY: valid output slots and security structure; ownership moves immediately.
    let (read, write) = unsafe {
        assert_ne!(CreatePipe(&mut read, &mut write, &attributes, 0), 0);
        (
            OwnedHandle::from_raw_handle(read),
            OwnedHandle::from_raw_handle(write),
        )
    };
    let first = spawn(104, &cmd, &default_args, root, &env);
    let second = spawn(105, &cmd, &default_args, root, &env);
    assert_eq!(first.tab(), TabId(104));
    assert_eq!(second.tab(), TabId(105));
    assert_ne!(first.child_id(), second.child_id());
    assert_ne!(
        first.owned.console.as_ref().unwrap().handle,
        second.owned.console.as_ref().unwrap().handle
    );
    drop(write);
    // SAFETY: live read handle; null optional output pointers permitted by PeekNamedPipe.
    assert_eq!(
        unsafe {
            PeekNamedPipe(
                read.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                null_mut(),
            )
        },
        0
    );
    assert_eq!(
        io::Error::last_os_error().raw_os_error(),
        Some(ERROR_BROKEN_PIPE as i32)
    );
    let observed = first
        .owned
        .child
        .as_ref()
        .unwrap()
        ._handle
        .try_clone()
        .unwrap();
    let observed_second = second
        .owned
        .child
        .as_ref()
        .unwrap()
        ._handle
        .try_clone()
        .unwrap();
    drop(first);
    // SAFETY: both process handles remain owned, waits are finite.
    unsafe {
        assert_eq!(
            WaitForSingleObject(observed.as_raw_handle(), 15000),
            WAIT_OBJECT_0
        );
        assert_eq!(
            WaitForSingleObject(
                second.owned.child.as_ref().unwrap()._handle.as_raw_handle(),
                0
            ),
            WAIT_TIMEOUT
        );
    }
    drop(second);
    // SAFETY: duplicate process handle stays live beyond session drop.
    assert_eq!(
        unsafe { WaitForSingleObject(observed_second.as_raw_handle(), 15000) },
        WAIT_OBJECT_0
    );
    for (program, cwd) in [
        (root.join("missing.exe"), root.clone()),
        (cmd.clone(), root.join("missing")),
    ] {
        let error = PtySession::spawn(PtySpawnRequest {
            tab: TabId(106),
            program: program.as_os_str(),
            args: &[],
            cwd: &cwd,
            environment: &env,
            size: PtySize {
                rows: 24,
                columns: 80,
            },
        })
        .err()
        .unwrap();
        assert_eq!(error.tab, TabId(106));
        assert_eq!(error.stage, SpawnStage::Spawn);
    }
}
