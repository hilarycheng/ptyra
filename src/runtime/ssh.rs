//! An explicit POSIX prompt query. PTY output only selects fixed result values.
use crate::{
    TabId,
    clock::{Clock, Deadline},
};
use std::{fs::File, io::Read, time::Duration};

pub(super) const TERMS: [&str; 4] = ["ptyra", "xterm-256color", "xterm", "vt100"];

pub(super) fn nonce() -> Result<u128, &'static str> {
    let mut bytes = [0; 16];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| "Cannot create a query marker.")?;
    Ok(u128::from_le_bytes(bytes))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    Found,
    NotFound,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QueryState {
    Ready,
    Pending,
    Entries([Entry; 4]),
    NoTool,
    Unknown,
    TimedOut,
}

pub(super) struct Query {
    pub tab: TabId,
    pub state: QueryState,
    marker: u128,
    prefix: String,
    deadline: Option<Deadline>,
    remaining: usize,
    in_frame: bool,
    frame: Vec<u8>,
}

impl Query {
    pub fn new(tab: TabId, marker: u128) -> Self {
        Self {
            tab,
            state: QueryState::Ready,
            marker,
            prefix: format!("PTYRA-Q{marker:032x}:"),
            deadline: None,
            remaining: 64 * 1024,
            in_frame: false,
            frame: Vec::new(),
        }
    }

    pub fn command(&self) -> String {
        // infocmp's failure status alone does not distinguish a database error
        // from a missing entry. tput returns 3 for an unrecognized terminal type.
        format!(
            concat!(
                "(if command -v infocmp >/dev/null 2>&1; then r=; for t in {}; do ",
                "if command infocmp \"$t\" >/dev/null 2>&1; then v=Y; ",
                "elif [ \"$?\" -eq 1 ] && command -v tput >/dev/null 2>&1; then ",
                "if command tput -T \"$t\" longname >/dev/null 2>&1; then v=U; ",
                "else case $? in 3) v=N;; *) v=U;; esac; fi; else v=U; fi; ",
                "r=$r$v; done; else r=M; fi; ",
                "printf '\\033]777;\\036PTYRA-Q%s:%s\\037\\007' '{:032x}' \"$r\")"
            ),
            TERMS.join(" "),
            self.marker
        )
    }

    pub fn begin(&mut self, tab: TabId, confirmed: bool, clock: &impl Clock) -> Option<Vec<u8>> {
        if !confirmed || self.tab != tab || self.state != QueryState::Ready {
            return None;
        }
        self.deadline = Some(Deadline::after(clock, Duration::from_secs(10))?);
        self.state = QueryState::Pending;
        let mut bytes = self.command().into_bytes();
        bytes.push(b'\r');
        Some(bytes)
    }

    pub fn deadline(&self) -> Option<Deadline> {
        self.deadline
    }

    pub fn expire(&mut self, clock: &impl Clock) -> bool {
        if self.deadline.is_some_and(|deadline| deadline.is_due(clock)) {
            self.finish(QueryState::TimedOut)
        } else {
            false
        }
    }

    pub fn rejected(&mut self) {
        if self.state == QueryState::Pending {
            self.finish(QueryState::Unknown);
        }
    }

    fn finish(&mut self, state: QueryState) -> bool {
        self.state = state;
        self.deadline = None;
        self.frame.clear();
        self.in_frame = false;
        true
    }

    pub fn feed(&mut self, tab: TabId, bytes: &[u8], clock: &impl Clock) -> bool {
        if self.tab != tab || self.state != QueryState::Pending {
            return false;
        }
        if self.expire(clock) {
            return true;
        }
        for &byte in bytes {
            if self.remaining == 0 {
                return self.finish(QueryState::Unknown);
            }
            self.remaining -= 1;
            match byte {
                0x1e => {
                    self.frame.clear();
                    self.in_frame = true;
                }
                0x1f if self.in_frame => {
                    self.in_frame = false;
                    if let Some(payload) = self.frame.strip_prefix(self.prefix.as_bytes()) {
                        let result = match payload {
                            b"M" => QueryState::NoTool,
                            [a, b, c, d]
                                if payload.iter().all(|v| matches!(v, b'Y' | b'N' | b'U')) =>
                            {
                                QueryState::Entries([*a, *b, *c, *d].map(|v| match v {
                                    b'Y' => Entry::Found,
                                    b'N' => Entry::NotFound,
                                    _ => Entry::Unknown,
                                }))
                            }
                            _ => QueryState::Unknown,
                        };
                        return self.finish(result);
                    }
                }
                _ if self.in_frame && self.frame.len() == 64 => {
                    if self.frame.starts_with(self.prefix.as_bytes()) {
                        return self.finish(QueryState::Unknown);
                    }
                    self.in_frame = false;
                }
                _ if self.in_frame => self.frame.push(byte),
                _ => {}
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FakeClock;
    use std::time::Duration;

    #[test]
    #[ignore = "requires /usr/sbin/sshd, ssh-keygen and tic for an isolated SSH session"]
    fn ssh_query_over_owned_openssh_session() {
        let query = Query::new(TabId(7), 42);
        let output = std::process::Command::new("python3")
            .args(["-B", "tests/native_ssh.py", &query.command()])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn ssh_term_query_is_explicit_bounded_and_tab_bound() {
        let (tab, other) = (TabId(3), TabId(4));
        let clock = FakeClock::default();
        let mut query = Query::new(tab, 42);
        assert!(query.begin(tab, false, &clock).is_none());
        assert!(query.begin(other, true, &clock).is_none());
        assert!(query.deadline().is_none());
        let command = query.begin(tab, true, &clock).unwrap();
        assert_eq!(command.last(), Some(&b'\r'));
        assert!(query.begin(tab, true, &clock).is_none());
        assert!(!query.feed(tab, &command, &clock));
        let stale = format!("\x1ePTYRA-Q{:032x}:MMMM\x1f", 10);
        assert!(!query.feed(tab, stale.as_bytes(), &clock));
        let frame = format!("\x1ePTYRA-Q{:032x}:YNUY\x1f", 42);
        assert!(!query.feed(other, frame.as_bytes(), &clock));
        for fragment in frame.as_bytes().chunks(2) {
            query.feed(tab, fragment, &clock);
        }
        assert_eq!(
            query.state,
            QueryState::Entries([Entry::Found, Entry::NotFound, Entry::Unknown, Entry::Found])
        );
        assert!(query.deadline().is_none());
        assert!(!query.feed(tab, stale.as_bytes(), &clock));
        let mut malformed = Query::new(tab, 42);
        malformed.begin(tab, true, &clock).unwrap();
        assert!(malformed.feed(tab, frame.replace("YNUY", "Y;NY").as_bytes(), &clock));
        assert_eq!(malformed.state, QueryState::Unknown);
        let mut flood = Query::new(tab, 42);
        flood.begin(tab, true, &clock).unwrap();
        assert!(flood.feed(tab, &vec![b'X'; 65537], &clock));
        assert_eq!(flood.state, QueryState::Unknown);
        let mut late = Query::new(tab, 43);
        late.begin(tab, true, &clock).unwrap();
        clock.advance(Duration::from_secs(30));
        assert!(late.expire(&clock));
        assert_eq!(late.state, QueryState::TimedOut);
    }
}
