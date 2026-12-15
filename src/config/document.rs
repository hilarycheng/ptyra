use super::{Config, settings::SettingsDraft};
use toml_edit::{DocumentMut, Item, Value};

/// Only update edited schema values. Keep the source document and its comments.
pub(crate) fn update_document(
    source: Option<&str>,
    chosen: &Config,
) -> Result<String, &'static str> {
    let old = Config::from_toml(source).map_err(|_| "Original config is invalid.")?;
    let source = source.unwrap_or_default();
    if &old == chosen {
        return Ok(source.to_owned());
    }
    let mut document = source
        .parse::<DocumentMut>()
        .map_err(|_| "Cannot edit the original TOML.")?;
    for (before, after) in SettingsDraft::new(&old)
        .fields
        .iter()
        .zip(SettingsDraft::new(chosen).fields)
    {
        if before.value == after.value {
            continue;
        }
        let mut slot = document.as_item_mut();
        for name in after.path.split('.') {
            if !slot.is_none() && !slot.is_table_like() {
                return Err("Invalid field path.");
            }
            slot = &mut slot[name];
        }
        let mut value = match after.path.as_str() {
            "scrollback_lines" => Value::from(chosen.scrollback_lines as i64),
            "font_size" => Value::from(chosen.font_size),
            path if path.starts_with("bindings.") && after.value.contains(',') => {
                Value::Array(after.value.split(", ").collect())
            }
            _ => Value::from(after.value),
        };
        if let Some(previous) = slot.as_value() {
            *value.decor_mut() = previous.decor().clone();
        }
        *slot = Item::Value(value);
    }
    let updated = document.to_string();
    if Config::from_toml(Some(&updated)).as_ref() != Ok(chosen) {
        return Err("Saved values failed validation.");
    }
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multiple_shortcuts_per_action_roundtrip() {
        let mut draft = SettingsDraft::new(&Config::default());
        let field = draft
            .fields
            .iter_mut()
            .find(|f| f.path == "bindings.copy")
            .unwrap();
        field.value = "Ctrl+Insert, Alt+x".into();
        let chosen = draft.validate().unwrap();
        let text = update_document(None, &chosen).unwrap();
        assert!(text.contains("copy = ["));
        assert_eq!(Config::from_toml(Some(&text)).unwrap(), chosen);
    }

    #[test]
    fn settings_save_preserves_unedited_config_and_original_on_failure() {
        let source = "# fonts\nfont_size = 14 # pixels\nosc52_write = false\n[bindings] # keys\ncopy = 'Alt+x' # mine\n";
        let original = Config::from_toml(Some(source)).unwrap();
        let mut chosen = original.clone();
        chosen.font_size = 18.;
        chosen.colors.ansi[2] = 0x12ab34;
        let saved = update_document(Some(source), &chosen).unwrap();
        assert_eq!(Config::from_toml(Some(&saved)).unwrap(), chosen);
        for keep in [
            "# fonts",
            "# pixels",
            "osc52_write = false",
            "[bindings] # keys",
            "copy = 'Alt+x' # mine",
        ] {
            assert!(saved.contains(keep), "{keep}");
        }
        assert_eq!(update_document(Some(source), &original).unwrap(), source);
        assert!(update_document(Some("font_size='bad'"), &chosen).is_err());
        let new = update_document(None, &chosen).unwrap();
        assert_eq!(Config::from_toml(Some(&new)).unwrap(), chosen);
        assert!(!new.contains("osc52_write"));
        let source = "font_size=14\n[shell] # custom shell\nprogram='/bin/sh'\nargs=['-l']\n";
        let mut chosen = Config::from_toml(Some(source)).unwrap();
        chosen.font_size = 18.;
        let saved = update_document(Some(source), &chosen).unwrap();
        assert!(saved.contains("[shell] # custom shell\nprogram='/bin/sh'\nargs=['-l']"));
        assert_eq!(Config::from_toml(Some(&saved)).unwrap(), chosen);
    }
}
