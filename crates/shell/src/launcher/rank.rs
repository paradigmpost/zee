//! Ranking desktop entries against a query.
//!
//! Each entry is matched fuzzily (nucleo, fzf-style scoring) on its name,
//! generic name, keywords and program name, with the name counting most.
//! On top of that, a query that starts the name, or starts one of its words,
//! gets a bonus, so "fi" puts Files and Firefox above Profile Manager. Apps
//! launched before get a bonus proportional to the match; with no query they come first, most
//! recent first, then everything else by name.

use std::collections::HashMap;

use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{AtomKind, CaseMatching, Normalization, Pattern},
};
use unicode_segmentation::UnicodeSegmentation as _;

use super::desktop_entry::DesktopEntry;

/// One ranked entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    /// Index into the entries.
    pub index: usize,
    pub score: u32,
    /// Byte offsets of the matched characters in the entry's name, for
    /// highlighting. Empty when another field matched.
    pub positions: Vec<usize>,
}

/// Launch history, by desktop file ID (in memory only, for now).
#[derive(Clone, Debug, Default)]
pub struct Usage {
    launches: HashMap<String, Launches>,
    clock: u64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Launches {
    count: u32,
    /// When it was last launched, on `Usage::clock`.
    last: u64,
}

impl Usage {
    pub fn record(&mut self, id: &str) {
        self.clock += 1;
        let launches = self.launches.entry(id.to_string()).or_default();
        launches.count += 1;
        launches.last = self.clock;
    }

    fn get(&self, id: &str) -> Launches {
        self.launches.get(id).copied().unwrap_or_default()
    }
}

/// Field weights, in percent of a name match.
const GENERIC_NAME_WEIGHT: u32 = 75;
const KEYWORD_WEIGHT: u32 = 65;
const PROGRAM_WEIGHT: u32 = 60;
/// Bonuses on a field's score when the query starts it, or starts a word in it.
const PREFIX_BONUS: u32 = 60;
const WORD_PREFIX_BONUS: u32 = 35;
/// Per earlier launch, in percent of the match score; capped. Proportional, so
/// a frequently used app climbs among good matches but a poor match stays poor.
const USAGE_PERCENT: u32 = 5;
const USAGE_CAP: u32 = 6;

pub struct Ranker {
    matcher: Matcher,
    buf: Vec<char>,
    indices: Vec<u32>,
}

impl Default for Ranker {
    fn default() -> Self {
        Self {
            // Prefixes get our own bonus (prefer_prefix would also pull a
            // highlight to an early scattered letter: F-o-x in Firefox).
            matcher: Matcher::new(Config::DEFAULT),
            buf: Vec::new(),
            indices: Vec::new(),
        }
    }
}

impl Ranker {
    /// The entries matching `query`, best first.
    pub fn rank(&mut self, entries: &[DesktopEntry], query: &str, usage: &Usage) -> Vec<Match> {
        let query = query.trim();
        if query.is_empty() {
            let mut matches: Vec<_> = (0..entries.len())
                .map(|index| Match {
                    index,
                    score: 0,
                    positions: Vec::new(),
                })
                .collect();
            // Entries are sorted by name already; a stable sort keeps that.
            matches.sort_by_key(|m| std::cmp::Reverse(usage.get(&entries[m.index].id).last));
            return matches;
        }

        let pattern = Pattern::new(
            query,
            CaseMatching::Ignore,
            Normalization::Smart,
            AtomKind::Fuzzy,
        );
        let query_lower = query.to_lowercase();
        let mut matches = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            let mut best: Option<u32> = None;
            let mut consider = |score: Option<u32>| {
                if let Some(score) = score {
                    best = Some(best.map_or(score, |best| best.max(score)));
                }
            };

            self.indices.clear();
            let name_score = pattern
                .indices(
                    Utf32Str::new(&entry.name, &mut self.buf),
                    &mut self.matcher,
                    &mut self.indices,
                )
                .map(|score| score + prefix_bonus(&entry.name, &query_lower));
            let positions = if name_score.is_some() {
                byte_positions(&entry.name, &mut self.indices)
            } else {
                Vec::new()
            };
            consider(name_score);

            let fields = entry
                .generic_name
                .iter()
                .map(|text| (text.as_str(), GENERIC_NAME_WEIGHT))
                .chain(
                    entry
                        .keywords
                        .iter()
                        .map(|text| (text.as_str(), KEYWORD_WEIGHT)),
                )
                .chain(program_name(entry).map(|text| (text, PROGRAM_WEIGHT)));
            for (text, weight) in fields {
                let score = pattern
                    .score(Utf32Str::new(text, &mut self.buf), &mut self.matcher)
                    .map(|score| (score + prefix_bonus(text, &query_lower)) * weight / 100);
                consider(score);
            }

            if let Some(score) = best {
                let count = usage.get(&entry.id).count.min(USAGE_CAP);
                matches.push(Match {
                    index,
                    score: score * (100 + count * USAGE_PERCENT) / 100,
                    positions,
                });
            }
        }
        // Best score first; then shorter names (an exact-ish match), then by name
        // (entries are sorted by name, so by index).
        matches.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| {
                    let len = |m: &Match| entries[m.index].name.chars().count();
                    len(a).cmp(&len(b))
                })
                .then_with(|| a.index.cmp(&b.index))
        });
        matches
    }
}

/// The bonus for `query` (lowercase) starting `text`, or starting a word in it.
fn prefix_bonus(text: &str, query_lower: &str) -> u32 {
    let text = text.to_lowercase();
    if text.starts_with(query_lower) {
        PREFIX_BONUS
    } else if text
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| !word.is_empty() && word.starts_with(query_lower))
    {
        WORD_PREFIX_BONUS
    } else {
        0
    }
}

/// The executable's file name, e.g. `nautilus` for `Exec=/usr/bin/nautilus %U`.
fn program_name(entry: &DesktopEntry) -> Option<&str> {
    let program = entry.exec.split_whitespace().next()?;
    let program = program.trim_matches('"');
    Some(program.rsplit('/').next().unwrap_or(program)).filter(|name| !name.is_empty())
}

/// nucleo's match indices (per grapheme) as byte offsets into `text`.
fn byte_positions(text: &str, indices: &mut Vec<u32>) -> Vec<usize> {
    indices.sort_unstable();
    indices.dedup();
    let positions: Vec<usize> = if text.is_ascii() {
        indices.iter().map(|&i| i as usize).collect()
    } else {
        let starts: Vec<usize> = text.grapheme_indices(true).map(|(i, _)| i).collect();
        indices
            .iter()
            .filter_map(|&i| starts.get(i as usize).copied())
            .collect()
    };
    positions
        .into_iter()
        .filter(|&i| i < text.len() && text.is_char_boundary(i))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn entry(name: &str, generic: Option<&str>, keywords: &[&str], exec: &str) -> DesktopEntry {
        DesktopEntry {
            id: format!("{}.desktop", name.to_lowercase().replace(' ', "-")),
            source: PathBuf::new(),
            name: name.into(),
            generic_name: generic.map(Into::into),
            comment: None,
            keywords: keywords.iter().map(|k| k.to_string()).collect(),
            icon: None,
            icon_path: None,
            startup_wm_class: None,
            exec: exec.into(),
            path: None,
            terminal: false,
        }
    }

    /// A small desktop, sorted by name like `scan` returns it.
    fn entries() -> Vec<DesktopEntry> {
        let mut entries = vec![
            entry(
                "Files",
                Some("File Manager"),
                &["folder", "explore"],
                "nautilus %U",
            ),
            entry(
                "Firefox",
                Some("Web Browser"),
                &["internet", "www"],
                "firefox %u",
            ),
            entry(
                "Konsole",
                Some("Terminal"),
                &["shell", "prompt", "cli"],
                "konsole",
            ),
            entry("Thermal Monitor", None, &[], "thermal-monitor"),
            entry("Profile Manager", None, &[], "profile-manager"),
            entry(
                "System Settings",
                None,
                &["preferences", "config"],
                "systemsettings",
            ),
            entry("Settings Helper", None, &[], "settings-helper"),
            entry(
                "Text Editor",
                Some("Editor"),
                &["notepad"],
                "gnome-text-editor",
            ),
            entry("Électricité", None, &[], "electricite"),
        ];
        entries.sort_by_key(|e| e.name.to_lowercase());
        entries
    }

    fn names(query: &str, usage: &Usage) -> Vec<String> {
        let entries = entries();
        Ranker::default()
            .rank(&entries, query, usage)
            .into_iter()
            .map(|m| entries[m.index].name.clone())
            .collect()
    }

    fn top(query: &str) -> String {
        names(query, &Usage::default())
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    #[test]
    fn empty_query_lists_everything_by_name() {
        let all = names("", &Usage::default());
        assert_eq!(all.len(), entries().len());
        let mut sorted = all.clone();
        sorted.sort_by_key(|n| n.to_lowercase());
        assert_eq!(all, sorted);
    }

    #[test]
    fn prefix_and_word_start_first() {
        let fi = names("fi", &Usage::default());
        assert_eq!(&fi[..2], ["Files", "Firefox"]);
        assert!(fi.iter().position(|n| n == "Profile Manager") > Some(1));
        assert_eq!(top("set"), "Settings Helper");
        assert_eq!(top("sett"), "Settings Helper");
        // A word start beats a scattered match.
        assert_eq!(top("man"), "Profile Manager");
        assert_eq!(top("ed"), "Text Editor");
    }

    #[test]
    fn other_fields() {
        // GenericName beats a scattered match in a name.
        assert_eq!(top("term"), "Konsole");
        assert_eq!(top("browser"), "Firefox");
        assert_eq!(top("notepad"), "Text Editor");
        // Program name.
        assert_eq!(top("nautilus"), "Files");
        assert!(names("zzzz", &Usage::default()).is_empty());
    }

    #[test]
    fn multiple_words_and_case() {
        assert_eq!(top("sys set"), "System Settings");
        assert_eq!(top("FIREFOX"), "Firefox");
        assert_eq!(top("elec"), "Électricité");
    }

    #[test]
    fn usage_breaks_ties_and_orders_empty_query() {
        let mut usage = Usage::default();
        usage.record("settings-helper.desktop");
        for _ in 0..4 {
            usage.record("system-settings.desktop");
        }
        assert_eq!(top("set"), "Settings Helper");
        assert_eq!(names("settings", &usage)[0], "System Settings");
        let all = names("", &usage);
        assert_eq!(&all[..2], ["System Settings", "Settings Helper"]);
        assert_eq!(all[2], "Files");
    }

    #[test]
    fn highlight_positions_are_byte_offsets() {
        let entries = entries();
        let mut ranker = Ranker::default();
        let m = &ranker.rank(&entries, "elec", &Usage::default())[0];
        let name = &entries[m.index].name;
        assert_eq!(name, "Électricité");
        // "É" is two bytes.
        assert_eq!(m.positions, [0, 2, 3, 4]);
        let m = &ranker.rank(&entries, "fire", &Usage::default())[0];
        assert_eq!(entries[m.index].name, "Firefox");
        assert_eq!(m.positions, [0, 1, 2, 3]);
        // A keyword match highlights nothing in the name.
        let m = &ranker.rank(&entries, "notepad", &Usage::default())[0];
        assert!(m.positions.is_empty());
    }
}
