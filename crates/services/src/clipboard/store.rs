//! The history on disk: `history.json` plus one file per image, readable
//! only by the user since a clipboard holds whatever was copied.

use std::fs;
use std::path::PathBuf;

use anyhow::Context;
use tracing::warn;

use super::{Captured, ClipContent, ClipEntry};

const INDEX: &str = "history.json";

#[derive(Debug)]
pub(super) struct Store {
    /// `None` keeps the history in memory only, without images.
    dir: Option<PathBuf>,
}

impl Store {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir }
    }

    /// Entries whose image is gone are dropped, and so are the image files
    /// no entry names (left by a crash or a stop mid-capture).
    pub fn load(&self) -> Vec<ClipEntry> {
        let Some(dir) = &self.dir else {
            return Vec::new();
        };
        let Ok(json) = fs::read(dir.join(INDEX)) else {
            return Vec::new();
        };
        match serde_json::from_slice::<Vec<ClipEntry>>(&json) {
            Ok(entries) => {
                let entries: Vec<_> = entries
                    .into_iter()
                    .filter(|entry| image(entry).is_none_or(|path| path.exists()))
                    .collect();
                for file in fs::read_dir(dir).into_iter().flatten().flatten() {
                    let path = file.path();
                    if file.file_name() != INDEX
                        && !entries.iter().any(|entry| image(entry) == Some(&path))
                    {
                        let _ = fs::remove_file(path);
                    }
                }
                entries
            }
            Err(err) => {
                warn!("Ignoring unreadable clipboard history: {err}");
                Vec::new()
            }
        }
    }

    pub fn save(&self, entries: &[ClipEntry]) -> anyhow::Result<()> {
        let Some(dir) = &self.dir else {
            return Ok(());
        };
        let tmp = crate::cache::write_private(
            dir,
            &format!("{INDEX}.tmp"),
            &serde_json::to_vec(entries)?,
        )?;
        fs::rename(&tmp, dir.join(INDEX))?;
        Ok(())
    }

    /// Turn a capture into stored content, writing an image to its own file.
    pub fn content(&self, id: u64, captured: Captured) -> anyhow::Result<ClipContent> {
        Ok(match captured {
            Captured::Text(text) => ClipContent::Text(text),
            Captured::Files(uris) => ClipContent::Files(uris),
            Captured::Image { mime, bytes } => {
                let (width, height) = dimensions(&bytes).unwrap_or_default();
                // The preview renders an `.svg`, and any program can copy one.
                let extension = mime
                    .strip_prefix("image/")
                    .filter(|ext| !ext.eq_ignore_ascii_case("svg"))
                    .unwrap_or("img");
                let dir = self.dir.as_ref().context("No cache directory for images")?;
                let path = crate::cache::store_image(dir, id, extension, &bytes)?;
                ClipContent::Image {
                    path,
                    mime,
                    width,
                    height,
                    bytes: bytes.len() as u64,
                }
            }
        })
    }

    pub fn remove_files(&self, entries: &[ClipEntry]) {
        for path in entries.iter().filter_map(image) {
            if let Err(err) = fs::remove_file(path) {
                warn!("Failed to remove {}: {err}", path.display());
            }
        }
    }
}

fn image(entry: &ClipEntry) -> Option<&PathBuf> {
    match &entry.content {
        ClipContent::Image { path, .. } => Some(path),
        ClipContent::Text(_) | ClipContent::Files(_) => None,
    }
}

fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn history_round_trips_and_drops_missing_images() {
        let dir = std::env::temp_dir().join(format!("gpuishell-clip-{}", std::process::id()));
        let store = Store::new(Some(dir.clone()));
        let text = ClipEntry {
            id: 1,
            content: store.content(1, Captured::Text("hi".into())).unwrap(),
            copied_at: SystemTime::UNIX_EPOCH,
            hash: 1,
        };
        let image = ClipEntry {
            id: 2,
            content: store
                .content(
                    2,
                    Captured::Image {
                        mime: "image/png".into(),
                        bytes: vec![1, 2, 3],
                    },
                )
                .unwrap(),
            copied_at: SystemTime::UNIX_EPOCH,
            hash: 2,
        };
        store.save(&[image.clone(), text.clone()]).unwrap();
        assert_eq!(store.load(), [image.clone(), text.clone()]);

        store.remove_files(std::slice::from_ref(&image));
        assert_eq!(store.load(), [text]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_copied_svg_keeps_its_type_but_not_its_extension() {
        let dir = std::env::temp_dir().join(format!("gpuishell-clip-svg-{}", std::process::id()));
        let store = Store::new(Some(dir.clone()));
        for copied in ["image/svg", "image/SVG", "image/svg+xml"] {
            let capture = Captured::Image {
                mime: copied.into(),
                bytes: b"<svg/>".to_vec(),
            };
            let ClipContent::Image { path, mime, .. } = store.content(1, capture).unwrap() else {
                unreachable!()
            };
            assert_eq!(path.extension().unwrap(), "img");
            assert_eq!(
                (mime.as_str(), fs::read(path).unwrap()),
                (copied, b"<svg/>".to_vec())
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn loading_deletes_the_images_no_entry_names() {
        let dir =
            std::env::temp_dir().join(format!("gpuishell-clip-orphan-{}", std::process::id()));
        let store = Store::new(Some(dir.clone()));
        let png = |id| {
            store.content(
                id,
                Captured::Image {
                    mime: "image/png".into(),
                    bytes: vec![id as u8],
                },
            )
        };
        let kept = ClipEntry {
            id: 1,
            content: png(1).unwrap(),
            copied_at: SystemTime::UNIX_EPOCH,
            hash: 1,
        };
        let ClipContent::Image { path: orphan, .. } = png(2).unwrap() else {
            unreachable!()
        };
        store.save(std::slice::from_ref(&kept)).unwrap();

        assert_eq!(store.load(), std::slice::from_ref(&kept));
        assert!(!orphan.exists());
        assert!(image(&kept).unwrap().exists() && dir.join(INDEX).exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
