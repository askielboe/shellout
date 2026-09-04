use super::*;

#[test]
fn fuzzy_match_cases() {
    for (query, target, expected) in [
        ("", "anything", true),
        ("", "", true),
        ("test", "test", true),
        ("foo", "foobar", true),
        ("bar", "foobar", true),
        ("fb", "foobar", true),
        ("fob", "foobar", true),
        ("fbr", "foobar", true),
        ("FOO", "foobar", true),
        ("foo", "FOOBAR", true),
        ("FoO", "FoObAr", true),
        ("xyz", "foobar", false),
        ("fob", "food", false),
    ] {
        assert_eq!(fuzzy_score(query, target).is_some(), expected);
    }
}

#[test]
fn test_fuzzy_score_prefix_better_than_char_sequence() {
    let prefix_score = fuzzy_score("foo", "foobar").unwrap();
    let char_sequence_score = fuzzy_score("fbr", "foobar").unwrap();

    assert!(prefix_score > char_sequence_score);
}

#[test]
fn test_fuzzy_score_returns_scores() {
    assert!(fuzzy_score("foo", "foo").is_some());
    assert!(fuzzy_score("foo", "foobar").is_some());
    assert!(fuzzy_score("xyz", "foo").is_none());
}

#[test]
fn test_fuzzy_score_unicode_danish() {
    let good_match = fuzzy_score("Løn", "Lønoverførsel Løn").unwrap();
    let weak_match = fuzzy_score("Løn", "Wikipedia Gaver & Velgørenhed").unwrap();
    assert!(good_match > weak_match);
}

#[test]
fn test_payee_similarity_exact_match() {
    assert_eq!(payee_similarity("NETTO", "NETTO"), 1000);
}

#[test]
fn test_payee_similarity_case_insensitive() {
    assert_eq!(payee_similarity("Netto", "netto"), 1000);
    assert_eq!(payee_similarity("NETTO", "netto"), 1000);
}

#[test]
fn test_payee_similarity_empty_strings() {
    assert_eq!(payee_similarity("", "NETTO"), 0);
    assert_eq!(payee_similarity("NETTO", ""), 0);
    assert_eq!(payee_similarity("", ""), 0);
}

#[test]
fn test_payee_similarity_partial_match() {
    let score = payee_similarity("NETTO STORE", "NETTO");
    assert!(score > 0, "Expected partial match score > 0, got {}", score);
}

#[test]
fn test_payee_similarity_symmetric() {
    let score1 = payee_similarity("NETTO STORE", "NETTO");
    let score2 = payee_similarity("NETTO", "NETTO STORE");
    assert_eq!(score1, score2);
}
