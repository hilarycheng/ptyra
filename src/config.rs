//! Bounded TOML configuration; diagnostics contain metadata, never source text or values.
pub mod bindings;
#[cfg(target_os = "linux")]
pub(crate) mod document;
pub mod load;
#[cfg(target_os = "linux")]
pub(crate) use document::update_document;
pub mod palette;
#[cfg(target_os = "linux")]
pub(crate) mod save;
#[cfg(target_os = "linux")]
pub(crate) mod settings;
pub mod shell;
pub const MAX_CONFIG_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontZoom {
    pub step: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl FontZoom {
    pub(crate) fn adjust(self, base: f64, current: Option<f64>, steps: i32) -> Option<f64> {
        if steps == 0 {
            return None;
        }
        let size = (current.unwrap_or(base) + f64::from(steps) * self.step).clamp(
            self.min.unwrap_or(base.min(8.)),
            self.max.unwrap_or(base.max(48.)),
        );
        (size != base).then_some(size)
    }
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowsPty {
    Auto,
    Conpty,
    Msys2,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    #[cfg(windows)]
    pub windows_pty: WindowsPty,
    #[cfg(windows)]
    pub msys2: Option<shell::Shell>,
    pub shell: Option<shell::Shell>,
    pub bindings: bindings::Bindings,
    pub colors: palette::Palette,
    pub font_family: String,
    pub font_size: f64,
    pub zoom: FontZoom,
    pub scrollback_lines: usize,
    pub clipboard_bytes: usize,
    pub osc52_write: bool,
    pub glyph_cache_bytes: usize,
    pub image_bytes: usize,
    pub image_pixels: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub field: &'static str,
    pub reason: &'static str,
    pub offset: Option<usize>,
}

fn error(field: &'static str, reason: &'static str) -> ConfigError {
    ConfigError {
        field,
        reason,
        offset: None,
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            #[cfg(windows)]
            windows_pty: WindowsPty::Auto,
            #[cfg(windows)]
            msys2: None,
            shell: None,
            bindings: bindings::Bindings::default(),
            colors: palette::Palette::default(),
            font_family: "Fira Code".into(),
            font_size: 16.0,
            zoom: FontZoom {
                step: 1.,
                min: None,
                max: None,
            },
            scrollback_lines: crate::terminal::DEFAULT_SCROLLBACK_LINES,
            clipboard_bytes: crate::clipboard::read::MAX_PASTE_BYTES,
            osc52_write: false,
            glyph_cache_bytes: crate::font::cache::MAX_CACHE_BYTES,
            image_bytes: crate::kitty::graphics::transfer::MAX_IMAGE_BYTES,
            image_pixels: crate::kitty::graphics::decode::MAX_IMAGE_PIXELS,
        }
    }
}

impl Config {
    pub fn image_limits(
        &self,
    ) -> Result<crate::kitty::graphics::decode::ImageLimits, crate::error::AppError> {
        crate::kitty::graphics::decode::ImageLimits::new(self.image_bytes, self.image_pixels)
    }
    pub fn glyph_cache(&self) -> Result<crate::font::cache::GlyphCache, crate::error::AppError> {
        crate::font::cache::GlyphCache::new(
            self.glyph_cache_bytes,
            crate::font::cache::MAX_CACHE_ENTRIES,
        )
    }

    pub fn clipboard_receiver(
        &self,
    ) -> Result<crate::clipboard::read::ClipboardReceive, crate::error::AppError> {
        crate::clipboard::read::ClipboardReceive::with_limit(self.clipboard_bytes)
    }

    pub fn tab_registry<P: crate::tabs::TabPty>(
        &self,
    ) -> Result<crate::tabs::TabRegistry<P>, crate::error::AppError> {
        let mut tabs = crate::tabs::TabRegistry::with_scrollback(self.scrollback_lines)?;
        tabs.palette = self.colors;
        tabs.image_limits = self.image_limits()?;
        tabs.set_osc52_write_enabled(self.osc52_write);
        Ok(tabs)
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if let Some(shell) = &self.shell {
            shell.validate()?;
        }
        #[cfg(windows)]
        if let Some(profile) = &self.msys2 {
            profile.validate()?;
        } else if self.windows_pty == WindowsPty::Msys2 && self.shell.is_none() {
            return Err(error("windows_pty", "msys2 needs a configured shell"));
        }
        self.bindings.validate()?;
        self.colors.validate()?;
        self.image_limits().map_err(|_| {
            error(
                "image_limits",
                "expected bytes 1..=16777216 and pixels 1..=4194304",
            )
        })?;
        if self.scrollback_lines > crate::terminal::MAX_SCROLLBACK_LINES {
            return Err(error("scrollback_lines", "expected 0..=10000 lines"));
        }
        if self.clipboard_bytes == 0
            || self.clipboard_bytes > crate::clipboard::read::MAX_PASTE_BYTES
        {
            return Err(error("clipboard_bytes", "expected 1..=16777216 bytes"));
        }
        if self.glyph_cache_bytes > crate::font::cache::MAX_CACHE_BYTES {
            return Err(error("glyph_cache_bytes", "expected 0..=16777216 bytes"));
        }
        if !self.font_size.is_finite() || !(1.0..=256.0).contains(&self.font_size) {
            return Err(error(
                "font_size",
                "expected finite logical pixel size in 1..=256",
            ));
        }
        if !(0.01..=256.).contains(&self.zoom.step) {
            return Err(error("font_size_step", "expected 0.01..=256"));
        }
        if self
            .zoom
            .min
            .is_some_and(|v| !(1.0..=self.font_size).contains(&v))
        {
            return Err(error("font_size_min", "expected 1..=font_size"));
        }
        if self
            .zoom
            .max
            .is_some_and(|v| !(self.font_size..=256.).contains(&v))
        {
            return Err(error("font_size_max", "expected font_size..=256"));
        }
        if self.font_family.trim().is_empty()
            || self.font_family.len() > 256
            || self.font_family.chars().any(char::is_control)
        {
            return Err(error(
                "font_family",
                "expected nonempty family, at most 256 bytes, without controls",
            ));
        }
        Ok(())
    }

    pub fn from_toml(source: Option<&str>) -> Result<Self, ConfigError> {
        let source = source.unwrap_or_default();
        if source.len() > MAX_CONFIG_BYTES {
            return Err(error("config", "file exceeds 64 KiB"));
        }
        let table: toml::Table = source.parse().map_err(|e: toml::de::Error| ConfigError {
            field: "config",
            reason: "invalid TOML",
            offset: e.span().map(|span| span.start),
        })?;
        let mut config = Self::default();
        for (key, value) in table {
            match key.as_str() {
                #[cfg(windows)]
                "windows_pty" => {
                    config.windows_pty = match value.as_str() {
                        Some("auto") => WindowsPty::Auto,
                        Some("msys2") => WindowsPty::Msys2,
                        Some("conpty") => WindowsPty::Conpty,
                        _ => return Err(error("windows_pty", "expected auto, conpty or msys2")),
                    }
                }
                #[cfg(windows)]
                "msys2" => config.msys2 = Some(shell::Shell::from_value(&value)?),
                "shell" => config.shell = Some(shell::Shell::from_value(&value)?),
                "bindings" => config.bindings = bindings::Bindings::from_value(&value)?,
                "colors" => config.colors = palette::Palette::from_value(&value)?,
                "font_family" => {
                    config.font_family = value
                        .as_str()
                        .ok_or_else(|| error("font_family", "expected string"))?
                        .to_owned()
                }
                "font_size" => config.font_size = number(&value, "font_size")?,
                "font_size_step" => config.zoom.step = number(&value, "font_size_step")?,
                "font_size_min" => config.zoom.min = Some(number(&value, "font_size_min")?),
                "font_size_max" => config.zoom.max = Some(number(&value, "font_size_max")?),
                "scrollback_lines" => {
                    config.scrollback_lines = integer(&value, "scrollback_lines")?
                }
                "osc52_write" => {
                    config.osc52_write = value
                        .as_bool()
                        .ok_or_else(|| error("osc52_write", "expected boolean"))?;
                }
                "clipboard_bytes" => config.clipboard_bytes = integer(&value, "clipboard_bytes")?,
                "image_bytes" => config.image_bytes = integer(&value, "image_bytes")?,
                "image_pixels" => config.image_pixels = integer(&value, "image_pixels")?,
                "glyph_cache_bytes" => {
                    config.glyph_cache_bytes = integer(&value, "glyph_cache_bytes")?
                }
                _ => return Err(error("config", "unknown field")),
            }
        }
        config.validate()?;
        Ok(config)
    }
}

fn integer(value: &toml::Value, field: &'static str) -> Result<usize, ConfigError> {
    value
        .as_integer()
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| error(field, "expected nonnegative integer"))
}

fn number(value: &toml::Value, field: &'static str) -> Result<f64, ConfigError> {
    value
        .as_float()
        .or_else(|| value.as_integer().map(|n| n as f64))
        .ok_or_else(|| error(field, "expected number"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_cwd_applies_to_initial_and_new_tabs() {
        let (program, cwd) = if cfg!(windows) {
            (r"C:\工具\fish.exe", r"C:\工作 folder")
        } else {
            ("/bin/fish", "/tmp/工作 folder")
        };
        let base = format!("[shell]\nprogram='{program}'\nargs=['--login']\n");
        let source = format!("{base}cwd='{cwd}'");
        let config = Config::from_toml(Some(&source)).unwrap();
        for bad in ["''", "'   '", "'relative'", "1", r#""bad\u0000""#] {
            assert_eq!(
                Config::from_toml(Some(&format!("{base}cwd={bad}")))
                    .unwrap_err()
                    .field,
                "shell.cwd"
            );
        }
        assert!(
            Config::from_toml(Some(&format!("{base}cwd='{cwd}{}'", "x".repeat(32768)))).is_err()
        );
        let shell = config.shell.unwrap();
        assert_eq!(shell.cwd.as_deref(), Some(cwd));
        assert_eq!(shell.args, ["--login"]);
        assert_eq!(shell.program, program);
        assert_eq!(
            shell::working_directory(None).unwrap(),
            std::env::current_dir().unwrap()
        );
    }

    #[test]
    fn shell_config_preserves_program_and_arguments() {
        let program = if cfg!(windows) {
            r"C:\工具 folder\bash.exe"
        } else {
            "/opt/工具 folder/bash"
        };
        let source = format!(
            "font_size = 18\n[shell]\nprogram = '{program}'\nargs = ['--login', '', '繁體中文 & ; $(literal)', 'quote\"tail\\']"
        );
        let config = Config::from_toml(Some(&source)).unwrap();
        assert_eq!(config.font_size, 18.0);
        assert!(Config::default().shell.is_none());
        let shell = config.shell.as_ref().unwrap();
        assert_eq!(shell.program, program);
        assert_eq!(
            shell.args,
            ["--login", "", "繁體中文 & ; $(literal)", "quote\"tail\\"]
        );
        let (actual_program, actual_args) = shell.command();
        assert_eq!(actual_program, std::ffi::OsStr::new(program));
        assert_eq!(
            actual_args,
            shell
                .args
                .iter()
                .map(std::ffi::OsString::from)
                .collect::<Vec<_>>()
        );
        Config::from_toml(Some(&format!("[shell]\nprogram='{program}'"))).unwrap();
        for value in [
            "shell = 'SECRET'".to_owned(),
            "[shell]".to_owned(),
            "[shell]\nargs=['--login']".to_owned(),
            "[shell]\nprogram=1".to_owned(),
            "[shell]\nprogram=''".to_owned(),
            "[shell]\nprogram='relative.exe'".to_owned(),
            format!("[shell]\nprogram='{program}'\nargs='--login'"),
            format!("[shell]\nprogram='{program}'\nargs=[1]"),
            format!("[shell]\nprogram='{program}'\nunknown='SECRET'"),
            format!("[shell]\nprogram='{program}'\nargs=[\"SECRET\\u0000\"]"),
            format!(
                "[shell]\nprogram='{program}'\nargs=[{}]",
                vec!["''"; 257].join(",")
            ),
            format!(
                "[shell]\nprogram='{program}'\nargs=['{}']",
                "x".repeat(32767)
            ),
        ] {
            let error = Config::from_toml(Some(&value)).unwrap_err();
            assert!(error.field.starts_with("shell"), "{error:?}");
            assert!(!format!("{error:?}").contains("SECRET"));
        }
    }

    #[test]
    fn documented_config_examples_parse_with_defaults() {
        use bindings::BindingAction;
        let defaults = Config::default();
        let documented =
            Config::from_toml(Some(include_str!("../assets/config.default.toml"))).unwrap();
        assert_eq!(documented, defaults);
        let mut example =
            Config::from_toml(Some(include_str!("../assets/config.example.toml"))).unwrap();
        assert_eq!(example.font_size, 16.0);
        assert_eq!(example.scrollback_lines, 1000);
        assert_eq!(example.clipboard_bytes, 1024 * 1024);
        assert_eq!(example.colors.background, 0x101820);
        let modifiers = crate::keymap::Modifiers {
            depressed: kbvm::ModifierMask::CONTROL.0 | kbvm::ModifierMask::ALT.0,
            ..Default::default()
        };
        assert!(
            example
                .bindings
                .get(BindingAction::NewTab)
                .matches(modifiers, b't' as u32)
        );
        for action in [
            BindingAction::Copy,
            BindingAction::Paste,
            BindingAction::ImeToggle,
            BindingAction::CloseTab,
            BindingAction::NextTab,
            BindingAction::PreviousTab,
            BindingAction::ScrollPageUp,
            BindingAction::ScrollPageDown,
            BindingAction::ScrollTop,
            BindingAction::ScrollBottom,
        ] {
            assert_eq!(example.bindings.get(action), defaults.bindings.get(action));
        }
        example.font_size = defaults.font_size;
        example.scrollback_lines = defaults.scrollback_lines;
        example.clipboard_bytes = defaults.clipboard_bytes;
        example.colors.background = defaults.colors.background;
        example.bindings = bindings::Bindings::default();
        assert_eq!(example, defaults, "unspecified fields keep defaults");
    }

    #[test]
    fn config_palette_validates_and_defaults() {
        use alacritty_terminal::{
            term::color::Colors,
            vte::ansi::{Color, NamedColor},
        };
        let default = palette::Palette::default();
        for source in [None, Some(""), Some("[colors]"), Some("[colors.ansi]")] {
            assert_eq!(Config::from_toml(source).unwrap().colors, default);
        }
        // Default fallback values are the same for cells and terminal replies.
        let overrides = Colors::default();
        for (index, expected) in default.ansi.into_iter().enumerate() {
            assert_eq!(
                crate::renderer::palette::color(Color::Indexed(index as u8), &overrides, &default),
                expected
            );
        }
        for (name, expected) in [
            (NamedColor::Foreground, default.foreground),
            (NamedColor::Background, default.background),
            (NamedColor::Cursor, default.cursor),
        ] {
            assert_eq!(
                crate::renderer::palette::color(Color::Named(name), &overrides, &default),
                expected
            );
        }
        let source = "[colors]\nforeground='#010203'\ncursor='#AbCdEf'\n[colors.ansi]\nred='#00FF00'\nbright_white='#123456'";
        let parsed = Config::from_toml(Some(source)).unwrap();
        assert_eq!(parsed.colors.foreground, 0x010203);
        assert_eq!(parsed.colors.background, default.background);
        assert_eq!(parsed.colors.cursor, 0xabcdef);
        for index in 0..16 {
            assert_eq!(
                parsed.colors.ansi[index],
                match index {
                    1 => 0x00ff00,
                    15 => 0x123456,
                    _ => default.ansi[index],
                }
            );
        }
        let names = [
            "black",
            "red",
            "green",
            "yellow",
            "blue",
            "magenta",
            "cyan",
            "white",
            "bright_black",
            "bright_red",
            "bright_green",
            "bright_yellow",
            "bright_blue",
            "bright_magenta",
            "bright_cyan",
            "bright_white",
        ];
        let mut all = String::from("[colors.ansi]\n");
        for (index, name) in names.into_iter().enumerate() {
            all.push_str(&format!("{name}='#{index:06x}'\n"));
        }
        assert_eq!(
            Config::from_toml(Some(&all)).unwrap().colors.ansi,
            std::array::from_fn(|i| i as u32)
        );
        let extremes =
            Config::from_toml(Some("[colors]\nbackground='#000000'\nforeground='#ffffff'"))
                .unwrap();
        assert_eq!(
            (extremes.colors.background, extremes.colors.foreground),
            (0, 0xffffff)
        );
        for value in [
            "123",
            "-1",
            "16777216",
            "true",
            "1.5",
            "[]",
            "{}",
            "''",
            "'#fff'",
            "'#12345678'",
            "'123456'",
            "'#GG0000'",
            "'#-12345'",
            "' #123456'",
            "'#123456 '",
            "'＃123456'",
            "'#繁體字'",
        ] {
            for field in ["foreground", "background", "cursor"] {
                let source = format!("[colors]\n{field}={value}");
                assert!(Config::from_toml(Some(&source)).is_err(), "{source}");
            }
            assert!(Config::from_toml(Some(&format!("[colors.ansi]\nred={value}"))).is_err());
        }
        for source in [
            "colors=[]",
            "colors=1",
            "[colors]\nansi=[]",
            "[colors]\nunknown='#123456'",
            "[colors.ansi]\nbright_purple='#123456'",
            "[colors.ansi]\n16='#123456'",
            "[colors]\nforeground='#123456'\nforeground='#abcdef'",
        ] {
            assert!(Config::from_toml(Some(source)).is_err(), "{source}");
        }
        let error = Config::from_toml(Some("[colors]\nforeground='PRIVATE-TEXT'")).unwrap_err();
        assert_eq!(error.field, "colors.foreground");
        assert!(!format!("{error:?}").contains("PRIVATE-TEXT"));
        let mut invalid = Config::default();
        invalid.colors.cursor = 0x1000000;
        assert_eq!(invalid.validate().unwrap_err().field, "colors");
        invalid.colors = default;
        invalid.colors.ansi[15] = u32::MAX;
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn config_limits_are_bounded() {
        for source in [
            "scrollback_lines=10001",
            "clipboard_bytes=0",
            "clipboard_bytes=16777217",
            "glyph_cache_bytes=16777217",
            "scrollback_lines=-1",
            "clipboard_bytes=9223372036854775807",
        ] {
            assert!(Config::from_toml(Some(source)).is_err(), "{source}");
        }
        let config = Config::from_toml(Some(
            "scrollback_lines=0\nclipboard_bytes=4\nglyph_cache_bytes=0",
        ))
        .unwrap();
        let cache = config.glyph_cache().unwrap();
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.bytes_used(), 0);
        let mut receiver = config.clipboard_receiver().unwrap();
        let mut input = std::io::Cursor::new(b"12345");
        assert!(receiver.read_ready(&mut input).is_err());
        struct FakePty;
        impl crate::tabs::TabPty for FakePty {
            fn tab(&self) -> crate::TabId {
                crate::TabId(1)
            }
        }
        let mut tabs = config.tab_registry::<FakePty>().unwrap();
        tabs.insert(crate::TabId(1), 2, 8).unwrap();
        tabs.get_mut(crate::TabId(1))
            .unwrap()
            .terminal_mut()
            .feed(crate::TabId(1), b"a\r\nb\r\nc\r\nd")
            .unwrap();
        use alacritty_terminal::grid::Dimensions;
        assert_eq!(
            tabs.get(crate::TabId(1))
                .unwrap()
                .terminal()
                .grid()
                .unwrap()
                .history_size(),
            0
        );
        let maximum = Config::from_toml(Some(
            "scrollback_lines=10000\nclipboard_bytes=16777216\nglyph_cache_bytes=16777216",
        ))
        .unwrap();
        assert!(maximum.validate().is_ok());
    }

    #[test]
    fn config_rejects_invalid_font_size() {
        for size in ["0", "-1", "nan", "inf", "-inf", "1e300", "257", "'large'"] {
            let err = Config::from_toml(Some(&format!("font_size = {size}"))).unwrap_err();
            assert_eq!(err.field, "font_size");
        }
        for size in ["1", "14.5", "256"] {
            assert!(Config::from_toml(Some(&format!("font_size = {size}"))).is_ok());
        }
        for family in ["''", "'   '", "\"bad\\nname\"", "123"] {
            assert_eq!(
                Config::from_toml(Some(&format!("font_family = {family}")))
                    .unwrap_err()
                    .field,
                "font_family"
            );
        }
        let config = Config {
            font_family: "字".repeat(100),
            ..Config::default()
        };
        assert!(config.validate().is_err());
        assert_eq!(
            Config::from_toml(Some("font_family = '思源等寬'\nfont_size=18.5"))
                .unwrap()
                .font_family,
            "思源等寬"
        );
    }

    #[test]
    fn config_defaults_are_valid() {
        assert!(!Config::from_toml(None).unwrap().osc52_write);
        assert!(
            Config::from_toml(Some("osc52_write=true"))
                .unwrap()
                .osc52_write
        );
        assert!(
            !Config::from_toml(Some("osc52_write=false"))
                .unwrap()
                .osc52_write
        );
        for value in ["1", "\"true\"", "[]"] {
            assert!(Config::from_toml(Some(&format!("osc52_write={value}"))).is_err());
        }
        let defaults = Config::default();
        assert_eq!(Config::from_toml(None).unwrap(), defaults);
        assert_eq!(
            Config::from_toml(Some("# no overrides\n")).unwrap(),
            defaults
        );
        assert_eq!(defaults.font_family, "Fira Code");
        assert_eq!(defaults.font_size, 16.0);
        assert_eq!(
            defaults.scrollback_lines,
            crate::terminal::DEFAULT_SCROLLBACK_LINES
        );
        assert!(crate::font::cache::GlyphCache::new(defaults.glyph_cache_bytes, 4096).is_ok());
        assert!(
            crate::clipboard::read::ClipboardReceive::with_limit(defaults.clipboard_bytes).is_ok()
        );
        let custom = Config::from_toml(Some(
            "font_family = 'Example Mono'\nfont_size = 16\nscrollback_lines = 100",
        ))
        .unwrap();
        assert_eq!(custom.font_family, "Example Mono");
        assert_eq!(custom.font_size, 16.0);
        assert_eq!(custom.scrollback_lines, 100);
        assert_eq!(custom.clipboard_bytes, defaults.clipboard_bytes);
    }
}
