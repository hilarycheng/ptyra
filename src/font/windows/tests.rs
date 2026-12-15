use super::*;
use ab_glyph::Font;

pub(super) const PRIMARY: &[u8] = include_bytes!("../../../tests/fixtures/fallback-primary.ttf");
pub(super) const CJK: &[u8] = include_bytes!("../../../tests/fixtures/fallback-cjk.ttf");
const MARK: &[u8] = include_bytes!("../../../tests/fixtures/fallback-mark.ttf");

fn family(bytes: &[u8]) -> String {
    ttf_parser::Face::parse(bytes, 0)
        .unwrap()
        .names()
        .into_iter()
        .find(|name| name.name_id == 1 && name.is_unicode())
        .unwrap()
        .to_string()
        .unwrap()
}

pub(super) fn collection(faces: &[&[u8]]) -> Vec<u8> {
    let mut bytes = b"ttcf\0\x01\0\0".to_vec();
    bytes.extend_from_slice(&(faces.len() as u32).to_be_bytes());
    bytes.resize(12 + faces.len() * 4, 0);
    for (index, face) in faces.iter().enumerate() {
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
        let offset = bytes.len();
        bytes[12 + index * 4..16 + index * 4].copy_from_slice(&(offset as u32).to_be_bytes());
        bytes.extend_from_slice(face);
        let count = u16::from_be_bytes(face[4..6].try_into().unwrap()) as usize;
        for table in 0..count {
            let at = offset + 12 + table * 16 + 8;
            let old = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
            bytes[at..at + 4].copy_from_slice(&(old + offset as u32).to_be_bytes());
        }
    }
    bytes
}

#[test]
fn default_font_keeps_monospace_fallbacks() {
    let names = families("Fira Code");
    assert_eq!(
        &names[..4],
        &["Fira Code", "Cascadia Mono", "Consolas", "Courier New"]
    );
}

#[test]
fn windows_font_discovery_preserves_coverage_and_limits() {
    let ttc = collection(&[PRIMARY, CJK]);
    let wanted = family(CJK);
    let entries = vec![
        Entry {
            label: wanted.clone(),
            path: "字型/不存在.ttf".into(),
        },
        Entry {
            label: wanted.clone(),
            path: "字型/壞檔.ttf".into(),
        },
        Entry {
            label: wanted.clone(),
            path: "字型/字集.ttc".into(),
        },
        Entry {
            label: wanted.clone(),
            path: "字型/字集.ttc".into(),
        },
        Entry {
            label: family(MARK),
            path: "字型/組合.ttf".into(),
        },
    ];
    let mut calls = Vec::new();
    let fonts = load_inventory(&wanted, entries, MAX_TOTAL_BYTES, |path, limit| {
        calls.push(path.to_owned());
        let bytes = match path.to_str().unwrap() {
            "字型/字集.ttc" => &ttc[..],
            "字型/組合.ttf" => MARK,
            "字型/壞檔.ttf" => b"not a font",
            _ => return Err("missing font"),
        };
        assert!(bytes.len() <= limit);
        Ok(bytes.to_vec())
    })
    .unwrap();
    assert_eq!(calls.len(), 4, "duplicate paths must not be read twice");
    assert_ne!(fonts[0].glyph_id('中').0, 0, "must select TTC face 1");
    assert_eq!(
        crate::font::select_font('\u{301}', &fonts, |f, c| f.glyph_id(c).0 != 0),
        Some(1)
    );
    assert_eq!(
        crate::font::select_font('\u{10ffff}', &fonts, |f, c| f.glyph_id(c).0 != 0),
        None
    );
    assert!(
        load_inventory(
            "missing family",
            vec![],
            MAX_TOTAL_BYTES,
            |_, _| unreachable!()
        )
        .is_err()
    );
    let entry = || Entry {
        label: family(PRIMARY),
        path: "primary.ttf".into(),
    };
    assert!(
        load_inventory(
            &family(PRIMARY),
            vec![entry()],
            PRIMARY.len() - 1,
            |_, _| Ok(PRIMARY.to_vec())
        )
        .is_err()
    );
    let mut calls = 0;
    let entries = (0..MAX_CANDIDATES + 10)
        .map(|i| Entry {
            label: "bad".into(),
            path: format!("{i}.ttf").into(),
        })
        .collect();
    assert!(
        load_inventory("bad", entries, MAX_TOTAL_BYTES, |_, _| {
            calls += 1;
            Err("bad")
        })
        .is_err()
    );
    assert_eq!(calls, MAX_CANDIDATES);
    let entries = || {
        std::iter::once(entry())
            .chain((0..MAX_FONTS + 2).map(|i| Entry {
                label: "unknown fallback".into(),
                path: format!("fallback-{i}.ttf").into(),
            }))
            .collect()
    };
    let read = |path: &Path, limit: usize| {
        assert!(limit <= MAX_FONT_BYTES);
        Ok(if path == Path::new("primary.ttf") {
            PRIMARY
        } else {
            CJK
        }
        .to_vec())
    };
    assert_eq!(
        load_inventory(&family(PRIMARY), entries(), MAX_TOTAL_BYTES, read)
            .unwrap()
            .len(),
        MAX_FONTS
    );
    let bounded =
        load_inventory(&family(PRIMARY), entries(), PRIMARY.len() + CJK.len(), read).unwrap();
    assert_eq!(bounded.len(), 2);
    assert_eq!(
        bounded.iter().map(|f| f.as_slice().len()).sum::<usize>(),
        PRIMARY.len() + CJK.len()
    );
    let excessive = collection(&[PRIMARY; 33]);
    assert!(
        load_inventory(&family(PRIMARY), vec![entry()], MAX_TOTAL_BYTES, |_, _| Ok(
            excessive.clone()
        ))
        .is_err()
    );
    let fonts = load_inventory(&family(PRIMARY), vec![entry()], PRIMARY.len(), |_, _| {
        let mut bytes = Vec::with_capacity(PRIMARY.len() * 4);
        bytes.extend_from_slice(PRIMARY);
        Ok(bytes)
    })
    .unwrap();
    assert_eq!(
        fonts
            .into_iter()
            .map(|f| f.into_vec().capacity())
            .sum::<usize>(),
        PRIMARY.len()
    );
}
