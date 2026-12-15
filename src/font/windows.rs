//! Windows font inventory selection; native discovery stays in its adapter.
use crate::renderer::raster::MAX_FONTS;
use ab_glyph::FontVec;
use std::path::{Path, PathBuf};

#[cfg(target_os = "windows")]
mod native;
#[cfg(target_os = "windows")]
pub use native::load;

type Result<T> = std::result::Result<T, &'static str>;
const MAX_CANDIDATES: usize = 64;
const MAX_FONT_BYTES: usize = 32 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 48 * 1024 * 1024;
const MAX_READ_BYTES: usize = 64 * 1024 * 1024;
const FALLBACKS: &[&str] = &[
    "Microsoft JhengHei",
    "PMingLiU",
    "Noto Sans Mono CJK TC",
    "Noto Sans CJK TC",
    "MingLiU",
    "Segoe UI Symbol",
    "Segoe UI",
    "Arial",
];

struct Entry {
    label: String,
    path: PathBuf,
}

fn families(family: &str) -> Vec<&str> {
    let mut names = Vec::new();
    if !family.eq_ignore_ascii_case("monospace") {
        names.push(family);
    }
    if names.is_empty() || family.eq_ignore_ascii_case("Fira Code") {
        names.extend(["Cascadia Mono", "Consolas", "Courier New"]);
    }
    names.extend_from_slice(FALLBACKS);
    names
}

fn load_inventory(
    family: &str,
    mut entries: Vec<Entry>,
    budget: usize,
    mut read: impl FnMut(&Path, usize) -> Result<Vec<u8>>,
) -> Result<Vec<FontVec>> {
    if family.trim().is_empty() || family.len() > 256 || family.chars().any(char::is_control) {
        return Err("invalid Windows font family");
    }
    let names = families(family);
    let primary_count = names.len() - FALLBACKS.len();
    // Registry names are only ordering hints; the file's actual face names decide selection.
    entries.sort_by_key(|entry| {
        let label = entry.label.to_lowercase();
        (
            names
                .iter()
                .position(|name| label.contains(&name.to_lowercase()))
                .unwrap_or(usize::MAX),
            label.contains("bold") || label.contains("italic") || label.contains("oblique"),
            !label.contains("regular"),
        )
    });
    let mut retained = budget.min(MAX_TOTAL_BYTES);
    let mut remaining_read = MAX_READ_BYTES;
    let mut fonts = Vec::new();
    let mut seen = Vec::new();
    for entry in entries.into_iter().take(MAX_CANDIDATES) {
        if seen.contains(&entry.path) {
            continue;
        }
        seen.push(entry.path.clone());
        let hint = names
            .iter()
            .position(|name| entry.label.to_lowercase().contains(&name.to_lowercase()));
        if hint.is_some_and(|hint| {
            fonts.iter().any(|((rank, _, _), _)| {
                *rank == hint || (*rank < primary_count && hint < primary_count)
            })
        }) {
            continue;
        }
        let limit = retained.min(MAX_FONT_BYTES).min(remaining_read);
        if limit == 0 {
            break;
        }
        let Ok(bytes) = read(&entry.path, limit) else {
            continue;
        };
        remaining_read = remaining_read.saturating_sub(bytes.len());
        if bytes.len() > limit {
            continue;
        }
        let count = ttf_parser::fonts_in_collection(&bytes).unwrap_or(1);
        if count > 32 {
            continue;
        }
        let selected = (0..count)
            .filter_map(|index| {
                let face = ttf_parser::Face::parse(&bytes, index).ok()?;
                let rank = face
                    .names()
                    .into_iter()
                    .take(128)
                    .filter(|name| matches!(name.name_id, 1 | 16) && name.name.len() <= 512)
                    .filter_map(|name| name.to_string())
                    .filter_map(|name| {
                        names
                            .iter()
                            .position(|wanted| name.to_lowercase() == wanted.to_lowercase())
                    })
                    .min()
                    .unwrap_or(usize::MAX);
                Some((
                    rank,
                    face.is_italic(),
                    face.weight().to_number().abs_diff(400),
                    index,
                ))
            })
            .min();
        let Some((rank, italic, weight, index)) = selected else {
            continue;
        };
        if rank != usize::MAX
            && fonts.iter().any(|((loaded, _, _), _)| {
                *loaded == rank || (*loaded < primary_count && rank < primary_count)
            })
        {
            continue;
        }
        // Exact capacity accounting includes the entire TTC retained by FontVec.
        let bytes = bytes.into_boxed_slice().into_vec();
        let Ok(font) = FontVec::try_from_vec_and_index(bytes, index) else {
            continue;
        };
        retained -= font.as_slice().len();
        fonts.push(((rank, italic, weight), font));
        if fonts.len() == MAX_FONTS {
            break;
        }
    }
    fonts.sort_by_key(|(rank, _)| *rank);
    if fonts
        .first()
        .is_none_or(|(rank, _)| rank.0 >= primary_count)
    {
        return Err("requested Windows font unavailable, invalid or exceeds limits");
    }
    Ok(fonts.into_iter().map(|(_, font)| font).collect())
}

#[cfg(test)]
mod tests;
