use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

use clap::ValueEnum;
use serde_json::Value;
use unicode_names2 as unicode_names;

use super::IconPickerTab;
use super::nerd_fonts;

/// Search algorithm used to filter icon lists by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SearchMode {
    /// Case-insensitive substring match only.
    Simple,
    /// Substring match, falling back to word-level Levenshtein distance
    /// so small typos still find the right icon.
    Fuzzy,
}

#[derive(Clone, Debug)]
pub struct IconEntry {
    pub icon: String,
    pub name: String,
    /// Lowercased name plus any search keywords; what the query is matched against.
    pub search_text: String,
}

pub struct IconSection {
    pub title: String,
    pub entries: Vec<IconEntry>,
}

/// A filtered view over a catalog section. Entries borrow from the catalog;
/// title borrows from the section string.
pub struct SectionView<'a> {
    pub title: &'a str,
    pub entries: Vec<&'a IconEntry>,
}

struct CachedUnicodeQuery {
    query: String,
    sections: Vec<IconSection>,
}

pub struct IconCatalogData {
    all_sections: Vec<IconSection>,
    emoji_sections: Vec<IconSection>,
    kaomoji_sections: Vec<IconSection>,
    unicode_browse_sections: Vec<IconSection>,
    nerd_sections: Vec<IconSection>,
    unicode_query_cache: RefCell<Vec<CachedUnicodeQuery>>,
}

const UNICODE_SEARCH_LIMIT: usize = 200;

/// Number of recent unicode queries kept in the LRU. Covers typing across a
/// search word plus a few backspaces without rescanning the codepoint range.
const UNICODE_QUERY_CACHE_CAP: usize = 16;

impl IconCatalogData {
    /// `enabled_tabs` controls which category catalogs
    /// feed into the "All" tab's combined set.
    /// Disabled tabs icons are excluded from "All".
    ///
    /// `custom_kaomoji_file` can be optionally provided to
    /// override the builtin list of kaomoji.
    pub fn load(
        enabled_tabs: &[IconPickerTab],
        custom_kaomoji_file: Option<&Path>,
    ) -> Result<Self, String> {
        let emoji_keywords = load_emoji_keywords();
        let emoji_sections = vec![
            IconSection {
                title: "Common Emoji".to_string(),
                entries: build_emoji_common(&emoji_keywords),
            },
            IconSection {
                title: "All Emoji".to_string(),
                entries: build_emoji_all(&emoji_keywords),
            },
        ];

        let kaomoji_entries = match custom_kaomoji_file {
            Some(path) => load_custom_kaomoji(path)?,
            None => load_builtin_kaomoji(),
        };
        let kaomoji_sections = vec![IconSection {
            title: "Kaomoji".to_string(),
            entries: kaomoji_entries,
        }];

        let unicode_browse_sections = {
            let mut sections = vec![IconSection {
                title: "Common Unicode".to_string(),
                entries: build_unicode_common(),
            }];
            sections.extend(load_unicode_ranges());
            sections
        };

        let nerd_all_raw = nerd_fonts::load();
        let (nerd_common, nerd_all) = build_nerd_sections(&nerd_all_raw);
        let nerd_sections = vec![
            IconSection {
                title: "Common Nerd Font".to_string(),
                entries: nerd_common,
            },
            IconSection {
                title: "All Nerd Font".to_string(),
                entries: nerd_all,
            },
        ];

        let all_sections = build_all_sections(
            enabled_tabs,
            &emoji_sections,
            &kaomoji_sections,
            &unicode_browse_sections,
            &nerd_sections,
        );

        Ok(Self {
            all_sections,
            emoji_sections,
            kaomoji_sections,
            unicode_browse_sections,
            nerd_sections,
            unicode_query_cache: RefCell::new(Vec::with_capacity(UNICODE_QUERY_CACHE_CAP)),
        })
    }

    pub fn with_filtered<R>(
        &self,
        tab: IconPickerTab,
        query: &str,
        mode: SearchMode,
        f: impl FnOnce(&[SectionView<'_>]) -> R,
    ) -> R {
        match tab {
            IconPickerTab::All => {
                let sections = filter_sections(&self.all_sections, query, mode);
                f(&sections)
            }
            IconPickerTab::Emoji => {
                let sections = filter_sections(&self.emoji_sections, query, mode);
                f(&sections)
            }
            IconPickerTab::Kaomoji => {
                let sections = filter_sections(&self.kaomoji_sections, query, mode);
                f(&sections)
            }
            IconPickerTab::Unicode => {
                let query = query.trim();
                if query.is_empty() {
                    let sections = filter_sections(&self.unicode_browse_sections, "", mode);
                    return f(&sections);
                }

                {
                    let mut cache = self.unicode_query_cache.borrow_mut();
                    if let Some(pos) = cache.iter().position(|c| c.query == query) {
                        if pos != 0 {
                            let hit = cache.remove(pos);
                            cache.insert(0, hit);
                        }
                    } else {
                        let sections = build_unicode_search_sections(query);
                        cache.insert(
                            0,
                            CachedUnicodeQuery {
                                query: query.to_string(),
                                sections,
                            },
                        );
                        if cache.len() > UNICODE_QUERY_CACHE_CAP {
                            cache.pop();
                        }
                    }
                }

                let cache = self.unicode_query_cache.borrow();
                let cached = cache.first().expect("unicode query cache missing");
                let sections = filter_sections(&cached.sections, "", mode);
                f(&sections)
            }
            IconPickerTab::NerdFont => {
                let sections = filter_sections(&self.nerd_sections, query, mode);
                f(&sections)
            }
        }
    }
}

/// Concatenates every catalog into one combined set for the "All" tab,
/// prefixing each section title with its category so headers stay
/// distinguishable (e.g. "Emoji · Common Emoji").
///
/// Categories appear in the same order as `enabled_tabs`, so reordering the
/// tab strip also reorders the "All" tab's sections and search results.
fn build_all_sections(
    enabled_tabs: &[IconPickerTab],
    emoji_sections: &[IconSection],
    kaomoji_sections: &[IconSection],
    unicode_browse_sections: &[IconSection],
    nerd_sections: &[IconSection],
) -> Vec<IconSection> {
    enabled_tabs
        .iter()
        .flat_map(|tab| match tab {
            IconPickerTab::All => Vec::new(),
            IconPickerTab::Emoji => prefixed_sections("Emoji", emoji_sections),
            IconPickerTab::Kaomoji => prefixed_sections("Kaomoji", kaomoji_sections),
            IconPickerTab::Unicode => prefixed_sections("Unicode", unicode_browse_sections),
            IconPickerTab::NerdFont => prefixed_sections("Nerd Font", nerd_sections),
        })
        .collect()
}

fn prefixed_sections(category: &str, sections: &[IconSection]) -> Vec<IconSection> {
    sections
        .iter()
        .map(|section| {
            let title = if section.title.eq_ignore_ascii_case(category) {
                section.title.clone()
            } else {
                format!("{category} · {}", section.title)
            };
            IconSection {
                title,
                entries: section.entries.clone(),
            }
        })
        .collect()
}

fn filter_sections<'a>(
    sections: &'a [IconSection],
    query: &str,
    mode: SearchMode,
) -> Vec<SectionView<'a>> {
    let query_lower = query.to_lowercase();
    sections
        .iter()
        .filter_map(|section| {
            let entries: Vec<&IconEntry> = if query_lower.is_empty() {
                section.entries.iter().collect()
            } else {
                let mut matched: Vec<&IconEntry> = section
                    .entries
                    .iter()
                    .filter(|entry| match mode {
                        SearchMode::Simple => entry.search_text.contains(&query_lower),
                        SearchMode::Fuzzy => fuzzy_match(&entry.search_text, &query_lower),
                    })
                    .collect();
                // Stable sort: equally ranked entries keep catalog order.
                matched.sort_by_cached_key(|entry| match_rank(entry, &query_lower));
                matched
            };
            if entries.is_empty() {
                None
            } else {
                Some(SectionView {
                    title: &section.title,
                    entries,
                })
            }
        })
        .collect()
}

/// Ranks a matched entry against a lowercased query; lower sorts first.
/// Whole-word matches beat prefixes, which beat substrings, which beat
/// fuzzy-only matches; within each tier the name beats the keywords.
fn match_rank(entry: &IconEntry, query: &str) -> u8 {
    let name = entry.name.to_lowercase();
    // search_text is the lowercased name followed by the keywords.
    let keywords = entry.search_text.strip_prefix(name.as_str()).unwrap_or("");
    let has_word = |text: &str| words(text).any(|word| word == query);
    let has_word_prefix = |text: &str| words(text).any(|word| word.starts_with(query));
    if name == query {
        0
    } else if has_word(&name) {
        1
    } else if has_word(keywords) {
        2
    } else if name.starts_with(query) {
        3
    } else if has_word_prefix(&name) {
        4
    } else if has_word_prefix(keywords) {
        5
    } else if name.contains(query) {
        6
    } else if keywords.contains(query) {
        7
    } else {
        8
    }
}

/// Splits on whitespace, yielding each word as-is (so emoticons like ":)"
/// match whole) and with separator punctuation trimmed ("person: beard").
/// Hyphenated words ("heart-eyes") and symbols ("+1") stay intact.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split_whitespace()
        .flat_map(|word| [word, word.trim_matches([':', ',', '(', ')'])])
}

/// Returns true if `name` matches `query` — exact substring first, then
/// word-level Levenshtein so that small typos still find the right icon.
fn fuzzy_match(name: &str, query: &str) -> bool {
    if name.contains(query) {
        return true;
    }

    let query_words: Vec<&str> = query.split_whitespace().collect();
    if query_words.is_empty() {
        return true;
    }

    let name_words: Vec<&str> = name.split_whitespace().collect();
    query_words
        .iter()
        .all(|qw| name_words.iter().any(|nw| word_match(qw, nw)))
}

/// A query word matches a name word if it is a substring of it, or the
/// Levenshtein edit distance is within a length-based tolerance.
fn word_match(query_word: &str, name_word: &str) -> bool {
    if name_word.contains(query_word) {
        return true;
    }

    let max_dist: usize = match query_word.len() {
        0..=2 => 0,
        3..=5 => 1,
        _ => 2,
    };

    if query_word.len().abs_diff(name_word.len()) > max_dist {
        return false;
    }

    levenshtein(query_word, name_word) <= max_dist
}

/// Single-row DP Levenshtein distance between two strings.
fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (m, n) = (a.len(), b.len());
    let mut row: Vec<usize> = (0..=n).collect();

    for i in 1..=m {
        let mut prev = row[0];
        row[0] = i;
        for j in 1..=n {
            let old = row[j];
            row[j] = if a[i - 1] == b[j - 1] {
                prev
            } else {
                1 + prev.min(row[j]).min(row[j - 1])
            };
            prev = old;
        }
    }
    row[n]
}

fn make_entry(icon: String, name: String) -> IconEntry {
    IconEntry {
        icon,
        search_text: name.to_lowercase(),
        name,
    }
}

/// Extra search keywords per emoji (e.g. "coffee" for ☕ "hot beverage"),
/// generated from rofimoji's emoji data (MIT): https://github.com/fdw/rofimoji
/// plus hand-written ASCII emoticons (e.g. ":D" for 😄).
/// Keys have U+FE0F stripped so they match regardless of variation selector.
fn load_emoji_keywords() -> HashMap<String, String> {
    let mut keywords: HashMap<String, String> =
        serde_json::from_str(include_str!("../../data/emoji_keywords.json"))
            .expect("invalid emoji_keywords.json");
    let emoticons: HashMap<String, String> =
        serde_json::from_str(include_str!("../../data/emoji_emoticons.json"))
            .expect("invalid emoji_emoticons.json");
    for (emoji, emoticons) in emoticons {
        let kw = keywords.entry(emoji).or_default();
        *kw = format!("{kw} {emoticons}").trim_start().to_string();
    }
    keywords
}

fn make_emoji_entry(emoji: &emojis::Emoji, keywords: &HashMap<String, String>) -> IconEntry {
    let mut entry = make_entry(emoji.as_str().to_string(), emoji.name().to_string());
    if let Some(kw) = keywords.get(&emoji.as_str().replace('\u{fe0f}', "")) {
        entry.search_text = format!("{} {}", entry.search_text, kw.to_lowercase());
    }
    entry
}

fn build_emoji_common(keywords: &HashMap<String, String>) -> Vec<IconEntry> {
    let raw = include_str!("../../data/emoji.json");
    let val: Value = serde_json::from_str(raw).expect("invalid emoji.json");
    let common = val["common"]
        .as_array()
        .expect("emoji.json: missing 'common'");
    common
        .iter()
        .filter_map(|v| v.as_str())
        .filter_map(|s| Some(make_emoji_entry(emojis::get(s)?, keywords)))
        .collect()
}

fn build_emoji_all(keywords: &HashMap<String, String>) -> Vec<IconEntry> {
    emojis::iter()
        .map(|emoji| make_emoji_entry(emoji, keywords))
        .collect()
}

fn load_builtin_kaomoji() -> Vec<IconEntry> {
    let raw = include_str!("../../data/kaomoji.json");
    parse_kaomoji_json(raw).expect("invalid kaomoji.json")
}

fn parse_kaomoji_json(raw: &str) -> Result<Vec<IconEntry>, String> {
    let entries: Vec<Value> = serde_json::from_str(raw).map_err(|err| err.to_string())?;
    Ok(entries
        .iter()
        .filter_map(|v| {
            let icon = v.get("icon")?.as_str()?;
            let name = v.get("name")?.as_str()?;
            Some(make_entry(icon.to_string(), name.to_string()))
        })
        .collect())
}

/// Attempts to load the list of kaomoji from a custom user-supplied file.
fn load_custom_kaomoji(path: &Path) -> Result<Vec<IconEntry>, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|err| format!("could not read kaomoji file {}: {err}", path.display()))?;
    parse_kaomoji_json(&raw)
        .map_err(|err| format!("could not parse kaomoji file {}: {err}", path.display()))
}

fn build_unicode_common() -> Vec<IconEntry> {
    let raw = include_str!("../../data/unicode.json");
    let val: Value = serde_json::from_str(raw).expect("invalid unicode.json");
    let common = val["common"]
        .as_array()
        .expect("unicode.json: missing 'common'");
    common
        .iter()
        .filter_map(|v| v.as_str())
        .filter_map(|s| s.chars().next())
        .filter_map(make_named_unicode_entry)
        .collect()
}

fn load_unicode_ranges() -> Vec<IconSection> {
    let raw = include_str!("../../data/unicode.json");
    let val: Value = serde_json::from_str(raw).expect("invalid unicode.json");
    let ranges = val["ranges"]
        .as_array()
        .expect("unicode.json: missing 'ranges'");
    ranges
        .iter()
        .filter_map(|v| {
            let title = v.get("title")?.as_str()?.to_string();
            let start = parse_hex(v.get("start")?.as_str()?)?;
            let end = parse_hex(v.get("end")?.as_str()?)?;
            Some(build_unicode_range(title, start..=end))
        })
        .collect()
}

fn parse_hex(s: &str) -> Option<u32> {
    let hex = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    u32::from_str_radix(hex, 16).ok()
}

fn build_unicode_range(title: String, range: std::ops::RangeInclusive<u32>) -> IconSection {
    let entries = range
        .filter_map(char::from_u32)
        .filter_map(make_named_unicode_entry)
        .collect();
    IconSection { title, entries }
}

fn build_unicode_search_sections(query: &str) -> Vec<IconSection> {
    let mut sections = Vec::new();
    let mut seen = std::collections::HashSet::new();

    if let Some(ch) = resolve_unicode_query(query)
        && let Some(entry) = make_unicode_entry(ch, true)
    {
        seen.insert(ch);
        sections.push(IconSection {
            title: "Exact Match".to_string(),
            entries: vec![entry],
        });
    }

    if should_scan_unicode_names(query) {
        let matches = scan_unicode_matches(query, &seen, UNICODE_SEARCH_LIMIT);
        if !matches.is_empty() {
            sections.push(IconSection {
                title: "Unicode Matches".to_string(),
                entries: matches,
            });
        }
    }

    sections
}

fn resolve_unicode_query(query: &str) -> Option<char> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }

    if query.chars().count() == 1 {
        let ch = query.chars().next()?;
        if !ch.is_control() {
            return Some(ch);
        }
    }

    parse_codepoint_query(query).or_else(|| unicode_names::character(query))
}

fn should_scan_unicode_names(query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return false;
    }
    if query.chars().count() == 1 {
        return false;
    }
    true
}

fn scan_unicode_matches(
    query: &str,
    seen: &std::collections::HashSet<char>,
    limit: usize,
) -> Vec<IconEntry> {
    let query_lower = query.trim().to_lowercase();
    let mut matches = Vec::new();

    for codepoint in 0..=0x10FFFF {
        let Some(ch) = char::from_u32(codepoint) else {
            continue;
        };
        if seen.contains(&ch) || ch.is_control() {
            continue;
        }
        let Some(name) = unicode_names::name(ch) else {
            continue;
        };
        let display = format!("{name} · U+{codepoint:04X}");
        if display.to_lowercase().contains(&query_lower) {
            matches.push(make_entry(ch.to_string(), display));
            if matches.len() >= limit {
                break;
            }
        }
    }

    matches
}

fn parse_codepoint_query(query: &str) -> Option<char> {
    let trimmed = query.trim();
    let hex = trimmed
        .strip_prefix("U+")
        .or_else(|| trimmed.strip_prefix("u+"))
        .or_else(|| trimmed.strip_prefix("0x"))
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);

    if hex.is_empty() || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }

    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
}

fn make_named_unicode_entry(ch: char) -> Option<IconEntry> {
    make_unicode_entry(ch, false)
}

fn make_unicode_entry(ch: char, allow_unnamed: bool) -> Option<IconEntry> {
    if ch.is_control() {
        return None;
    }

    let label = match unicode_names::name(ch) {
        Some(name) => format!("{name} · U+{:04X}", ch as u32),
        None if allow_unnamed => format!("U+{:04X}", ch as u32),
        None => return None,
    };
    Some(make_entry(ch.to_string(), label))
}

fn build_nerd_sections(all: &[nerd_fonts::NerdFontGlyph]) -> (Vec<IconEntry>, Vec<IconEntry>) {
    let raw = include_str!("../../data/common_nerd.json");
    let common_names: Vec<String> = serde_json::from_str(raw).expect("invalid common_nerd.json");

    let common = common_names
        .iter()
        .filter_map(|name| {
            all.iter()
                .find(|glyph| &glyph.name == name)
                .map(|glyph| make_entry(glyph.icon.clone(), glyph.name.clone()))
        })
        .collect();

    let all_entries = all
        .iter()
        .map(|glyph| make_entry(glyph.icon.clone(), glyph.name.clone()))
        .collect();

    (common, all_entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str) -> IconEntry {
        make_entry("x".to_string(), name.to_string())
    }

    #[test]
    fn filter_sections_empty_query_keeps_everything() {
        let sections = vec![IconSection {
            title: "A".to_string(),
            entries: vec![entry("Fire"), entry("Water")],
        }];
        let views = filter_sections(&sections, "", SearchMode::Fuzzy);
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].entries.len(), 2);
    }

    #[test]
    fn filter_sections_drops_sections_with_no_matches() {
        let sections = vec![
            IconSection {
                title: "A".to_string(),
                entries: vec![entry("Fire")],
            },
            IconSection {
                title: "B".to_string(),
                entries: vec![entry("Water")],
            },
        ];
        let views = filter_sections(&sections, "fire", SearchMode::Fuzzy);
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].title, "A");
    }

    #[test]
    fn filter_sections_matches_are_case_insensitive() {
        let sections = vec![IconSection {
            title: "A".to_string(),
            entries: vec![entry("Grinning Face")],
        }];
        let views = filter_sections(&sections, "GRIN", SearchMode::Fuzzy);
        assert_eq!(views[0].entries.len(), 1);
    }

    #[test]
    fn filter_sections_simple_mode_rejects_typos() {
        let sections = vec![IconSection {
            title: "A".to_string(),
            entries: vec![entry("Grinning Face")],
        }];
        let views = filter_sections(&sections, "grining", SearchMode::Simple);
        assert!(views.is_empty());
    }

    #[test]
    fn filter_sections_simple_mode_accepts_substring() {
        let sections = vec![IconSection {
            title: "A".to_string(),
            entries: vec![entry("Grinning Face")],
        }];
        let views = filter_sections(&sections, "grin", SearchMode::Simple);
        assert_eq!(views[0].entries.len(), 1);
    }

    #[test]
    fn filter_sections_ranks_exact_then_word_then_prefix_then_substring() {
        let sections = vec![IconSection {
            title: "A".to_string(),
            entries: vec![
                entry("teddy bear"),
                entry("bearded person"),
                entry("forbearance"),
                entry("bear"),
            ],
        }];
        let views = filter_sections(&sections, "bear", SearchMode::Simple);
        let names: Vec<&str> = views[0].entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            ["bear", "teddy bear", "bearded person", "forbearance"]
        );
    }

    #[test]
    fn emoji_search_puts_best_match_first() {
        let sections = vec![IconSection {
            title: "A".to_string(),
            entries: build_emoji_all(&load_emoji_keywords()),
        }];
        for (query, icon) in [
            ("bear", "🐻"),
            ("cog", "⚙\u{fe0f}"),
            (":D", "😄"),
            (":)", "🙂"),
            (":(", "🙁"),
            ("<3", "❤\u{fe0f}"),
        ] {
            let views = filter_sections(&sections, query, SearchMode::Fuzzy);
            assert_eq!(views[0].entries[0].icon, icon, "{query}");
        }
    }

    #[test]
    fn emoji_found_by_keyword_not_in_name() {
        let sections = vec![IconSection {
            title: "A".to_string(),
            entries: build_emoji_all(&load_emoji_keywords()),
        }];
        for (query, icon) in [
            ("coffee", "☕"),
            ("devil", "😈"),
            ("+1", "👍"),
            (":D", "😄"),
            ("<3", "❤\u{fe0f}"),
        ] {
            let views = filter_sections(&sections, query, SearchMode::Simple);
            assert!(
                views[0].entries.iter().any(|e| e.icon == icon),
                "{query} should find {icon}"
            );
        }
    }

    #[test]
    fn fuzzy_match_tolerates_a_small_typo() {
        assert!(fuzzy_match("grinning face", "grining"));
    }

    #[test]
    fn fuzzy_match_rejects_unrelated_query() {
        assert!(!fuzzy_match("grinning face", "xyz"));
    }

    #[test]
    fn word_match_accepts_substring_regardless_of_length() {
        assert!(word_match("ab", "cab"));
    }

    #[test]
    fn word_match_rejects_short_words_beyond_zero_edit_distance() {
        assert!(!word_match("ab", "xy"));
    }

    #[test]
    fn levenshtein_matches_known_distances() {
        assert_eq!(levenshtein("kitten", "sitting"), 3);
        assert_eq!(levenshtein("same", "same"), 0);
    }

    #[test]
    fn parse_hex_accepts_0x_prefix_and_either_case() {
        assert_eq!(parse_hex("0x1F600"), Some(0x1F600));
        assert_eq!(parse_hex("0X1f600"), Some(0x1F600));
        assert_eq!(parse_hex("1F600"), Some(0x1F600));
        assert_eq!(parse_hex("not-hex"), None);
    }

    #[test]
    fn parse_codepoint_query_accepts_u_plus_and_0x_forms() {
        assert_eq!(parse_codepoint_query("U+1F600"), char::from_u32(0x1F600));
        assert_eq!(parse_codepoint_query("u+1f600"), char::from_u32(0x1F600));
        assert_eq!(parse_codepoint_query("0x41"), Some('A'));
        assert_eq!(parse_codepoint_query("not-hex"), None);
    }

    #[test]
    fn resolve_unicode_query_prefers_direct_char_then_codepoint() {
        assert_eq!(resolve_unicode_query("A"), Some('A'));
        assert_eq!(resolve_unicode_query("U+0041"), Some('A'));
    }

    #[test]
    fn should_scan_unicode_names_skips_empty_and_single_char_queries() {
        assert!(!should_scan_unicode_names(""));
        assert!(!should_scan_unicode_names("a"));
        assert!(should_scan_unicode_names("smile"));
    }

    #[test]
    fn make_unicode_entry_rejects_control_characters() {
        assert!(make_unicode_entry('\u{0007}', true).is_none());
    }

    #[test]
    fn make_named_unicode_entry_requires_a_known_name() {
        // U+E000 is in the Private Use Area and has no Unicode name.
        let unnamed = char::from_u32(0xE000).unwrap();
        assert!(make_named_unicode_entry(unnamed).is_none());
        assert!(make_unicode_entry(unnamed, true).is_some());
    }

    #[test]
    fn prefixed_sections_skips_redundant_category_title() {
        let sections = vec![IconSection {
            title: "Kaomoji".to_string(),
            entries: vec![entry("x")],
        }];
        let out = prefixed_sections("Kaomoji", &sections);
        assert_eq!(out[0].title, "Kaomoji");

        let sections = vec![IconSection {
            title: "Common Emoji".to_string(),
            entries: vec![entry("x")],
        }];
        let out = prefixed_sections("Emoji", &sections);
        assert_eq!(out[0].title, "Emoji · Common Emoji");
    }

    fn section(title: &str) -> Vec<IconSection> {
        vec![IconSection {
            title: title.to_string(),
            entries: vec![entry("bear")],
        }]
    }

    fn all_titles(enabled_tabs: &[IconPickerTab]) -> Vec<String> {
        build_all_sections(
            enabled_tabs,
            &section("Emoji"),
            &section("Kaomoji"),
            &section("Unicode"),
            &section("Nerd Font"),
        )
        .into_iter()
        .map(|s| s.title)
        .collect()
    }

    #[test]
    fn build_all_sections_follows_tab_order() {
        let tabs = [
            IconPickerTab::All,
            IconPickerTab::Kaomoji,
            IconPickerTab::Emoji,
            IconPickerTab::NerdFont,
            IconPickerTab::Unicode,
        ];
        assert_eq!(
            all_titles(&tabs),
            ["Kaomoji", "Emoji", "Nerd Font", "Unicode"]
        );
    }

    #[test]
    fn build_all_sections_excludes_disabled_tabs() {
        let tabs = [
            IconPickerTab::NerdFont,
            IconPickerTab::All,
            IconPickerTab::Emoji,
        ];
        assert_eq!(all_titles(&tabs), ["Nerd Font", "Emoji"]);
    }

    #[test]
    fn parse_kaomoji_json_reads_icon_and_name() {
        let raw = r#"[{"icon": "(o_o)", "name": "surprised"}]"#;
        let entries = parse_kaomoji_json(raw).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].icon, "(o_o)");
        assert_eq!(entries[0].name, "surprised");
    }

    #[test]
    fn parse_kaomoji_json_rejects_invalid_json() {
        assert!(parse_kaomoji_json("not json").is_err());
    }

    #[test]
    fn load_custom_kaomoji_errs_on_missing_file() {
        let result = load_custom_kaomoji(Path::new("/nonexistent/latuicon-test-kaomoji.json"));
        assert!(result.is_err());
    }
}
