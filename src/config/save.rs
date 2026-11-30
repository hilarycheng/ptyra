//! Atomic user-config replacement through a pinned directory descriptor.
use crate::{config::MAX_CONFIG_BYTES, install::open_parent};
use nix::{
    errno::Errno,
    fcntl::{OFlag, RenameFlags, openat, renameat2},
    sys::stat::Mode,
    unistd::{Gid, UnlinkatFlags, fchown, geteuid, unlinkat},
};
use std::{
    ffi::OsStr,
    fs::{File, Metadata, Permissions},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Component, Path},
    sync::atomic::{AtomicU64, Ordering},
};

const CHANGED: &str = "Config changed on disk. Reopen before saving.";
const UNSAFE: &str = "Save needs a regular user-owned file in a safe directory.";
const FAILED: &str = "Could not write or replace the config file.";

fn original(
    dir: &File,
    name: &OsStr,
    expected: Option<&str>,
) -> Result<Option<Metadata>, &'static str> {
    let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
    let file = match openat(dir, name, flags, Mode::empty()) {
        Ok(fd) => File::from(fd),
        Err(Errno::ENOENT) if expected.is_none() => return Ok(None),
        Err(Errno::ENOENT) => return Err(CHANGED),
        Err(_) => return Err(UNSAFE),
    };
    let meta = file.metadata().map_err(|_| FAILED)?;
    if !meta.is_file() || meta.uid() != geteuid().as_raw() || meta.mode() & 0o7022 != 0 {
        return Err(UNSAFE);
    }
    let expected = expected.ok_or(CHANGED)?;
    if meta.len() != expected.len() as u64 {
        return Err(CHANGED);
    }
    let mut bytes = Vec::with_capacity(expected.len());
    file.take(MAX_CONFIG_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| FAILED)?;
    if bytes != expected.as_bytes() {
        return Err(CHANGED);
    }
    Ok(Some(meta))
}

fn identity(meta: &Metadata) -> (u64, u64, u32, u32, i64, i64) {
    (
        meta.dev(),
        meta.ino(),
        meta.mode(),
        meta.gid(),
        meta.mtime(),
        meta.mtime_nsec(),
    )
}

struct Scratch<'a> {
    dir: &'a File,
    name: String,
    cleanup: bool,
}

impl<'a> Scratch<'a> {
    fn create(dir: &'a File, destination: &OsStr) -> Result<(Self, File), &'static str> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let flags =
            OFlag::O_RDWR | OFlag::O_CREAT | OFlag::O_EXCL | OFlag::O_CLOEXEC | OFlag::O_NOFOLLOW;
        for _ in 0..16 {
            let name = format!(
                ".ptyra-save-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            if OsStr::new(&name) == destination {
                continue;
            }
            match openat(dir, name.as_str(), flags, Mode::from_bits_truncate(0o600)) {
                Ok(fd) => {
                    return Ok((
                        Self {
                            dir,
                            name,
                            cleanup: true,
                        },
                        File::from(fd),
                    ));
                }
                Err(Errno::EEXIST) => continue,
                Err(_) => return Err(FAILED),
            }
        }
        Err(FAILED)
    }
}

impl Drop for Scratch<'_> {
    fn drop(&mut self) {
        if self.cleanup {
            let _ = unlinkat(self.dir, self.name.as_str(), UnlinkatFlags::NoRemoveDir);
        }
    }
}

fn publish(
    dir: &File,
    scratch: &OsStr,
    destination: &OsStr,
    flags: RenameFlags,
) -> nix::Result<()> {
    renameat2(dir, scratch, dir, destination, flags)
}

pub(crate) fn replace_config(
    path: &Path,
    expected: Option<&str>,
    updated: &str,
) -> Result<(), &'static str> {
    replace_with(
        path,
        expected,
        updated,
        |file, bytes| file.write_all(bytes),
        publish,
    )
}

fn replace_with(
    path: &Path,
    expected: Option<&str>,
    updated: &str,
    write: impl FnOnce(&mut File, &[u8]) -> io::Result<()>,
    rename: impl FnOnce(&File, &OsStr, &OsStr, RenameFlags) -> nix::Result<()>,
) -> Result<(), &'static str> {
    if updated.len() > MAX_CONFIG_BYTES || expected.is_some_and(|s| s.len() > MAX_CONFIG_BYTES) {
        return Err("Config exceeds 64 KiB.");
    }
    if !path.is_absolute()
        || geteuid().is_root()
        || path.components().any(|c| c == Component::ParentDir)
        || ["/etc", "/usr", "/sys", "/proc", "/dev", "/boot"]
            .iter()
            .any(|p| path.starts_with(p))
    {
        return Err(UNSAFE);
    }
    let name = path.file_name().ok_or(UNSAFE)?;
    let mkdir = expected.is_none().then(|| Mode::from_bits_truncate(0o700));
    let dir = open_parent(path, mkdir).map_err(|_| UNSAFE)?;
    let parent_meta = dir.metadata().map_err(|_| FAILED)?;
    if parent_meta.uid() != geteuid().as_raw() {
        return Err(UNSAFE);
    }
    // Lock the directory, whose inode survives every config replacement. A second
    // Ptyra process fails promptly rather than blocking its event loop.
    dir.try_lock()
        .map_err(|_| "Another save is in progress or locking is unavailable.")?;
    let before = original(&dir, name, expected)?;
    let stamp = before.as_ref().map(identity);
    let (mut scratch, mut file) = Scratch::create(&dir, name)?;
    let tmp = OsStr::new(&scratch.name);
    write(&mut file, updated.as_bytes()).map_err(|_| FAILED)?;
    if let Some(meta) = &before {
        if meta.gid() != file.metadata().map_err(|_| FAILED)?.gid() {
            fchown(&file, None, Some(Gid::from_raw(meta.gid()))).map_err(|_| FAILED)?;
        }
        file.set_permissions(Permissions::from_mode(meta.mode() & 0o777))
            .map_err(|_| FAILED)?;
    }
    file.sync_all().map_err(|_| FAILED)?;
    let new_stamp = Some(identity(&file.metadata().map_err(|_| FAILED)?));
    let parent = open_parent(path, None)
        .and_then(|f| f.metadata())
        .map_err(|_| CHANGED)?;
    if (parent.dev(), parent.ino()) != (parent_meta.dev(), parent_meta.ino())
        || original(&dir, name, expected)?.as_ref().map(identity) != stamp
    {
        return Err(CHANGED);
    }
    let flags = if before.is_some() {
        RenameFlags::RENAME_EXCHANGE
    } else {
        RenameFlags::RENAME_NOREPLACE
    };
    rename(&dir, tmp, name, flags).map_err(|e| {
        if matches!(e, Errno::EEXIST | Errno::ENOENT) {
            CHANGED
        } else {
            FAILED
        }
    })?;
    if before.is_some() {
        // Another editor can ignore flock. Compare the entry actually displaced
        // by exchange before unlinking it, even after a successful pre-check.
        scratch.cleanup = false;
        if original(&dir, tmp, expected).map(|m| m.as_ref().map(identity)) != Ok(stamp) {
            if original(&dir, name, Some(updated)).map(|m| m.as_ref().map(identity))
                == Ok(new_stamp)
                && publish(&dir, tmp, name, RenameFlags::RENAME_EXCHANGE).is_ok()
            {
                scratch.cleanup = original(&dir, tmp, Some(updated))
                    .map(|m| m.as_ref().map(identity))
                    == Ok(new_stamp);
            }
            return Err(if scratch.cleanup {
                CHANGED
            } else {
                "Concurrent save. A displaced entry is preserved under .ptyra-save-*."
            });
        }
        scratch.cleanup = true;
    } else {
        scratch.cleanup = false;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    };

    #[test]
    fn settings_save_preserves_unedited_config_and_original_on_failure() {
        let root = nix::unistd::mkdtemp("/tmp/ptyra-save-XXXXXX").unwrap();
        let path = root.join("config/settings.toml");
        let source = "# keep this\nfont_size = 14\n";
        let updated = "# keep this\nfont_size = 18\n";
        replace_config(&path, None, source).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert!(replace_config(&path, None, updated).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        replace_config(&path, Some(source), updated).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), updated);
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o640);
        assert!(replace_config(&path, Some(source), updated).is_err());
        let alias = root.join("alias");
        symlink(&path, &alias).unwrap();
        assert!(replace_config(&alias, Some(updated), source).is_err());
        let alias_dir = root.join("alias-dir");
        symlink(path.parent().unwrap(), &alias_dir).unwrap();
        assert!(replace_config(&alias_dir.join("settings.toml"), Some(updated), source).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), updated);
        assert_eq!(
            crate::config::load::load_config(&path).unwrap().font_size,
            18.
        );
        assert!(replace_config(&root.join("../bad"), None, updated).is_err());
        assert!(replace_config(&path, Some(updated), &" ".repeat(MAX_CONFIG_BYTES + 1)).is_err());
        let locked = File::open(path.parent().unwrap()).unwrap();
        locked.try_lock().unwrap();
        assert!(replace_config(&path, Some(updated), source).is_err());
        drop(locked);

        let original_ino = fs::metadata(&path).unwrap().ino();
        let partial = replace_with(
            &path,
            Some(updated),
            source,
            |f, _| {
                f.write_all(b"partial")?;
                Err(io::ErrorKind::StorageFull.into())
            },
            publish,
        );
        assert_eq!(partial, Err(FAILED));
        let refused = replace_with(
            &path,
            Some(updated),
            source,
            |f, b| f.write_all(b),
            |_, _, _, _| Err(Errno::EROFS),
        );
        assert_eq!(refused, Err(FAILED));
        assert_eq!(fs::metadata(&path).unwrap().ino(), original_ino);
        assert_eq!(fs::read_to_string(&path).unwrap(), updated);
        let external = "# external change\n";
        let raced = replace_with(
            &path,
            Some(updated),
            source,
            |f, b| f.write_all(b),
            |dir, tmp, dest, flags| {
                fs::write(&path, external).unwrap();
                publish(dir, tmp, dest, flags)
            },
        );
        assert_eq!(raced, Err(CHANGED));
        assert_eq!(fs::metadata(&path).unwrap().ino(), original_ino);
        assert_eq!(fs::read_to_string(&path).unwrap(), external);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }
}
