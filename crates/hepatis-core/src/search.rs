//! Searching titles: exact, fuzzy, regular expression, or all three in turn.
//!
//! A match carries the character ranges to highlight.

use std::collections::HashMap;
use std::ops::Range;

use regex::Regex;

use crate::settings::SearchMode;

/// One title that matched, by its position in the list that was searched.
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub index: usize,
    /// Lower is better. Only fuzzy matches are scored.
    pub score: Option<f64>,
    /// Character offsets into the title.
    pub ranges: Vec<Range<usize>>,
}

/// Titles longer than this are searched fuzzily only up to here.
const FUZZY_LIMIT: usize = 5_000;
/// Found by Maccy by trial and error.
const FUZZY_THRESHOLD: f64 = 0.7;

/// The titles that match `query`, in list order — fuzzy matches best first.
/// An empty query matches everything.
pub fn search(query: &str, titles: &[&str], mode: SearchMode) -> Vec<Match> {
    if query.is_empty() {
        return (0..titles.len())
            .map(|index| Match { index, score: None, ranges: Vec::new() })
            .collect();
    }
    match mode {
        SearchMode::Exact => exact(query, titles),
        SearchMode::Regexp => regexp(query, titles),
        SearchMode::Fuzzy => fuzzy(query, titles),
        SearchMode::Mixed => {
            let found = exact(query, titles);
            if !found.is_empty() {
                return found;
            }
            let found = regexp(query, titles);
            if !found.is_empty() {
                return found;
            }
            fuzzy(query, titles)
        }
    }
}

/// Case-insensitive substring. Diacritics are not folded: é is not e.
fn exact(query: &str, titles: &[&str]) -> Vec<Match> {
    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    titles
        .iter()
        .enumerate()
        .filter_map(|(index, title)| {
            let range = find_folded(title, &needle)?;
            Some(Match { index, score: None, ranges: vec![range] })
        })
        .collect()
}

/// The first place `needle` (already lower case) occurs in `title`, as
/// character offsets into `title`.
fn find_folded(title: &str, needle: &[char]) -> Option<Range<usize>> {
    // Lower-casing can turn one character into several; remember which
    // character of the title each folded one came from.
    let mut folded = Vec::new();
    let mut origin = Vec::new();
    for (i, c) in title.chars().enumerate() {
        for lower in c.to_lowercase() {
            folded.push(lower);
            origin.push(i);
        }
    }
    if needle.is_empty() || needle.len() > folded.len() {
        return None;
    }
    let at = folded.windows(needle.len()).position(|window| window == needle)?;
    Some(origin[at]..origin[at + needle.len() - 1] + 1)
}

/// A query that is not a valid pattern matches nothing.
fn regexp(query: &str, titles: &[&str]) -> Vec<Match> {
    let Ok(regex) = Regex::new(query) else { return Vec::new() };
    titles
        .iter()
        .enumerate()
        .filter_map(|(index, title)| {
            let found = regex.find(title)?;
            let start = title[..found.start()].chars().count();
            let end = start + found.as_str().chars().count();
            Some(Match { index, score: None, ranges: vec![start..end] })
        })
        .collect()
}

fn fuzzy(query: &str, titles: &[&str]) -> Vec<Match> {
    let Some(pattern) = Pattern::new(query) else { return Vec::new() };
    let mut found: Vec<Match> = titles
        .iter()
        .enumerate()
        .filter_map(|(index, title)| {
            let text: Vec<char> = title.chars().take(FUZZY_LIMIT + 1).collect();
            let (score, ranges) = pattern.search(&text)?;
            Some(Match { index, score: Some(score), ranges })
        })
        .collect();
    found.sort_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal));
    found
}

/// The Bitap search Fuse does: a match may have errors, and is scored by how
/// many it has and how far from the start it sits. Written from the
/// algorithm, with Fuse's defaults (location 0, distance 100).
struct Pattern {
    text: Vec<char>,
    mask: u64,
    alphabet: HashMap<char, u64>,
}

const DISTANCE: f64 = 100.0;

impl Pattern {
    /// None for an empty query, or one too long for a machine word.
    fn new(query: &str) -> Option<Self> {
        let text: Vec<char> = query.to_lowercase().chars().collect();
        let len = text.len();
        if len == 0 || len > 64 {
            return None;
        }
        let mut alphabet = HashMap::new();
        for (i, c) in text.iter().enumerate() {
            *alphabet.entry(*c).or_insert(0u64) |= 1 << (len - i - 1);
        }
        Some(Self { text, mask: 1 << (len - 1), alphabet })
    }

    fn score(&self, errors: usize, at: usize) -> f64 {
        errors as f64 / self.text.len() as f64 + at as f64 / DISTANCE
    }

    fn search(&self, title: &[char]) -> Option<(f64, Vec<Range<usize>>)> {
        let text: Vec<char> = title.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
        let (len, text_len) = (self.text.len(), text.len());
        if text == self.text {
            return Some((0.0, vec![0..text_len]));
        }

        // An exact occurrence tightens the threshold before the fuzzy passes.
        let mut threshold = FUZZY_THRESHOLD;
        if len <= text_len {
            let mut occurrences =
                text.windows(len).enumerate().filter(|(_, w)| *w == &self.text[..]);
            if let Some((first, _)) = occurrences.next() {
                threshold = threshold.min(self.score(0, first));
            }
        }

        let mut matched = vec![false; text_len];
        let mut best: Option<usize> = None;
        let mut score = 1.0;
        let mut bin_max = len + text_len;
        let mut last: Vec<u64> = Vec::new();

        for errors in 0..len {
            // How far from the start a match with this many errors may sit
            // and still beat the threshold.
            let (mut bin_min, mut bin_mid) = (0, bin_max);
            while bin_min < bin_mid {
                if self.score(errors, bin_mid) <= threshold {
                    bin_min = bin_mid;
                } else {
                    bin_max = bin_mid;
                }
                bin_mid = (bin_max - bin_min) / 2 + bin_min;
            }
            bin_max = bin_mid;

            let mut start = 1;
            let finish = bin_mid.min(text_len) + len;
            let mut bits = vec![0u64; finish + 2];
            bits[finish + 1] = if errors == 0 { 0 } else { (1u64 << errors) - 1 };

            let mut j = finish;
            while j >= start {
                let at = j - 1;
                let char_match =
                    text.get(at).and_then(|c| self.alphabet.get(c)).copied().unwrap_or(0);
                if char_match != 0 {
                    matched[at] = true;
                }
                bits[j] = ((bits[j + 1] << 1) | 1) & char_match;
                if errors > 0 {
                    bits[j] |= (((last[j + 1] | last[j]) << 1) | 1) | last[j + 1];
                }
                if bits[j] & self.mask != 0 {
                    score = self.score(errors, at);
                    if score <= threshold {
                        threshold = score;
                        best = Some(at);
                        if at == 0 {
                            break;
                        }
                        // Nothing nearer the start than the start itself.
                        start = 1;
                    }
                }
                j -= 1;
            }

            if self.score(errors + 1, 0) > threshold {
                break;
            }
            last = bits;
        }

        best.map(|_| (score, runs(&matched)))
    }
}

/// The runs of matched characters.
fn runs(matched: &[bool]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, hit) in matched.iter().enumerate() {
        match (hit, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push(s..i);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push(s..matched.len());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indexes(found: &[Match]) -> Vec<usize> {
        found.iter().map(|m| m.index).collect()
    }

    const TITLES: [&str; 5] =
        ["Hello World", "git commit --amend", "Café au lait", "中文剪贴板历史", "hello again"];

    #[test]
    fn an_empty_query_matches_everything_in_order() {
        let found = search("", &TITLES, SearchMode::Exact);
        assert_eq!(indexes(&found), [0, 1, 2, 3, 4]);
        assert!(found.iter().all(|m| m.ranges.is_empty()));
    }

    #[test]
    fn exact_ignores_case_and_reports_where() {
        let found = search("WORLD", &TITLES, SearchMode::Exact);
        assert_eq!(indexes(&found), [0]);
        assert_eq!(found[0].ranges, [6..11]);
        assert_eq!(indexes(&search("hello", &TITLES, SearchMode::Exact)), [0, 4]);
    }

    #[test]
    fn exact_keeps_diacritics_apart() {
        assert_eq!(indexes(&search("cafe", &TITLES, SearchMode::Exact)), [] as [usize; 0]);
        assert_eq!(indexes(&search("café", &TITLES, SearchMode::Exact)), [2]);
    }

    #[test]
    fn exact_finds_chinese_and_counts_characters_not_bytes() {
        let found = search("剪贴板", &TITLES, SearchMode::Exact);
        assert_eq!(indexes(&found), [3]);
        assert_eq!(found[0].ranges, [2..5]);
    }

    #[test]
    fn a_character_that_grows_when_lowered_keeps_the_range_in_the_title() {
        // İ lowers to two characters.
        let found = search("b", &["İb"], SearchMode::Exact);
        assert_eq!(found[0].ranges, [1..2]);
    }

    #[test]
    fn regexp_matches_patterns() {
        let found = search(r"--\w+$", &TITLES, SearchMode::Regexp);
        assert_eq!(indexes(&found), [1]);
        assert_eq!(found[0].ranges, [11..18]);
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn regexp_ranges_count_characters() {
        let found = search("历史", &TITLES, SearchMode::Regexp);
        assert_eq!(found[0].ranges, [5..7]);
    }

    #[test]
    fn a_broken_pattern_matches_nothing() {
        assert!(search("(", &TITLES, SearchMode::Regexp).is_empty());
    }

    #[test]
    fn fuzzy_tolerates_a_typo_and_ranks_the_closer_match_first() {
        let found = search("helo", &TITLES, SearchMode::Fuzzy);
        let found = indexes(&found);
        assert!(found.contains(&0) && found.contains(&4), "{found:?}");
        let exact = search("hello again", &TITLES, SearchMode::Fuzzy);
        assert_eq!(exact[0].index, 4);
        assert_eq!(exact[0].score, Some(0.0));
    }

    #[test]
    fn fuzzy_rejects_what_is_nothing_like_the_query() {
        assert!(search("zzzzqqqq", &["hello"], SearchMode::Fuzzy).is_empty());
    }

    #[test]
    fn fuzzy_highlights_the_matched_runs() {
        let found = search("hello", &["say hello"], SearchMode::Fuzzy);
        assert_eq!(found.len(), 1);
        assert!(found[0].ranges.contains(&(4..9)), "{:?}", found[0].ranges);
    }

    #[test]
    fn a_fuzzy_query_too_long_for_the_algorithm_matches_nothing() {
        assert!(search(&"a".repeat(65), &[&"a".repeat(65)[..]], SearchMode::Fuzzy).is_empty());
    }

    #[test]
    fn mixed_tries_exact_then_regexp_then_fuzzy() {
        assert_eq!(indexes(&search("hello", &TITLES, SearchMode::Mixed)), [0, 4]);
        assert_eq!(indexes(&search(r"^git\s", &TITLES, SearchMode::Mixed)), [1]);
        assert!(indexes(&search("comit", &TITLES, SearchMode::Mixed)).contains(&1));
    }

    #[test]
    fn runs_of_matched_characters() {
        assert_eq!(runs(&[true, true, false, true]), [0..2, 3..4]);
        assert_eq!(runs(&[false, false]), [] as [Range<usize>; 0]);
    }
}
