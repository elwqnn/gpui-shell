//! Ratchet on hardcoded design values outside `ui::theme`: a file's count may
//! fall, never rise, and a file with none may not gain one. After a drop, run
//! with `TOKEN_AUDIT_UPDATE=1` to lower the baseline.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const ROOTS: &[&str] = &["crates/ui/src", "crates/app/src", "crates/story/src"];
const EXEMPT: &str = "crates/ui/src/theme/";
const BASELINE: &str = "tests/token_audit.baseline";

/// gpui spacing and sizing helpers that take a step, as in `.gap_2()`.
const HELPERS: &[&str] = &[
    "gap", "gap_x", "gap_y", "p", "px", "py", "pt", "pb", "pl", "pr", "m", "mx", "my", "mt", "mb",
    "ml", "mr", "w", "h", "size", "min_w", "min_h", "max_w", "max_h", "top", "bottom", "left",
    "right", "inset",
];
const SIZES: &[&str] = &["xs", "sm", "md", "lg", "xl", "2xl", "3xl"];

fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The numeric literal at the start of `s`, if there is one.
fn literal(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let end = s
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || c == '_' || (i == 0 && c == '-')))
        .map_or(s.len(), |(i, _)| i);
    s[..end].replace('_', "").trim_end_matches('.').parse().ok()
}

fn hardcoded_step(name: &str) -> bool {
    if let Some((base, step)) = name.rsplit_once('_') {
        let step_ok =
            step == "px" || step.ends_with("p5") || step.parse::<u32>().is_ok_and(|n| n > 0);
        if HELPERS.contains(&base) && step_ok {
            return true;
        }
        if name.starts_with("rounded_") && SIZES.contains(&step) {
            return true;
        }
        if base.starts_with("border") && step.parse::<u32>().is_ok_and(|n| n > 0) {
            return true;
        }
    }
    let sized = |prefix: &str, sizes: &[&str]| {
        name.strip_prefix(prefix)
            .is_some_and(|s| sizes.contains(&s))
    };
    sized("text_", SIZES) || sized("shadow_", &SIZES[1..6])
}

/// Every call `name(` in `line`, with what precedes it and its argument text.
fn calls(line: &str) -> impl Iterator<Item = (Option<char>, &str, &str)> {
    line.match_indices('(').filter_map(move |(open, _)| {
        let start = line[..open]
            .char_indices()
            .rev()
            .take_while(|&(_, c)| ident(c))
            .last()
            .map(|(i, _)| i)?;
        Some((
            line[..start].chars().last(),
            &line[start..open],
            &line[open + 1..],
        ))
    })
}

fn count_line(line: &str) -> usize {
    let mut n = ["IconSize::Exact(", "IconSize::Custom(", "IconSize::design("]
        .iter()
        .map(|p| line.matches(p).count())
        .sum::<usize>();
    if line.contains("const ")
        && let Some((_, value)) = line.split_once(": f32 = ")
        && literal(value).is_some_and(|v| v != 0.)
    {
        n += 1;
    }
    for (before, name, arg) in calls(line) {
        let method = before == Some('.');
        let free = !method;
        let lit = literal(arg);
        n += usize::from(match name {
            // `s` is the scaled grid of a preview miniature.
            "px" | "grid" | "s" if free => lit.is_some_and(|v| v != 0.),
            "rems" | "radius_px" if free => lit.is_some(),
            "hsla" | "rgb" | "rgba" if free => true,
            "black" | "white" | "red" | "green" | "blue" | "yellow" if free => arg.starts_with(')'),
            "from_millis" | "from_secs" | "from_secs_f32" | "from_secs_f64"
                if before == Some(':') =>
            {
                lit.is_some_and(|v| v != 0.)
            }
            "opacity" | "alpha" if method => lit.is_some_and(|v| v != 0. && v != 1.),
            _ if method => arg.starts_with(')') && hardcoded_step(name),
            _ => false,
        });
    }
    n
}

/// Counts `text` line by line, a call wrapped after its `(` joined to its
/// next line.
fn count_text(text: &str) -> usize {
    let mut lines = Vec::<String>::new();
    for line in text
        .lines()
        .take_while(|line| !line.contains("#[cfg(test)]"))
        .filter(|line| !line.trim_start().starts_with("//"))
    {
        match lines.last_mut() {
            Some(last) if last.ends_with('(') => last.push_str(line.trim()),
            _ => lines.push(line.trim_end().to_string()),
        }
    }
    lines.iter().map(|line| count_line(line)).sum()
}

fn count_file(path: &Path) -> usize {
    count_text(&std::fs::read_to_string(path).unwrap())
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn current(workspace: &Path) -> BTreeMap<String, usize> {
    let mut files = Vec::new();
    for root in ROOTS {
        walk(&workspace.join(root), &mut files);
    }
    files
        .into_iter()
        .filter_map(|path| {
            let rel = path
                .strip_prefix(workspace)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let count = count_file(&path);
            (!rel.starts_with(EXEMPT) && count > 0).then_some((rel, count))
        })
        .collect()
}

#[test]
fn hardcoded_design_values_never_grow() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace = manifest.join("../..").canonicalize().unwrap();
    let counts = current(&workspace);
    let baseline_path = manifest.join(BASELINE);

    if std::env::var_os("TOKEN_AUDIT_UPDATE").is_some() {
        const HEADER: &str = "# Hardcoded design values per file; see tests/token_audit.rs.\n\
             # Regenerate with TOKEN_AUDIT_UPDATE=1 cargo test -p ui --test token_audit\n\
             # A `# why` line right above an entry justifies it and survives regeneration.\n";
        // Keep each entry's justification line.
        let old = std::fs::read_to_string(&baseline_path).unwrap_or_default();
        let mut why = BTreeMap::new();
        let mut pending = None;
        for line in old.lines().filter(|line| !HEADER.contains(line)) {
            match line.strip_prefix("# ") {
                Some(note) => pending = Some(note.to_string()),
                None => {
                    if let (Some(note), Some((_, path))) = (pending.take(), line.split_once(' ')) {
                        why.insert(path.to_string(), note);
                    }
                }
            }
        }
        let mut out = String::from(HEADER);
        for (path, count) in &counts {
            if let Some(note) = why.get(path) {
                out += &format!("# {note}\n");
            }
            out += &format!("{count} {path}\n");
        }
        std::fs::write(&baseline_path, out).unwrap();
        return;
    }

    let baseline: BTreeMap<String, usize> = std::fs::read_to_string(&baseline_path)
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(|line| {
            let (count, path) = line.split_once(' ').unwrap();
            (path.to_string(), count.parse().unwrap())
        })
        .collect();
    let failures: Vec<String> = counts
        .iter()
        .filter_map(|(path, &count)| match baseline.get(path) {
            None => Some(format!("{path}: {count} hardcoded values in a new file")),
            Some(&was) if count > was => Some(format!("{path}: {was} -> {count}")),
            _ => None,
        })
        .collect();
    assert!(
        failures.is_empty(),
        "use a token instead:\n  {}",
        failures.join("\n  ")
    );
}

/// Stories of shell surfaces, which draw through the shell's builders only:
/// every `stories/*_states.rs` and these.
const SHELL_STORIES: &[&str] = &[
    "crates/story/src/stories/bar.rs",
    "crates/story/src/stories/shell_parts.rs",
    "crates/story/src/workbench/pages.rs",
];

/// A bar look or surface fill built by hand instead of by `BarSpec`, `Chrome`
/// or a pattern's surface builder.
const HAND_BUILT: &[&str] = &[
    "BarCtx {",
    "BarCtx::",
    "BarChip",
    "BarSegment",
    "ChipGeometry",
    "surface_for(",
    "theme.surface(",
    "().surface(",
    "surface_background",
    "element_background",
];

#[test]
fn shell_stories_use_the_shell_builders() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    walk(&workspace.join("crates/story/src"), &mut files);
    let stories: Vec<(String, String)> = files
        .into_iter()
        .filter_map(|path| {
            let rel = path.strip_prefix(&workspace).unwrap().to_string_lossy();
            let states =
                rel.starts_with("crates/story/src/stories/") && rel.ends_with("_states.rs");
            (states || SHELL_STORIES.contains(&rel.as_ref()))
                .then(|| (rel.into_owned(), std::fs::read_to_string(&path).unwrap()))
        })
        .collect();
    // The shell's usual spelling of the theme surface must stay covered.
    assert!(
        HAND_BUILT
            .iter()
            .any(|p| "cx.theme().surface(None)".contains(p))
    );
    // A moved folder would otherwise pass with nothing checked.
    assert!(
        stories.len() >= 12,
        "found only {} shell stories",
        stories.len()
    );
    let failures: Vec<String> = stories
        .iter()
        .flat_map(|(path, text)| {
            let code: Vec<&str> = text
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect();
            HAND_BUILT
                .iter()
                .filter(move |pattern| code.iter().any(|line| line.contains(*pattern)))
                .map(move |pattern| format!("{path}: {pattern}"))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "draw through BarSpec, Chrome or the pattern's surface builder:\n  {}",
        failures.join("\n  ")
    );
}

#[test]
fn the_scanner_counts_what_it_should() {
    let hits = [
        "div().gap_2()",
        "div().px_0p5()",
        "div().border_t_1()",
        "div().rounded_tl_md()",
        "div().text_sm()",
        "div().shadow_lg()",
        "size(px(12.), px(4.))",
        "rems(0.5)",
        "radius_px(6.)",
        "rgb(0xffffff)",
        "c.opacity(0.4)",
        "IconSize::Exact(9.)",
        "const LIFT: f32 = 4.0;",
        "white().opacity(0.5)",
        "black()",
        "div().bg(red())",
        "Duration::from_millis(150)",
        "Duration::from_secs_f32(0.2)",
        "div().gap(\n    px(6.),\n)",
        "size(\n    px(\n        12.,\n    ),\n    px(2.))",
        "div().w(grid(140.))",
        "div().mr(-grid(0.5))",
        "text_size(s(2.))",
    ];
    let expected = [
        1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 2, 1, 1, 1,
    ];
    for (text, want) in hits.iter().zip(expected) {
        assert_eq!(count_text(text), want, "{text}");
    }
    for miss in [
        "div().gap_0()",
        "div().w_full()",
        "div().w_1_2()",
        "px(0.)",
        "x.px(4.)",
        "c.opacity(1.)",
        "div().border_color(c)",
        "rems(size)",
        "const ZERO: f32 = 0.;",
        "transparent_black()",
        "theme.white()",
        "Duration::from_millis(0)",
        "Duration::from_millis(ms)",
        "grid(units)",
        "grid(0.)",
        "x.grid(2.)",
        "s(scale)",
        "// px(\n4.)",
    ] {
        assert_eq!(count_text(miss), 0, "{miss}");
    }
}
