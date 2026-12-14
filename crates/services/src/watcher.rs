//! File watcher service using inotify.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::stream::BoxStream;
use futures_util::{StreamExt, future};
use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask};
use tokio::sync::mpsc;

const DEBOUNCE: Duration = Duration::from_millis(200);

pub struct FileWatcher;

impl FileWatcher {
    /// Call from within the tokio runtime.
    pub fn watch(path: PathBuf) -> mpsc::UnboundedReceiver<()> {
        let (tx, rx) = mpsc::unbounded_channel();
        // Watches go up before this returns, so no early edit slips by.
        match edits(&path) {
            Ok(events) => {
                tokio::spawn(async move {
                    if let Err(err) = watch_file(&path, events, tx).await {
                        tracing::warn!("File watcher stopped: {}", err);
                    }
                });
            }
            Err(err) => tracing::warn!("File watcher stopped: {}", err),
        }
        rx
    }
}

/// Events that touch one file, from its own folder and, when it is a symlink
/// (dotfiles, stow), its target's, since an edit of the target fires there.
fn edits(path: &Path) -> anyhow::Result<BoxStream<'static, std::io::Result<()>>> {
    let inotify = Inotify::init()?;
    let mut names = vec![watch_dir_of(&inotify, path)?];
    if let Ok(target) = std::fs::canonicalize(path)
        && target != path
    {
        match watch_dir_of(&inotify, &target) {
            Ok(entry) => names.push(entry),
            Err(err) => tracing::warn!("Not watching {}: {}", target.display(), err),
        }
    }
    let events = inotify.into_event_stream([0u8; 4096])?;
    Ok(events
        .filter_map(move |event| {
            future::ready(match event {
                Ok(event) => concerns(&names, &event).then_some(Ok(())),
                Err(err) => Some(Err(err)),
            })
        })
        .boxed())
}

fn concerns(names: &[(WatchDescriptor, OsString)], event: &inotify::Event<OsString>) -> bool {
    event
        .mask
        .intersects(EventMask::MOVE_SELF | EventMask::DELETE_SELF)
        || names
            .iter()
            .any(|(wd, name)| event.wd == *wd && event.name.as_ref() == Some(name))
}

fn watch_dir_of(inotify: &Inotify, path: &Path) -> anyhow::Result<(WatchDescriptor, OsString)> {
    let (dir, name) = path
        .parent()
        .zip(path.file_name())
        .ok_or_else(|| anyhow::anyhow!("{} has no parent directory", path.display()))?;
    let wd = inotify.watches().add(
        dir,
        WatchMask::MODIFY
            | WatchMask::CLOSE_WRITE
            | WatchMask::CREATE
            | WatchMask::DELETE
            | WatchMask::MOVED_TO
            | WatchMask::MOVE_SELF
            | WatchMask::DELETE_SELF,
    )?;
    Ok((wd, name.to_os_string()))
}

async fn watch_file(
    path: &Path,
    mut events: BoxStream<'static, std::io::Result<()>>,
    tx: mpsc::UnboundedSender<()>,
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
        if tx.send(()).is_err() {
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
}
