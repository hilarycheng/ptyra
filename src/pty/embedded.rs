//! 快取只用嚟避免重寫。建立程序之前，逐 byte 驗證並鎖定映像同目錄。
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_READ, FILE_SHARE_WRITE,
};

const IMAGE: &[u8] = include_bytes!("../../msys-helper/ptyra-msys-x86_64.bin");

// FNV-1a 只用嚟分開版本，絕不靠 hash 判斷可否執行。
const KEY: u64 = {
    let mut h = 0xcbf29ce484222325u64;
    let mut i = 0;
    while i < IMAGE.len() {
        h = (h ^ IMAGE[i] as u64).wrapping_mul(0x100000001b3);
        i += 1;
    }
    h
};

pub(super) struct Image {
    pub path: PathBuf,
    _file: File,
    _dirs: [File; 3],
}

pub(super) fn cached() -> io::Result<Image> {
    let root = std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?;
    extract(Path::new(&root))
}

fn pin(path: &Path, dir: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    if dir {
        options
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
    } else {
        options
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || meta.is_dir() != dir {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(file)
}

fn directory(path: &Path) -> io::Result<File> {
    match fs::create_dir(path) {
        Ok(()) => (),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e),
    }
    pin(path, true)
}

fn verified(path: &Path) -> io::Result<Option<File>> {
    let mut file = match pin(path, false) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    if file.metadata()?.len() != IMAGE.len() as u64 {
        return Ok(None);
    }
    let mut buf = [0u8; 4096];
    for bytes in IMAGE.chunks(buf.len()) {
        file.read_exact(&mut buf[..bytes.len()])?;
        if &buf[..bytes.len()] != bytes {
            return Ok(None);
        }
    }
    Ok(Some(file))
}

fn extract(root: &Path) -> io::Result<Image> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if !root.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let app = root.join("ptyra");
    let cache = app.join(format!("msys-v1-{KEY:016x}"));
    let dirs = [pin(root, true)?, directory(&app)?, directory(&cache)?];
    let path = cache.join("ptyra-msys.exe");
    // 另一個程序可能正替換損壞嘅舊版本。只喺 Windows 暫時鎖檔時有界重試。
    let mut tries = 0;
    let file = loop {
        let publish = || -> io::Result<File> {
            if let Some(file) = verified(&path)? {
                return Ok(file);
            }
            let temp = cache.join(format!(
                "{}.{}.tmp",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let mut out = File::create_new(&temp)?;
            let result = out.write_all(IMAGE);
            drop(out);
            if let Err(error) = result.and_then(|_| fs::rename(&temp, &path)) {
                let _ = fs::remove_file(&temp);
                return Err(error);
            }
            verified(&path)?.ok_or(io::ErrorKind::InvalidData.into())
        };
        match publish() {
            Ok(file) => break file,
            Err(e) if tries < 6 && matches!(e.raw_os_error(), Some(32 | 5 | 80 | 183)) => {
                std::thread::sleep(std::time::Duration::from_millis(1 << tries));
                tries += 1;
            }
            Err(e) => return Err(e),
        }
    };
    Ok(Image {
        path,
        _file: file,
        _dirs: dirs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_helper_is_verified_and_reused() {
        let root = std::env::temp_dir().join(format!("ptyra 測試-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = {
            let first = extract(&root).unwrap();
            let second = extract(&root).unwrap();
            assert_eq!(first.path, second.path);
            assert!(fs::write(&first.path, b"bad").is_err());
            assert_eq!(fs::read(&first.path).unwrap(), IMAGE);
            first.path.clone()
        };
        let mut wrong = IMAGE.to_vec();
        wrong[0] ^= 1;
        fs::write(&path, wrong).unwrap();
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| assert_eq!(extract(&root).unwrap().path, path));
            }
        });
        assert_eq!(fs::read(&path).unwrap(), IMAGE);
        assert!(extract(std::path::Path::new("relative")).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
