use super::Result;
use crate::config::Config;
pub(super) use crate::renderer::raster::Raster;
#[cfg(test)]
use crate::terminal::Terminal;

impl Raster {
    pub fn load(config: &Config) -> Result<Self> {
        Self::new(super::fonts::load(&config.font_family)?, config)
    }
}

#[cfg(test)]
use {
    crate::{font::cache::GlyphCache, renderer::raster::graphics},
    ab_glyph::{Font, FontVec},
};

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::term::cell::Flags;

    #[test]
    fn terminfo_background_erase_matches_core_and_raster() {
        use alacritty_terminal::{
            index::{Column, Line},
            vte::ansi::{Color, NamedColor, Rgb},
        };
        let font = FontVec::try_from_vec(
            include_bytes!("../../tests/fixtures/fallback-primary.ttf").to_vec(),
        )
        .unwrap();
        let mut raster = Raster::new(vec![font], &Config::default()).unwrap();
        for alternate in [false, true] {
            for inverse in [false, true] {
                for (sgr, expected, pixel) in [
                    ("49", Color::Named(NamedColor::Background), 0xff181818u32),
                    ("41", Color::Named(NamedColor::Red), 0xffcc0000),
                    (
                        "48;2;18;52;86",
                        Color::Spec(Rgb {
                            r: 18,
                            g: 52,
                            b: 86,
                        }),
                        0xff123456,
                    ),
                ] {
                    for operation in [
                        "\x1b[K",
                        "\x1b[2J",
                        "\x1b[2X",
                        "\x1b[L",
                        "\x1b[M",
                        "\x1b[S",
                        "\x1b[T",
                        "\x1b[@",
                        "\x1b[P",
                        "\x1b[H\x1bM",
                    ] {
                        let tab = crate::TabId(1);
                        let mut terminal = Terminal::new(tab, 3, 6).unwrap();
                        if alternate {
                            terminal.feed(tab, b"\x1b[?1049h").unwrap();
                        }
                        terminal
                            .feed(tab, b"XXXXXX\r\nXXXXXX\r\nXXXXXX\x1b[?25l\x1b[2;3H")
                            .unwrap();
                        terminal
                            .feed(tab, format!("\x1b[{sgr}m").as_bytes())
                            .unwrap();
                        if inverse {
                            terminal.feed(tab, b"\x1b[7m").unwrap();
                        }
                        terminal.feed(tab, operation.as_bytes()).unwrap();
                        let size = (6 * raster.cell_width, 3 * raster.cell_height);
                        let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
                        raster
                            .draw(&terminal, size, &mut pixels, true, true)
                            .unwrap();
                        let grid = terminal.grid().unwrap();
                        let mut blanks = 0;
                        for row in 0..3 {
                            for col in 0..6 {
                                let cell = &grid[Line(row)][Column(col)];
                                if cell.c != ' ' {
                                    continue;
                                }
                                blanks += 1;
                                assert_eq!(cell.bg, expected, "{operation:?}");
                                assert!(!cell.flags.contains(Flags::INVERSE));
                                let offset = ((row as u32 * raster.cell_height * size.0
                                    + col as u32 * raster.cell_width)
                                    * 4) as usize;
                                assert_eq!(
                                    u32::from_ne_bytes(
                                        pixels[offset..offset + 4].try_into().unwrap()
                                    ),
                                    pixel,
                                    "{operation:?}"
                                );
                            }
                        }
                        assert!(blanks > 0);
                    }
                }
            }
        }
        assert!(
            crate::terminfo::SOURCE
                .split(',')
                .any(|field| field.trim() == "bce")
        );
    }

    #[test]
    fn terminfo_text_styles_match_raster() {
        use crate::terminfo::test_sequence;
        let font = FontVec::try_from_vec(
            include_bytes!("../../tests/fixtures/fallback-primary.ttf").to_vec(),
        )
        .unwrap();
        let mut raster = Raster::new(vec![font], &Config::default()).unwrap();
        let render = |raster: &mut Raster, sequence: &str| {
            let tab = crate::TabId(1);
            let mut terminal = Terminal::new(tab, 1, 4).unwrap();
            terminal
                .feed(tab, format!("\x1b[?25l{sequence}A").as_bytes())
                .unwrap();
            let flags = terminal.grid().unwrap()[alacritty_terminal::index::Line(0)]
                [alacritty_terminal::index::Column(0)]
            .flags;
            let size = (4 * raster.cell_width, raster.cell_height);
            let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
            raster
                .draw(&terminal, size, &mut pixels, true, true)
                .unwrap();
            (pixels, flags)
        };
        for scale in [1, 2] {
            raster.set_scale(scale);
            let regular = render(&mut raster, "");
            for (name, flag, sgr, exit) in [
                ("smso", Flags::INVERSE, 7, "rmso"),
                ("smul", Flags::UNDERLINE, 4, "rmul"),
                ("sitm", Flags::ITALIC, 3, "ritm"),
                ("dim", Flags::DIM, 2, "sgr0"),
                ("invis", Flags::HIDDEN, 8, "sgr0"),
            ] {
                let on = test_sequence(name);
                let off = test_sequence(exit);
                let styled = render(&mut raster, &on);
                assert!(styled.1.contains(flag));
                assert_ne!(styled.0, regular.0, "{name}");
                assert_eq!(styled, render(&mut raster, &format!("\x1b[{sgr}m")));
                assert_eq!(render(&mut raster, &format!("{on}{off}")), regular);
                if exit != "sgr0" {
                    let combined = format!(
                        "{}{}{}{}",
                        test_sequence("bold"),
                        test_sequence("smso"),
                        test_sequence("smul"),
                        test_sequence("sitm")
                    );
                    let after = render(&mut raster, &format!("{combined}{off}"));
                    assert_eq!(
                        after.1,
                        (Flags::BOLD | Flags::INVERSE | Flags::UNDERLINE | Flags::ITALIC) - flag
                    );
                }
            }
        }
    }

    #[test]
    fn runtime_partial_damage_preserves_other_pixels() {
        let font = FontVec::try_from_vec(
            include_bytes!("../../tests/fixtures/fallback-primary.ttf").to_vec(),
        )
        .unwrap();
        let mut raster = Raster::new(vec![font], &Config::default()).unwrap();
        let size = (raster.cell_width * 8, raster.cell_height * 4 + 3);
        let mut terminal = Terminal::with_scrollback(crate::TabId(1), 4, 8, 0).unwrap();
        terminal
            .feed(crate::TabId(1), b"\x1b[?25lA\x1b[2;1HB\x1b[3;1HC")
            .unwrap();
        let mut pixels = vec![0x55; (size.0 * size.1 * 4) as usize];
        raster
            .draw_rows(
                &terminal,
                size,
                &mut pixels,
                true,
                true,
                raster.cell_height..2 * raster.cell_height,
            )
            .unwrap();
        let stride = size.0 as usize * 4;
        assert!(
            pixels[..raster.cell_height as usize * stride]
                .iter()
                .all(|&p| p == 0x55)
        );
        assert!(
            pixels[2 * raster.cell_height as usize * stride..]
                .iter()
                .all(|&p| p == 0x55)
        );
        let preserved = pixels.clone();
        for rows in [
            1..raster.cell_height,
            0..size.1 + 1,
            std::ops::Range {
                start: raster.cell_height,
                end: 0,
            },
        ] {
            assert!(
                raster
                    .draw_rows(&terminal, size, &mut pixels, true, true, rows)
                    .is_err()
            );
            assert_eq!(pixels, preserved, "invalid damage cannot modify pixels");
        }
        raster
            .draw_rows(&terminal, size, &mut pixels, true, true, 0..0)
            .unwrap();
        assert_eq!(pixels, preserved);

        // A retained four-row grid can be clipped to one row plus three pixels.
        let clipped = (size.0, raster.cell_height + 3);
        let mut pixels = vec![0; (clipped.0 * clipped.1 * 4) as usize];
        raster
            .draw(&terminal, clipped, &mut pixels, true, true)
            .unwrap();
        terminal.damage_rows();
        terminal.damage_presented();
        for text in [b"\x1b[2;1HQ\x1b[?25h".as_slice(), b"\x1b[4;1H", b"Z"] {
            terminal.feed(crate::TabId(1), text).unwrap();
            let rows = terminal.damage_rows().unwrap();
            if let Some(rows) =
                super::super::damage::Band::terminal(rows, 4, clipped.1, raster.cell_height)
            {
                raster
                    .draw_rows(&terminal, clipped, &mut pixels, true, true, rows.range())
                    .unwrap();
            }
            let mut full = vec![0; pixels.len()];
            raster
                .draw(&terminal, clipped, &mut full, true, true)
                .unwrap();
            assert_eq!(
                pixels, full,
                "retained-grid damage is clipped to visible pixels"
            );
            terminal.damage_presented();
        }
    }

    #[test]
    fn runtime_partial_frames_match_full_raster_and_reused_buffers() {
        use super::super::{bar, damage, notice, selection_overlay};
        use crate::{
            TabId,
            selection::Screen,
            tabs::{SelectionAction, TabPty, TabRegistry},
        };
        use alacritty_terminal::index::{Column, Line, Point};
        struct Fake;
        impl TabPty for Fake {
            fn tab(&self) -> TabId {
                TabId(1)
            }
        }
        let fonts = [
            include_bytes!("../../tests/fixtures/fallback-primary.ttf").as_slice(),
            include_bytes!("../../tests/fixtures/fallback-cjk.ttf").as_slice(),
            include_bytes!("../../tests/fixtures/fallback-mark.ttf").as_slice(),
        ]
        .into_iter()
        .map(|f| FontVec::try_from_vec(f.to_vec()).unwrap())
        .collect();
        let mut raster = Raster::new(fonts, &Config::default()).unwrap();
        let mut tabs = TabRegistry::<Fake>::with_scrollback(20).unwrap();
        tabs.insert(TabId(1), 6, 12).unwrap();
        tabs.insert(TabId(2), 6, 12).unwrap();
        let cell_height = raster.cell_height;
        let mut damage = damage::State::default();
        let size = (
            12 * raster.cell_width,
            6 * raster.cell_height + raster.cell_height + 8 + 3,
        );
        let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
        let mut slots = [pixels.clone(), pixels.clone()];
        let mut index = 0;
        let mut frame = |tabs: &mut TabRegistry<Fake>,
                         visible,
                         focused,
                         message: Option<notice::Notice>| {
            let id = tabs.active().unwrap();
            let layout = bar::Layout::new(tabs, size, (raster.cell_width, raster.cell_height), 1);
            let terminal = tabs.get_mut(id).unwrap().terminal_mut();
            let total_rows = terminal.snapshot().unwrap().rows;
            let changed = terminal.damage_rows().and_then(|rows| {
                damage::Band::terminal(rows, total_rows, layout.content.1, raster.cell_height)
            });
            let tab = tabs.get(id).unwrap();
            let mut overlays = selection_overlay::bounds(tab, raster.cell_height)
                .map(|b| b.shifted(layout.height));
            if let Some(message) = message {
                let height = notice::height(size, (raster.cell_width, raster.cell_height), message);
                damage::Band::add(&mut overlays, damage::Band::new(size.1 - height, size.1));
            }
            let plan = damage.prepare(
                damage::View {
                    tab: id,
                    size,
                    cell: (raster.cell_width, raster.cell_height),
                    scale: 1,
                    origin: layout.height,
                    titles: tabs
                        .ids()
                        .map(|id| (id, tabs.get(id).unwrap().title().to_owned()))
                        .collect(),
                },
                changed,
                overlays,
            );
            let offset = (size.0 * layout.height * 4) as usize;
            let before = pixels.clone();
            if let Some(rows) = plan.content {
                raster
                    .draw_rows(
                        tab.terminal(),
                        layout.content,
                        &mut pixels[offset..],
                        focused,
                        visible,
                        rows.range(),
                    )
                    .unwrap();
                selection_overlay::draw_rows(
                    tab,
                    layout.content,
                    (raster.cell_width, raster.cell_height),
                    &mut pixels[offset..],
                    rows.range(),
                )
                .unwrap();
            }
            if plan.bar {
                layout
                    .draw(tabs, &mut raster, size, &mut pixels[..offset])
                    .unwrap();
            }
            if let Some(message) = message {
                notice::draw(&mut raster, size, &mut pixels, message).unwrap();
            }
            for y in 0..size.1 {
                if !plan
                    .surface
                    .iter()
                    .flatten()
                    .any(|b| b.range().contains(&y))
                {
                    let start = (y * size.0 * 4) as usize;
                    assert_eq!(
                        &pixels[start..start + (size.0 * 4) as usize],
                        &before[start..start + (size.0 * 4) as usize]
                    );
                }
            }
            let mut full = vec![0; pixels.len()];
            raster
                .draw(
                    tab.terminal(),
                    layout.content,
                    &mut full[offset..],
                    focused,
                    visible,
                )
                .unwrap();
            selection_overlay::draw(
                tab,
                layout.content,
                (raster.cell_width, raster.cell_height),
                &mut full[offset..],
            )
            .unwrap();
            layout
                .draw(tabs, &mut raster, size, &mut full[..offset])
                .unwrap();
            if let Some(message) = message {
                notice::draw(&mut raster, size, &mut full, message).unwrap();
            }
            assert_eq!(pixels, full, "partial frame differs from full composition");
            if let Some(stale) = damage.stale(index) {
                let start = (stale.start * size.0 * 4) as usize;
                let end = (stale.end * size.0 * 4) as usize;
                slots[index][start..end].copy_from_slice(&pixels[start..end]);
            }
            assert_eq!(slots[index], full, "alternating slot retains stale pixels");
            damage.submitted(index);
            tabs.get_mut(id).unwrap().terminal_mut().damage_presented();
            index = 1 - index;
            plan
        };
        let feed = |tabs: &mut TabRegistry<Fake>, bytes: &[u8]| {
            let id = tabs.active().unwrap();
            tabs.get_mut(id)
                .unwrap()
                .terminal_mut()
                .feed(id, bytes)
                .unwrap();
        };
        feed(
            &mut tabs,
            "\x1b[?25lA\x1b[2;1H中e\u{301}\x1b[3;1H\x1b[1;3;4:3;9mAA\x1b[0m\x1b[4;1HZZ".as_bytes(),
        );
        frame(&mut tabs, true, true, None);
        feed(&mut tabs, b"\x1b[4;1HQ");
        let one = frame(&mut tabs, true, true, None);
        assert!(!one.bar);
        assert_eq!(
            one.content.unwrap().end - one.content.unwrap().start,
            cell_height
        );
        for bytes in [
            "\x1b[2;2H ",
            "\x1b[2;1H中e\u{301}",
            "\x1b[2;4H\u{301}",
            "\x1b[3;1H\x1b[K",
            "\x1b[?25h\x1b[2;1H",
            "\x1b[3 q",
            "\x1b[5 q",
        ] {
            feed(&mut tabs, bytes.as_bytes());
            frame(&mut tabs, true, true, None);
        }
        frame(&mut tabs, false, true, None);
        frame(&mut tabs, true, false, None);
        frame(&mut tabs, true, true, None);
        let point = Point::new(Line(1), Column(1));
        let tab = tabs.get_mut(TabId(1)).unwrap();
        tab.select(Screen::Main, SelectionAction::Press, point);
        tab.select(Screen::Main, SelectionAction::Release, point);
        frame(&mut tabs, true, true, None);
        frame(&mut tabs, false, true, None); // Repainting selection must not XOR it twice.
        let point = Point::new(Line(3), Column(0));
        let tab = tabs.get_mut(TabId(1)).unwrap();
        tab.select(Screen::Main, SelectionAction::Press, point);
        tab.select(Screen::Main, SelectionAction::Release, point);
        frame(&mut tabs, true, true, None);
        feed(&mut tabs, b"\x1b[4;2HB"); // Content epoch clears the prior selection.
        frame(&mut tabs, true, true, None);
        frame(&mut tabs, true, true, Some(notice::Notice::TransferFailed));
        frame(&mut tabs, true, true, Some(notice::Notice::Empty));
        frame(&mut tabs, true, true, None);
        feed(&mut tabs, b"\x1b]10;#123456\x07");
        frame(&mut tabs, true, true, None);
        feed(&mut tabs, b"\x1b]110\x07");
        frame(&mut tabs, true, true, None);
        feed(&mut tabs, b"\x1b[?1049hOther screen");
        frame(&mut tabs, true, true, None);
        feed(&mut tabs, b"\x1b[?1049l");
        frame(&mut tabs, true, true, None);
        feed(&mut tabs, b"\r\n1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7");
        frame(&mut tabs, true, true, None);
        tabs.get_mut(TabId(1))
            .unwrap()
            .terminal_mut()
            .scroll_viewport(alacritty_terminal::grid::Scroll::Top)
            .unwrap();
        frame(&mut tabs, true, true, None);
        feed(&mut tabs, b"\r\nmore");
        frame(&mut tabs, true, true, None);
        tabs.get_mut(TabId(1))
            .unwrap()
            .terminal_mut()
            .scroll_viewport(alacritty_terminal::grid::Scroll::Bottom)
            .unwrap();
        frame(&mut tabs, true, true, None);
        assert!(tabs.activate(TabId(2)));
        feed(&mut tabs, b"Other tab");
        frame(&mut tabs, true, true, None);
        assert!(tabs.activate(TabId(1)));
        frame(&mut tabs, true, true, None);
    }

    #[test]
    fn terminfo_cursor_visibility_matches_raster() {
        let font = FontVec::try_from_vec(
            include_bytes!("../../tests/fixtures/fallback-primary.ttf").to_vec(),
        )
        .unwrap();
        let mut raster = Raster::new(vec![font], &Config::default()).unwrap();
        let tab = crate::TabId(1);
        let mut terminal = Terminal::new(tab, 2, 8).unwrap();
        terminal.feed(tab, b"AB\x1b[H").unwrap();
        for scale in [1, 2, 1] {
            raster.set_scale(scale);
            let size = (8 * raster.cell_width, 2 * raster.cell_height);
            let render = |raster: &mut Raster, terminal: &Terminal, visible, focused| {
                let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
                raster
                    .draw(terminal, size, &mut pixels, focused, visible)
                    .unwrap();
                pixels
            };
            terminal
                .feed(tab, crate::terminfo::test_sequence("civis").as_bytes())
                .unwrap();
            assert!(
                !terminal
                    .mode()
                    .unwrap()
                    .contains(alacritty_terminal::term::TermMode::SHOW_CURSOR)
            );
            let no_cursor = render(&mut raster, &terminal, true, true);
            terminal
                .feed(tab, crate::terminfo::test_sequence("cnorm").as_bytes())
                .unwrap();
            assert!(
                terminal
                    .mode()
                    .unwrap()
                    .contains(alacritty_terminal::term::TermMode::SHOW_CURSOR)
            );
            for shape in [1, 3, 5] {
                terminal
                    .feed(tab, format!("\x1b[{shape} q").as_bytes())
                    .unwrap();
                let grid = terminal.grid().unwrap().clone();
                let visible = render(&mut raster, &terminal, true, true);
                assert_ne!(visible, no_cursor);
                assert_eq!(render(&mut raster, &terminal, false, true), no_cursor);
                assert_eq!(render(&mut raster, &terminal, true, true), visible);
                assert_eq!(
                    terminal.grid().unwrap(),
                    &grid,
                    "blink rendering cannot mutate terminal cells"
                );
                let hollow = render(&mut raster, &terminal, true, false);
                assert_ne!(hollow, no_cursor);
                assert_eq!(render(&mut raster, &terminal, true, false), hollow);
                for y in 0..size.1 {
                    for x in 0..size.0 {
                        if x >= raster.cell_width || y >= raster.cell_height {
                            let offset = ((y * size.0 + x) * 4) as usize;
                            assert_eq!(
                                &visible[offset..offset + 4],
                                &no_cursor[offset..offset + 4]
                            );
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn runtime_sgr_styles_match_terminal_cells() {
        let fonts = [
            include_bytes!("../../tests/fixtures/fallback-primary.ttf").as_slice(),
            include_bytes!("../../tests/fixtures/fallback-cjk.ttf").as_slice(),
            include_bytes!("../../tests/fixtures/fallback-mark.ttf").as_slice(),
        ]
        .map(|bytes| FontVec::try_from_vec(bytes.to_vec()).unwrap());
        let mut raster = Raster::new(
            fonts.into(),
            &Config {
                font_size: 20.,
                ..Config::default()
            },
        )
        .unwrap();
        let render = |raster: &mut Raster, sgr: &str, text: &str| {
            let tab = crate::TabId(1);
            let mut terminal = Terminal::new(tab, 1, 8).unwrap();
            terminal
                .feed(
                    tab,
                    format!("\x1b[?25l\x1b[38;2;200;160;120m\x1b[48;2;16;32;48m\x1b[{sgr}m{text}")
                        .as_bytes(),
                )
                .unwrap();
            let size = (8 * raster.cell_width, raster.cell_height);
            let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
            raster
                .draw(&terminal, size, &mut pixels, true, true)
                .unwrap();
            pixels
        };
        let pixel = |pixels: &[u8], scale: u32, x: u32, y: u32| {
            let offset = ((y * scale * 96 * scale + x * scale) * 4) as usize;
            u32::from_ne_bytes(pixels[offset..offset + 4].try_into().unwrap())
        };
        let fg = 0xffc8a078;
        let bg = 0xff102030;
        let dim = 0xff64503c;
        let mut original = None;
        for scale in [1, 2, 1] {
            raster.set_scale(scale);
            let regular = render(&mut raster, "22;23", "A");
            assert_eq!(pixel(&regular, scale, 2, 4), fg);
            assert_eq!(pixel(&regular, scale, 10, 8), bg);
            let bold = render(&mut raster, "1", "A");
            assert_eq!(
                pixel(&bold, scale, 10, 8),
                fg,
                "synthetic weight expands ink"
            );
            let italic = render(&mut raster, "3", "A");
            assert_eq!(
                pixel(&italic, scale, 2, 4),
                bg,
                "italic shifts the top right"
            );
            assert_eq!(pixel(&italic, scale, 11, 4), fg);
            let both = render(&mut raster, "1;3", "A");
            assert_ne!(both, bold);
            assert_ne!(both, italic);
            for (sgr, expected) in [
                ("22;23", &regular),
                ("1", &bold),
                ("3", &italic),
                ("1;3", &both),
            ] {
                assert_eq!(
                    &render(&mut raster, sgr, "A"),
                    expected,
                    "cache retains independent style masks"
                );
            }
            let faint = render(&mut raster, "2", "A");
            assert_eq!(pixel(&faint, scale, 3, 8), dim);
            assert_eq!(pixel(&faint, scale, 0, 0), bg);
            for sgr in ["31;2", "38;5;1;2"] {
                assert_eq!(
                    pixel(&render(&mut raster, sgr, "A"), scale, 3, 8),
                    0xff660000
                );
                assert_eq!(
                    pixel(
                        &render(&mut raster, sgr, "\x1b]4;1;#204060\x07A"),
                        scale,
                        3,
                        8
                    ),
                    0xff102030
                );
            }
            let indexed_underline = render(&mut raster, "4;58;5;1", "\x1b]4;1;#204060\x07 ");
            assert_eq!(pixel(&indexed_underline, scale, 0, 19), 0xff204060);
            let bold_dim = render(&mut raster, "1;2", "A");
            assert_eq!(pixel(&bold_dim, scale, 10, 8), dim);
            let inverse = render(&mut raster, "7", "A");
            assert_eq!(pixel(&inverse, scale, 0, 0), fg);
            assert_eq!(pixel(&inverse, scale, 3, 8), bg);
            let inverse_dim = render(&mut raster, "2;7", "A");
            assert_eq!(pixel(&inverse_dim, scale, 0, 0), dim);
            assert_eq!(pixel(&inverse_dim, scale, 3, 8), bg);
            for sgr in ["8", "1;2;3;4:3;9;8"] {
                let hidden = render(&mut raster, sgr, "A");
                assert!(
                    (0..20).all(|y| (0..12).all(|x| pixel(&hidden, scale, x, y) == bg)),
                    "hidden suppresses all ink"
                );
            }
            let strike = render(&mut raster, "9", " ");
            assert_eq!(pixel(&strike, scale, 0, 10), fg);
            assert_eq!(pixel(&strike, scale, 0, 9), bg);
            let mut underlines = Vec::new();
            for sgr in ["4", "4:2", "4:3", "4:4", "4:5"] {
                let underline = render(&mut raster, sgr, " ");
                assert!(underline != render(&mut raster, "24", " "));
                assert!(
                    !underlines.contains(&underline),
                    "each variant has distinct pixels"
                );
                underlines.push(underline);
            }
            assert_eq!(pixel(&underlines[0], scale, 0, 19), fg);
            assert_eq!(pixel(&underlines[0], scale, 0, 17), bg);
            assert_eq!(pixel(&underlines[1], scale, 0, 17), fg);
            assert_eq!(pixel(&underlines[1], scale, 0, 18), bg);
            assert_eq!(pixel(&underlines[2], scale, 2, 17), fg);
            assert_eq!(pixel(&underlines[2], scale, 2, 19), bg);
            assert_eq!(pixel(&underlines[3], scale, 0, 19), fg);
            assert_eq!(pixel(&underlines[3], scale, 1, 19), bg);
            assert_eq!(pixel(&underlines[4], scale, 3, 19), fg);
            assert_eq!(pixel(&underlines[4], scale, 4, 19), bg);
            let colored = render(&mut raster, "4;58;2;18;52;86", " ");
            assert_eq!(pixel(&colored, scale, 0, 19), 0xff123456);
            let reset_color = render(&mut raster, "4;58;2;18;52;86;59", " ");
            assert_eq!(reset_color, underlines[0]);
            assert_eq!(
                render(&mut raster, "1;21", "A"),
                regular,
                "pinned core uses SGR 21 to cancel bold"
            );
            assert_eq!(render(&mut raster, "4:1", " "), underlines[0]);
            assert_eq!(
                render(&mut raster, "4:3;4:0", " "),
                render(&mut raster, "24", " ")
            );
            let inverse_underline = render(&mut raster, "2;7;4;58;2;18;52;86", " ");
            assert_eq!(pixel(&inverse_underline, scale, 0, 19), 0xff123456);
            assert_eq!(pixel(&inverse_underline, scale, 0, 18), dim);
            let hidden_underline = render(&mut raster, "8;4;58;2;18;52;86", " ");
            assert_eq!(pixel(&hidden_underline, scale, 0, 19), bg);
            assert_eq!(
                render(&mut raster, "4:2;24;9;29;1;2;22;3;23;7;27;8;28", "A"),
                regular
            );
            // Fallback faces, combining marks, wide-cell clipping and resets use the same styles.
            let wide = render(&mut raster, "1;3;4;9", "中\u{301}\x1b[0mA");
            assert_eq!(pixel(&wide, scale, 23, 19), fg);
            assert_eq!(pixel(&wide, scale, 24, 19), 0xff181818);
            assert_eq!(pixel(&wide, scale, 26, 4), 0xffd3d7cf);
            assert_ne!(wide, render(&mut raster, "4;9", "中\u{301}\x1b[0mA"));
            assert_eq!(render(&mut raster, "22;23", "A"), regular);
            if scale == 1 {
                if let Some(first) = &original {
                    assert_eq!(&both, first);
                }
                original = Some(both);
            }
        }
        // Disabled cache renders the same styles, without retaining masks.
        let reference = render(&mut raster, "1;2;3;4:3;9", "e\u{301}中🦀");
        raster.cache = GlyphCache::new(0, 0).unwrap();
        assert_eq!(
            render(&mut raster, "1;2;3;4:3;9", "e\u{301}中🦀"),
            reference
        );
        assert!(raster.cache.is_empty());
        let font = FontVec::try_from_vec(
            include_bytes!("../../tests/fixtures/fallback-primary.ttf").to_vec(),
        )
        .unwrap();
        let mut tiny = Raster::new(
            vec![font],
            &Config {
                font_size: 1.,
                ..Config::default()
            },
        )
        .unwrap();
        tiny.set_scale(2);
        let tab = crate::TabId(1);
        let mut terminal = Terminal::new(tab, 2, 8).unwrap();
        terminal.feed(tab, b"\x1b[?25l\x1b[1;3;4:3;9mA").unwrap();
        let size = (8 * tiny.cell_width, 2 * tiny.cell_height);
        let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
        tiny.draw(&terminal, size, &mut pixels, true, true).unwrap();
        assert!(
            pixels[(tiny.cell_height * size.0 * 4) as usize..]
                .chunks_exact(4)
                .all(|p| u32::from_ne_bytes(p.try_into().unwrap()) == 0xff181818),
            "tiny decorations never spill into the next row"
        );
    }
    #[test]
    fn runtime_font_fallback_covers_cjk_and_combining() {
        let fixture = |bytes: &[u8]| FontVec::try_from_vec(bytes.to_vec()).unwrap();
        let fonts = vec![
            fixture(include_bytes!("../../tests/fixtures/fallback-primary.ttf")),
            fixture(include_bytes!("../../tests/fixtures/fallback-cjk.ttf")),
            fixture(include_bytes!("../../tests/fixtures/fallback-mark.ttf")),
        ];
        for (ch, expected) in [
            ('A', Some(0)),
            ('繁', Some(1)),
            ('體', Some(1)),
            ('中', Some(1)),
            ('𠮷', Some(1)),
            ('\u{301}', Some(2)),
            ('🦀', None),
        ] {
            assert_eq!(
                crate::font::select_font(ch, &fonts, |font, ch| font.glyph_id(ch).0 != 0),
                expected
            );
        }
        let config = Config {
            font_size: 20.,
            ..Config::default()
        };
        let mut raster = Raster::new(fonts, &config).unwrap();
        assert_eq!(raster.logical_cell(), (12, 20));
        assert_eq!(raster.baseline, 16.);
        let tab = crate::TabId(1);
        let draw = |raster: &mut Raster, text: &str| {
            let mut terminal = Terminal::new(tab, 2, 8).unwrap();
            terminal.feed(tab, b"\x1b[?25l").unwrap();
            terminal.feed(tab, text.as_bytes()).unwrap();
            let size = (8 * raster.cell_width, 2 * raster.cell_height);
            let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
            raster
                .draw(&terminal, size, &mut pixels, true, true)
                .unwrap();
            pixels
        };
        let mut at_scale_one = None;
        for scale in [1, 2, 1] {
            raster.set_scale(scale);
            let plain = draw(&mut raster, "A中e");
            let marked = draw(&mut raster, "A中e\u{301}");
            assert!(plain != marked, "negative-bearing mark must not disappear");
            let w = 8 * raster.cell_width;
            let ink = |pixels: &[u8], x: u32, y: u32| {
                let offset = ((y * w + x) * 4) as usize;
                u32::from_ne_bytes(pixels[offset..offset + 4].try_into().unwrap()) != 0xff181818
            };
            assert!(ink(&plain, 3 * scale, 10 * scale));
            assert!(
                ink(&plain, 32 * scale, 10 * scale),
                "CJK reaches second cell"
            );
            assert!(
                !ink(&plain, 36 * scale, 10 * scale),
                "wide glyph does not spill"
            );
            for y in 16 * scale..20 * scale {
                assert!((0..w).all(|x| !ink(&plain, x, y)), "shared baseline");
            }
            for y in 0..2 * raster.cell_height {
                for x in 0..w {
                    if !(36 * scale..48 * scale).contains(&x) || y >= 4 * scale {
                        let o = ((y * w + x) * 4) as usize;
                        assert_eq!(&plain[o..o + 4], &marked[o..o + 4]);
                    }
                }
            }
            let both = draw(&mut raster, "e\u{301}中\u{301}");
            assert!(ink(&both, 4 * scale, scale));
            assert!(
                ink(&both, 23 * scale, scale),
                "same mark centers over a wide base"
            );
            assert!(
                !ink(&both, 15 * scale, scale),
                "narrow mask is not reused for wide base"
            );
            let later = draw(&mut raster, "E");
            assert!(
                ink(&later, 4 * scale, 8 * scale),
                "mapped blank face must not hide a later outline"
            );
            let unsupported = draw(&mut raster, "B");
            assert!(
                ink(&unsupported, scale, 8 * scale),
                "mapped but unsupported visible glyph gets tofu"
            );
            assert!(!ink(&unsupported, 4 * scale, 8 * scale));
            let missing = draw(&mut raster, "🦀A");
            assert!(
                (0..raster.cell_height)
                    .any(|y| (0..2 * raster.cell_width).any(|x| ink(&missing, x, y))),
                "missing glyph must have an explicit visible fallback"
            );
            assert_eq!(draw(&mut raster, "🦀A"), missing, "cached mask is stable");
            if scale == 1 {
                if let Some(first) = &at_scale_one {
                    assert_eq!(&marked, first);
                }
                at_scale_one = Some(marked);
            }
        }
    }
    #[test]
    fn runtime_scaled_glyphs_rebuild_cache_and_preserve_grid_geometry() {
        let font = FontVec::try_from_vec(include_bytes!("../../tests/fixtures/demo.ttf").to_vec())
            .unwrap();
        let mut raster = Raster::new(vec![font], &Config::default()).unwrap();
        let mut terminal = Terminal::new(crate::TabId(1), 2, 8).unwrap();
        terminal
            .feed(crate::TabId(1), "\x1b[?25l\x1b[41mA中e\u{301}".as_bytes())
            .unwrap();
        let cell = raster.logical_cell();
        let draw = |raster: &mut Raster| {
            let size = (8 * raster.cell_width, 2 * raster.cell_height);
            let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
            raster
                .draw(&terminal, size, &mut pixels, true, true)
                .unwrap();
            pixels
        };
        let original = draw(&mut raster);
        let cache_bytes = raster.cache.bytes_used();
        assert!(cache_bytes > 0);
        raster.set_scale(2);
        assert!(raster.cache.is_empty());
        assert_eq!(
            (raster.cell_width, raster.cell_height),
            (cell.0 * 2, cell.1 * 2)
        );
        assert_eq!(raster.logical_cell(), cell);
        assert_eq!(raster.baseline, raster.logical_baseline * 2.);
        let scaled = draw(&mut raster);
        assert_eq!(scaled.len(), original.len() * 4);
        assert_eq!(raster.cache.bytes_used(), cache_bytes * 4);
        raster.set_scale(2);
        assert_eq!(
            raster.cache.bytes_used(),
            cache_bytes * 4,
            "unchanged scale retains cache"
        );
        raster.set_scale(1);
        assert_eq!(draw(&mut raster), original);
    }
    #[test]
    fn runtime_query_palette_matches_cell_and_cursor_pixels() {
        let font = FontVec::try_from_vec(include_bytes!("../../tests/fixtures/demo.ttf").to_vec())
            .unwrap();
        let mut raster = Raster::new(vec![font], &Config::default()).unwrap();
        let mut terminal = Terminal::with_scrollback(crate::TabId(1), 2, 8, 0).unwrap();
        terminal.set_cell_pixels((raster.cell_width, raster.cell_height));
        terminal.feed(crate::TabId(1), b"\x1b]4;1;#123456\x07\x1b]12;#abcdef\x07\x1b[41m \x1b[0m\x1b[6 q\x1b]4;1;?\x07\x1b]12;?\x07").unwrap();
        let size = (8 * raster.cell_width, 2 * raster.cell_height);
        let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
        raster
            .draw(&terminal, size, &mut pixels, true, true)
            .unwrap();
        let pixel = |x: u32, y: u32| {
            let offset = ((y * size.0 + x) * 4) as usize;
            u32::from_ne_bytes(pixels[offset..offset + 4].try_into().unwrap())
        };
        assert_eq!(pixel(0, 0), 0xff123456);
        assert_eq!(pixel(raster.cell_width, 0), 0xffabcdef);
        assert_eq!(pixel(raster.cell_width * 2, 0), 0xff181818);
        assert_eq!(
            terminal.take_core_replies().0,
            b"\x1b]4;1;rgb:1212/3434/5656\x07\x1b]12;rgb:abab/cdcd/efef\x07"
        );
        terminal
            .feed(crate::TabId(1), b"\x1b]112\x07\x1b]12;?\x07")
            .unwrap();
        raster
            .draw(&terminal, size, &mut pixels, true, true)
            .unwrap();
        let offset = (raster.cell_width * 4) as usize;
        assert_eq!(
            u32::from_ne_bytes(pixels[offset..offset + 4].try_into().unwrap()),
            0xffeeeeec
        );
        assert_eq!(
            terminal.take_core_replies().0,
            b"\x1b]12;rgb:eeee/eeee/ecec\x07"
        );
    }
    #[test]
    fn runtime_history_rows_use_display_offset() {
        use alacritty_terminal::grid::Scroll;
        let font = FontVec::try_from_vec(include_bytes!("../../tests/fixtures/demo.ttf").to_vec())
            .unwrap();
        let mut raster = Raster::new(vec![font], &Config::default()).unwrap();
        let tab = crate::TabId(1);
        let mut history = Terminal::new(tab, 3, 8).unwrap();
        let first = "\x1b[?25l\x1b[41mA中e\u{301} BCD\x1b[42mEF中G HI\x1b[44mJKLMN OP";
        history.feed(tab, first.as_bytes()).unwrap();
        let render = |raster: &mut Raster, terminal: &Terminal, rows, columns| {
            let size = (columns * raster.cell_width, rows * raster.cell_height);
            let mut pixels = vec![0x55; (size.0 * size.1 * 4) as usize];
            raster
                .draw(terminal, size, &mut pixels, true, true)
                .unwrap();
            pixels
        };
        let expected = render(&mut raster, &history, 3, 8);
        history
            .feed(tab, b"\r\n\x1b[0mnew\r\nmore\r\nlast")
            .unwrap();
        history.scroll_viewport(Scroll::Top).unwrap();
        assert_eq!(history.snapshot().unwrap().content.display_offset, 3);
        assert_eq!(render(&mut raster, &history, 3, 8), expected);

        // Reflow the same original soft-wrapped CJK/combining text into six columns.
        let mut reference = Terminal::new(tab, 4, 6).unwrap();
        reference.feed(tab, first.as_bytes()).unwrap();
        history.resize(4, 6).unwrap();
        history.scroll_viewport(Scroll::Top).unwrap();
        assert_eq!(
            render(&mut raster, &history, 4, 6),
            render(&mut raster, &reference, 4, 6)
        );
        history.scroll_viewport(Scroll::Bottom).unwrap();
        let bottom = render(&mut raster, &history, 4, 6);
        history.scroll_viewport(Scroll::Top).unwrap();
        history.scroll_viewport(Scroll::Bottom).unwrap();
        assert_eq!(render(&mut raster, &history, 4, 6), bottom);

        // The live cursor is a grid point: it must move down by display_offset,
        // or disappear entirely when it is below the visible grid, even with padding.
        let mut cursor = Terminal::new(tab, 3, 8).unwrap();
        cursor.feed(tab, b"\r\n\r\n\r\n\r\n").unwrap();
        cursor.scroll_viewport(Scroll::Top).unwrap();
        let visible = render(&mut raster, &cursor, 5, 8);
        cursor.feed(tab, b"\x1b[?25l").unwrap();
        assert_eq!(visible, render(&mut raster, &cursor, 5, 8));
        cursor.feed(tab, b"\x1b[?25h\x1b[H").unwrap();
        cursor.scroll_viewport(Scroll::Bottom).unwrap();
        cursor.scroll_viewport(Scroll::Delta(1)).unwrap();
        let shifted = render(&mut raster, &cursor, 3, 8);
        cursor.scroll_viewport(Scroll::Bottom).unwrap();
        cursor.feed(tab, b"\x1b[2;1H").unwrap();
        assert_eq!(shifted, render(&mut raster, &cursor, 3, 8));
    }
    #[test]
    fn runtime_raster_draws_terminal_cells() {
        let config = crate::config::Config::default();
        let font = FontVec::try_from_vec(include_bytes!("../../tests/fixtures/demo.ttf").to_vec())
            .unwrap();
        let mut raster = Raster::new(vec![font], &config).unwrap();
        let mut terminal = crate::terminal::Terminal::new(crate::TabId(1), 2, 8).unwrap();
        terminal
            .feed(crate::TabId(1), b"\x1b[31;44mA\x1b[0m\x1b[?25l")
            .unwrap();
        let mut pixels = vec![0; 128 * 64 * 4];
        raster
            .draw(&terminal, (128, 64), &mut pixels, true, true)
            .unwrap();
        let colors: std::collections::BTreeSet<_> = pixels
            .chunks_exact(4)
            .map(|p| u32::from_ne_bytes(p.try_into().unwrap()))
            .collect();
        assert!(colors.contains(&0xff3465a4));
        assert!(
            colors.len() > 3,
            "glyph antialiasing must produce real pixels"
        );
        assert!(!raster.cache.is_empty());
        assert!(
            raster
                .draw(&terminal, (128, 64), &mut pixels[..16], true, true)
                .is_err()
        );
    }
}

#[cfg(test)]
mod palette_tests;

#[cfg(test)]
mod resource_tests;

#[cfg(test)]
mod graphics_test {
    use super::*;
    #[test]
    fn runtime_graphics_pixels_respect_clipping_and_layers() {
        let font = FontVec::try_from_vec(include_bytes!("../../tests/fixtures/demo.ttf").to_vec())
            .unwrap();
        let mut raster = Raster::new(vec![font], &Config::default()).unwrap();
        let mut term = Terminal::new(crate::TabId(1), 2, 8).unwrap();
        term.set_cell_pixels((raster.cell_width, raster.cell_height));
        term.feed(
            term.tab(),
            b"\x1b[?25l\x1b_Ga=T,i=1,f=32,s=1,v=1,c=1,r=1,C=1;/wAA/w==\x1b\\",
        )
        .unwrap();
        let size = (8 * raster.cell_width, 2 * raster.cell_height);
        let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
        raster.draw(&term, size, &mut pixels, false, true).unwrap();
        let x = raster.cell_width / 2;
        let y = raster.cell_height / 2;
        let start = ((y * size.0 + x) * 4) as usize;
        assert_eq!(
            u32::from_ne_bytes(pixels[start..start + 4].try_into().unwrap()),
            0xffff0000
        );
        term.feed(term.tab(), b"\x1b_Ga=d,d=A\x1b\\\x1b[1;8H\x1b_Ga=T,i=2,p=1,f=32,s=2,v=1,x=1,w=1,c=2,C=1;AP8A//8AAIA=\x1b\\").unwrap();
        for scale in [1, 2] {
            raster.set_scale(scale);
            let cell = (raster.cell_width, raster.cell_height);
            let size = (8 * cell.0, 2 * cell.1);
            let blue = 0xff0000ffu32.to_ne_bytes();
            let mut pixels = blue.repeat((size.0 * size.1) as usize);
            let y = cell.0 / 2;
            graphics::draw(&term, size, cell, &mut pixels, y..y + 1, false, None);
            let sample = |data: &[u8], x, y| {
                let offset = ((y * size.0 + x) * 4) as usize;
                u32::from_ne_bytes(data[offset..offset + 4].try_into().unwrap())
            };
            assert_eq!(sample(&pixels, size.0 - 1, y), 0xff80007f);
            assert_eq!(sample(&pixels, 0, y), 0xff0000ff);
            assert_eq!(sample(&pixels, size.0 - 1, y + 1), 0xff0000ff);
            let mut protected = blue.repeat((size.0 * size.1) as usize);
            graphics::draw(
                &term,
                size,
                cell,
                &mut protected,
                0..size.1,
                false,
                Some((7 * cell.0, 0, cell.0, cell.1)),
            );
            assert_eq!(sample(&protected, size.0 - 1, y), 0xff0000ff);
        }
        raster.set_scale(1);
        term.feed(
            term.tab(),
            b"A\x1b[1;8H\x1b_Ga=p,i=2,p=1,x=1,w=1,c=2,C=1,z=-1\x1b\\",
        )
        .unwrap();
        let mut behind = vec![0; (size.0 * size.1 * 4) as usize];
        raster.draw(&term, size, &mut behind, false, true).unwrap();
        term.feed(term.tab(), b"\x1b_Ga=p,i=2,p=1,x=1,w=1,c=2,C=1,z=1\x1b\\")
            .unwrap();
        let mut above = vec![0; behind.len()];
        raster.draw(&term, size, &mut above, false, true).unwrap();
        assert_ne!(above, behind, "negative z preserves foreground glyphs");
        term.feed(
            term.tab(),
            b"\x1b[2;1H\n\x1b[H\x1b_Ga=T,i=4,f=32,s=1,v=1,c=1,r=1,C=1;/wAA/w==\x1b\\",
        )
        .unwrap();
        term.scroll_viewport(alacritty_terminal::grid::Scroll::Delta(1))
            .unwrap();
        raster.draw(&term, size, &mut above, false, true).unwrap();
        let shifted = (((y + raster.cell_height) * size.0 + x) * 4) as usize;
        assert_eq!(
            u32::from_ne_bytes(above[shifted..shifted + 4].try_into().unwrap()),
            0xffff0000
        );
        assert_ne!(
            u32::from_ne_bytes(above[start..start + 4].try_into().unwrap()),
            0xffff0000
        );
    }
}
