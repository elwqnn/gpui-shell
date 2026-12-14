//! The shell's cache directory and the image files services hand to gpui.

use std::ffi::OsString;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// `$XDG_CACHE_HOME/gpuishell/<sub>`, else `$HOME/.cache/gpuishell/<sub>`, else
/// `$XDG_RUNTIME_DIR/gpuishell-cache/<sub>`; `None` leaves callers without a disk cache.
pub fn dir(sub: &str) -> Option<PathBuf> {
    dir_from(
        std::env::var_os("XDG_CACHE_HOME"),
        std::env::var_os("HOME"),
        std::env::var_os("XDG_RUNTIME_DIR"),
        sub,
    )
}

fn dir_from(
    xdg: Option<OsString>,
    home: Option<OsString>,
    runtime: Option<OsString>,
    sub: &str,
) -> Option<PathBuf> {
    // XDG says to ignore a relative path.
    let absolute = |var: Option<OsString>| var.map(PathBuf::from).filter(|p| p.is_absolute());
    let base = absolute(xdg)
        .map(|xdg| xdg.join("gpuishell"))
        .or_else(|| absolute(home).map(|home| home.join(".cache/gpuishell")))
        .or_else(|| absolute(runtime).map(|run| run.join("gpuishell-cache")))?;
    Some(base.join(sub))
}

/// Write `bytes` to `dir/name`, readable by the user only. `dir` must be a
/// directory of ours; one left group or world readable is tightened to 0700.
pub fn write_private(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    // Follows a symlinked dir (dotfile setups); the target must still be ours.
    let meta = fs::metadata(dir)?;
    // /proc/self belongs to the effective uid; std has no geteuid.
    if !meta.is_dir() || meta.uid() != fs::metadata("/proc/self")?.uid() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is not a directory of ours", dir.display()),
        ));
    }
    if meta.mode() & 0o077 != 0 {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    let path = dir.join(name);
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)?
        .write_all(bytes)?;
    Ok(path)
}

/// Store an image as `dir/<id>-<ms>.<ext>`. The time keeps gpui's image cache
/// from serving an older file under a reused id.
pub fn store_image(dir: &Path, id: u64, ext: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    // `ext` can come from a client (a clipboard mime type).
    let ext = if (1..=8).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
        ext
    } else {
        "img"
    };
    write_private(dir, &format!("{id}-{ms}.{ext}"), bytes)
}

/// Remove the files in `dir` older than `age`, except those `keep` names.
pub fn prune(dir: &Path, age: Duration, keep: impl Fn(&Path) -> bool) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let cutoff = SystemTime::now() - age;
    for entry in entries.flatten() {
        let stale = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|modified| modified < cutoff);
        if stale && !keep(&entry.path()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dir_falls_back_from_xdg_to_home_to_runtime() {
        let dir = |xdg: Option<&str>, home: Option<&str>, run: Option<&str>| {
            dir_from(
                xdg.map(Into::into),
                home.map(Into::into),
                run.map(Into::into),
                "t",
            )
        };
        let some = |path: &str| Some(PathBuf::from(path));
        assert_eq!(dir(Some("/x"), Some("/h"), None), some("/x/gpuishell/t"));
        assert_eq!(
            dir(Some("rel"), Some("/h"), None),
            some("/h/.cache/gpuishell/t")
        );
        assert_eq!(
            dir(None, None, Some("/run/u")),
            some("/run/u/gpuishell-cache/t")
        );
        assert_eq!(dir(None, Some("rel"), None), None);
    }

    #[test]
    fn a_stored_image_is_private_and_pruned_by_age() {
        let dir = std::env::temp_dir().join(format!("gpuishell-cache-{}", std::process::id()));
        DirBuilder::new()
            .recursive(true)
            .mode(0o755)
            .create(&dir)
            .unwrap();
        let path = store_image(&dir, 7, "png", b"png").unwrap();
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
        let odd = store_image(&dir, 8, "svg+xml", b"x").unwrap();
        assert_eq!(odd.extension().unwrap(), "img");
        assert!(
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("7-")
        );
        prune(&dir, Duration::from_secs(60), |_| false);
        assert!(path.exists());
        prune(&dir, Duration::ZERO, |kept| kept == odd);
        assert!(!path.exists() && odd.exists());
        prune(&dir, Duration::ZERO, |_| false);
        assert!(!odd.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
