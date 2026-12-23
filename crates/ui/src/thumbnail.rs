//! Images from paths and http(s) URLs at their drawn size, decoded off the UI
//! thread.
//!
//! Handing a path to `img()` makes gpui decode the file at full size into an
//! asset cache that is never evicted. [`ThumbnailCache`] decodes once on the
//! background executor, shrinks to the slot's device-pixel size, keeps a PNG
//! copy of a file on disk, and holds the result in a byte-bounded LRU whose
//! evictions go through `App::drop_image` so their sprite-atlas tiles are freed
//! too.
//! [`scaled`] puts it behind an `img()`.
//!
//! Other programs choose many of these images, so every read is capped and the
//! header is checked before the pixels are decoded.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, ensure};
use futures::AsyncReadExt as _;
use gpui::http_client::{AsyncBody, HttpClient};
use gpui::{
    App, DevicePixels, EntityId, Global, ImageCacheError, ImageSource, ImgResourceLoader, Pixels,
    RenderImage, Resource, Size, SvgRenderer, SvgSize, Window,
};
use image::metadata::Orientation;
use image::{DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, RgbaImage, imageops};
use usvg::roxmltree::{Document, ParsingOptions};

use crate::media::is_http;
use crate::svg_budget;

/// Default memory budget: about 300 wallpaper previews at 2x.
pub const DEFAULT_THUMBNAIL_BUDGET: usize = 32 * 1024 * 1024;

/// Loads that run at the same time, for files and for URLs: a 4K source takes
/// 33 MB while it decodes, and a slow server must not hold up the files.
const MAX_LOADS: usize = 4;

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
/// Largest response body and largest SVG.
pub const MAX_FETCH_BYTES: u64 = 16 * 1024 * 1024;

/// Decoded size that a header may declare: a 67 megapixel photo.
const MAX_FILE_PIXEL_BYTES: u64 = 256 * 1024 * 1024;
/// The same for a URL and for an image inside an SVG: 4096x4096.
const MAX_FETCH_PIXEL_BYTES: u64 = 64 * 1024 * 1024;
/// All images that an SVG draws, as each use decodes one again.
const MAX_SVG_PIXEL_BYTES: u64 = 1024 * 1024 * 1024;

/// Raster formats the cache decodes; anything else is left to the caller.
const SUPPORTED_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "webp"];

/// Bumped when the on-disk encoding changes, so old files simply miss.
const DISK_FORMAT_VERSION: u8 = 2;

/// Whether `path` names a raster format the cache can thumbnail.
pub fn is_thumbnailable(path: &Path) -> bool {
    has_extension(path, SUPPORTED_EXTENSIONS)
}

/// Whether `path` ends in one of `extensions`, case aside.
pub fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| extensions.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

/// Device-pixel box for a slot of `logical` size at `scale`.
pub fn target_size(logical: Size<Pixels>, scale: f32) -> (u32, u32) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let px = |v: Pixels| ((f32::from(v) * scale).ceil() as u32).max(1);
    (px(logical.width), px(logical.height))
}

/// Smallest size that covers `max` and keeps the source aspect ratio, never
/// upscaling, so it is sharp under both `Cover` and `Contain`.
pub fn fit_within(src: (u32, u32), max: (u32, u32)) -> (u32, u32) {
    cover((src.0.into(), src.1.into()), max, 1.)
}

fn cover((sw, sh): (f64, f64), max: (u32, u32), max_ratio: f64) -> (u32, u32) {
    let (mw, mh) = (f64::from(max.0.max(1)), f64::from(max.1.max(1)));
    if !(sw > 0. && sh > 0.) {
        return (1, 1);
    }
    // A 1x30000 strip covers no box at a sane size, so its long side has a limit.
    let longest = 4. * mw.max(mh) / sw.max(sh);
    let ratio = (mw / sw).max(mh / sh).min(longest).min(max_ratio);
    let side = |v: f64| ((v * ratio).round() as u32).max(1);
    (side(sw), side(sh))
}

/// Identity of a thumbnail in memory and on disk: a changed mtime or size is
/// a different thumbnail.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ThumbnailKey {
    /// A file, or an http(s) URL.
    pub path: PathBuf,
    /// The source's mtime as the caller last saw it. `None` is resolved on
    /// the background thread for the disk name, but the memory entry then
    /// never notices the file changing.
    pub mtime: Option<SystemTime>,
    /// Device-pixel box to cover; see [`target_size`].
    pub size: (u32, u32),
}

impl ThumbnailKey {
    pub fn new(path: impl Into<PathBuf>, mtime: Option<SystemTime>, size: (u32, u32)) -> Self {
        Self {
            path: path.into(),
            mtime,
            size,
        }
    }

    fn url(&self) -> Option<&str> {
        self.path.to_str().filter(|path| is_http(path))
    }

    /// Whether the slot is that of an icon, up to one in a dock at 3x.
    fn is_icon(&self) -> bool {
        self.size.0 == self.size.1 && self.size.0 <= 128
    }

    /// File name under the disk cache directory.
    pub fn file_name(&self) -> String {
        format!("{:016x}.png", self.hash())
    }

    // FNV-1a: stable across builds, unlike `DefaultHasher`.
    fn hash(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut feed = |bytes: &[u8]| {
            for byte in bytes {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
        };
        feed(&[DISK_FORMAT_VERSION]);
        feed(self.path.as_os_str().as_encoded_bytes());
        // Separator so a path suffix cannot collide with the numbers below.
        feed(&[0]);
        let nanos = self
            .mtime
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        feed(&nanos.to_le_bytes());
        feed(&self.size.0.to_le_bytes());
        feed(&self.size.1.to_le_bytes());
        hash
    }
}

pub fn cached_image(
    path: &Path,
    mtime: Option<SystemTime>,
    slot: Size<Pixels>,
    owner: EntityId,
    scale: f32,
    cx: &App,
) -> Option<Arc<RenderImage>> {
    let cache = ThumbnailCache::global(cx)?;
    let key = ThumbnailKey::new(path.to_path_buf(), mtime, target_size(slot, scale));
    match cache.get(&key, owner, cx) {
        Thumbnail::Ready(image) => Some(image),
        Thumbnail::Loading | Thumbnail::Failed => None,
    }
}

/// `source` for an `img()` that draws in `slot`: a path or URL goes through
/// the [`ThumbnailCache`], anything else stays as it is. Without a cache (the
/// story app) gpui loads it.
pub fn scaled(source: impl Into<ImageSource>, slot: Size<Pixels>) -> ImageSource {
    let resource = match source.into() {
        ImageSource::Resource(resource) => resource,
        source => return source,
    };
    let path = match &resource {
        Resource::Path(path) => path.to_path_buf(),
        Resource::Uri(uri) if is_http(uri) => PathBuf::from(uri.as_ref()),
        Resource::Uri(_) => return (|_: &mut Window, _: &mut App| Some(Err(failed()))).into(),
        Resource::Embedded(_) => return ImageSource::Resource(resource),
    };
    (move |window: &mut Window, cx: &mut App| {
        let Some(cache) = ThumbnailCache::global(cx) else {
            return window.use_asset::<ImgResourceLoader>(&resource, cx);
        };
        let size = target_size(slot, window.scale_factor());
        let key = ThumbnailKey::new(path.clone(), None, size);
        match cache.get(&key, window.current_view(), cx) {
            Thumbnail::Loading => None,
            Thumbnail::Ready(image) => Some(Ok(image)),
            Thumbnail::Failed => Some(Err(failed())),
        }
    })
    .into()
}

fn failed() -> ImageCacheError {
    ImageCacheError::Asset("no thumbnail".into())
}

/// What a row should draw this frame.
#[derive(Clone)]
pub enum Thumbnail {
    /// Not ready yet; draw a placeholder. The owner is notified when it lands.
    Loading,
    Ready(Arc<RenderImage>),
    /// Could not be decoded; draw the caller's fallback.
    Failed,
}

enum Slot {
    Loading(Vec<EntityId>),
    Ready {
        image: Arc<RenderImage>,
        bytes: usize,
        last_used: u64,
    },
    Failed,
}

struct State {
    entries: HashMap<ThumbnailKey, Slot>,
    budget: usize,
    bytes: usize,
    tick: u64,
    disk_dir: Option<PathBuf>,
    /// Requested by the frame that draws now, in its order.
    frame: Vec<ThumbnailKey>,
    /// Waiting for one of the [`MAX_LOADS`] places, the last one goes first.
    queue: Vec<ThumbnailKey>,
    /// Running loads of files and of URLs.
    loads: [usize; 2],
}

impl State {
    /// The newest frame goes first, as it is still on screen, from its top.
    fn queue_frame(&mut self) {
        self.queue.extend(self.frame.drain(..).rev());
    }

    fn next_load(&mut self) -> Option<ThumbnailKey> {
        let loads = self.loads;
        let free = |key: &ThumbnailKey| loads[usize::from(key.url().is_some())] < MAX_LOADS;
        let key = self.queue.remove(self.queue.iter().rposition(free)?);
        self.loads[usize::from(key.url().is_some())] += 1;
        Some(key)
    }

    /// Ready entries to drop so `bytes` fits the budget, the least recently used
    /// first. Icons go after the previews, as an idle dock is the oldest entry,
    /// but only while they leave half the budget for a page of previews.
    fn evict(&mut self, keep: &ThumbnailKey) -> Vec<Arc<RenderImage>> {
        let mut evicted = Vec::new();
        while self.bytes > self.budget {
            let icons: usize = self
                .entries
                .iter()
                .map(|(key, slot)| match slot {
                    Slot::Ready { bytes, .. } if key.is_icon() => *bytes,
                    _ => 0,
                })
                .sum();
            let icons_first = icons > self.budget / 2;
            let oldest = self
                .entries
                .iter()
                .filter(|(key, _)| *key != keep)
                .filter_map(|(key, slot)| match slot {
                    Slot::Ready { last_used, .. } => {
                        Some(((key.is_icon() != icons_first, *last_used), key))
                    }
                    _ => None,
                })
                .min_by_key(|(order, _)| *order)
                .map(|(_, key)| key.clone());
            let Some(key) = oldest else { break };
            if let Some(Slot::Ready { image, bytes, .. }) = self.entries.remove(&key) {
                self.bytes -= bytes;
                evicted.push(image);
            }
        }
        evicted
    }
}

/// Process-wide, byte-bounded LRU of downscaled images. Clones share state.
#[derive(Clone)]
pub struct ThumbnailCache(Rc<RefCell<State>>);

impl Global for ThumbnailCache {}

impl ThumbnailCache {
    pub fn new(budget_bytes: usize, disk_dir: Option<PathBuf>) -> Self {
        Self(Rc::new(RefCell::new(State {
            entries: HashMap::new(),
            budget: budget_bytes,
            bytes: 0,
            tick: 0,
            disk_dir,
            frame: Vec::new(),
            queue: Vec::new(),
            loads: [0; 2],
        })))
    }

    /// Install the shared cache with the default budget and disk location.
    /// `disk_dir` comes from the app, so the cache dir follows one rule (`services::cache`).
    pub fn init(cx: &mut App, disk_dir: Option<PathBuf>) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::new(DEFAULT_THUMBNAIL_BUDGET, disk_dir));
        }
    }

    pub fn global(cx: &App) -> Option<Self> {
        cx.try_global::<Self>().cloned()
    }

    /// The thumbnail for `key`, starting a background load on a miss.
    /// `owner` is notified when the load finishes.
    pub fn get(&self, key: &ThumbnailKey, owner: EntityId, cx: &App) -> Thumbnail {
        let first_of_frame = {
            let mut state = self.0.borrow_mut();
            state.tick += 1;
            let tick = state.tick;
            match state.entries.get_mut(key) {
                Some(Slot::Ready {
                    image, last_used, ..
                }) => {
                    *last_used = tick;
                    return Thumbnail::Ready(image.clone());
                }
                Some(Slot::Failed) => return Thumbnail::Failed,
                Some(Slot::Loading(owners)) => {
                    if !owners.contains(&owner) {
                        owners.push(owner);
                    }
                    return Thumbnail::Loading;
                }
                None => {}
            }
            state
                .entries
                .insert(key.clone(), Slot::Loading(vec![owner]));
            state.frame.push(key.clone());
            state.frame.len() == 1
        };
        if first_of_frame {
            let this = self.clone();
            cx.spawn(async move |cx| {
                this.0.borrow_mut().queue_frame();
                cx.update(|cx| this.start_loads(cx));
            })
            .detach();
        }
        Thumbnail::Loading
    }

    fn start_loads(&self, cx: &App) {
        loop {
            let (key, disk_dir) = {
                let mut state = self.0.borrow_mut();
                let Some(key) = state.next_load() else {
                    return;
                };
                (key, state.disk_dir.clone())
            };
            let job = cx.background_executor().spawn(load_thumbnail(
                key.clone(),
                disk_dir,
                cx.svg_renderer(),
                cx.http_client(),
            ));
            let this = self.clone();
            cx.spawn(async move |cx| {
                let image = job
                    .await
                    .map(|buffer| Arc::new(RenderImage::new(vec![Frame::new(buffer)])));
                cx.update(|cx| {
                    this.finish(key, image, cx);
                    this.start_loads(cx);
                });
            })
            .detach();
        }
    }

    fn finish(&self, key: ThumbnailKey, image: Option<Arc<RenderImage>>, cx: &mut App) {
        let (owners, evicted) = {
            let mut state = self.0.borrow_mut();
            state.loads[usize::from(key.url().is_some())] -= 1;
            let slot = match image {
                Some(image) => {
                    let dims = image.size(0);
                    let bytes = dims.width.0.max(0) as usize * dims.height.0.max(0) as usize * 4;
                    state.bytes += bytes;
                    state.tick += 1;
                    Slot::Ready {
                        image,
                        bytes,
                        last_used: state.tick,
                    }
                }
                None => Slot::Failed,
            };
            let owners = match state.entries.insert(key.clone(), slot) {
                Some(Slot::Loading(owners)) => owners,
                _ => Vec::new(),
            };
            (owners, state.evict(&key))
        };

        // Dropping the Arc alone leaves the atlas tile behind.
        for image in evicted {
            cx.drop_image(image, None);
        }
        for owner in owners {
            cx.notify(owner);
        }
    }
}

/// Disk hit or fresh decode, as BGRA ready for `RenderImage`.
async fn load_thumbnail(
    mut key: ThumbnailKey,
    disk_dir: Option<PathBuf>,
    svg: SvgRenderer,
    http: Arc<dyn HttpClient>,
) -> Option<RgbaImage> {
    if key.mtime.is_none() {
        key.mtime = std::fs::metadata(&key.path).and_then(|m| m.modified()).ok();
    }
    // A URL has no mtime: its copy would outlive a change behind it.
    let cached = disk_dir
        .filter(|_| key.url().is_none())
        .map(|dir| dir.join(key.file_name()));

    let from_disk = cached.as_deref().and_then(|file| {
        let image = ImageReader::open(file).ok()?.decode();
        match image {
            Ok(image) => Some(image.into_rgba8()),
            Err(err) => {
                tracing::debug!("thumbnail cache entry {} unreadable: {err}", file.display());
                None
            }
        }
    });

    let mut rgba = match from_disk {
        Some(rgba) => rgba,
        None => {
            let fresh = match key.url() {
                Some(url) => fetch(url, &*http)
                    .await
                    .and_then(|bytes| decode(&bytes, key.size, MAX_FETCH_PIXEL_BYTES, None)),
                None => read_file(&key.path)
                    .and_then(|bytes| decode(&bytes, key.size, MAX_FILE_PIXEL_BYTES, Some(&svg))),
            };
            let rgba = fresh
                .inspect_err(|err| tracing::debug!("thumbnail {}: {err:#}", key.path.display()))
                .ok()?;
            if let Some(file) = cached.as_deref() {
                write_disk_entry(file, &rgba);
            }
            rgba
        }
    };
    swap_red_blue(&mut rgba);
    Some(rgba)
}

fn swap_red_blue(image: &mut RgbaImage) {
    for pixel in image.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
}

async fn fetch(url: &str, http: &dyn HttpClient) -> anyhow::Result<Vec<u8>> {
    let response = http.get(url, AsyncBody::empty(), true).await?;
    ensure!(response.status().is_success(), "{}", response.status());
    let mut bytes = Vec::new();
    let mut body = response.into_body().take(MAX_FETCH_BYTES + 1);
    body.read_to_end(&mut bytes).await?;
    ensure!(bytes.len() as u64 <= MAX_FETCH_BYTES, "body too large");
    Ok(bytes)
}

fn read_file(path: &Path) -> anyhow::Result<Vec<u8>> {
    // O_NONBLOCK: a FIFO cannot block the open.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(0o4000)
        .open(path)?;
    ensure!(file.metadata()?.is_file(), "not a file");
    let mut bytes = Vec::new();
    Read::take(file, MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_FILE_BYTES, "file too large");
    Ok(bytes)
}

/// `max_bytes` caps the pixels that the header declares. Bytes in no raster
/// format are an SVG if there is a renderer for it.
fn decode(
    bytes: &[u8],
    max: (u32, u32),
    max_bytes: u64,
    svg: Option<&SvgRenderer>,
) -> anyhow::Result<RgbaImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    if reader.format().is_none() {
        return render_svg(bytes, max, svg.context("unknown image format")?);
    }
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(max_bytes);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    let size = decoder.total_bytes().max(rgba_bytes(w, h));
    ensure!(size <= max_bytes, "{w}x{h} pixels are too many");
    let orientation = decoder.orientation()?;
    let image = DynamicImage::from_decoder(decoder)?;

    // Turned after the shrink, so a large photo is not in memory twice.
    let max = match orientation {
        Orientation::Rotate90
        | Orientation::Rotate270
        | Orientation::Rotate90FlipH
        | Orientation::Rotate270FlipH => (max.1, max.0),
        _ => max,
    };
    let mut image = DynamicImage::from(shrink(image, fit_within((w, h), max)));
    image.apply_orientation(orientation);
    Ok(image.into_rgba8())
}

fn rgba_bytes(width: u32, height: u32) -> u64 {
    (u64::from(width) * u64::from(height)).saturating_mul(4)
}

fn shrink(image: DynamicImage, (w, h): (u32, u32)) -> RgbaImage {
    if (w, h) == (image.width(), image.height()) {
        return image.into_rgba8();
    }
    if !image.color().has_alpha() {
        return image.thumbnail_exact(w, h).into_rgba8();
    }
    // Averaged as straight alpha, the black of clear pixels darkens the edges.
    let mut full = image.into_rgba8();
    map_colors(&mut full, |c, a| (c * a + 127) / 255);
    let mut small = imageops::thumbnail(&full, w, h);
    map_colors(&mut small, |c, a| (c * 255 + a / 2) / a.max(1));
    small
}

fn map_colors(image: &mut RgbaImage, map: impl Fn(u32, u32) -> u32) {
    for [colors @ .., alpha] in image.as_chunks_mut::<4>().0 {
        for color in colors {
            *color = map((*color).into(), (*alpha).into()).min(255) as u8;
        }
    }
}

fn render_svg(bytes: &[u8], max: (u32, u32), svg: &SvgRenderer) -> anyhow::Result<RgbaImage> {
    check_svg(bytes)?;
    let parsed = svg.parse_svg(bytes)?;
    let size = parsed.intrinsic_size();
    let (w, h) = cover((size.width.into(), size.height.into()), max, f64::INFINITY);
    let size = gpui::size(DevicePixels(w as i32), DevicePixels(h as i32));
    let image = svg.render_parsed(&parsed, SvgSize::ExactSize(size))?;
    let (size, pixels) = (image.size(0), image.as_bytes(0).unwrap_or_default());
    let mut rgba = RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, pixels.to_vec())
        .context("empty SVG")?;
    swap_red_blue(&mut rgba);
    Ok(rgba)
}

/// gpui's renderer inflates a compressed SVG, decodes the images inside it and
/// draws each node with no limit.
fn check_svg(bytes: &[u8]) -> anyhow::Result<()> {
    ensure!(bytes.len() as u64 <= MAX_FETCH_BYTES, "SVG too large");
    ensure!(!bytes.starts_with(&[0x1f, 0x8b]), "compressed SVG");
    let options = ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let xml = Document::parse_with_options(std::str::from_utf8(bytes)?, options)?;
    let images = svg_budget::check(&xml)?;
    let max_bytes = MAX_FETCH_PIXEL_BYTES.min(MAX_SVG_PIXEL_BYTES / images.max(1));

    let refused = AtomicBool::new(false);
    let resolve = usvg::ImageHrefResolver::default_data_resolver();
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|mime, data, options, resolvers| {
                // An SVG in an SVG would need the same checks again.
                let image = image::guess_format(&data)
                    .is_ok()
                    .then(|| resolve(mime, data, options, resolvers))
                    .flatten();
                let allowed = match &image {
                    Some(
                        usvg::ImageKind::JPEG(data)
                        | usvg::ImageKind::PNG(data)
                        | usvg::ImageKind::GIF(data)
                        | usvg::ImageKind::WEBP(data),
                    ) => ImageReader::new(Cursor::new(data.as_slice()))
                        .with_guessed_format()
                        .is_ok_and(|reader| {
                            reader
                                .into_dimensions()
                                .is_ok_and(|(w, h)| rgba_bytes(w, h) <= max_bytes)
                        }),
                    Some(usvg::ImageKind::SVG(_)) | None => false,
                };
                refused.fetch_or(!allowed, Ordering::Relaxed);
                image
            }),
            resolve_string: Box::new(|_, _, _| None),
        },
        ..Default::default()
    };
    usvg::Tree::from_xmltree(&xml, &usvg::Options::default(), &resolvers)?;
    ensure!(!refused.load(Ordering::Relaxed), "SVG with a refused image");
    Ok(())
}

fn write_disk_entry(file: &Path, rgba: &RgbaImage) {
    let Some(dir) = file.parent() else { return };
    let mut png = Vec::new();
    let result = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(image::ImageError::IoError)
        .and_then(|()| rgba.write_to(&mut Cursor::new(&mut png), ImageFormat::Png))
        .and_then(|()| {
            // Rename so a reader never sees a half-written file.
            let tmp = file.with_extension("png.tmp");
            std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp)
                .and_then(|mut out| out.write_all(&png))
                .and_then(|()| std::fs::rename(&tmp, file))
                .map_err(image::ImageError::IoError)
        });
    if let Err(err) = result {
        tracing::warn!("thumbnail: cannot write {}: {err}", file.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::AppContext as _;
    use std::time::Duration;

    fn key(mtime_secs: u64, size: (u32, u32)) -> ThumbnailKey {
        ThumbnailKey {
            path: PathBuf::from("/walls/forest.jpg"),
            mtime: Some(UNIX_EPOCH + Duration::from_secs(mtime_secs)),
            size,
        }
    }

    #[test]
    fn disk_entries_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("gpuishell-thumbs-{}", std::process::id()));
        let file = dir.join("t.png");
        write_disk_entry(&file, &RgbaImage::new(1, 1));
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&file)), (0o700, 0o600));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn file_name_is_stable_and_png() {
        let name = key(100, (80, 56)).file_name();
        assert_eq!(name, key(100, (80, 56)).file_name());
        assert!(name.ends_with(".png"));
        assert_eq!(name.len(), 16 + ".png".len());
    }

    #[test]
    fn changed_mtime_misses() {
        assert_ne!(
            key(100, (80, 56)).file_name(),
            key(101, (80, 56)).file_name()
        );
    }

    #[test]
    fn changed_size_or_path_misses() {
        assert_ne!(
            key(100, (80, 56)).file_name(),
            key(100, (40, 28)).file_name()
        );
        let mut other = key(100, (80, 56));
        other.path = PathBuf::from("/walls/forest.png");
        assert_ne!(other.file_name(), key(100, (80, 56)).file_name());
    }

    #[test]
    fn fit_covers_the_slot() {
        assert_eq!(fit_within((3888, 2187), (80, 56)), (100, 56));
        assert_eq!(fit_within((1000, 2000), (80, 56)), (80, 160));
        assert_eq!(fit_within((512, 512), (56, 56)), (56, 56));
    }

    #[test]
    fn fit_never_upscales_and_bounds_a_strip() {
        assert_eq!(fit_within((32, 32), (56, 56)), (32, 32));
        assert_eq!(fit_within((40, 400), (56, 56)), (22, 224));
        assert_eq!(fit_within((0, 10), (56, 56)), (1, 1));
        assert_eq!(fit_within((1, 30_000), (56, 56)), (1, 224));
        assert_eq!(cover((1., 1e30), (56, 56), f64::INFINITY), (1, 224));
    }

    #[test]
    fn target_size_applies_scale() {
        let slot = gpui::size(gpui::px(40.), gpui::px(28.));
        assert_eq!(target_size(slot, 2.0), (80, 56));
        assert_eq!(target_size(slot, 1.5), (60, 42));
        assert_eq!(target_size(slot, 0.0), (40, 28));
    }

    #[test]
    fn evicts_least_recently_used_over_budget() {
        let image = || Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(4, 4))]));
        let cache = ThumbnailCache::new(2 * 64, None);
        let mut state = cache.0.borrow_mut();
        for (name, last_used) in [("a", 3), ("b", 1), ("c", 2)] {
            state.entries.insert(
                ThumbnailKey::new(name, None, (4, 4)),
                Slot::Ready {
                    image: image(),
                    bytes: 64,
                    last_used,
                },
            );
            state.bytes += 64;
        }
        let keep = ThumbnailKey::new("c", None, (4, 4));
        assert_eq!(state.evict(&keep).len(), 1);
        assert_eq!(state.bytes, 128);
        assert!(
            !state
                .entries
                .contains_key(&ThumbnailKey::new("b", None, (4, 4)))
        );
        assert!(state.entries.contains_key(&keep));
    }

    #[test]
    fn an_idle_icon_outlives_the_previews_within_half_the_budget() {
        let cache = ThumbnailCache::new(1000, None);
        let mut state = cache.0.borrow_mut();
        let mut insert = |key: &ThumbnailKey, bytes: usize, last_used: u64| {
            let image = Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(1, 1))]));
            let slot = Slot::Ready {
                image,
                bytes,
                last_used,
            };
            state.entries.insert(key.clone(), slot);
            state.bytes += bytes;
            state.evict(key);
            assert!(state.bytes <= 1000);
            let mut left: Vec<_> = state.entries.keys().map(|key| key.path.clone()).collect();
            left.sort();
            left
        };
        let icon = |name: &str| ThumbnailKey::new(name, None, (40, 40));
        let preview = |name: &str| ThumbnailKey::new(name, None, (160, 90));
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        insert(&icon("dock"), 100, 0);
        insert(&preview("a"), 500, 1);
        assert_eq!(insert(&preview("b"), 500, 2), paths(&["b", "dock"]));
        assert_eq!(insert(&icon("cover"), 401, 3), paths(&["b", "cover"]));
    }

    #[test]
    fn loads_are_capped_and_go_down_the_newest_frame_first() {
        let cache = ThumbnailCache::new(0, None);
        let mut state = cache.0.borrow_mut();
        let requests: Vec<_> = (0..MAX_LOADS as u64 + 2).map(|n| key(n, (1, 1))).collect();
        let (old, new) = requests.split_at(MAX_LOADS);
        for frame in [old, new] {
            state.frame = frame.to_vec();
            state.queue_frame();
        }
        let loads: Vec<_> = std::iter::from_fn(|| state.next_load()).collect();
        assert_eq!(loads, [new, &old[..2]].concat());
        assert_eq!((state.loads, state.queue.len()), ([MAX_LOADS, 0], 2));
        let url = ThumbnailKey::new("http://test/a.png", None, (1, 1));
        state.queue.insert(0, url.clone());
        assert_eq!(state.next_load(), Some(url));
        assert!(state.next_load().is_none());
        state.loads[0] -= 1;
        assert!(state.next_load().is_some());
    }

    #[test]
    fn extensions_are_case_insensitive() {
        assert!(is_thumbnailable(Path::new("/a/b.JPG")));
        assert!(is_thumbnailable(Path::new("/a/b.webp")));
        assert!(!is_thumbnailable(Path::new("/a/b.svg")));
        assert!(!is_thumbnailable(Path::new("/a/b")));
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        RgbaImage::from_pixel(width, height, image::Rgba([200, 40, 20, 255]))
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    /// One pixel, under a header that declares `side` x `side`.
    fn gif_header(side: u16) -> Vec<u8> {
        let mut out = Vec::new();
        RgbaImage::new(1, 1)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Gif)
            .unwrap();
        let side = side.to_le_bytes();
        out[6..10].copy_from_slice(&[side, side].concat());
        out
    }

    fn load(cx: &mut gpui::TestAppContext, path: impl Into<PathBuf>, side: u32) -> Thumbnail {
        load_with(cx, None, path, side)
    }

    fn load_with(
        cx: &mut gpui::TestAppContext,
        disk_dir: Option<PathBuf>,
        path: impl Into<PathBuf>,
        side: u32,
    ) -> Thumbnail {
        let cache = ThumbnailCache::new(1 << 20, disk_dir);
        let key = ThumbnailKey::new(path, None, (side, side));
        let owner = cx.new(|_| ()).entity_id();
        cx.update(|cx| cache.get(&key, owner, cx));
        cx.run_until_parked();
        cx.update(|cx| cache.get(&key, owner, cx))
    }

    fn load_bytes(cx: &mut gpui::TestAppContext, name: &str, bytes: &[u8], side: u32) -> Thumbnail {
        let path = std::env::temp_dir().join(format!("gpuishell-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let thumbnail = load(cx, path.clone(), side);
        std::fs::remove_file(path).unwrap();
        thumbnail
    }

    fn side(thumbnail: Thumbnail) -> Option<(i32, i32)> {
        match thumbnail {
            Thumbnail::Ready(image) => Some((image.size(0).width.0, image.size(0).height.0)),
            Thumbnail::Loading => panic!("still loading"),
            Thumbnail::Failed => None,
        }
    }

    #[gpui::test]
    fn an_svg_is_drawn_at_the_slot_size(cx: &mut gpui::TestAppContext) {
        let svg = |side: u32| {
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}"><rect width="{side}" height="{side}" fill="#c82814"/></svg>"##
            )
        };
        let Thumbnail::Ready(image) = load_bytes(cx, "big.svg", svg(1024).as_bytes(), 40) else {
            panic!("no image");
        };
        assert_eq!(
            image.size(0),
            gpui::size(DevicePixels(40), DevicePixels(40))
        );
        assert_eq!(image.as_bytes(0).unwrap()[..4], [0x14, 0x28, 0xc8, 0xff]);
        let small = load_bytes(cx, "small.svg", svg(8).as_bytes(), 40);
        assert_eq!(side(small), Some((40, 40)));
    }

    #[gpui::test]
    fn an_image_too_large_in_its_header_is_refused(cx: &mut gpui::TestAppContext) {
        let huge = gif_header(60_000);
        assert_eq!(side(load_bytes(cx, "huge.png", &huge, 40)), None);
        let error = decode(&huge, (40, 40), MAX_FILE_PIXEL_BYTES, None).unwrap_err();
        assert_eq!(error.to_string(), "60000x60000 pixels are too many");
        let mut gray = Vec::new();
        DynamicImage::new_luma_a8(10, 10)
            .write_to(&mut Cursor::new(&mut gray), ImageFormat::Png)
            .unwrap();
        assert!(decode(&gray, (40, 40), 400, None).is_ok());
        assert!(decode(&gray, (40, 40), 399, None).is_err());

        let svg = |kind: &str, image: &[u8]| {
            let data: String = image.iter().map(|byte| format!("%{byte:02x}")).collect();
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><image width="9" height="9" href="data:image/{kind},{data}"/></svg>"#
            )
        };
        assert!(check_svg(svg("png", &png(9, 9)).as_bytes()).is_ok());
        let many = svg("png", &png(1000, 1000));
        let start = many.find("<image").unwrap();
        let uses = |n| {
            let uses = r##"<use href="#i"/>"##.repeat(n);
            let image = many[start..].replace("<image", r#"<image id="i""#);
            format!("{}{uses}{image}", &many[..start])
        };
        assert!(check_svg(uses(200).as_bytes()).is_ok());
        assert!(check_svg(uses(300).as_bytes()).is_err());
        assert!(check_svg(svg("gif", &huge).as_bytes()).is_err());
        assert!(check_svg(svg("svg+xml", svg("png", &png(9, 9)).as_bytes()).as_bytes()).is_err());
        assert!(check_svg(&[0x1f, 0x8b, 8]).is_err());
    }

    #[test]
    fn a_photo_is_turned_upright() {
        use image::ImageEncoder as _;
        let photo = RgbaImage::from_fn(80, 40, |x, _| match x < 40 {
            true => image::Rgba([255, 0, 0, 255]),
            false => image::Rgba([0, 0, 255, 255]),
        });
        // One TIFF entry: orientation (0x0112), a short, is 6.
        let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let mut jpeg = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut jpeg);
        encoder.set_exif_metadata(exif.to_vec()).unwrap();
        encoder
            .encode_image(&DynamicImage::from(photo).into_rgb8())
            .unwrap();
        let upright = decode(&jpeg, (20, 30), MAX_FETCH_PIXEL_BYTES, None).unwrap();
        assert_eq!(upright.dimensions(), (20, 40));
        assert!(upright[(10, 5)].0[0] > 200 && upright[(10, 35)].0[2] > 200);
    }

    #[gpui::test]
    fn only_regular_files_are_read(cx: &mut gpui::TestAppContext) {
        assert_eq!(side(load(cx, "/dev/zero", 40)), None);
        assert_eq!(side(load(cx, "/", 40)), None);
        assert_eq!(side(load(cx, "ftp://test.example/a.png", 40)), None);
    }

    #[gpui::test]
    fn a_url_is_fetched_at_the_slot_size(cx: &mut gpui::TestAppContext) {
        use gpui::http_client::{FakeHttpClient, Response};
        let client = FakeHttpClient::create(|request| async move {
            let (status, body) = match request.uri().path() {
                "/cover.png" => (200, png(640, 640)),
                "/huge.png" => (200, gif_header(5000)),
                "/long" => (200, vec![0; MAX_FETCH_BYTES as usize + 1]),
                "/cover.svg" => (
                    200,
                    br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#.to_vec(),
                ),
                _ => (404, png(640, 640)),
            };
            Ok(Response::builder().status(status).body(body.into())?)
        });
        cx.update(|cx| cx.set_http_client(client));
        let mut get = |path: &str| side(load(cx, format!("http://test.example{path}"), 40));
        assert_eq!(get("/cover.png"), Some((40, 40)));
        for refused in ["/huge.png", "/long", "/cover.svg", "/missing.png"] {
            assert_eq!(get(refused), None, "{refused}");
        }
    }

    #[gpui::test]
    fn a_url_is_not_kept_on_disk(cx: &mut gpui::TestAppContext) {
        use gpui::http_client::{FakeHttpClient, Response};
        let side_now = Arc::new(std::sync::atomic::AtomicU32::new(8));
        let next = side_now.clone();
        cx.update(|cx| {
            cx.set_http_client(FakeHttpClient::create(move |_| {
                let side = next.fetch_add(1, Ordering::Relaxed);
                async move { Ok(Response::new(png(side, side).into())) }
            }))
        });
        let dir = std::env::temp_dir().join(format!("gpuishell-urls-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut get = || {
            side(load_with(
                cx,
                Some(dir.clone()),
                "http://test.example/now",
                40,
            ))
        };
        assert_eq!((get(), get()), (Some((8, 8)), Some((9, 9))));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn clear_pixels_do_not_darken_an_edge() {
        let image = RgbaImage::from_fn(4, 4, |x, _| match x {
            0 => image::Rgba([200, 40, 20, 255]),
            _ => image::Rgba([0; 4]),
        });
        let edge = shrink(DynamicImage::ImageRgba8(image), (1, 1))[(0, 0)].0;
        assert!(edge[0].abs_diff(200) <= 2 && edge[3] == 64, "{edge:?}");
    }
}
