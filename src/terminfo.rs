/// Conservative source; assets/ptyra.terminfo.bin is generated with tic for the PTY adapter.
pub const SOURCE: &str = include_str!("../assets/ptyra.terminfo");
pub const COMPILED: &[u8] = include_bytes!("../assets/ptyra.terminfo.bin");

#[cfg(test)]
pub(crate) fn test_sequence(name: &str) -> String {
    SOURCE
        .split(',')
        .find_map(|field| {
            let (key, value) = field.trim().split_once('=')?;
            (key == name).then(|| {
                value
                    .replace("\\E", "\x1b")
                    .replace("\\r", "\r")
                    .replace("\\n", "\n")
                    .replace("\\t", "\t")
                    .replace("^?", "\x7f")
            })
        })
        .unwrap_or_else(|| panic!("missing capability: {name}"))
}

// Only the simple positional templates used by these fixtures; ncurses tparm is tested separately.
#[cfg(test)]
fn test_expand(name: &str, parameters: &[usize]) -> String {
    let mut sequence = test_sequence(name);
    let increment = usize::from(sequence.contains("%i"));
    sequence = sequence.replace("%i", "");
    for (index, value) in parameters.iter().enumerate() {
        sequence = sequence.replace(
            &format!("%p{}%d", index + 1),
            &(value + increment).to_string(),
        );
    }
    assert!(!sequence.contains('%'));
    sequence
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TabId, terminal::Terminal};
    use alacritty_terminal::{
        index::{Column, Line},
        term::{TermMode, cell::Flags},
        vte::ansi::{Color, NamedColor},
    };

    #[test]
    fn terminfo_cursor_operations_match_core_state() {
        use alacritty_terminal::index::Point;
        let tab = TabId(1);
        let mut terminal = Terminal::new(tab, 4, 24).unwrap();
        terminal.feed(tab, b"\x1b[4;20H").unwrap();
        terminal
            .feed(tab, test_sequence("home").as_bytes())
            .unwrap();
        assert_eq!(
            terminal.grid().unwrap().cursor.point,
            Point::new(Line(0), Column(0))
        );
        for (column, row) in [(7, 2), (99, 99), (0, 0)] {
            terminal
                .feed(tab, test_expand("hpa", &[column]).as_bytes())
                .unwrap();
            terminal
                .feed(tab, test_expand("vpa", &[row]).as_bytes())
                .unwrap();
            assert_eq!(
                terminal.grid().unwrap().cursor.point,
                Point::new(Line(row.min(3) as i32), Column(column.min(23)))
            );
        }
        terminal.feed(tab, b"\x1b[2;4H\x1b[31;44;1;3m").unwrap();
        terminal.feed(tab, test_sequence("sc").as_bytes()).unwrap();
        let cursor = terminal.grid().unwrap().cursor.clone();
        terminal.feed(tab, b"\x1b[4;20H\x1b[0m").unwrap();
        terminal.feed(tab, test_sequence("rc").as_bytes()).unwrap();
        assert_eq!(terminal.grid().unwrap().cursor, cursor);
        terminal.feed(tab, b"\x1b[0m\x1b[HABCDE\x1b[1;3H").unwrap();
        terminal.feed(tab, test_sequence("el1").as_bytes()).unwrap();
        let row: String = (0..5)
            .map(|col| terminal.grid().unwrap()[Line(0)][Column(col)].c)
            .collect();
        assert_eq!(row, "   DE");
        terminal
            .feed(tab, test_sequence("home").as_bytes())
            .unwrap();
        for (name, column) in [
            ("ht", 8),
            ("ht", 16),
            ("ht", 23),
            ("ht", 23),
            ("cbt", 16),
            ("cbt", 8),
            ("cbt", 0),
            ("cbt", 0),
        ] {
            terminal.feed(tab, test_sequence(name).as_bytes()).unwrap();
            assert_eq!(terminal.grid().unwrap().cursor.point.column, Column(column));
        }
        terminal
            .feed(tab, b"\x1b[3g\x1b[1;6H\x1bH\x1b[1;12H\x1bH\x1b[H")
            .unwrap();
        for (name, column) in [("ht", 5), ("ht", 11), ("cbt", 5), ("cbt", 0)] {
            terminal.feed(tab, test_sequence(name).as_bytes()).unwrap();
            assert_eq!(terminal.grid().unwrap().cursor.point.column, Column(column));
        }
        terminal.feed(tab, b"\x1b[2;4r\x1b[?6h\x1b[2;24Hx").unwrap();
        assert!(terminal.grid().unwrap().cursor.input_needs_wrap);
        terminal.feed(tab, b"\x1b[0").unwrap();
        terminal.feed(tab, b"Zx").unwrap();
        let grid = terminal.grid().unwrap();
        assert_eq!(grid[Line(2)][Column(11)].c, 'x');
        assert_eq!(grid.cursor.point, Point::new(Line(2), Column(12)));
        for cleared in [false, true] {
            if cleared {
                terminal.feed(tab, b"\x1b[3g").unwrap();
            }
            terminal.feed(tab, b"\x1b[2;24H\x1b[65535Z").unwrap();
            let cursor = &terminal.grid().unwrap().cursor;
            assert_eq!(cursor.point, Point::new(Line(2), Column(0)));
            assert!(!cursor.input_needs_wrap);
        }
    }

    #[test]
    fn terminfo_character_operations_preserve_cell_boundaries() {
        use alacritty_terminal::{index::Point, selection::SelectionRange};
        for (name, count, text, column, expected) in [
            ("ich1", 1, "ABC中", 1, " ABC "),
            ("ich", 2, "A\u{301}中BC", 2, "A\u{301}  中"),
            ("ich", 99, "ABC中", 4, "ABC  "),
            ("dch1", 1, "A中BC", 2, "A BC "),
            ("dch", 2, "A\u{301}中BC", 2, "A\u{301}BC  "),
            ("dch", 99, "ABC中", 5, "ABC  "),
            ("ech", 1, "A中BC", 2, "A  BC"),
            ("ech", 2, "A中BC", 3, "A   C"),
            ("ech", 99, "ABC中", 5, "ABC  "),
        ] {
            let tab = TabId(1);
            let mut terminal = Terminal::new(tab, 2, 5).unwrap();
            let sequence = test_expand(name, &[count]);
            terminal
                .feed(tab, format!("{text}\x1b[1;{column}H{sequence}").as_bytes())
                .unwrap();
            let grid = terminal.grid().unwrap();
            let mut expect_spacer = false;
            for col in 0..5 {
                let cell = &grid[Line(0)][Column(col)];
                let spacer = cell.flags.contains(Flags::WIDE_CHAR_SPACER);
                assert_eq!(spacer, expect_spacer, "{name} at column {col}");
                expect_spacer = cell.flags.contains(Flags::WIDE_CHAR);
            }
            assert!(!expect_spacer, "{name} split a wide cell at the right edge");
            assert_eq!(grid.cursor.point.column, Column(column - 1));
            let range = SelectionRange::new(
                Point::new(Line(0), Column(0)),
                Point::new(Line(0), Column(4)),
                false,
            );
            assert_eq!(
                terminal.copy_range_text(range).as_deref(),
                Some(expected),
                "{name} at column {column}"
            );
        }
    }

    #[test]
    fn terminfo_line_operations_respect_scroll_region() {
        assert_eq!(test_expand("csr", &[1, 4]), "\x1b[2;5r");
        for alternate in [false, true] {
            for (name, expected, large) in [
                ("il", "AB  CF", "AB   F"),
                ("dl", "ABE  F", "AB   F"),
                ("indn", "ADE  F", "A    F"),
                ("rin", "A  BCF", "A    F"),
                ("dl1", "ABDE F", "ABDE F"),
            ] {
                for (count, expected) in [(2, expected), (99, large)] {
                    let tab = TabId(1);
                    let mut terminal = Terminal::new(tab, 6, 4).unwrap();
                    if alternate {
                        terminal.feed(tab, b"\x1b[?1049h").unwrap();
                    }
                    terminal.feed(tab, b"A\r\nB\r\nC\r\nD\r\nE\r\nF").unwrap();
                    terminal
                        .feed(tab, test_expand("csr", &[1, 4]).as_bytes())
                        .unwrap();
                    assert_eq!(terminal.grid().unwrap().cursor.point.line, Line(0));
                    terminal.feed(tab, b"\x1b[3;1H").unwrap();
                    terminal
                        .feed(tab, test_expand(name, &[count]).as_bytes())
                        .unwrap();
                    let grid = terminal.grid().unwrap();
                    let rows: String = (0..6).map(|row| grid[Line(row)][Column(0)].c).collect();
                    assert_eq!(rows, expected, "{name}, {count}");
                    assert_eq!(grid.cursor.point.line, Line(2));
                    assert_eq!(grid.cursor.point.column, Column(0));
                }
            }
        }
    }

    #[test]
    fn terminfo_reverse_scroll_matches_core() {
        for (name, escape) in [("ri", "\\EM"), ("il1", "\\E[L")] {
            assert!(
                SOURCE
                    .split(',')
                    .any(|s| s.trim() == format!("{name}={escape}"))
            );
            for alternate in [false, true] {
                for (region, row, expected) in [
                    ("", 1, " ABCD"),
                    ("\x1b[2;4r", 2, "A BCE"),
                    ("\x1b[2;4r", 4, if name == "ri" { "ABCDE" } else { "ABC E" }),
                    ("\x1b[2;4r", 3, if name == "ri" { "ABCDE" } else { "AB CE" }),
                    ("\x1b[2;4r", 5, "ABCDE"),
                ] {
                    let tab = TabId(1);
                    let mut terminal = Terminal::new(tab, 5, 4).unwrap();
                    if alternate {
                        terminal.feed(tab, b"\x1b[?1049h").unwrap();
                    }
                    terminal.feed(tab, b"A\r\nB\r\nC\r\nD\r\nE").unwrap();
                    terminal
                        .feed(tab, format!("{region}\x1b[{row};1H").as_bytes())
                        .unwrap();
                    terminal
                        .feed(tab, escape.replace("\\E", "\x1b").as_bytes())
                        .unwrap();
                    let grid = terminal.grid().unwrap();
                    let actual: String = (0..5).map(|line| grid[Line(line)][Column(0)].c).collect();
                    assert_eq!(actual, expected, "{name}, row {row}, region {region:?}");
                    let cursor_row = if name == "ri" && row > 1 && !(row == 2 && !region.is_empty())
                    {
                        row - 2
                    } else {
                        row - 1
                    };
                    assert_eq!(grid.cursor.point.line, Line(cursor_row));
                    assert_eq!(grid.cursor.point.column, Column(0));
                }
            }
        }
    }

    #[test]
    fn terminfo_does_not_claim_unsupported_features() {
        let source = SOURCE
            .lines()
            .filter(|line| !line.starts_with('#'))
            .collect::<String>();
        let mut fields = source
            .split(',')
            .map(str::trim)
            .filter(|field| !field.is_empty());
        assert_eq!(fields.next(), Some("ptyra|Ptyra conservative terminal"));
        let fields: Vec<_> = fields.collect();
        let allowed = [
            "am", "xenl", "cols", "lines", "colors", "pairs", "clear", "cup", "el", "ed", "cr",
            "ind", "cuu1", "cud1", "cub1", "cuf1", "sgr0", "bold", "rev", "op", "setaf", "setab",
            "smcup", "rmcup", "rs2", "ri", "il1", "bce", "home", "hpa", "vpa", "sc", "rc", "el1",
            "ht", "cbt", "csr", "dl1", "il", "dl", "indn", "rin", "smso", "rmso", "smul", "rmul",
            "dim", "sitm", "ritm", "invis", "civis", "cnorm", "smkx", "rmkx", "kcuu1", "kcud1",
            "kcub1", "kcuf1", "khome", "kend", "kich1", "kdch1", "kpp", "knp", "kbs", "kcbt",
            "kent", "kf1", "kf2", "kf3", "kf4", "kf5", "kf6", "kf7", "kf8", "kf9", "kf10", "kf11",
            "kf12", "ich1", "ich", "dch1", "dch", "ech",
        ];
        let mut seen = std::collections::BTreeSet::new();
        for field in &fields {
            let name = field.split(['=', '#']).next().unwrap();
            assert!(allowed.contains(&name), "unverified capability: {name}");
            assert!(seen.insert(name), "duplicate capability: {name}");
        }
        assert_eq!(seen.len(), allowed.len());
        assert!(fields.contains(&"colors#256"));
        assert!(fields.contains(&"pairs#32767"));
        let value = |name: &str| {
            fields
                .iter()
                .find_map(|field| {
                    field
                        .split_once('=')
                        .filter(|(key, _)| *key == name)
                        .map(|(_, value)| value)
                })
                .unwrap()
        };
        let sequence = |name: &str| {
            value(name)
                .replace("\\E", "\x1b")
                .replace("\\r", "\r")
                .replace("\\n", "\n")
        };
        let mut terminal = Terminal::new(TabId(1), 4, 8).unwrap();
        let send = |terminal: &mut Terminal, bytes: &str| {
            terminal.feed(TabId(1), bytes.as_bytes()).unwrap()
        };
        send(&mut terminal, "main");
        send(&mut terminal, &sequence("smcup"));
        assert!(terminal.mode().unwrap().contains(TermMode::ALT_SCREEN));
        send(&mut terminal, "alternate");
        send(&mut terminal, &sequence("rmcup"));
        assert!(!terminal.mode().unwrap().contains(TermMode::ALT_SCREEN));
        assert_eq!(terminal.grid().unwrap()[Line(0)][Column(0)].c, 'm');
        send(&mut terminal, &sequence("clear"));
        assert!(
            terminal
                .grid()
                .unwrap()
                .display_iter()
                .all(|cell| cell.cell.c == ' ')
        );
        assert_eq!(terminal.grid().unwrap().cursor.point.line, Line(0));
        assert_eq!(terminal.grid().unwrap().cursor.point.column, Column(0));
        assert_eq!(value("cup"), "\\E[%i%p1%d;%p2%dH");
        send(&mut terminal, "\x1b[2;3H");
        assert_eq!(terminal.grid().unwrap().cursor.point.line, Line(1));
        assert_eq!(terminal.grid().unwrap().cursor.point.column, Column(2));
        assert_eq!(
            value("setaf"),
            "\\E[%?%p1%{8}%<%t3%p1%d%e%p1%{16}%<%t9%p1%{8}%-%d%e38;5;%p1%d%;m"
        );
        assert_eq!(
            value("setab"),
            "\\E[%?%p1%{8}%<%t4%p1%d%e%p1%{16}%<%t10%p1%{8}%-%d%e48;5;%p1%d%;m"
        );
        assert_eq!(value("op"), "\\E[39;49m");
        assert_eq!(value("bold"), "\\E[1m");
        // Every advertised ANSI color, including bright black, has a distinct core index.
        let names = [
            NamedColor::Black,
            NamedColor::Red,
            NamedColor::Green,
            NamedColor::Yellow,
            NamedColor::Blue,
            NamedColor::Magenta,
            NamedColor::Cyan,
            NamedColor::White,
            NamedColor::BrightBlack,
            NamedColor::BrightRed,
            NamedColor::BrightGreen,
            NamedColor::BrightYellow,
            NamedColor::BrightBlue,
            NamedColor::BrightMagenta,
            NamedColor::BrightCyan,
            NamedColor::BrightWhite,
        ];
        for (index, name) in names.into_iter().enumerate() {
            let fg = if index < 8 {
                30 + index
            } else {
                90 + index - 8
            };
            let bg = if index < 8 {
                40 + index
            } else {
                100 + index - 8
            };
            send(&mut terminal, &format!("\x1b[H\x1b[{fg};{bg}mX"));
            let cell = &terminal.grid().unwrap()[Line(0)][Column(0)];
            assert_eq!(cell.fg, Color::Named(name));
            assert_eq!(cell.bg, Color::Named(name));
        }
        for index in 16..=255 {
            send(
                &mut terminal,
                &format!("\x1b[H\x1b[38;5;{index};48;5;{index}mX"),
            );
            let cell = &terminal.grid().unwrap()[Line(0)][Column(0)];
            assert_eq!(cell.fg, Color::Indexed(index));
            assert_eq!(cell.bg, Color::Indexed(index));
        }
        send(&mut terminal, &sequence("bold"));
        send(&mut terminal, &sequence("op"));
        send(&mut terminal, "Y");
        let cell = &terminal.grid().unwrap()[Line(0)][Column(1)];
        assert_eq!(cell.fg, Color::Named(NamedColor::Foreground));
        assert_eq!(cell.bg, Color::Named(NamedColor::Background));
        assert!(
            cell.flags.contains(Flags::BOLD),
            "op resets colors, not attributes"
        );
        send(&mut terminal, &sequence("sgr0"));
        send(&mut terminal, "\x1b[2;3H\x1b[31m\x1b[44m");
        send(&mut terminal, &sequence("rev"));
        send(&mut terminal, "X");
        let cell = &terminal.grid().unwrap()[Line(1)][Column(2)];
        assert_eq!(cell.fg, Color::Named(NamedColor::Red));
        assert_eq!(cell.bg, Color::Named(NamedColor::Blue));
        assert!(cell.flags.contains(Flags::INVERSE));
        send(&mut terminal, &sequence("sgr0"));
        send(&mut terminal, "Y");
        let cell = &terminal.grid().unwrap()[Line(1)][Column(3)];
        assert_eq!(cell.fg, Color::Named(NamedColor::Foreground));
        assert_eq!(cell.bg, Color::Named(NamedColor::Background));
        assert!(!cell.flags.contains(Flags::INVERSE));
        terminal.feed(TabId(1), b"\x1b[>31u\x1b[?u").unwrap();
        assert_eq!(terminal.take_keyboard_reply().unwrap().bytes, b"\x1b[?1u");
    }
}
