//! 只讀 PE 匯入表，唔執行 Shell，唔解析程式輸出，亦唔載入任何 DLL。
use crate::config::WindowsPty;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

pub(super) fn resolve(backend: WindowsPty, path: &Path) -> WindowsPty {
    if backend != WindowsPty::Auto {
        return backend;
    }
    let msys = path.is_absolute()
        && path.is_file()
        && File::open(path).ok().and_then(|mut f| imports_msys(&mut f)) == Some(true);
    if msys {
        WindowsPty::Msys2
    } else {
        WindowsPty::Conpty
    }
}

fn imports_msys(file: &mut (impl Read + Seek)) -> Option<bool> {
    let mut read = |offset: u64, bytes: &mut [u8]| {
        file.seek(SeekFrom::Start(offset)).ok()?;
        file.read_exact(bytes).ok()
    };
    let word = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let dword = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut dos = [0; 64];
    read(0, &mut dos)?;
    let pe = u64::from(dword(&dos, 60));
    if &dos[..2] != b"MZ" || !(64..=1_048_576).contains(&pe) {
        return None;
    }
    let mut header = [0; 24];
    read(pe, &mut header)?;
    let count = usize::from(word(&header, 6));
    let optional = u64::from(word(&header, 20));
    if &header[..4] != b"PE\0\0" || !(1..=96).contains(&count) {
        return None;
    }
    let mut opt = [0; 128];
    read(pe + 24, &mut opt)?;
    let dirs = match word(&opt, 0) {
        0x10b => 96,  // PE32
        0x20b => 112, // PE32+
        _ => return None,
    };
    if optional < (dirs + 16) as u64 || dword(&opt, dirs - 4) < 2 {
        return None;
    }
    let imports = dword(&opt, dirs + 8);
    let len = dword(&opt, dirs + 12);
    if imports == 0 || len < 40 {
        return None;
    }
    let mut sections = vec![0; count * 40];
    read(pe + 24 + optional, &mut sections)?;
    // RVA 必須完整落在同一節嘅檔案資料內，唔讀虛擬補零或 overlay。
    let offset = |rva: u32, size: u32| {
        sections.chunks_exact(40).find_map(|s| {
            let delta = rva.checked_sub(dword(s, 12))?;
            let end = delta.checked_add(size)?;
            let virtual_size = dword(s, 8);
            if end > dword(s, 16) || (virtual_size != 0 && end > virtual_size) {
                return None;
            }
            Some(u64::from(dword(s, 20).checked_add(delta)?))
        })
    };
    // 固定上限，唔按檔案宣告嘅表格大小分配記憶體。
    let mut descriptor = [0; 20];
    let mut name = [0; 13];
    let mut found = false;
    for index in 0..(len / 20).min(512) {
        read(
            offset(imports.checked_add(index * 20)?, 20)?,
            &mut descriptor,
        )?;
        if descriptor == [0; 20] {
            return Some(found);
        }
        if dword(&descriptor, 16) == 0 {
            return None;
        }
        read(offset(dword(&descriptor, 12), 13)?, &mut name)?;
        found |= name.eq_ignore_ascii_case(b"msys-2.0.dll\0");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WindowsPty::*;
    use std::io::Cursor;
    #[test]
    fn auto_pty_checks_direct_imports_and_preserves_overrides() {
        // 真實 x64 PE fixture，唔載入 DLL。
        let image = include_bytes!("../../msys-helper/ptyra-msys-x86_64.bin");
        let inspect = |raw: &[u8]| imports_msys(&mut Cursor::new(raw)).unwrap_or(false);
        assert!(inspect(image));
        let mut raw = image.to_vec();
        let needle = b"msys-2.0.dll\0";
        let pos = raw
            .windows(needle.len())
            .position(|w| w.eq_ignore_ascii_case(needle))
            .unwrap();
        raw[pos..pos + needle.len()].make_ascii_uppercase();
        assert!(inspect(&raw));
        raw[pos + 12] = b'x';
        raw.extend_from_slice(needle);
        assert!(!inspect(&raw));
        raw[60..64].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!inspect(&raw));
        for len in [0, 2, 63, 64, 128, 511, pos] {
            assert!(!inspect(&image[..len]));
        }
        let path = std::env::current_exe().unwrap();
        assert_eq!(resolve(Auto, &path), Conpty);
        assert_eq!(resolve(Msys2, &path), Msys2);
        assert_eq!(resolve(Auto, Path::new("missing.exe")), Conpty);
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("msys-helper/ptyra-msys-x86_64.bin");
        assert_eq!(resolve(Auto, &path), Msys2);
        assert_eq!(resolve(Conpty, &path), Conpty);
    }
}
