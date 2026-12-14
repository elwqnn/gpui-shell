//! File watcher service using inotify.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::stream::{BoxStream, select_all};
use futures_util::{StreamExt, future};
use inotify::{EventMask, EventStream, Inotify, WatchMask};
use tokio::sync::mpsc;

const DEBOUNCE: Duration = Duration::from_millis(200);

/// Inotify events for `path` on the tokio reactor: dropping the stream drops
/// the watch, so it ends with its run. Call from within the runtime.
pub(crate) fn watch_path(path: &Path, mask: WatchMask) -> std::io::Result<EventStream<[u8; 1024]>> {
    let inotify = Inotify::init()?;
    inotify.watches().add(path, mask)?;
    inotify.into_event_stream([0; 1024])
}

pub struct FileWatcher;

impl FileWatcher {
    /// Record that `path` holds `text`, as the shell just read it.
    pub fn read(path: &Path, text: &str) {
        known().insert(resolved(path), text.to_string());
    }

    /// Record the shell's write of `text` to `path`, before it lands, so its
    /// event is skipped. Not when the file changed since the shell last read
    /// or wrote it: that edit is in `text` but not live, so the event reloads.
    pub fn writing(path: &Path, text: &str) {
        let path = resolved(path);
        let mut known = known();
        if std::fs::read_to_string(&path).ok().as_ref() == known.get(&path) {
            known.insert(path, text.to_string());
        } else {
            known.remove(&path);
        }
    }

    /// Forget a write that failed.
    pub fn forget(path: &Path) {
        known().remove(&resolved(path));
    }

    /// Watch until the receiver drops, skipping events while the file holds
    /// what the shell last read or wrote. Call from within the tokio runtime.
    pub fn watch(path: PathBuf) -> mpsc::UnboundedReceiver<()> {
        let (tx, rx) = mpsc::unbounded_channel();
        // Watches go up before this returns, so no early edit slips by.
        match edits(&path) {
            Ok(events) => {
                tokio::spawn(async move {
                    let watched = tokio::select! {
                        watched = watch_file(&path, events, &tx) => watched,
                        () = tx.closed() => Ok(()),
                    };
                    if let Err(err) = watched {
                        tracing::warn!("File watcher stopped: {}", err);
                    }
                });
            }
            Err(err) => tracing::warn!("File watcher stopped: {}", err),
        }
        rx
    }
}

/// The text the shell last read from or wrote to each file.
fn known() -> MutexGuard<'static, HashMap<PathBuf, String>> {
    static KNOWN: LazyLock<Mutex<HashMap<PathBuf, String>>> = LazyLock::new(Default::default);
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `path` with every symlink resolved, its directory's if the file is not there yet.
fn resolved(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        let dir = path
            .parent()
            .and_then(|dir| std::fs::canonicalize(dir).ok());
        match (dir, path.file_name()) {
            (Some(dir), Some(name)) => dir.join(name),
            _ => path.to_path_buf(),
        }
    })
}

/// Whether `path` holds what the shell last read or wrote. Other text is
/// forgotten: a hand edit back to it reloads.
fn unchanged(path: &Path) -> bool {
    let path = resolved(path);
    let mut known = known();
    let Some(text) = known.get(&path) else {
        return false;
    };
    if std::fs::read_to_string(&path).is_ok_and(|now| now == *text) {
        return true;
    }
    known.remove(&path);
    false
}

/// Events that touch one file, from its own folder and, when it is a symlink
/// (dotfiles, stow), its target's, since an edit of the target fires there.
fn edits(path: &Path) -> anyhow::Result<BoxStream<'static, std::io::Result<()>>> {
    let mut streams = vec![dir_edits(path)?];
    if let Ok(target) = std::fs::canonicalize(path)
        && target != path
    {
        match dir_edits(&target) {
            Ok(events) => streams.push(events),
            Err(err) => tracing::warn!("Not watching {}: {}", target.display(), err),
        }
    }
    Ok(select_all(streams).boxed())
}

/// Events in the folder of `path` that concern the file itself.
fn dir_edits(path: &Path) -> anyhow::Result<BoxStream<'static, std::io::Result<()>>> {
    let (dir, name) = path
        .parent()
        .zip(path.file_name())
        .ok_or_else(|| anyhow::anyhow!("{} has no parent directory", path.display()))?;
    let name = name.to_os_string();
    let events = watch_path(
        dir,
        WatchMask::MODIFY
            | WatchMask::CLOSE_WRITE
            | WatchMask::CREATE
            | WatchMask::DELETE
            | WatchMask::MOVED_TO
            | WatchMask::MOVE_SELF
            | WatchMask::DELETE_SELF,
    )?;
    Ok(events
        .filter_map(move |event| {
            future::ready(match event {
                Ok(event) => concerns(&name, &event).then_some(Ok(())),
                Err(err) => Some(Err(err)),
            })
        })
        .boxed())
}

fn concerns(name: &OsString, event: &inotify::Event<OsString>) -> bool {
    event
        .mask
        .intersects(EventMask::MOVE_SELF | EventMask::DELETE_SELF)
        || event.name.as_ref() == Some(name)
}

async fn watch_file(
    path: &Path,
    mut events: BoxStream<'static, std::io::Result<()>>,
    tx: &mpsc::UnboundedSender<()>,
) -> anyhow::Result<()> {
    while let Some(first) = events.next().await {
        // Editors save by truncating or by delete-and-rename, so the first
        // event often shows an empty or missing file. Wait for the burst to
        // end, so the reload reads the final write.
        for event in crate::debounce(first, &mut events, DEBOUNCE).await {
            event?;
        }

        // The link may point elsewhere now. Re-watch before the reload reads.
        let rewatched = edits(path);
        if !unchanged(path) && tx.send(()).is_err() {
            break;
        }
        events = rewatched?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    async fn changed(rx: &mut mpsc::UnboundedReceiver<()>) -> bool {
        tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .is_ok_and(|event| event.is_some())
    }

    #[tokio::test]
    async fn a_symlinked_file_reloads_on_target_edits_and_retargets() {
        let root = std::env::temp_dir().join(format!("gpuishell-watch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (links, dotfiles, other) = (root.join("links"), root.join("dot"), root.join("other"));
        for dir in [&links, &dotfiles, &other] {
            fs::create_dir_all(dir).unwrap();
        }
        let link = links.join("config.toml");
        fs::write(dotfiles.join("config.toml"), "a").unwrap();
        symlink(dotfiles.join("config.toml"), &link).unwrap();

        let mut rx = FileWatcher::watch(link.clone());

        // An in-place edit of the target.
        fs::write(dotfiles.join("config.toml"), "b").unwrap();
        assert!(changed(&mut rx).await, "in-place edit of the target");

        // A rename save, as vim and VS Code do.
        fs::write(dotfiles.join("config.toml.tmp"), "c").unwrap();
        fs::rename(
            dotfiles.join("config.toml.tmp"),
            dotfiles.join("config.toml"),
        )
        .unwrap();
        assert!(changed(&mut rx).await, "rename save of the target");

        // The link is retargeted, as home-manager does.
        fs::write(other.join("config.toml"), "d").unwrap();
        symlink(other.join("config.toml"), links.join("config.toml.new")).unwrap();
        fs::rename(links.join("config.toml.new"), &link).unwrap();
        assert!(changed(&mut rx).await, "link retargeted");

        // The new target is watched now.
        fs::write(other.join("config.toml"), "e").unwrap();
        assert!(changed(&mut rx).await, "edit of the new target");

        let _ = fs::remove_dir_all(&root);
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gpuishell-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Only the shell's own bytes are skipped; a hand edit reloads, even
    /// one back to what the shell wrote.
    #[test]
    fn the_watcher_skips_only_the_shells_own_write() {
        let dir = scratch("echo");
        let path = dir.join("config.toml");
        assert!(!unchanged(&path));

        FileWatcher::writing(&path, "a = 1");
        fs::write(&path, "a = 1").unwrap();
        assert!(unchanged(&path));

        fs::write(&path, "a = 2").unwrap();
        assert!(!unchanged(&path));
        fs::write(&path, "a = 1").unwrap();
        assert!(!unchanged(&path));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A hand edit the shell's write read and kept is not live yet, so the
    /// write's event must reload.
    #[test]
    fn a_write_over_a_hand_edit_reloads() {
        let dir = scratch("race");
        let path = dir.join("config.toml");
        fs::write(&path, "a = 1").unwrap();
        FileWatcher::read(&path, "a = 1");

        fs::write(&path, "a = 2").unwrap();
        FileWatcher::writing(&path, "a = 2\nb = 1");
        fs::write(&path, "a = 2\nb = 1").unwrap();
        assert!(!unchanged(&path));

        // The reload reads it, so the next write is the shell's own again.
        FileWatcher::read(&path, "a = 2\nb = 1");
        FileWatcher::writing(&path, "a = 3");
        fs::write(&path, "a = 3").unwrap();
        assert!(unchanged(&path));
        fs::remove_dir_all(&dir).unwrap();
    }
}
