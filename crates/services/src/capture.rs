//! A screen region as a picture, with `slurp` and `grim`, and the QR codes, the
//! text or the colour in it. The screen as a video, with `wf-recorder`.

use std::io::{self, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use image::{GrayImage, ImageFormat, imageops};
use rustix::process::Signal;

use crate::{clipboard, process};

/// The user can take their time to drag a region.
const CHOOSE: Duration = Duration::from_secs(300);
const WORK: Duration = Duration::from_secs(20);
/// A full screen of small text takes `tesseract` most of this.
const READ: Duration = Duration::from_secs(60);
/// `wf-recorder` writes the end of the file after a stop.
const FINISH: Duration = Duration::from_secs(10);
/// A smaller video holds no picture.
const MIN_VIDEO: u64 = 1024;
const RECORDER: &str = "wf-recorder";
/// No border: the compositor fades slurp out, and grim would catch it. The
/// grey shows on black and on white.
const REGION_LOOK: [&str; 4] = ["-w", "0", "-b", "80808066"];
const MAX_PNG: usize = 128 << 20;
/// A QR code holds 7089 characters at most, a full screen of text about 50 000.
const MAX_TEXTS: usize = 256 << 10;

/// Reads a PNG on stdin and prints its QR codes, see [`qr_worker`].
pub const QR_WORKER_ARG: &str = "--qr-worker";

/// Let the user drag a region, as `grim -g` takes it. `None` when they cancel.
pub async fn choose_region() -> Result<Option<String>> {
    choose(&REGION_LOOK).await
}

/// [`choose_region`], cropped to one output: `wf-recorder` takes no other.
pub async fn choose_video_region() -> Result<Option<String>> {
    choose(&[&REGION_LOOK[..], &["-f", "%x,%y %Wx%H"]].concat()).await
}

/// Let the user click one point. It is the last pixel of the region.
pub async fn choose_point() -> Result<Option<String>> {
    // No tint: it would change the colour under the pointer.
    let args = ["-p", "-w", "0", "-b", "00000000", "-f", "%x %y %X %Y"];
    let point = choose(&args).await?;
    point
        .map(|point| up_to(&point).with_context(|| format!("slurp gave no point: {point}")))
        .transpose()
}

/// The region that ends at `point`, given in the layout and in its output.
/// `grim` blends pixels unless a region starts on the edge of one. A scale is a
/// multiple of 1/120, so each 120th step from the edge of the output does. Not
/// when the compositor rounds the size of the output: 2560x1440 at 1.5 on Niri.
fn up_to(point: &str) -> Option<String> {
    let numbers: Result<Vec<i32>, _> = point.split(' ').map(str::parse).collect();
    let [x, y, in_x, in_y] = numbers.ok()?[..] else {
        return None;
    };
    let (left, up) = (in_x % 120, in_y % 120);
    Some(format!("{},{} {}x{}", x - left, y - up, left + 1, up + 1))
}

async fn choose(args: &[&str]) -> Result<Option<String>> {
    let output = tool("slurp", args, b"", CHOOSE, 256).await?;
    if String::from_utf8_lossy(&output.stderr).contains("selection cancelled") {
        return Ok(None);
    }
    let region = String::from_utf8(succeeded("slurp", output)?)?;
    Ok(Some(region.trim().to_string()))
}

/// The pixels of `region`, as PNG.
pub async fn grab(region: &str) -> Result<Vec<u8>> {
    let output = tool("grim", &["-g", region, "-"], b"", WORK, MAX_PNG).await?;
    succeeded("grim", output)
}

/// The user's picture folder, when it exists.
pub fn picture_dir() -> Result<PathBuf> {
    user_dir("XDG_PICTURES_DIR", "Pictures", "picture")
}

/// The user's video folder, when it exists.
pub fn video_dir() -> Result<PathBuf> {
    user_dir("XDG_VIDEOS_DIR", "Videos", "video")
}

fn user_dir(key: &str, default: &str, kind: &str) -> Result<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?);
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map_or_else(|| home.join(".config"), PathBuf::from)
        .join("user-dirs.dirs");
    let dirs = std::fs::read_to_string(config).unwrap_or_default();
    let dir = named_user_dir(&dirs, key, &home).unwrap_or_else(|| home.join(default));
    if !dir.is_dir() {
        bail!("The {kind} folder {} does not exist", dir.display());
    }
    Ok(dir)
}

fn named_user_dir(user_dirs: &str, key: &str, home: &Path) -> Option<PathBuf> {
    let value = user_dirs
        .lines()
        .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))?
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

/// What [`record`] takes.
pub enum Area {
    /// See [`choose_video_region`].
    Region(String),
    /// The name of an output.
    Screen(String),
}

/// An error when `wf-recorder` is missing.
pub async fn recorder_ready() -> Result<()> {
    tool(RECORDER, &["--version"], b"", WORK, MAX_TEXTS).await?;
    Ok(())
}

/// Record `area` as a new file in `dir` until `stop` resolves, with what the
/// computer plays when `sound` is on.
pub async fn record(
    area: Area,
    sound: bool,
    dir: PathBuf,
    stop: impl Future<Output = ()>,
) -> Result<PathBuf> {
    let name = chrono::Local::now().format("Recording_%Y-%m-%d_%H-%M-%S-%3f.mp4");
    let path = dir.join(name.to_string());
    let file = path
        .to_str()
        .context("The video folder has no valid name")?;
    let run = process::run_until(RECORDER, &recorder_args(&area, sound, file), stop, FINISH).await;
    recorded(run, path)
}

fn recorder_args<'a>(area: &'a Area, sound: bool, file: &'a str) -> Vec<&'a str> {
    let mut args = match area {
        Area::Region(region) => vec!["-g", region],
        Area::Screen(output) => vec!["-o", output],
    };
    args.extend(["--pixel-format", "yuv420p"]);
    if sound {
        args.push("--audio=@DEFAULT_MONITOR@");
    }
    args.extend(["-f", file]);
    args
}

/// The video at `path` after `run`. One that holds no picture is removed.
fn recorded(run: io::Result<Output>, path: PathBuf) -> Result<PathBuf> {
    let size = std::fs::metadata(&path).ok().map(|file| file.len());
    let ended = run.as_ref().is_ok_and(|output| output.status.success());
    if ended && size.is_some() {
        return Ok(path);
    }
    let empty = size.is_none_or(|size| size < MIN_VIDEO);
    if empty {
        let _ = std::fs::remove_file(&path);
    }
    let output = run.map_err(|err| not_run("setpriv", err))?;
    // A stop can come before wf-recorder listens for the signal.
    if ended || empty && output.status.signal() == Some(Signal::INT.as_raw()) {
        bail!("Nothing was recorded");
    }
    match process::last_line(&output.stderr) {
        Some(line) => bail!("{RECORDER} failed: {line}"),
        None => bail!("{RECORDER} failed: {}", output.status),
    }
}

/// The languages that `tesseract` can read, for its `-l`.
pub async fn text_languages() -> Result<String> {
    let output = tool("tesseract", &["--list-langs"], b"", WORK, MAX_TEXTS).await?;
    let list = String::from_utf8(succeeded("tesseract", output)?)?;
    languages(&list).context("tesseract has no language data")
}

/// The list has a header. `osd` finds the direction of a page, not its text.
fn languages(list: &str) -> Option<String> {
    let names = list.lines().skip(1).map(str::trim);
    let names: Vec<_> = names
        .filter(|name| !name.is_empty() && *name != "osd")
        .collect();
    (!names.is_empty()).then(|| names.join("+"))
}

/// The text in `png`. `None` when there is none.
pub async fn read_text(png: &[u8], languages: &str) -> Result<Option<String>> {
    let args = ["stdin", "stdout", "-l", languages];
    let output = tool("tesseract", &args, png, READ, MAX_TEXTS).await?;
    let text = String::from_utf8(succeeded("tesseract", output)?)?;
    let text = text.trim();
    Ok((!text.is_empty()).then(|| text.to_string()))
}

/// The colour of the last pixel of `png` as `#RRGGBB`, see [`choose_point`].
pub fn read_colour(png: &[u8]) -> Result<String> {
    let picture = image::load_from_memory_with_format(png, ImageFormat::Png)?.to_rgb8();
    let pixel = picture.pixels().next_back();
    let [r, g, b] = pixel.context("The picture has no pixel")?.0;
    Ok(format!("#{r:02X}{g:02X}{b:02X}"))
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

async fn tool(
    program: &str,
    args: &[&str],
    input: &[u8],
    time: Duration,
    max_bytes: usize,
) -> Result<Output> {
    let run = process::run(program, args, input, time, max_bytes).await;
    run.map_err(|err| not_run(program, err))
}

fn not_run(program: &str, err: io::Error) -> anyhow::Error {
    match err.kind() {
        io::ErrorKind::NotFound => anyhow!("{program} is not installed"),
        _ => err.into(),
    }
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
        let error = tool("gpuishell-no-such-tool", &[], b"", WORK, 1).await;
        let error = error.unwrap_err().to_string();
        assert_eq!(error, "gpuishell-no-such-tool is not installed");
    }

    #[test]
    fn every_language_reads_but_not_the_page_direction() {
        let list = |names: &str| languages(&format!("List of available languages (3):\n{names}"));
        assert_eq!(list("eng\nfra\nosd\n").as_deref(), Some("eng+fra"));
        assert_eq!(list("osd\n"), None);
    }

    #[test]
    fn a_colour_is_the_last_pixel() {
        for side in [1, 2] {
            let mut picture = image::RgbImage::from_pixel(side, side, image::Rgb([9, 9, 9]));
            picture.put_pixel(side - 1, side - 1, image::Rgb([0x0a, 0xb0, 0xff]));
            let mut png = io::Cursor::new(Vec::new());
            picture.write_to(&mut png, ImageFormat::Png).unwrap();
            assert_eq!(read_colour(png.get_ref()).unwrap(), "#0AB0FF");
        }
    }

    /// `grim` gives `length * scale` pixels, with no part of one.
    #[test]
    fn a_point_ends_a_region_of_whole_pixels() {
        let (out_x, out_y) = (3001, -77);
        for scale in [120, 150, 160, 180, 240] {
            for at in 0..700 {
                let region = up_to(&format!("{} {} {at} {at}", out_x + at, out_y + at)).unwrap();
                let (from, size) = region.split_once(' ').unwrap();
                let (x, y) = from.split_once(',').unwrap();
                let (width, height) = size.split_once('x').unwrap();
                for (from, length, out) in [(x, width, out_x), (y, height, out_y)] {
                    let start = from.parse::<i32>().unwrap() - out;
                    let length: i32 = length.parse().unwrap();
                    assert!(start >= 0 && start + length == at + 1, "{region}");
                    assert_eq!(start * scale % 120, 0, "{region} starts in a pixel");
                    let end = start * scale / 120 + length * scale / 120;
                    let point = at * scale + 1..=(at + 1) * scale;
                    assert!(point.contains(&(end * 120)), "{at} at {scale}/120");
                }
            }
        }
        assert_eq!(up_to("1 2 3"), None);
    }

    #[test]
    fn a_user_folder_comes_from_the_user_dirs() {
        let home = Path::new("/home/tester");
        let named = |text| named_user_dir(text, "XDG_PICTURES_DIR", home);
        assert_eq!(
            named("# x\nXDG_MUSIC_DIR=\"$HOME/Music\"\nXDG_PICTURES_DIR=\"$HOME/Images\"\n"),
            Some(home.join("Images"))
        );
        assert_eq!(
            named("XDG_PICTURES_DIR=\"/data/pics\""),
            Some("/data/pics".into())
        );
        assert_eq!(named(""), None);
        let both = "XDG_PICTURES_DIR=\"$HOME/Images\"\nXDG_VIDEOS_DIR=\"$HOME/Films\"\n";
        let videos = named_user_dir(both, "XDG_VIDEOS_DIR", home);
        assert_eq!(videos, Some(home.join("Films")));
    }

    #[test]
    fn the_recorder_gets_its_area_and_the_sound() {
        let region = Area::Region("10,20 300x200".into());
        assert_eq!(
            recorder_args(&region, true, "/v/a b.mp4").join("|"),
            "-g|10,20 300x200|--pixel-format|yuv420p|--audio=@DEFAULT_MONITOR@|-f|/v/a b.mp4"
        );
        assert_eq!(
            recorder_args(&Area::Screen("DP-1".into()), false, "/v/a.mp4").join("|"),
            "-o|DP-1|--pixel-format|yuv420p|-f|/v/a.mp4"
        );
    }

    #[tokio::test]
    async fn a_recording_is_its_file_or_an_error() {
        let path = process::tests::pid_file("video");
        let record = async |script: &str| {
            let args = ["-c", script, path.to_str().unwrap()];
            let run = process::run_until("sh", &args, std::future::pending(), FINISH).await;
            recorded(run, path.clone()).map_err(|err| err.to_string())
        };
        let nothing = Err("Nothing was recorded".to_string());
        assert_eq!(record("exit 0").await, nothing);
        assert_eq!(record("kill -INT $$").await, nothing);
        assert_eq!(record("echo x > \"$0\"").await, Ok(path.clone()));

        let failed = |line: &str| Err(format!("wf-recorder failed: {line}"));
        let small = "echo x > \"$0\"; echo one >&2; echo two >&2; echo >&2; exit 1";
        assert_eq!(record(small).await, failed("two"));
        assert!(!path.exists());
        let large = "head -c 2000 /dev/zero > \"$0\"; exit 1";
        assert_eq!(record(large).await, failed("exit status: 1"));
        assert!(path.exists());
        let killed = "head -c 2000 /dev/zero > \"$0\"; echo end >&2; kill -INT $$";
        assert_eq!(record(killed).await, failed("end"));
        assert!(path.exists());
        std::fs::remove_file(path).unwrap();
    }
}
