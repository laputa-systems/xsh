//! CPython's `difflib.get_close_matches`, result for result.

use rustc_hash::FxHashMap;

/// `difflib` ignores the frequent characters of a word at least this long.
const AUTOJUNK_MIN_CHARS: usize = 200;

/// The candidates whose similarity to `word` is at least `cutoff`, best first
/// and at most `limit` of them. Equal scores are ordered by descending text,
/// and repeated candidates are kept.
pub(crate) fn close_matches<'a>(
    word: &str,
    candidates: impl IntoIterator<Item = &'a str>,
    limit: usize,
    cutoff: f64,
) -> Vec<&'a str> {
    let word = Word::new(word);
    let mut scored: Vec<(f64, &str)> = candidates
        .into_iter()
        .filter_map(|candidate| Some((word.score(candidate, cutoff)?, candidate)))
        .collect();
    scored.sort_by(|left, right| right.0.total_cmp(&left.0).then_with(|| right.1.cmp(left.1)));
    scored.into_iter().take(limit).map(|(_, candidate)| candidate).collect()
}

struct Word {
    chars: Vec<char>,
    counts: FxHashMap<char, usize>,
    /// Ascending positions of each character that can start a matching run.
    positions: FxHashMap<char, Vec<usize>>,
}

impl Word {
    fn new(word: &str) -> Self {
        let chars: Vec<char> = word.chars().collect();
        let mut positions = FxHashMap::<char, Vec<usize>>::default();
        for (index, &ch) in chars.iter().enumerate() {
            positions.entry(ch).or_default().push(index);
        }
        let counts = positions.iter().map(|(&ch, at)| (ch, at.len())).collect();
        if chars.len() >= AUTOJUNK_MIN_CHARS {
            let popular_above = chars.len() / 100 + 1;
            positions.retain(|_, at| at.len() <= popular_above);
        }
        Self { chars, counts, positions }
    }

    /// The similarity ratio of `candidate`, when it reaches `cutoff`.
    fn score(&self, candidate: &str, cutoff: f64) -> Option<f64> {
        let candidate: Vec<char> = candidate.chars().collect();
        let total = candidate.len() + self.chars.len();
        let ratio = |matched: usize| {
            if total == 0 { 1.0 } else { 2.0 * matched as f64 / total as f64 }
        };
        // Both bounds are never below the ratio, so they only save work.
        if ratio(candidate.len().min(self.chars.len())) < cutoff
            || ratio(self.shared_chars(&candidate)) < cutoff
        {
            return None;
        }
        Some(ratio(self.matched_chars(&candidate))).filter(|&score| score >= cutoff)
    }

    fn shared_chars(&self, candidate: &[char]) -> usize {
        let mut available = self.counts.clone();
        candidate
            .iter()
            .filter(|&ch| {
                available.get_mut(ch).is_some_and(|left| {
                    let found = *left > 0;
                    *left = left.saturating_sub(1);
                    found
                })
            })
            .count()
    }

    /// Total length of the matching blocks: the longest common run, then the
    /// same on each side of it.
    fn matched_chars(&self, candidate: &[char]) -> usize {
        let mut matched = 0;
        let mut pending = vec![(0, candidate.len(), 0, self.chars.len())];
        while let Some((low, high, word_low, word_high)) = pending.pop() {
            let (start, word_start, size) =
                self.longest_match(candidate, low, high, word_low, word_high);
            if size == 0 {
                continue;
            }
            matched += size;
            if low < start && word_low < word_start {
                pending.push((low, start, word_low, word_start));
            }
            if start + size < high && word_start + size < word_high {
                pending.push((start + size, high, word_start + size, word_high));
            }
        }
        matched
    }

    /// The earliest longest common run of `candidate[low..high]` and
    /// `word[word_low..word_high]`, as both starts and its length.
    fn longest_match(
        &self,
        candidate: &[char],
        low: usize,
        high: usize,
        word_low: usize,
        word_high: usize,
    ) -> (usize, usize, usize) {
        let (mut start, mut word_start, mut size) = (low, word_low, 0);
        let mut previous = FxHashMap::<usize, usize>::default();
        let mut current = FxHashMap::<usize, usize>::default();
        for (index, ch) in candidate.iter().enumerate().take(high).skip(low) {
            current.clear();
            for &at in self.positions.get(ch).map_or(&[][..], Vec::as_slice) {
                if at < word_low {
                    continue;
                }
                if at >= word_high {
                    break;
                }
                let run = 1 + at.checked_sub(1).and_then(|before| previous.get(&before)).map_or(0, |run| *run);
                current.insert(at, run);
                if run > size {
                    (start, word_start, size) = (index + 1 - run, at + 1 - run, run);
                }
            }
            std::mem::swap(&mut previous, &mut current);
        }
        // A run may continue through characters that cannot start one.
        while start > low && word_start > word_low && candidate[start - 1] == self.chars[word_start - 1] {
            (start, word_start, size) = (start - 1, word_start - 1, size + 1);
        }
        while start + size < high
            && word_start + size < word_high
            && candidate[start + size] == self.chars[word_start + size]
        {
            size += 1;
        }
        (start, word_start, size)
    }
}
