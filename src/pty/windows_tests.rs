use super::*;
use std::{cell::RefCell, rc::Rc};

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().collect()
}
fn compare(a: &[u16], b: &[u16]) -> Ordering {
    let fold = |value: &u16| {
        if (97..=122).contains(value) {
            *value - 32
        } else {
            *value
        }
    };
    a.iter().map(fold).cmp(b.iter().map(fold))
}

#[test]
fn windows_spawn_diagnostic_keeps_stage_and_os_code_without_payload() {
    let error = failure(TabId(7), SpawnStage::Spawn, io::Error::from_raw_os_error(2));
    assert_eq!(error.raw_os_error, Some(2));
    let message = error.to_string();
    assert!(message.contains("stage Spawn"));
    assert!(message.contains("OS error 2 (0x00000002)"));
    let error = failure(
        TabId(7),
        SpawnStage::Validate,
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "SECRET path, argv, environment",
        ),
    );
    assert_eq!(error.raw_os_error, None);
    assert_eq!(error.to_string(), "stage Validate: pty: InvalidInput");
    assert!(!format!("{error:?}").contains("SECRET"));
}
fn request(tab: u64) -> Request {
    Request {
        tab: TabId(tab),
        program: wide(r"C:\工具 folder\shell.exe"),
        args: vec![wide(""), wide("繁體中文 & ; $()"), wide("quote\"tail\\")],
        cwd: wide(r"C:\工作 folder"),
        environment: vec![
            (wide("Z"), wide("繁體中文")),
            (wide("Path"), wide("one;two")),
            (wide("term"), wide("xterm-kitty")),
            (wide("TERMINFO"), wide("/unix")),
            (wide("COLORTERM"), wide("truecolor")),
        ],
        size: PtySize {
            rows: 24,
            columns: 80,
        },
    }
}

#[test]
fn windows_spawn_preserves_environment_terminal_variables() {
    let mut input = request(21);
    input
        .environment
        .push((wide("TERMINFO_DIRS"), wide("/one:/two")));
    assert_eq!(
        prepare(input, compare).unwrap().environment,
        wide(
            "COLORTERM=truecolor\0Path=one;two\0term=xterm-kitty\0TERMINFO=/unix\0TERMINFO_DIRS=/one:/two\0Z=繁體中文\0\0"
        )
    );
}

#[test]
fn windows_spawn_preserves_environment_duplicate_names_and_values() {
    let mut input = request(22);
    input.environment = vec![
        (wide("ALL_PROXY"), wide("upper = value")),
        (wide("all_proxy"), wide("lower")),
        (wide("ALL_PROXY"), wide("third")),
        (wide("EMPTY"), vec![]),
        (wide("=C:"), wide(r"C:\工作 folder")),
        (vec![0xd800], vec![0xdc00]),
    ];
    let mut expected = wide(
        "=C:=C:\\工作 folder\0ALL_PROXY=upper = value\0all_proxy=lower\0ALL_PROXY=third\0EMPTY=\0",
    );
    expected.extend([0xd800, 61, 0xdc00, 0, 0]);
    assert_eq!(prepare(input, compare).unwrap().environment, expected);
}

struct Handle(&'static str, Rc<RefCell<Vec<&'static str>>>);
impl Drop for Handle {
    fn drop(&mut self) {
        self.1.borrow_mut().push(self.0);
    }
}
struct Fake {
    step: usize,
    fail: usize,
    drops: Rc<RefCell<Vec<&'static str>>>,
}
impl Fake {
    fn handle(&mut self, name: &'static str) -> std::io::Result<Handle> {
        self.step += 1;
        if self.step == self.fail {
            return Err(if self.fail == 5 {
                std::io::ErrorKind::Unsupported
            } else {
                std::io::ErrorKind::Other
            }
            .into());
        }
        Ok(Handle(name, self.drops.clone()))
    }
}
impl Backend for Fake {
    type Handle = Handle;
    type Console = Handle;
    type Attributes = Handle;
    type Child = Handle;
    fn pipe(&mut self, read_async: bool) -> std::io::Result<(Handle, Handle)> {
        assert_eq!(read_async, self.step == 2);
        let read = self.handle("read")?;
        Ok((read, self.handle("write")?))
    }
    fn console(
        &mut self,
        size: PtySize,
        input: &Handle,
        output: &Handle,
    ) -> std::io::Result<Handle> {
        assert_eq!((input.0, output.0), ("read", "write"));
        assert_eq!(
            size,
            PtySize {
                rows: 24,
                columns: 80
            }
        );
        self.handle("console")
    }
    fn attributes(&mut self, _: &Handle) -> std::io::Result<Handle> {
        self.handle("attributes")
    }
    fn spawn(&mut self, plan: &mut Plan, _: &Handle) -> std::io::Result<Handle> {
        assert_eq!(
            plan.program,
            [wide(r"C:\工具 folder\shell.exe"), vec![0]].concat()
        );
        assert_eq!(plan.cwd, [wide(r"C:\工作 folder"), vec![0]].concat());
        assert_eq!(
            plan.environment,
            wide(
                "COLORTERM=truecolor\0Path=one;two\0term=xterm-kitty\0TERMINFO=/unix\0Z=繁體中文\0\0"
            )
        );
        assert_eq!(
            String::from_utf16(&plan.command_line).unwrap(),
            "\"C:\\工具 folder\\shell.exe\" \"\" \"繁體中文 & ; $()\" \"quote\\\"tail\\\\\"\0"
        );
        self.handle("child")
    }
}

#[test]
fn windows_conpty_spawn_is_tab_owned() {
    for fail in 1..=8 {
        let drops = Rc::new(RefCell::new(Vec::new()));
        let mut fake = Fake {
            step: 0,
            fail,
            drops: drops.clone(),
        };
        let plan = prepare(request(17), compare).unwrap();
        let result = spawn_with_backend(plan, &mut fake);
        if fail <= 7 {
            let error = result.err().unwrap();
            assert_eq!(error.tab, TabId(17));
            assert_eq!(
                error.stage,
                match fail {
                    1..=4 => SpawnStage::Pipe,
                    5 => SpawnStage::Console,
                    6 => SpawnStage::Attributes,
                    _ => SpawnStage::Spawn,
                }
            );
            assert_eq!(
                error.error.kind(),
                if fail == 5 {
                    std::io::ErrorKind::Unsupported
                } else {
                    std::io::ErrorKind::Other
                }
            );
            assert_eq!(drops.borrow().len(), fail - 1);
        } else {
            let spawned = result.unwrap();
            assert_eq!(spawned.tab, TabId(17));
            assert!(spawned.child.is_some());
            drop(spawned);
            assert_eq!(drops.borrow().len(), 7);
        }
        let log = drops.borrow();
        if let Some(console) = log.iter().position(|name| *name == "console") {
            assert_eq!(
                log[..console]
                    .iter()
                    .filter(|name| **name == "read")
                    .count(),
                2
            );
            assert_eq!(
                log[..console]
                    .iter()
                    .filter(|name| **name == "write")
                    .count(),
                2
            );
        }
    }
    for change in 0..20 {
        let mut input = request(18);
        match change {
            0 => input.program = wide("relative.exe"),
            1 => input.cwd = wide("C:relative"),
            2 => input.args.push(vec![0]),
            3 => input.args = vec![vec![]; 257],
            4 => input.args = vec![vec![65; 32767]],
            5 => input.environment.push((wide("bad=name"), wide("value"))),
            6 => input.environment.push((wide("bad\0name"), wide("value"))),
            7 => input.size.rows = 0,
            8 => input.size.columns = 32768,
            9 => input
                .environment
                .push((wide("huge"), vec![65; MAX_ENV_UNITS])),
            10 => input.environment.push((wide("=C:="), wide("value"))),
            11 => input.environment.push((vec![], vec![])),
            12 => input.environment.push((wide("="), wide("value"))),
            13 => input.environment.push((wide("NULL"), vec![0])),
            14 => input.program.push(0),
            15 => input.cwd.push(0),
            16 => input.program = wide(r"C:\script.cmd"),
            17 => input.program = wide("C:\\bad\"name.exe"),
            18 => input.args = vec![vec![34; MAX_COMMAND_UNITS / 2]],
            _ => {
                input.size = PtySize {
                    rows: 256,
                    columns: 256,
                }
            }
        }
        assert!(prepare(input, compare).is_err(), "case {change}");
    }
    let mut input = request(19);
    input.environment = vec![
        (wide("=::"), wide(r"C:\工作 folder")),
        (wide("=C:"), wide(r"C:\")),
    ];
    input.args = vec![vec![0xd800], wide("/d")];
    let plan = prepare(input, compare).unwrap();
    assert_eq!(plan.environment, wide("=::=C:\\工作 folder\0=C:=C:\\\0\0"));
    assert!(plan.command_line.contains(&0xd800));
    let mut input = request(20);
    input.environment.clear();
    assert_eq!(prepare(input, compare).unwrap().environment, [0, 0]);
}
