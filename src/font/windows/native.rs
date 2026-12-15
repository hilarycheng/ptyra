//! Read-only installed-font registry discovery; never register or download fonts.
use super::*;
use crate::{config::Config, font::load::read_bounded};
use std::{
    ffi::OsString,
    fs::File,
    os::windows::ffi::OsStringExt,
    path::{Component, Prefix},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Storage::FileSystem::GetDriveTypeW,
        System::{Registry::*, SystemInformation::GetWindowsDirectoryW},
    },
    core::w,
};

const MAX_ENTRIES: u32 = 4096;
const MAX_METADATA: usize = 1024 * 1024;

mod mapping;
pub(crate) use mapping::MappedFont;

pub(crate) fn load_mapped(config: &Config) -> Result<Vec<MappedFont>> {
    config
        .validate()
        .map_err(|_| "invalid Windows font configuration")?;
    select_inventory(
        &config.font_family,
        inventory()?,
        MAX_TOTAL_BYTES,
        mapping::open,
        mapping::View::face,
    )
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: only successfully opened keys are owned; predefined roots are borrowed.
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

/// Load once per application and pass the faces to the shared Raster with the same config.
pub fn load(config: &Config) -> Result<Vec<FontVec>> {
    config
        .validate()
        .map_err(|_| "invalid Windows font configuration")?;
    load_inventory(
        &config.font_family,
        inventory()?,
        MAX_TOTAL_BYTES,
        read_file,
    )
}

fn read_file(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let file = File::open(path).map_err(|_| "Windows font file unavailable")?;
    let metadata = file
        .metadata()
        .map_err(|_| "Windows font metadata unavailable")?;
    if !metadata.is_file() || metadata.len() > limit as u64 {
        return Err("Windows font file exceeds limit or is not a regular file");
    }
    let mut bytes = Vec::new();
    read_bounded(file, &mut bytes, limit + 1).map_err(|_| "Windows font read failed")?;
    Ok(bytes)
}

fn local_path(path: PathBuf, fonts: &Path) -> Option<PathBuf> {
    let path = if path.components().count() == 1 {
        fonts.join(path)
    } else {
        path
    };
    let mut parts = path.components();
    let Component::Prefix(prefix) = parts.next()? else {
        return None;
    };
    let drive = match prefix.kind() {
        Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => drive,
        _ => return None, // No UNC/device names or implicit network font access.
    };
    if parts.next() != Some(Component::RootDir)
        || parts.any(|part| matches!(part, Component::ParentDir))
    {
        return None;
    }
    let root = [drive as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: fixed NUL-terminated drive root, read-only query; DRIVE_FIXED is 3.
    (unsafe { GetDriveTypeW(root.as_ptr()) } == 3).then_some(path)
}

fn inventory() -> Result<Vec<Entry>> {
    let mut directory = [0u16; 4096];
    // SAFETY: writable UTF-16 buffer with its exact capacity.
    let len =
        unsafe { GetWindowsDirectoryW(directory.as_mut_ptr(), directory.len() as u32) } as usize;
    if len == 0 || len >= directory.len() {
        return Err("Windows font directory unavailable");
    }
    let fonts = PathBuf::from(OsString::from_wide(&directory[..len])).join("Fonts");
    let mut entries = Vec::new();
    let mut total = 0usize;
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut handle = null_mut();
        // SAFETY: static key name, borrowed root, initialized out handle; query access only.
        let status = unsafe {
            RegOpenKeyExW(
                root,
                w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts"),
                0,
                KEY_QUERY_VALUE,
                &mut handle,
            )
        };
        if status == ERROR_FILE_NOT_FOUND {
            continue;
        }
        if status != ERROR_SUCCESS {
            return Err("Windows font registry unavailable");
        }
        let key = Key(handle);
        for index in 0..=MAX_ENTRIES {
            let mut name = [0u16; 512];
            let mut data = [0u16; 4096];
            let mut name_len = name.len() as u32;
            let mut data_len = size_of_val(&data) as u32;
            let mut kind = 0;
            // SAFETY: initialized buffers; API data length is bytes, name length is UTF-16 units.
            let status = unsafe {
                RegEnumValueW(
                    key.0,
                    index,
                    name.as_mut_ptr(),
                    &mut name_len,
                    null(),
                    &mut kind,
                    data.as_mut_ptr().cast(),
                    &mut data_len,
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if index == MAX_ENTRIES {
                return Err("Windows font inventory exceeds limit");
            }
            if status == ERROR_MORE_DATA {
                return Err("Windows font registry record exceeds limit");
            }
            if status != ERROR_SUCCESS {
                return Err("Windows font registry enumeration failed");
            }
            if kind != REG_SZ
                || !data_len.is_multiple_of(2)
                || data_len as usize > size_of_val(&data)
                || name_len as usize >= name.len()
            {
                continue;
            }
            total += data_len as usize + name_len as usize * 2;
            if total > MAX_METADATA {
                return Err("Windows font inventory exceeds byte limit");
            }
            let data = &data[..data_len as usize / 2];
            let end = data
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(data.len());
            if end == 0 || data[end..].iter().any(|unit| *unit != 0) {
                continue;
            }
            let Some(path) = local_path(PathBuf::from(OsString::from_wide(&data[..end])), &fonts)
            else {
                continue;
            };
            let Ok(label) = String::from_utf16(&name[..name_len as usize]) else {
                continue;
            };
            entries.push(Entry { label, path });
        }
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ab_glyph::Font;

    #[test]
    fn windows_mapped_font_preserves_ttc_and_releases_view() {
        use super::super::tests::{CJK, PRIMARY, collection};
        let path = std::env::temp_dir().join(format!("ptyra-316-{}.ttc", std::process::id()));
        let bytes = collection(&[PRIMARY, CJK]);
        let mut file = File::create_new(&path).unwrap();
        std::io::Write::write_all(&mut file, &bytes).unwrap();
        assert!(mapping::open(&path, bytes.len()).is_err());
        drop(file);
        assert!(mapping::open(&path, bytes.len() - 1).is_err());
        let view = mapping::open(&path, bytes.len()).unwrap();
        assert_eq!(view.as_ref(), bytes.as_slice());
        assert!(view.face(2).is_none());
        let font = mapping::open(&path, bytes.len()).unwrap().face(1).unwrap();
        assert_ne!(font.font().glyph_id('中').0, 0);
        assert!(File::options().write(true).open(&path).is_err());
        drop(font);
        std::fs::write(&path, b"bad font").unwrap();
        assert!(mapping::open(&path, 128).unwrap().face(0).is_none());
        std::fs::write(&path, []).unwrap();
        assert!(mapping::open(&path, 128).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn windows_system_fonts_headless() {
        let config = Config {
            font_family: "Consolas".into(),
            font_size: 18.,
            ..Config::default()
        };
        let fonts = load(&config).unwrap();
        let mapped = load_mapped(&config).unwrap();
        assert!(fonts.len() <= MAX_FONTS);
        assert_eq!(mapped.len(), fonts.len());
        for (view, owned) in mapped.iter().zip(&fonts) {
            assert_eq!(view.font().font_data().len(), owned.as_slice().len());
            for ch in "M繁體中文e\u{301}\u{10ffff}".chars() {
                assert_eq!(view.font().glyph_id(ch), owned.glyph_id(ch));
            }
        }
        assert!(
            fonts
                .iter()
                .map(|font| font.as_slice().len())
                .sum::<usize>()
                <= MAX_TOTAL_BYTES
        );
        for ch in "A繁體中文e\u{301}".chars() {
            assert!(
                fonts.iter().any(|font| font.glyph_id(ch).0 != 0),
                "missing coverage for {ch}"
            );
        }
        eprintln!(
            "Windows system fonts: {} bounded faces, {} bytes",
            fonts.len(),
            fonts.iter().map(|f| f.as_slice().len()).sum::<usize>()
        );
        assert!(
            load(&Config {
                font_family: "Ptyra nonexistent font 228".into(),
                ..Config::default()
            })
            .is_err()
        );
        let temp = std::env::temp_dir().join(format!("ptyra-字型-{}", std::process::id()));
        std::fs::create_dir(&temp).unwrap();
        let path = temp.join("中文.ttc");
        let bytes = super::super::tests::collection(&[
            super::super::tests::PRIMARY,
            super::super::tests::CJK,
        ]);
        std::fs::write(&path, &bytes).unwrap();
        let read = read_file(&path, bytes.len());
        let oversized = read_file(&path, bytes.len() - 1);
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(MAX_FONT_BYTES as u64 + 1).unwrap();
        drop(file);
        assert!(read_file(&path, MAX_FONT_BYTES).is_err());
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&temp).unwrap();
        assert_eq!(read.unwrap(), bytes);
        assert!(oversized.is_err());
        assert!(local_path("\\\\server\\fonts\\font.ttf".into(), &temp).is_none());
        assert!(local_path("C:relative.ttf".into(), &temp).is_none());
        // This same system-font scene also runs through the native GL headless fixture.
        let mut raster = crate::renderer::raster::Raster::new(fonts, &config).unwrap();
        let cell = raster.logical_cell();
        let mapped = crate::renderer::raster::Raster::windows(&config).unwrap();
        assert_eq!(mapped.logical_cell(), cell);
        assert!(cell.0 > 0 && cell.1 > 0);
        raster.set_scale(2);
        assert_eq!(
            (raster.cell_width, raster.cell_height),
            (cell.0 * 2, cell.1 * 2)
        );
    }
}
