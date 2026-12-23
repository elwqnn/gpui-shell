//! Helpers shared by the media surfaces: cover loading and home paths.

use std::path::PathBuf;

use gpui::ImageSource;

/// `http(s)` sources are fetched through the app's HTTP client; anything
/// else is a path, with `~/` expanded.
pub fn image_source(source: &str) -> ImageSource {
    if is_http(source) {
        return source.to_string().into();
    }
    expand_home(source).into()
}

pub(crate) fn is_http(source: &str) -> bool {
    source.starts_with("http://") || source.starts_with("https://")
}

/// A leading `~/` against `$HOME`; left alone when `$HOME` is unset, so the
/// path fails like any other bad path.
pub fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}
