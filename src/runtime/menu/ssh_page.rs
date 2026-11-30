use super::{Command, Entry, Query, QueryState, TERMS, wrap_text};

pub(super) struct SshPage {
    pub(super) query: Option<Query>,
    pub(super) error: Option<&'static str>,
    columns: usize,
}

impl SshPage {
    pub(super) fn new(columns: usize) -> Self {
        Self {
            query: None,
            error: None,
            columns,
        }
    }

    pub(super) fn rows(&self) -> Vec<(String, Command)> {
        let mut rows = Vec::new();
        let mut add = |text: &str, command| {
            rows.extend(
                wrap_text(text, self.columns)
                    .into_iter()
                    .map(|line| (line, command)),
            );
        };
        match self.query.as_ref() {
            None => {
                add("Check TERM", Command::PrepareQuery);
                add("SSH Session", Command::None);
                add(
                    self.error
                        .unwrap_or("Check four entries in the current shell's terminfo database."),
                    Command::None,
                );
            }
            Some(query) if query.state == QueryState::Ready => {
                add("Check TERM in this tab", Command::None);
                add(
                    "Confirm only at an empty remote POSIX shell prompt. The query uses remote infocmp and changes no settings.",
                    Command::None,
                );
                add(&query.command(), Command::None);
                add("Confirm query at this prompt", Command::ConfirmQuery);
            }
            Some(query) => {
                add("SSH Session", Command::None);
                match query.state {
                    QueryState::Pending => add("Waiting for the shell reply...", Command::None),
                    QueryState::Entries(entries) => {
                        add(
                            "Database entries only. Host identity and compatibility are unverified.",
                            Command::None,
                        );
                        for (name, entry) in TERMS.iter().zip(entries) {
                            let status = match entry {
                                Entry::Found => "found",
                                Entry::NotFound => "missing",
                                Entry::Unknown => "unknown",
                            };
                            add(&format!("{name}   {status}"), Command::None);
                        }
                    }
                    QueryState::NoTool => add("Remote infocmp is unavailable.", Command::None),
                    QueryState::Unknown => add(
                        "Could not verify the reply. Check the shell prompt.",
                        Command::None,
                    ),
                    QueryState::TimedOut => add(
                        "Query timed out. Check the prompt and POSIX shell.",
                        Command::None,
                    ),
                    QueryState::Ready => unreachable!(),
                }
                if query.state != QueryState::Pending {
                    add("Check TERM again", Command::PrepareQuery);
                }
            }
        }
        add("Close", Command::Close);
        rows
    }
}
