//! Fuzzy matching utilities for payee similarity and search scoring.
//!
//! Provides `fuzzy_score` for ranking search results and `payee_similarity`
//! for comparing payee names across transactions.

use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{AtomKind, CaseMatching, Normalization, Pattern},
};

/// Maximum payee similarity score (exact match).
pub const MAX_SIMILARITY_SCORE: u32 = 1000;

thread_local! {
    static MATCHER: std::cell::RefCell<Matcher> = std::cell::RefCell::new(Matcher::new(Config::DEFAULT));
    static BUF: std::cell::RefCell<Vec<char>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Scores a fuzzy match of `query` against `target`.
///
/// Returns `Some(score)` if the query matches, with higher scores
/// indicating better matches. Returns `None` if there is no match.
/// An empty query matches everything with score 0.
pub fn fuzzy_score(query: &str, target: &str) -> Option<u32> {
    if query.is_empty() {
        return Some(0);
    }
    MATCHER.with(|m| {
        BUF.with(|b| {
            let mut matcher = m.borrow_mut();
            let mut buf = b.borrow_mut();
            buf.clear();
            let haystack = Utf32Str::new(target, &mut buf);
            let pattern = Pattern::new(
                query,
                CaseMatching::Ignore,
                Normalization::Smart,
                AtomKind::Fuzzy,
            );
            pattern.score(haystack, &mut matcher)
        })
    })
}

/// Computes a symmetric similarity score between two payee names.
///
/// Returns [`MAX_SIMILARITY_SCORE`] for exact (case-insensitive) matches,
/// 0 if either string is empty, and a fuzzy score otherwise.
pub fn payee_similarity(payee1: &str, payee2: &str) -> u32 {
    if payee1.is_empty() || payee2.is_empty() {
        return 0;
    }

    let p1_lower = payee1.to_lowercase();
    let p2_lower = payee2.to_lowercase();

    if p1_lower == p2_lower {
        return MAX_SIMILARITY_SCORE;
    }

    let score1 = fuzzy_score(&p1_lower, &p2_lower).unwrap_or(0);
    let score2 = fuzzy_score(&p2_lower, &p1_lower).unwrap_or(0);

    score1.max(score2).min(MAX_SIMILARITY_SCORE)
}

/// Returns whether `query` fuzzy-matches `target`.
#[cfg(test)]
pub fn fuzzy_match(query: &str, target: &str) -> bool {
    fuzzy_score(query, target).is_some()
}

#[cfg(test)]
mod tests;
