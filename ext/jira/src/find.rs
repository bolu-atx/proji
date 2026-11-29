//! Quick find (story 6.1): find any saved issue by key or title.
//!
//! Pure data logic: no SQL, no network, no I/O and no clock. The caller reads
//! the saved issues and hands the normal ones to [`FindIndex::build`] as plain
//! [`IssueInput`] values. The caller leaves out context issues: they never
//! show in quick find (`docs/relationships.md` says context issues are "not
//! in counts, the status layout or quick find"). [`FindIndex::build`] also
//! skips any input with `is_context` set, so a caller that passes everything
//! still hides them.
//!
//! The index keeps a lower-cased form of each key and title, so a search does
//! not redo that work for every issue. Case is ignored with Unicode
//! lower-casing (`char::to_lowercase`, no locale rules), never ASCII-only.
//! There is no fuzzy matching: every query word must appear in the key or the
//! title, and punctuation only ever matches itself, so it can never match
//! everything or panic.
//!
//! Ranking, best first:
//!
//! 1. The whole text is the key (`APP-142`).
//! 2. The key's number alone (`142` finds `APP-142` and `OPS-142`).
//! 3. A key prefix (`APP-14`; `app142` also finds `APP-142`). Every word of a
//!    longer text must match the key for this rank.
//! 4. The title starts with the whole text.
//! 5. Every word starts a word in the title.
//! 6. The words are anywhere in the key or title.
//!
//! Within one rank, open issues come before done ones (an unknown status counts
//! as open here, only for the order), then the newest update, then the key
//! (the project as text, the number as a number), then the ID.

use std::cmp::Ordering;
use std::collections::HashSet;

use crate::views::StatusKind;
use crate::views::load::id_order;
use crate::views::sort::key_parts;
use crate::views::text;

#[cfg(test)]
#[path = "find/tests.rs"]
mod tests;

/// How many characters of the search text are used. The rest is ignored.
pub const MAX_QUERY_CHARS: usize = 200;

/// One saved issue for the index. The caller leaves out context issues; the
/// index also checks `is_context`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueInput {
    /// Jira's issue ID. It never changes.
    pub id: String,
    /// The issue key, such as `APP-142`.
    pub key: String,
    /// The title.
    pub title: String,
    /// The status category key, if known.
    pub status_category: Option<String>,
    /// The status name, if known.
    pub status_name: Option<String>,
    /// The parent's key, if any.
    pub parent_key: Option<String>,
    /// UTC `YYYY-MM-DDTHH:MM:SSZ`, if known.
    pub updated: Option<String>,
    /// The project ID, if known.
    pub project_id: Option<String>,
    /// True for a parent saved only for context. Never shown: the caller
    /// leaves these out, and the index skips them too.
    pub is_context: bool,
}

/// One found issue, ready to draw. TSX draws these rows and handles input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundIssue {
    /// Jira's issue ID.
    pub id: String,
    /// The issue key.
    pub key: String,
    /// The title.
    pub title: String,
    /// The icon, from the status category.
    pub status_kind: StatusKind,
    /// The status name, or `No status`.
    pub status_name: String,
    /// The parent's key, if any.
    pub parent_key: Option<String>,
    /// The project ID, if known. Kept from the input for later stories (views
    /// group by project); the rank never uses it.
    pub project_id: Option<String>,
    /// Where the query matched the key: character ranges in the original key.
    pub key_ranges: Vec<(usize, usize)>,
    /// Where the query matched the title: character ranges in the original
    /// title.
    pub title_ranges: Vec<(usize, usize)>,
    /// The name a screen reader says.
    pub name: String,
}

/// What one search returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchOutput {
    /// The best matches, at most the asked limit, in rank order.
    pub results: Vec<FoundIssue>,
    /// How many issues matched, before the limit.
    pub total: usize,
    /// `Showing 50 of 312` when matches were cut, else `None`.
    pub cut_text: Option<String>,
    /// Why there is nothing to show when no issue matched, else `None`.
    pub empty_text: Option<String>,
}

/// `Showing 50 of 312`: how many of the matches are shown.
pub fn cut_text(shown: usize, total: usize) -> String {
    format!("Showing {shown} of {total}")
}

/// Why a search with text shows nothing: `No issues match "foo".`
pub fn no_match_text(query: &str) -> String {
    format!("No issues match \"{query}\".")
}

/// Why an empty search shows nothing: there is no open issue.
pub fn no_open_text() -> String {
    "No open issues.".to_owned()
}

/// The name a screen reader says for one found issue.
pub fn accessible_name(
    key: &str,
    title: &str,
    status_name: &str,
    parent_key: Option<&str>,
) -> String {
    let mut name = format!("{key}, {title}. Status: {status_name}.");
    if let Some(parent) = parent_key {
        name.push_str(&format!(" Parent: {parent}."));
    }
    name
}

/// Lower-cased characters of `text`, with the original character index of each
/// one. One character can lower-case to several (such as `İ` to `i` plus
/// U+0307 COMBINING DOT ABOVE); the dot is dropped so that `İ` matches a
/// plain `i`, and every other mark stays, so accents still matter. A match in
/// the lower-cased form maps back to the original text through these indices.
fn lowered(text: &str) -> (Vec<char>, Vec<usize>) {
    let mut chars = Vec::new();
    let mut map = Vec::new();
    for (at, ch) in text.chars().enumerate() {
        for plain in ch.to_lowercase() {
            if plain == '\u{307}' {
                continue;
            }
            chars.push(plain);
            map.push(at);
        }
    }
    (chars, map)
}

/// The original character range of `lower[start..start + len]`.
fn original_range(map: &[usize], start: usize, len: usize) -> (usize, usize) {
    (map[start], map[start + len - 1] + 1)
}

/// The first character index where `needle` appears in `hay`, if any.
fn find_sub(hay: &[char], needle: &[char]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// True if every character is an ASCII digit. Empty is false.
fn is_number(word: &[char]) -> bool {
    !word.is_empty() && word.iter().all(|c| c.is_ascii_digit())
}

/// True if two digit strings are the same number (`0142` is `142`).
fn number_eq(a: &[char], b: &[char]) -> bool {
    fn strip(mut rest: &[char]) -> &[char] {
        while rest.len() > 1 && rest[0] == '0' {
            rest = &rest[1..];
        }
        rest
    }
    strip(a) == strip(b)
}

/// The number part of a lower-cased key: `142` starts at 4 in `app-142`.
/// Anything without trailing ASCII digits after a dash has none.
fn number_part(key_lower: &[char]) -> Option<(usize, usize)> {
    let dash = key_lower.iter().rposition(|c| *c == '-')?;
    let start = dash + 1;
    let digits = &key_lower[start..];
    if !digits.is_empty() && digits.iter().all(|c| c.is_ascii_digit()) {
        Some((start, digits.len()))
    } else {
        None
    }
}

/// The lower-cased key without dashes, with the key index of each character.
fn flat_key(key_lower: &[char]) -> (Vec<char>, Vec<usize>) {
    let mut flat = Vec::new();
    let mut map = Vec::new();
    for (at, ch) in key_lower.iter().enumerate() {
        if *ch != '-' {
            flat.push(*ch);
            map.push(at);
        }
    }
    (flat, map)
}

/// One indexed issue: the original texts plus their lower-cased forms.
#[derive(Debug, Clone)]
struct Entry {
    id: String,
    key: String,
    title: String,
    status_kind: StatusKind,
    status_name: String,
    parent_key: Option<String>,
    updated: Option<String>,
    project_id: Option<String>,
    done: bool,
    key_lower: Vec<char>,
    key_map: Vec<usize>,
    key_flat: Vec<char>,
    flat_map: Vec<usize>,
    number: Option<(usize, usize)>,
    title_lower: Vec<char>,
    title_map: Vec<usize>,
}

impl Entry {
    /// The indexed form of one issue.
    fn new(input: &IssueInput) -> Entry {
        let (key_lower, key_map) = lowered(&input.key);
        let (key_flat, flat_map) = flat_key(&key_lower);
        let number = number_part(&key_lower);
        let (title_lower, title_map) = lowered(&input.title);
        Entry {
            id: input.id.clone(),
            key: input.key.clone(),
            title: input.title.clone(),
            status_kind: text::status_kind(input.status_category.as_deref()),
            status_name: input
                .status_name
                .clone()
                .unwrap_or_else(|| "No status".to_owned()),
            parent_key: input.parent_key.clone(),
            updated: input.updated.clone(),
            project_id: input.project_id.clone(),
            done: input.status_category.as_deref() == Some("done"),
            key_lower,
            key_map,
            key_flat,
            flat_map,
            number,
            title_lower,
            title_map,
        }
    }
}

/// One match: its entry, its rank, and where the query matched.
struct Hit {
    entry: usize,
    rank: u8,
    key_ranges: Vec<(usize, usize)>,
    title_ranges: Vec<(usize, usize)>,
}

/// Where one query word matched the entry's key, as an original character
/// range: a key prefix, a dash-free prefix (`app142`), or the number part.
fn key_word_range(entry: &Entry, word: &[char]) -> Option<(usize, usize)> {
    if entry.key_lower.starts_with(word) {
        Some(original_range(&entry.key_map, 0, word.len()))
    } else if entry.key_flat.starts_with(word) {
        let first = entry.key_map[entry.flat_map[0]];
        let last = entry.key_map[entry.flat_map[word.len() - 1]];
        Some((first, last + 1))
    } else if is_number(word) {
        let (start, len) = entry.number?;
        if number_eq(&entry.key_lower[start..start + len], word) {
            Some(original_range(&entry.key_map, start, len))
        } else {
            None
        }
    } else {
        None
    }
}

/// True if `word` starts a word in the title. Title words are runs of letters
/// and numbers; anything else splits them.
fn word_starts_title(entry: &Entry, word: &[char]) -> bool {
    let mut at = 0;
    while at < entry.title_lower.len() {
        while at < entry.title_lower.len() && !entry.title_lower[at].is_alphanumeric() {
            at += 1;
        }
        let mut len = 0;
        while at + len < entry.title_lower.len()
            && len < word.len()
            && entry.title_lower[at + len] == word[len]
        {
            len += 1;
        }
        if len == word.len() {
            return true;
        }
        while at < entry.title_lower.len() && entry.title_lower[at].is_alphanumeric() {
            at += 1;
        }
    }
    false
}

/// How two matches compare: the rank, then open before done, then the newest
/// update (missing goes last), then the key (the project as text, the number
/// as a number, then the whole key), then the ID.
fn compare_hits(a: &Hit, b: &Hit, entries: &[Entry]) -> Ordering {
    let (x, y) = (&entries[a.entry], &entries[b.entry]);
    a.rank
        .cmp(&b.rank)
        .then_with(|| x.done.cmp(&y.done))
        .then_with(|| y.updated.cmp(&x.updated))
        .then_with(|| {
            key_parts(&x.key)
                .cmp(&key_parts(&y.key))
                .then_with(|| x.key.cmp(&y.key))
        })
        .then_with(|| id_order(&x.id, &y.id))
}

/// The index for quick find. Build once from plain data, search many times.
///
/// One search walks the index once, with no regex. Issues that do not match
/// cost only that walk: ranges and result rows are built for matches alone,
/// and only the shown top N are sorted when there are more matches than that.
#[derive(Debug, Clone, Default)]
pub struct FindIndex {
    entries: Vec<Entry>,
}

impl FindIndex {
    /// Builds the index. Context issues are skipped: the caller leaves them
    /// out, and any input with `is_context` set is skipped here too. If an ID
    /// appears twice, the first entry wins.
    pub fn build(issues: &[IssueInput]) -> FindIndex {
        let mut seen = HashSet::new();
        let mut entries = Vec::new();
        for input in issues {
            if input.is_context || !seen.insert(input.id.as_str()) {
                continue;
            }
            entries.push(Entry::new(input));
        }
        FindIndex { entries }
    }

    /// How many issues the index holds.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True if the index holds no issue.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Finds at most `limit` issues for `text`. Only the first 200 characters
    /// of the trimmed text are used. Empty text returns the most recently
    /// updated open issues.
    pub fn search(&self, text: &str, limit: usize) -> SearchOutput {
        let query: String = text.trim().chars().take(MAX_QUERY_CHARS).collect();
        if query.is_empty() {
            return self.search_open(limit);
        }
        let (whole, _) = lowered(&query);
        let words: Vec<Vec<char>> = whole
            .split(|c: &char| c.is_whitespace())
            .filter(|w| !w.is_empty())
            .map(|w| w.to_vec())
            .collect();
        // Nothing is left of text that is only a dropped mark (see `lowered`). It matches nothing.
        if words.is_empty() {
            return self.finish(Vec::new(), limit, no_match_text(&query));
        }
        let mut hits = Vec::new();
        for (at, entry) in self.entries.iter().enumerate() {
            if let Some(hit) = match_entry(entry, &whole, &words, at) {
                hits.push(hit);
            }
        }
        self.finish(hits, limit, no_match_text(&query))
    }

    /// The most recently updated open issues, at most `limit` of them. Unknown
    /// statuses count as open here, only for this order.
    fn search_open(&self, limit: usize) -> SearchOutput {
        let mut hits: Vec<Hit> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| !entry.done)
            .map(|(at, _)| Hit {
                entry: at,
                rank: 0,
                key_ranges: Vec::new(),
                title_ranges: Vec::new(),
            })
            .collect();
        let total = hits.len();
        let shown = results_len(&hits, limit);
        self.top(&mut hits, limit);
        let results = self.rows(&hits);
        SearchOutput {
            results,
            total,
            cut_text: cut_text_opt(shown, total),
            empty_text: if total == 0 {
                Some(no_open_text())
            } else {
                None
            },
        }
    }

    /// Sorts the best `limit` hits first and drops the rest. Sorting every
    /// match is skipped when a cut is needed.
    fn top(&self, hits: &mut Vec<Hit>, limit: usize) {
        if hits.len() > limit {
            let entries = &self.entries;
            hits.select_nth_unstable_by(limit, |a, b| compare_hits(a, b, entries));
            hits.truncate(limit);
        }
        let entries = &self.entries;
        hits.sort_by(|a, b| compare_hits(a, b, entries));
    }

    /// Builds the output rows from sorted hits.
    fn rows(&self, hits: &[Hit]) -> Vec<FoundIssue> {
        hits.iter()
            .map(|hit| {
                let entry = &self.entries[hit.entry];
                let mut key_ranges = hit.key_ranges.clone();
                let mut title_ranges = hit.title_ranges.clone();
                key_ranges.sort();
                title_ranges.sort();
                FoundIssue {
                    id: entry.id.clone(),
                    key: entry.key.clone(),
                    title: entry.title.clone(),
                    status_kind: entry.status_kind,
                    status_name: entry.status_name.clone(),
                    parent_key: entry.parent_key.clone(),
                    project_id: entry.project_id.clone(),
                    key_ranges,
                    title_ranges,
                    name: accessible_name(
                        &entry.key,
                        &entry.title,
                        &entry.status_name,
                        entry.parent_key.as_deref(),
                    ),
                }
            })
            .collect()
    }

    /// Trims sorted hits to the output: at most `limit` rows, the total before
    /// the cut, and the cut or empty text.
    fn finish(&self, mut hits: Vec<Hit>, limit: usize, empty_text: String) -> SearchOutput {
        let total = hits.len();
        self.top(&mut hits, limit);
        let results = self.rows(&hits);
        let cut_text = cut_text_opt(results.len(), total);
        SearchOutput {
            results,
            total,
            cut_text,
            empty_text: if total == 0 { Some(empty_text) } else { None },
        }
    }
}

/// `Showing 50 of 312` when matches were cut, else `None`.
fn cut_text_opt(shown: usize, total: usize) -> Option<String> {
    if total > shown {
        Some(cut_text(shown, total))
    } else {
        None
    }
}

/// The length the rows will have: `limit` at most, used before building them.
fn results_len(hits: &[Hit], limit: usize) -> usize {
    hits.len().min(limit)
}

/// Matches one entry against the whole lower-cased query and its words.
/// Every word must match the key or the title, else there is no match.
fn match_entry(entry: &Entry, whole: &[char], words: &[Vec<char>], at: usize) -> Option<Hit> {
    let mut key_ranges = Vec::new();
    let mut title_ranges = Vec::new();
    let mut all_key = true;
    let mut all_word_start = true;
    for word in words {
        if let Some(range) = key_word_range(entry, word) {
            key_ranges.push(range);
        } else {
            let found = find_sub(&entry.title_lower, word)?;
            title_ranges.push(original_range(&entry.title_map, found, word.len()));
            all_key = false;
        }
        if !word_starts_title(entry, word) {
            all_word_start = false;
        }
    }
    let number_word = words.len() == 1 && is_number(&words[0]);
    let number_hit = number_word
        && entry
            .number
            .is_some_and(|(start, len)| number_eq(&entry.key_lower[start..start + len], &words[0]));
    let rank = if whole == entry.key_lower.as_slice() {
        0
    } else if number_hit {
        1
    } else if all_key {
        2
    } else if entry.title_lower.starts_with(whole) {
        3
    } else if all_word_start {
        4
    } else {
        5
    };
    Some(Hit {
        entry: at,
        rank,
        key_ranges,
        title_ranges,
    })
}
