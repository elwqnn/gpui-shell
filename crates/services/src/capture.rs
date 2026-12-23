//! A screen region as a picture, with `slurp` and `grim`, and the QR codes in it.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use image::{GrayImage, ImageFormat, imageops};

use crate::{clipboard, process};

/// The user can take their time to drag a region.
const CHOOSE: Duration = Duration::from_secs(300);
const WORK: Duration = Duration::from_secs(20);
const MAX_PNG: usize = 128 << 20;
/// A QR code holds 7089 characters at most.
const MAX_TEXTS: usize = 256 << 10;

/// Reads a PNG on stdin and prints its QR codes, see [`qr_worker`].
pub const QR_WORKER_ARG: &str = "--qr-worker";

/// Let the user drag a region, as `grim -g` takes it. `None` when they cancel.
pub async fn choose_region() -> Result<Option<String>> {
    // No border: the compositor fades slurp out, and grim would catch it. The
    // grey shows on black and on white.
    let args = ["-w", "0", "-b", "80808066"];
    let output = tool("slurp", &args, CHOOSE, 256).await?;
    if String::from_utf8_lossy(&output.stderr).contains("selection cancelled") {
        return Ok(None);
    }
    let region = String::from_utf8(succeeded("slurp", output)?)?;
    Ok(Some(region.trim().to_string()))
}

/// The pixels of `region`, as PNG.
pub async fn grab(region: &str) -> Result<Vec<u8>> {
    let output = tool("grim", &["-g", region, "-"], WORK, MAX_PNG).await?;
    succeeded("grim", output)
}

/// The user's picture folder, when it exists.
pub fn picture_dir() -> Result<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?);
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map_or_else(|| home.join(".config"), PathBuf::from)
        .join("user-dirs.dirs");
    let dirs = std::fs::read_to_string(config).unwrap_or_default();
    let dir = named_picture_dir(&dirs, &home).unwrap_or_else(|| home.join("Pictures"));
    if !dir.is_dir() {
        bail!("The picture folder {} does not exist", dir.display());
    }
    Ok(dir)
}

fn named_picture_dir(user_dirs: &str, home: &Path) -> Option<PathBuf> {
    let value = user_dirs
        .lines()
        .find_map(|line| line.trim().strip_prefix("XDG_PICTURES_DIR="))?
        .trim_matches('"');
    Some(match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(value),
    })
}

/// Write `png` as a new file in `dir`, then copy the picture.
pub async fn save_screenshot(png: Vec<u8>, dir: PathBuf) -> Result<PathBuf> {
    let name = chrono::Local::now().format("Screenshot_%Y-%m-%d_%H-%M-%S-%3f.png");
    let path = dir.join(name.to_string());
    let (png, path) = tokio::task::spawn_blocking(move || {
        std::fs::File::create_new(&path)
            .and_then(|mut file| file.write_all(&png))
            .with_context(|| format!("writing {}", path.display()))
            .map(|()| (png, path))
    })
    .await??;
    clipboard::wl_copy(&["--type", "image/png"], &png)
        .await
        .with_context(|| format!("saved {}, but did not copy it", path.display()))?;
    Ok(path)
}

/// The text of each QR code in `png`. A picture is untrusted and the decoder
/// can panic on it, which aborts a release build: a child process takes that.
pub async fn read_qr(png: &[u8]) -> Result<Vec<String>> {
    let output = process::run("/proc/self/exe", &[QR_WORKER_ARG], png, WORK, MAX_TEXTS).await?;
    if !output.status.success() {
        bail!("The picture could not be read");
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// The child side of [`read_qr`].
pub fn qr_worker() -> Result<()> {
    let mut png = Vec::new();
    io::stdin().lock().read_to_end(&mut png)?;
    let picture = image::load_from_memory_with_format(&png, ImageFormat::Png)?;
    serde_json::to_writer(io::stdout().lock(), &decode(&picture.to_luma8()))?;
    Ok(())
}

/// As it is, then inverted for a dark theme, then twice the size for a small
/// or blurred code. The first pass that reads a code wins.
fn decode(picture: &GrayImage) -> Vec<String> {
    let inverted = || {
        let mut picture = picture.clone();
        imageops::invert(&mut picture);
        picture
    };
    let doubled = || {
        let (width, height) = picture.dimensions();
        imageops::resize(
            picture,
            width * 2,
            height * 2,
            imageops::FilterType::Triangle,
        )
    };
    let passes: [&dyn Fn() -> GrayImage; 3] = [&|| picture.clone(), &inverted, &doubled];
    passes
        .iter()
        .map(|pass| decode_once(&pass()))
        .find(|texts| !texts.is_empty())
        .unwrap_or_default()
}

fn decode_once(picture: &GrayImage) -> Vec<String> {
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| {
        picture.as_raw()[y * width + x]
    });
    let mut texts: Vec<String> = Vec::new();
    for grid in prepared.detect_grids() {
        if let Ok((_, text)) = grid.decode()
            && !text.is_empty()
            && !texts.contains(&text)
        {
            texts.push(text);
        }
    }
    texts
}

async fn tool(program: &str, args: &[&str], time: Duration, max_bytes: usize) -> Result<Output> {
    let run = process::run(program, args, b"", time, max_bytes).await;
    run.map_err(|err| match err.kind() {
        io::ErrorKind::NotFound => anyhow!("{program} is not installed"),
        _ => err.into(),
    })
}

fn succeeded(program: &str, output: Output) -> Result<Vec<u8>> {
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("{program} failed: {}", stderr.trim());
    }
    Ok(output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "https://example.org/a?b=c";

    fn code() -> GrayImage {
        let png = include_bytes!("capture/link.png");
        image::load_from_memory_with_format(png, ImageFormat::Png)
            .unwrap()
            .to_luma8()
    }

    #[test]
    fn a_code_reads_as_it_is_inverted_and_small() {
        let inverted = |mut picture: GrayImage| {
            imageops::invert(&mut picture);
            picture
        };
        assert_eq!(decode(&code()), [LINK]);
        assert_eq!(decode(&inverted(code())), [LINK]);

        let small = imageops::resize(&code(), 72, 72, imageops::FilterType::Triangle);
        assert!(decode_once(&small).is_empty());
        assert!(decode_once(&inverted(small.clone())).is_empty());
        assert_eq!(decode(&small), [LINK]);
        assert!(decode(&GrayImage::from_pixel(64, 64, image::Luma([255]))).is_empty());
    }

    #[tokio::test]
    async fn a_missing_tool_is_named() {
        let error = tool("gpuishell-no-such-tool", &[], WORK, 1).await;
        let error = error.unwrap_err().to_string();
        assert_eq!(error, "gpuishell-no-such-tool is not installed");
    }

    #[test]
    fn the_picture_folder_comes_from_the_user_dirs() {
        let home = Path::new("/home/tester");
        let named = |text| named_picture_dir(text, home);
        assert_eq!(
            named("# x\nXDG_MUSIC_DIR=\"$HOME/Music\"\nXDG_PICTURES_DIR=\"$HOME/Images\"\n"),
            Some(home.join("Images"))
        );
        assert_eq!(
            named("XDG_PICTURES_DIR=\"/data/pics\""),
            Some("/data/pics".into())
        );
        assert_eq!(named(""), None);
    }
}
