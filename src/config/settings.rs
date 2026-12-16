use super::{Config, ConfigError, bindings, error, palette};

#[derive(Clone, Copy)]
enum Setting {
    Family,
    Size,
    Scrollback,
    Binding(usize),
    Foreground,
    Background,
    Cursor,
    Ansi(usize),
}

pub(crate) struct SettingField {
    pub path: String,
    pub value: String,
    pub timing: &'static str,
    original: String,
    setting: Setting,
}

pub(crate) struct SettingsDraft {
    base: Config,
    pub fields: Vec<SettingField>,
}

impl SettingsDraft {
    pub fn new(config: &Config) -> Self {
        let mut fields = Vec::new();
        let mut add = |setting: Setting, path: &str, value: String| {
            fields.push(SettingField {
                setting,
                path: path.to_owned(),
                original: value.clone(),
                value,
                timing: if matches!(setting, Setting::Binding(_)) {
                    "Apply now"
                } else {
                    "Save + restart"
                },
            });
        };
        add(Setting::Family, "font_family", config.font_family.clone());
        add(Setting::Size, "font_size", config.font_size.to_string());
        add(
            Setting::Scrollback,
            "scrollback_lines",
            config.scrollback_lines.to_string(),
        );
        for (i, name) in bindings::NAMES.iter().enumerate() {
            add(
                Setting::Binding(i),
                &format!("bindings.{name}"),
                config.bindings.0[i].to_string(),
            );
        }
        for (setting, path, color) in [
            (
                Setting::Foreground,
                "colors.foreground",
                config.colors.foreground,
            ),
            (
                Setting::Background,
                "colors.background",
                config.colors.background,
            ),
            (Setting::Cursor, "colors.cursor", config.colors.cursor),
        ] {
            add(setting, path, format!("#{color:06x}"));
        }
        for (i, name) in palette::ANSI_NAMES.iter().enumerate() {
            add(
                Setting::Ansi(i),
                &format!("colors.ansi.{name}"),
                format!("#{:06x}", config.colors.ansi[i]),
            );
        }
        Self {
            base: config.clone(),
            fields,
        }
    }

    pub fn edited(&self) -> impl Iterator<Item = (&str, &str)> {
        self.fields
            .iter()
            .filter(|f| f.value != f.original)
            .map(|f| (f.path.as_str(), f.value.as_str()))
    }

    pub fn validate(&self) -> Result<Config, (usize, ConfigError)> {
        let mut config = self.base.clone();
        for (index, field) in self.fields.iter().enumerate() {
            if field.original == field.value {
                continue;
            }
            let text = field.value.as_str();
            let rgb = || palette::parse_rgb(text, "colors").map_err(|err| (index, err));
            match field.setting {
                Setting::Family => config.font_family = text.to_owned(),
                Setting::Size => {
                    config.font_size = text
                        .parse()
                        .map_err(|_| (index, error("font_size", "expected number")))?
                }
                Setting::Scrollback => {
                    config.scrollback_lines = text.parse().map_err(|_| {
                        (
                            index,
                            error("scrollback_lines", "expected nonnegative integer"),
                        )
                    })?
                }
                Setting::Binding(i) => {
                    config.bindings.0[i] =
                        bindings::Shortcuts::parse(text).map_err(|err| (index, err))?
                }
                Setting::Foreground => config.colors.foreground = rgb()?,
                Setting::Background => config.colors.background = rgb()?,
                Setting::Cursor => config.colors.cursor = rgb()?,
                Setting::Ansi(i) => config.colors.ansi[i] = rgb()?,
            }
        }
        // Check the final set after every edit. Two shortcuts can swap in one Apply.
        config.validate().map_err(|err| {
            let conflict = config.bindings.conflict();
            let index = self
                .fields
                .iter()
                .position(|field| match (field.setting, conflict) {
                    (Setting::Binding(i), Some((first, second))) if err.field == "bindings" => {
                        field.value != field.original && (i == first || i == second)
                    }
                    _ => field.path == err.field,
                })
                .unwrap_or(0);
            (index, err)
        })?;
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_draft_validates_before_apply() {
        let original = Config::from_toml(Some(
            "clipboard_bytes=50\n[bindings]\ncopy='Alt+x'\n[colors.ansi]\nblue='#123456'",
        ))
        .unwrap();
        let mut draft = SettingsDraft::new(&original);
        let row = |path: &str| {
            draft
                .fields
                .iter()
                .position(|field| field.path == path)
                .unwrap()
        };
        let (family, size, history, copy, paste, blue) = (
            row("font_family"),
            row("font_size"),
            row("scrollback_lines"),
            row("bindings.copy"),
            row("bindings.paste"),
            row("colors.ansi.blue"),
        );
        assert_eq!(draft.fields.len(), 43);
        for name in [
            "close_pane",
            "pane_left",
            "pane_right",
            "pane_up",
            "pane_down",
            "split_horizontal",
            "split_vertical",
        ] {
            let index = row(&format!("bindings.{name}"));
            assert_eq!(draft.fields[index].timing, "Apply now");
        }
        assert_eq!(draft.fields[blue].value, "#123456");
        assert_eq!(draft.fields[copy].value, "Alt+x");
        assert_eq!(draft.fields[copy].timing, "Apply now");
        assert_eq!(draft.fields[history].timing, "Save + restart");
        assert_eq!(draft.validate().unwrap(), original);
        assert_eq!(draft.edited().count(), 0);
        draft.fields[family].value = "思源等寬".into();
        draft.fields[size].value = "999".into();
        assert_eq!(draft.validate().unwrap_err().0, size);
        assert_eq!(draft.fields[size].value, "999");
        draft.fields[size].value = "18.5".into();
        draft.fields[copy].value = draft.fields[paste].value.clone();
        assert_eq!(draft.validate().unwrap_err().0, copy);
        draft.fields[paste].value = "Alt+x".into();
        draft.fields[blue].value = "#zzzzzz".into();
        assert_eq!(draft.validate().unwrap_err().0, blue);
        draft.fields[blue].value = "#123456".into();
        let applied = draft.validate().unwrap();
        assert_eq!(applied.clipboard_bytes, 50);
        assert_eq!(applied.font_family, "思源等寬");
        assert_eq!(applied.font_size, 18.5);
        assert_eq!(
            draft.edited().map(|(path, _)| path).collect::<Vec<_>>(),
            [
                "font_family",
                "font_size",
                "bindings.copy",
                "bindings.paste",
            ]
        );
        assert_eq!(original.font_size, 16.);
        drop(draft);
        assert_eq!(SettingsDraft::new(&original).validate().unwrap(), original);
    }
}
