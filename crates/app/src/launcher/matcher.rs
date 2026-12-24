//! Ranking shared by every module that leaves matching to the launcher.

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;

use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str, chars};

use super::content::{Item, Section};

/// The most a used item gains: half a matched letter, so it only settles
/// matches of about the same quality.
pub const USED_BONUS: u32 = 8;

/// What a title that is the search gains: more than any match can score.
const EQUAL: u32 = 1 << 24;

pub struct Ranked {
    pub index: usize,
    pub score: u32,
    pub highlights: Vec<usize>,
    pub detail_highlights: Vec<usize>,
}

impl Ranked {
    fn plain(index: usize) -> Self {
        Self {
            index,
            score: 0,
            highlights: Vec::new(),
            detail_highlights: Vec::new(),
        }
    }
}

/// What the matcher reads of a row.
struct Text<'a> {
    title: Cow<'a, str>,
    subtitle: Cow<'a, str>,
    keywords: Option<&'a str>,
    bonus: u32,
}

impl<'a> From<&'a Item> for Text<'a> {
    fn from(item: &'a Item) -> Self {
        Self {
            title: Cow::Borrowed(&item.title),
            subtitle: Cow::Borrowed(item.subtitle.as_deref().unwrap_or_default()),
            keywords: item.keywords.as_deref(),
            bonus: item.bonus,
        }
    }
}

impl<'a> From<&'a Path> for Text<'a> {
    fn from(path: &'a Path) -> Self {
        Self {
            title: path.file_name().unwrap_or_default().to_string_lossy(),
            subtitle: path.to_string_lossy(),
            keywords: None,
            bonus: 0,
        }
    }
}

pub struct Ranker {
    /// See [`List::by_name`](super::content::List::by_name).
    pub by_name: bool,
    matcher: Matcher,
    buf: Vec<char>,
    indices: Vec<u32>,
}

impl Default for Ranker {
    fn default() -> Self {
        Self {
            by_name: false,
            matcher: Matcher::new(Config::DEFAULT),
            buf: Vec::new(),
            indices: Vec::new(),
        }
    }
}

impl Ranker {
    /// The matching rows of each section, as `(section, rows)`. `by_score`
    /// puts the section with the best row first; ties keep the given order.
    pub fn rank_sections(
        &mut self,
        query: &str,
        sections: &[Section],
        filtering: bool,
        by_score: bool,
    ) -> Vec<(usize, Vec<Ranked>)> {
        let mut ranked: Vec<_> = sections
            .iter()
            .enumerate()
            .map(|(ix, section)| {
                let rows = if filtering && !section.exact {
                    self.rank(query, &section.items)
                } else {
                    (0..section.items.len()).map(Ranked::plain).collect()
                };
                (ix, rows)
            })
            .collect();
        if by_score || self.by_name {
            ranked.sort_by_key(|(ix, rows)| {
                std::cmp::Reverse(section_score(&sections[*ix], rows.first()))
            });
        }
        ranked
    }

    /// Matching items, best first; ties keep the module's order. A title that
    /// is the query leads. The title also matches by the starts of its words, the subtitle and keywords only
    /// as written.
    pub fn rank(&mut self, query: &str, items: &[Item]) -> Vec<Ranked> {
        self.rank_texts(query, items.iter().map(Text::from))
    }

    /// [`Self::rank`] for files, with the name as the title and the path as the
    /// subtitle. A match of the name beats each match of the path.
    pub fn rank_paths<'a>(
        &mut self,
        query: &str,
        paths: impl Iterator<Item = &'a Path>,
    ) -> Vec<Ranked> {
        let mut ranked = self.rank_texts(query, paths.map(Text::from));
        ranked.sort_by_key(|found| !found.detail_highlights.is_empty());
        ranked
    }

    fn rank_texts<'a>(
        &mut self,
        query: &str,
        texts: impl Iterator<Item = Text<'a>>,
    ) -> Vec<Ranked> {
        let query = query.trim();
        if query.is_empty() {
            return texts.enumerate().map(|(ix, _)| Ranked::plain(ix)).collect();
        }

        let (case, normalize) = (CaseMatching::Ignore, Normalization::Smart);
        let fuzzy = Pattern::new(query, case, normalize, AtomKind::Fuzzy);
        let written = Pattern::new(query, case, normalize, AtomKind::Substring);
        let mut ranked: Vec<Ranked> = texts
            .enumerate()
            .filter_map(|(index, text)| {
                let mut found = self.find(query, &fuzzy, &written, &text)?;
                found.index = index;
                found.score += text.bonus + self.equal(query, &text);
                Some(found)
            })
            .collect();
        ranked.sort_by_key(|found| std::cmp::Reverse(found.score));
        ranked
    }

    fn equal(&self, query: &str, text: &Text) -> u32 {
        let ascii = query.is_ascii();
        let is_query = |name: &str| {
            let query = query.chars().map(|letter| fold(letter, ascii));
            name.chars().map(|letter| fold(letter, ascii)).eq(query)
        };
        let keywords = text.keywords.filter(|_| self.by_name);
        if is_query(&text.title) {
            EQUAL
        } else if keywords.is_some_and(|names| names.split_whitespace().any(is_query)) {
            EQUAL / 2
        } else {
            0
        }
    }

    /// The best match of the title, the subtitle and the keywords. A title that
    /// holds the query as written counts double, so nothing beats it.
    fn find(
        &mut self,
        query: &str,
        fuzzy: &Pattern,
        written: &Pattern,
        text: &Text,
    ) -> Option<Ranked> {
        let in_title = |score, highlights| Ranked {
            score,
            highlights,
            ..Ranked::plain(0)
        };
        if let Some((score, at)) = self.indices(written, &text.title) {
            return Some(in_title(score * 2, at));
        }
        let title = self
            .indices(fuzzy, &text.title)
            .and_then(|(score, _)| Some(in_title(score, Runs::find(&text.title, query)?)));
        let subtitle = &*text.subtitle;
        let detail = self
            .indices(written, subtitle)
            .map(|(score, detail_highlights)| Ranked {
                score,
                detail_highlights,
                ..Ranked::plain(0)
            });
        let hidden = text.keywords.and_then(|keywords| {
            let (score, _) = self.indices(written, &[subtitle, keywords].join(" "))?;
            Some(Ranked {
                score,
                ..Ranked::plain(0)
            })
        });
        // `max_by_key` takes the last of equal scores.
        [hidden, detail, title]
            .into_iter()
            .flatten()
            .max_by_key(|found| found.score)
    }

    fn indices(&mut self, pattern: &Pattern, text: &str) -> Option<(u32, Vec<usize>)> {
        self.indices.clear();
        let haystack = Utf32Str::new(text, &mut self.buf);
        let score = pattern.indices(haystack, &mut self.matcher, &mut self.indices)?;
        Some((score, char_to_byte_offsets(text, &mut self.indices)))
    }
}

/// An exact section is an answer, so it leads; the fallbacks close the list.
fn section_score(section: &Section, best: Option<&Ranked>) -> u32 {
    let best = best.map_or(0, |found| found.score);
    match section {
        _ if section.alone_from.is_some() => 0,
        _ if section.exact => u32::MAX,
        _ if section.text => best % EQUAL / 2,
        _ => best,
    }
}

/// Finds the letters of a title that a query means: each run of them starts a
/// word, or a capital in one as in "LibreOffice", since letters from the middle
/// of words are in any long text. A run can skip one letter in a word, as in
/// "firfox".
struct Runs {
    title: Vec<char>,
    offsets: Vec<usize>,
    /// Whether each letter starts a word.
    starts: Vec<bool>,
}

impl Runs {
    fn new(title: &str, ascii: bool) -> Self {
        let mut before = ' ';
        let mut runs = Self {
            title: Vec::new(),
            offsets: Vec::new(),
            starts: Vec::new(),
        };
        for (offset, letter) in title.char_indices() {
            runs.starts.push(
                !before.is_alphanumeric() || (before.is_lowercase() && letter.is_uppercase()),
            );
            runs.offsets.push(offset);
            runs.title.push(fold(letter, ascii));
            before = letter;
        }
        runs
    }

    /// The byte offsets of the letters `query` means, each word on its own.
    fn find(title: &str, query: &str) -> Option<Vec<usize>> {
        let ascii = query.is_ascii();
        let runs = Self::new(title, ascii);
        let mut found = Vec::new();
        for word in query.split_whitespace() {
            let word: Vec<char> = word.chars().map(|letter| fold(letter, ascii)).collect();
            let mut at = Vec::with_capacity(word.len());
            if !runs.go_on(&word, &mut at, false, &mut HashSet::new()) {
                return None;
            }
            found.extend(at.into_iter().map(|ix| runs.offsets[ix]));
        }
        found.sort_unstable();
        found.dedup();
        Some(found)
    }

    /// Add the rest of `word` to `at`. `tried` holds the dead ends.
    fn go_on(
        &self,
        word: &[char],
        at: &mut Vec<usize>,
        skipped: bool,
        tried: &mut HashSet<(usize, usize, bool)>,
    ) -> bool {
        let Some(letter) = word.get(at.len()) else {
            return true;
        };
        let next = at.last().map_or(0, |last| last + 1);
        if !tried.insert((at.len(), next, skipped)) {
            return false;
        }
        let in_word =
            |ix: usize| self.title.get(ix).is_some_and(|c| c.is_alphanumeric()) && !self.starts[ix];
        let along = (!at.is_empty()).then_some((next, skipped));
        let skip = (!at.is_empty() && !skipped && in_word(next) && in_word(next + 1))
            .then_some((next + 1, true));
        let words = (next..self.title.len())
            .filter(|&ix| self.starts[ix])
            .map(|ix| (ix, false));
        for (ix, skipped) in along.into_iter().chain(skip).chain(words) {
            if self.title.get(ix) == Some(letter) {
                at.push(ix);
                if self.go_on(word, at, skipped, tried) {
                    return true;
                }
                at.pop();
            }
        }
        false
    }
}

/// `letter` as the matcher compares it: accents count only if the query has one.
fn fold(letter: char, ascii: bool) -> char {
    chars::to_lower_case(if ascii {
        chars::normalize(letter)
    } else {
        letter
    })
}

fn char_to_byte_offsets(text: &str, chars: &mut [u32]) -> Vec<usize> {
    chars.sort_unstable();
    let mut wanted = chars.iter().copied().peekable();
    let mut offsets = Vec::with_capacity(chars.len());
    for (ix, (byte, _)) in text.char_indices().enumerate() {
        if wanted.peek() == Some(&(ix as u32)) {
            offsets.push(byte);
            // Two words of a query can match the same letter.
            while wanted.next_if_eq(&(ix as u32)).is_some() {}
        }
    }
    offsets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(ranker: &mut Ranker, query: &str, items: &[Item]) -> Vec<String> {
        ranker
            .rank(query, items)
            .into_iter()
            .map(|r| items[r.index].title.to_string())
            .collect()
    }

    fn items() -> Vec<Item> {
        vec![
            Item::new("gimp", "GIMP").subtitle("Image editor"),
            Item::new("ff", "Firefox Browser").subtitle("Web browser"),
            Item::new("kitty", "Kitty").keywords("terminal"),
        ]
    }

    #[test]
    fn a_title_matches_by_its_words_and_forgives_a_skipped_letter() {
        let mut ranker = Ranker::default();
        let items = [
            "Visual Studio Code",
            "Panels › Close on click outside",
            "LibreOffice Impress",
            "Firefox Developer Edition",
            "kitty",
            "Cloud Editor",
            "Éditeur",
        ]
        .map(|title| Item::new(title, title));
        for (query, found) in [
            ("code", vec!["Visual Studio Code"]),
            ("vsc", vec!["Visual Studio Code"]),
            ("vistco", vec!["Visual Studio Code"]),
            ("studio s", vec!["Visual Studio Code"]),
            ("kity", vec!["kitty"]),
            ("kty", vec![]),
            ("firfox", vec!["Firefox Developer Edition"]),
            ("fe", vec!["Firefox Developer Edition"]),
            ("frefx", vec![]),
            ("loim", vec!["LibreOffice Impress"]),
            ("fice", vec!["LibreOffice Impress"]),
            ("fces", vec![]),
            ("editr", vec!["Cloud Editor"]),
            ("edteur", vec!["Éditeur"]),
        ] {
            assert_eq!(titles(&mut ranker, query, &items), found, "{query}");
        }
        for (query, at) in [
            ("studio s", vec![7, 8, 9, 10, 11, 12]),
            ("vistco", vec![0, 1, 7, 8, 14, 15]),
        ] {
            assert_eq!(ranker.rank(query, &items)[0].highlights, at, "{query}");
        }
    }

    #[test]
    fn a_long_title_of_equal_letters_ranks_in_no_time() {
        let title = "a ".repeat(400) + "b";
        let item = Item::new("a", title);
        assert!(
            Ranker::default()
                .rank("aaaaaaaaaaaaaaac", &[item])
                .is_empty()
        );
        assert_eq!(Runs::find(&"a ".repeat(400), "aaaaaaaaaaaaaaac"), None);
    }

    #[test]
    fn a_written_subtitle_beats_scattered_letters_in_its_own_title() {
        let item = Item::new("a", "Fast Image List Editor Set").subtitle("Sort your files");
        let ranked = Ranker::default().rank("files", &[item]);
        assert!(ranked[0].highlights.is_empty());
        assert_eq!(ranked[0].detail_highlights, [10, 11, 12, 13, 14]);
    }

    #[test]
    fn keywords_match_without_highlights() {
        let mut ranker = Ranker::default();
        let items = items();
        let ranked = ranker.rank("terminal", &items);
        assert_eq!(ranked.len(), 1);
        assert_eq!(items[ranked[0].index].title.as_ref(), "Kitty");
        assert!(ranked[0].highlights.is_empty());
        assert!(ranked[0].detail_highlights.is_empty());
    }

    #[test]
    fn a_subtitle_match_highlights_the_subtitle() {
        let items = vec![Item::new("ghostty", "Ghostty").subtitle("Terminal emulator")];
        let ranked = Ranker::default().rank("term", &items);
        assert!(ranked[0].highlights.is_empty());
        assert_eq!(ranked[0].detail_highlights, [0, 1, 2, 3]);
    }

    #[test]
    fn title_matches_rank_above_subtitle_matches() {
        let items = vec![
            Item::new("a", "Files").subtitle("browser"),
            Item::new("b", "Browser"),
        ];
        assert_eq!(
            titles(&mut Ranker::default(), "browser", &items),
            ["Browser", "Files"]
        );
    }

    /// The first row of the search, as `(section, title)`.
    fn first(query: &str, sections: &[Section]) -> (String, String) {
        let ranked = Ranker::default().rank_sections(query, sections, true, true);
        let (ix, rows) = ranked.iter().find(|(_, rows)| !rows.is_empty()).unwrap();
        let section = &sections[*ix];
        (
            section.title.clone().unwrap().to_string(),
            section.items[rows[0].index].title.to_string(),
        )
    }

    fn apps() -> Section {
        Section::new("Applications").items([
            Item::new("dolphin", "Dolphin")
                .subtitle("Manage your files")
                .keywords("files file management file browsing samba network shares Explorer"),
            Item::new("figma", "Figma Linux").subtitle(
                "Unofficial desktop application for the Figma design tool on Linux systems",
            ),
            Item::new("pavu", "PulseAudio Volume Control")
                .subtitle("Adjust the volume level of each device"),
            Item::new("qv4l2", "Qt V4L2 test Utility")
                .subtitle("Allow testing Video4Linux devices, inputs and options once"),
            Item::new("zed", "Zed").subtitle("A high-performance, multiplayer code editor."),
        ])
    }

    #[test]
    fn a_window_title_beats_scattered_letters_in_a_description() {
        let windows = Section::new("Windows").item(Item::new("w", "invoice draft"));
        assert_eq!(
            first("invoice", &[apps(), windows]),
            ("Windows".into(), "invoice draft".into())
        );
    }

    #[test]
    fn a_written_word_beats_scattered_letters() {
        for (query, app) in [("files", "Dolphin"), ("code", "Zed")] {
            assert_eq!(
                first(query, &[apps()]),
                ("Applications".into(), app.into()),
                "query {query:?}"
            );
        }
        let titles = titles(&mut Ranker::default(), "files", &apps().items);
        assert_eq!(titles, ["Dolphin"]);
    }

    #[test]
    fn a_keyword_beats_scattered_letters_in_a_title() {
        let items = [
            Item::new("a", "Font Inspector Large Editor Set"),
            Item::new("b", "Dolphin").keywords("files"),
        ];
        assert_eq!(
            titles(&mut Ranker::default(), "files", &items),
            ["Dolphin", "Font Inspector Large Editor Set"]
        );
    }

    #[test]
    fn a_used_app_wins_a_tie_but_not_a_better_match() {
        let mut ranker = Ranker::default();
        let tie = [
            Item::new("a", "Files"),
            Item::new("b", "Firefox").bonus(USED_BONUS),
        ];
        assert_eq!(titles(&mut ranker, "fi", &tie), ["Firefox", "Files"]);
        let better = [
            Item::new("a", "LibreOffice Draw").bonus(USED_BONUS),
            Item::new("b", "Files"),
        ];
        assert_eq!(
            titles(&mut ranker, "fi", &better),
            ["Files", "LibreOffice Draw"]
        );
    }

    #[test]
    fn copied_text_does_not_lead_an_app_with_the_same_word() {
        let clips = Section::new("Clipboard")
            .text()
            .item(Item::new("c", "move the files to the old disk"));
        assert_eq!(first("files", &[apps(), clips]).0, "Applications");
    }

    #[test]
    fn a_title_that_is_the_search_leads() {
        let apps = Section::new("Applications").items([
            Item::new("a", "Files Backup").bonus(USED_BONUS),
            Item::new("b", "Disks").keywords("files"),
            Item::new("c", "Files"),
        ]);
        let windows = Section::new("Windows").item(Item::new("w", "files"));
        let clips = Section::new("Clipboard")
            .text()
            .item(Item::new("d", "files"));
        assert_eq!(
            titles(&mut Ranker::default(), "FILES", &apps.items)[0],
            "Files"
        );
        assert_eq!(
            first("files", &[clips.clone(), apps.clone()]),
            ("Applications".into(), "Files".into())
        );
        let unnamed = Section::new("Applications").items(apps.items[..2].to_vec());
        assert_eq!(first("files", &[unnamed.clone(), windows]).0, "Windows");
        assert_eq!(first("files", &[clips, unnamed]).0, "Applications");
    }

    #[test]
    fn a_whole_keyword_counts_only_in_a_list_by_name() {
        let sections = [
            Section::new("Hearts").item(Item::new("a", "on fire").keywords("heart_on_fire")),
            Section::new("Nature").items([
                Item::new("b", "flame").keywords("hot fire"),
                Item::new("c", "Fire"),
            ]),
        ];
        let order = |by_name| -> Vec<&str> {
            let mut ranker = Ranker {
                by_name,
                ..Ranker::default()
            };
            let ranked = ranker.rank_sections("fire", &sections, true, false);
            let rows = ranked.iter().flat_map(|(ix, rows)| {
                rows.iter()
                    .map(|row| sections[*ix].items[row.index].id.as_ref())
            });
            rows.collect()
        };
        assert_eq!(order(false), ["a", "c", "b"]);
        assert_eq!(order(true), ["c", "b", "a"]);
    }

    #[test]
    fn an_answer_leads_and_the_fallbacks_stay_last() {
        let sections = [
            Section::new("Fallbacks")
                .exact()
                .alone(Item::new("all", "Show all modules")),
            Section::new("Settings").item(Item::new("s", "2 columns")),
            Section::new("Calculator").exact().item(Item::new("c", "4")),
        ];
        let order: Vec<usize> = Ranker::default()
            .rank_sections("2", &sections, true, true)
            .into_iter()
            .map(|(ix, _)| ix)
            .collect();
        assert_eq!(order, [2, 1, 0]);
    }

    #[test]
    fn empty_query_keeps_every_item_in_order() {
        assert_eq!(
            titles(&mut Ranker::default(), "  ", &items()),
            ["GIMP", "Firefox Browser", "Kitty"]
        );
    }

    #[test]
    fn the_name_of_a_file_beats_its_path() {
        let paths = ["notes/old/plan", "a/n-o-t-e-s", "x/notes.txt", "other"].map(Path::new);
        let order = |query| -> Vec<usize> {
            let ranked = Ranker::default().rank_paths(query, paths.into_iter());
            ranked.iter().map(|found| found.index).collect()
        };
        assert_eq!(order("notes"), [2, 1, 0]);
        assert_eq!(order(""), [0, 1, 2, 3]);
    }

    #[test]
    fn highlights_are_byte_offsets() {
        let items = vec![Item::new("a", "Ärger")];
        let ranked = Ranker::default().rank("rg", &items);
        // `Ä` is two bytes, so `r` starts at byte 2.
        assert_eq!(ranked[0].highlights, [2, 3]);
    }
}
