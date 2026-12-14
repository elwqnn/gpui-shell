//! Theme repository for fetching and caching Base16 color schemes.
//!
//! Clones the schemes repository (default: tinted-theming/schemes) via `git`
//! and reads Base16 YAML files from the local clone.

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::Deserialize;
use tracing::{debug, warn};

// =============================================================================
// Base16 Scheme Types
// =============================================================================

/// A parsed Base16 color scheme.
#[derive(Debug, Clone)]
pub struct Base16Scheme {
    pub name: String,
    pub author: String,
    pub variant: String,
    pub slug: String,
    pub palette: Base16Palette,
}

/// The 16-color palette from a Base16 scheme, as the YAML schemes and Stylix's
/// `palette.json` both spell it. Values are hex strings like "#1e1e2e".
#[derive(Debug, Clone, Deserialize)]
pub struct Base16Palette {
    pub base00: String,
    pub base01: String,
    pub base02: String,
    pub base03: String,
    pub base04: String,
    pub base05: String,
    pub base06: String,
    pub base07: String,
    pub base08: String,
    pub base09: String,
    #[serde(alias = "base0A")]
    pub base0a: String,
    #[serde(alias = "base0B")]
    pub base0b: String,
    #[serde(alias = "base0C")]
    pub base0c: String,
    #[serde(alias = "base0D")]
    pub base0d: String,
    #[serde(alias = "base0E")]
    pub base0e: String,
    #[serde(alias = "base0F")]
    pub base0f: String,
}

#[derive(Deserialize)]
struct Base16Yaml {
    name: Option<String>,
    author: Option<String>,
    variant: Option<String>,
    palette: Base16Palette,
}

// =============================================================================
// Theme Providers
// =============================================================================

/// A GitHub repository that provides Base16 theme schemes.
#[derive(Debug, Clone)]
pub struct ThemeProvider {
    /// Unique identifier used as cache directory name.
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// GitHub "owner/repo".
    pub repo: &'static str,
    /// Git branch to clone.
    pub branch: &'static str,
    /// Subdirectory inside the clone containing YAML scheme files.
    pub subdirectory: &'static str,
}

/// Known theme providers.
pub const PROVIDERS: &[ThemeProvider] = &[ThemeProvider {
    id: "tinted-theming",
    name: "Tinted Theming",
    repo: "tinted-theming/schemes",
    branch: "spec-0.11",
    subdirectory: "base16",
}];

// =============================================================================
// Theme Repository
// =============================================================================

/// Repository for fetching and caching Base16 theme schemes.
///
/// Each provider gets its own shallow git clone under the cache directory.
#[derive(Debug, Clone)]
pub struct ThemeRepository {
    repo: String,
    branch: String,
    subdirectory: String,
    cache_dir: Option<PathBuf>,
}

impl ThemeRepository {
    /// Create a repository handle for the given provider.
    pub fn new(provider: &ThemeProvider) -> Self {
        let cache_dir = crate::cache::dir("themes").map(|dir| dir.join(provider.id));
        Self {
            repo: provider.repo.to_string(),
            branch: provider.branch.to_string(),
            subdirectory: provider.subdirectory.to_string(),
            cache_dir,
        }
    }

    /// Whether this provider has already been cloned locally.
    pub fn is_cached(&self) -> bool {
        self.cache_dir
            .as_ref()
            .is_some_and(|dir| dir.join(".git").exists())
    }

    /// When the clone was last fetched; `FETCH_HEAD` is rewritten by every
    /// pull, `HEAD` only exists from the clone.
    pub fn last_updated(&self) -> Option<std::time::SystemTime> {
        let git = self.cache_dir.as_ref()?.join(".git");
        ["FETCH_HEAD", "HEAD"].iter().find_map(|name| {
            fs::metadata(git.join(name))
                .and_then(|meta| meta.modified())
                .ok()
        })
    }

    /// Directory containing Base16 YAML files inside the cloned repo.
    fn schemes_dir(&self) -> Option<PathBuf> {
        Some(self.cache_dir.as_ref()?.join(&self.subdirectory))
    }

    /// Load all cached Base16 schemes from the local clone.
    pub fn load_cached(&self) -> Vec<Base16Scheme> {
        let Some(dir) = self.schemes_dir().filter(|dir| dir.exists()) else {
            return Vec::new();
        };

        let mut schemes = Vec::new();
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) => {
                warn!("Failed to read theme schemes dir: {}", e);
                return Vec::new();
            }
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "yaml") {
                match parse_scheme_file(&path) {
                    Ok(scheme) => schemes.push(scheme),
                    Err(e) => {
                        warn!("Failed to parse theme {:?}: {}", path.file_name(), e);
                    }
                }
            }
        }

        schemes.sort_by_key(|s| s.name.to_lowercase());
        debug!("Loaded {} cached Base16 schemes", schemes.len());
        schemes
    }

    /// Clone or update the schemes repository, then load all Base16 schemes.
    pub fn fetch_and_cache(&self) -> Result<Vec<Base16Scheme>> {
        let clone_url = format!("https://github.com/{}.git", self.repo);
        let cache_dir = self
            .cache_dir
            .as_ref()
            .context("No cache directory for themes")?;

        if cache_dir.join(".git").exists() {
            debug!("Updating existing theme repo clone");
            let dir = cache_dir.to_string_lossy();
            let output = crate::process::output("git", &["-C", &dir, "pull", "--ff-only"])
                .context("Failed to execute git pull")?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                warn!("git pull failed, continuing with cached data: {}", stderr);
            }
        } else {
            if let Some(parent) = cache_dir.parent() {
                fs::create_dir_all(parent)
                    .context("Failed to create theme cache parent directory")?;
            }

            debug!("Cloning theme repo: {}", clone_url);
            let output = crate::process::output(
                "git",
                &[
                    "clone",
                    "--depth",
                    "1",
                    "--branch",
                    &self.branch,
                    &clone_url,
                    &cache_dir.to_string_lossy(),
                ],
            )
            .context("Failed to execute git clone")?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                anyhow::bail!("git clone failed: {}", stderr);
            }
        }

        Ok(self.load_cached())
    }
}

// =============================================================================
// Stylix
// =============================================================================

const STYLIX_PALETTE_PATH: &str = "/etc/stylix/palette.json";

/// Stylix's flat `palette.json`: the scheme facts beside the palette.
#[derive(Deserialize)]
struct StylixMeta {
    scheme: Option<String>,
    author: Option<String>,
    slug: Option<String>,
    #[serde(flatten)]
    palette: Base16Palette,
}

/// Load the active Stylix theme from `/etc/stylix/palette.json`, if present.
pub fn load_stylix_scheme() -> Option<Base16Scheme> {
    let path = std::path::Path::new(STYLIX_PALETTE_PATH);
    if !path.exists() {
        return None;
    }

    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            warn!("Failed to read Stylix palette: {}", e);
            return None;
        }
    };

    match parse_stylix(&content) {
        Ok(scheme) => Some(scheme),
        Err(e) => {
            warn!("Failed to parse Stylix palette: {}", e);
            None
        }
    }
}

fn parse_stylix(content: &str) -> Result<Base16Scheme> {
    let meta: StylixMeta = serde_json::from_str(content)?;
    let slug = meta.slug.unwrap_or_else(|| "stylix".to_string());
    Ok(Base16Scheme {
        name: meta.scheme.unwrap_or_else(|| slug.clone()),
        author: meta.author.unwrap_or_default(),
        variant: "dark".to_string(),
        slug,
        palette: meta.palette,
    })
}

// =============================================================================
// Helpers
// =============================================================================

fn parse_scheme_file(path: &std::path::Path) -> Result<Base16Scheme> {
    let slug = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();
    parse_scheme(&fs::read_to_string(path)?, slug)
}

fn parse_scheme(content: &str, slug: String) -> Result<Base16Scheme> {
    let yaml: Base16Yaml = serde_saphyr::from_str(content)?;
    Ok(Base16Scheme {
        name: yaml.name.unwrap_or_else(|| slug.clone()),
        author: yaml.author.unwrap_or_default(),
        variant: yaml.variant.unwrap_or_else(|| "dark".to_string()),
        slug,
        palette: yaml.palette,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLOTS: [&str; 16] = [
        "00", "01", "02", "03", "04", "05", "06", "07", "08", "09", "0A", "0B", "0C", "0D", "0E",
        "0F",
    ];

    #[test]
    fn a_yaml_scheme_and_a_stylix_palette_read_the_same_slots() {
        let yaml: String = SLOTS
            .iter()
            .map(|n| format!("  base{n}: \"#0000{n}\"\n"))
            .collect();
        let yaml =
            format!("system: \"base16\"\nname: \"Mine\"\nvariant: \"light\"\npalette:\n{yaml}");
        let scheme = parse_scheme(&yaml, "mine".into()).unwrap();
        assert_eq!(
            (scheme.name.as_str(), scheme.variant.as_str()),
            ("Mine", "light")
        );

        let json: Vec<String> = SLOTS
            .iter()
            .map(|n| format!("\"base{n}\": \"#0000{n}\""))
            .collect();
        let json = format!(
            "{{{}, \"scheme\": \"Mine\", \"slug\": \"mine\"}}",
            json.join(", ")
        );
        let stylix = parse_stylix(&json).unwrap();
        assert_eq!(
            (stylix.name.as_str(), stylix.slug.as_str()),
            ("Mine", "mine")
        );

        for p in [&scheme.palette, &stylix.palette] {
            assert_eq!(p.base00, "#000000");
            assert_eq!(p.base0a, "#00000A");
            assert_eq!(p.base0f, "#00000F");
        }
    }
}
