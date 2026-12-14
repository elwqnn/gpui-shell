//! The theme reference's token tables against `families!`: every key they
//! name exists, with the default and range the code has, and every token but
//! the per-role, per-spring and transition tables is documented.

use std::collections::{BTreeMap, BTreeSet};

use ui::{Leaf, Tokens};

const DOC: &str = include_str!("../../../docs/src/content/docs/reference/theme.md");

/// A range; `None` is none, or an empty Range cell.
type Range = Option<(f32, f32)>;

/// Each token's default as the docs spell it, and its range.
fn tokens() -> BTreeMap<String, (String, Range)> {
    let mut all = BTreeMap::new();
    Tokens::default().visit(|key, range, leaf| {
        let value = match leaf {
            Leaf::Number(n) | Leaf::Optional(Some(n)) => n.to_string(),
            Leaf::Optional(None) => "unset".into(),
            Leaf::Bool(b) => b.to_string(),
            Leaf::Slot(slot) => format!("{slot:?}").to_lowercase(),
            Leaf::Weight(weight) => format!("{weight:?}").to_lowercase(),
        };
        all.insert(key.to_string(), (value, range));
        None
    });
    all
}

/// The backticked words of `text`.
fn ticked(text: &str) -> Vec<&str> {
    text.split('`').skip(1).step_by(2).collect()
}

fn same(doc: &str, code: &str) -> bool {
    match (doc.parse::<f32>(), code.parse::<f32>()) {
        (Ok(a), Ok(b)) => (a - b).abs() < 1e-4,
        _ => doc == code,
    }
}

fn range(text: &str) -> Range {
    let (lo, hi) = text.trim().split_once('-')?;
    Some((lo.parse().ok()?, hi.parse().ok()?))
}

#[test]
fn the_theme_reference_matches_the_tokens() {
    let tokens = tokens();
    let mut wrong = Vec::new();
    let mut found: Vec<(String, String, Option<Range>)> = Vec::new();

    for section in DOC.split("\n### ").skip(1) {
        let (heading, body) = section.split_once('\n').unwrap_or((section, ""));
        let body = body.split("\n## ").next().unwrap_or(body);
        let Some(family) = heading
            .strip_prefix("`[tokens.")
            .and_then(|h| h.strip_suffix("]`"))
        else {
            continue;
        };
        if family.contains('<') {
            continue;
        }
        let mut range_column = None;
        for row in body.lines().filter_map(|line| line.strip_prefix('|')) {
            let cells: Vec<&str> = row.split('|').map(str::trim).collect();
            if cells[0] == "Key" {
                range_column = cells.iter().position(|c| *c == "Range");
                continue;
            }
            if cells[0].starts_with('-') {
                continue;
            }
            let keys = ticked(cells[0]);
            let defaults: Vec<&str> = if cells[1].contains("unset") {
                vec!["unset"]
            } else {
                ticked(cells[1])
            };
            let doc_range = range_column.map(|i| {
                let cell = cells.get(i).copied().unwrap_or("");
                let parsed = range(cell);
                if parsed.is_none() && !cell.is_empty() {
                    wrong.push(format!("{family}.{}: range cell `{cell}`", keys[0]));
                }
                parsed
            });
            for (i, key) in keys.iter().enumerate() {
                let default = defaults.get(i).or(defaults.first()).copied().unwrap_or("");
                found.push((format!("{family}.{key}"), default.into(), doc_range));
            }
        }
    }

    let mut documented = BTreeSet::new();
    for (key, default, doc_range) in found {
        let Some((value, code_range)) = tokens.get(&key) else {
            wrong.push(format!("{key}: no such token"));
            continue;
        };
        if !same(&default, value) {
            wrong.push(format!("{key}: documented {default}, default {value}"));
        }
        if let Some(doc_range) = doc_range
            && doc_range != *code_range
        {
            wrong.push(format!(
                "{key}: documented range {doc_range:?}, code {code_range:?}"
            ));
        }
        documented.insert(key);
    }

    let skipped = [
        "roles.",
        "motion.snappy.",
        "motion.smooth.",
        "motion.bouncy.",
        "motion.transitions.",
    ];
    for key in tokens.keys() {
        if !documented.contains(key) && !skipped.iter().any(|s| key.starts_with(s)) {
            wrong.push(format!("{key}: not documented"));
        }
    }
    assert!(
        wrong.is_empty(),
        "theme.md is out of step:\n{}",
        wrong.join("\n")
    );
}
