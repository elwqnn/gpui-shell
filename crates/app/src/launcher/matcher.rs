//! Ranking shared by every module that leaves matching to the launcher.

use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use super::content::{Item, Section};

/// The most a used item gains: half a matched letter, so it only settles
/// matches of about the same quality.
pub const USED_BONUS: u32 = 8;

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

pub struct Ranker {
    matcher: Matcher,
    buf: Vec<char>,
    indices: Vec<u32>,
}

impl Default for Ranker {
    fn default() -> Self {
        Self {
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
        if by_score {
            ranked.sort_by_key(|(ix, rows)| {
                std::cmp::Reverse(section_score(&sections[*ix], rows.first()))
            });
        }
        ranked
    }

    /// Matching items, best first; ties keep the module's order. The title
    /// also matches by the starts of its words, the subtitle and keywords only
    /// as written.
    pub fn rank(&mut self, query: &str, items: &[Item]) -> Vec<Ranked> {
        let query = query.trim();
        if query.is_empty() {
            return (0..items.len()).map(Ranked::plain).collect();
        }

        let (case, normalize) = (CaseMatching::Ignore, Normalization::Smart);
        let fuzzy = Pattern::parse(query, case, normalize);
        let written = Pattern::new(query, case, normalize, AtomKind::Substring);
        let mut ranked: Vec<Ranked> = items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let mut found = self.find(&fuzzy, &written, item)?;
                found.index = index;
                found.score += item.bonus;
                Some(found)
            })
            .collect();
        ranked.sort_by_key(|found| std::cmp::Reverse(found.score));
        ranked
    }

    /// The best match of the title, the subtitle and the keywords. A title that
    /// holds the query as written counts double, so nothing beats it.
    fn find(&mut self, fuzzy: &Pattern, written: &Pattern, item: &Item) -> Option<Ranked> {
        let in_title = |score, highlights| Ranked {
            score,
            highlights,
            ..Ranked::plain(0)
        };
        if let Some((score, at)) = self.indices(written, &item.title) {
            return Some(in_title(score * 2, at));
        }
        let title = self
            .indices(fuzzy, &item.title)
            .filter(|(_, at)| starts_words(&item.title, at))
            .map(|(score, at)| in_title(score, at));
        let subtitle = item.subtitle.as_deref().unwrap_or_default();
        let detail = self
            .indices(written, subtitle)
            .map(|(score, detail_highlights)| Ranked {
                score,
                detail_highlights,
                ..Ranked::plain(0)
            });
        let hidden = item.keywords.as_deref().and_then(|keywords| {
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
        _ if section.text => best / 2,
        _ => best,
    }
}

/// Whether each run of the letters `at` starts a word or a capital in one, as
/// in "LibreOffice": letters from the middle of words are in any long text.
fn starts_words(text: &str, at: &[usize]) -> bool {
    let mut run_end = 0;
    at.iter().all(|&ix| {
        let letter = text[ix..].chars().next().unwrap_or_default();
        let before = text[..ix].chars().next_back().unwrap_or_default();
        let goes_on = run_end == ix;
        run_end = ix + letter.len_utf8();
        goes_on || !before.is_alphanumeric() || (before.is_lowercase() && letter.is_uppercase())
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
    fn scattered_letters_match_only_the_starts_of_words() {
        let mut ranker = Ranker::default();
        let items = [
            Item::new("vsc", "Visual Studio Code"),
            Item::new("close", "Close on click outside"),
            Item::new("impress", "LibreOffice Impress"),
        ];
        for (query, found) in [
            ("vsc", vec!["Visual Studio Code"]),
            ("vistco", vec!["Visual Studio Code"]),
            ("studio s", vec!["Visual Studio Code"]),
            ("code", vec!["Visual Studio Code"]),
            ("loim", vec!["LibreOffice Impress"]),
            ("fire", vec![]),
        ] {
            assert_eq!(titles(&mut ranker, query, &items), found, "{query}");
        }
        let ranked = ranker.rank("studio s", &items);
        assert_eq!(ranked[0].highlights, [7, 8, 9, 10, 11, 12]);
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
    fn highlights_are_byte_offsets() {
        let items = vec![Item::new("a", "Ärger")];
        let ranked = Ranker::default().rank("rg", &items);
        // `Ä` is two bytes, so `r` starts at byte 2.
        assert_eq!(ranked[0].highlights, [2, 3]);
    }
}
