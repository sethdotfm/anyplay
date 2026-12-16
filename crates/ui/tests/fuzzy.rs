//! The pure matcher behind the FIND box of the METADATA tab.

use anyplay_ui::fuzzy::fuzzy_match;

fn score(needle: &str, haystack: &str) -> i32 {
    fuzzy_match(needle, haystack)
        .unwrap_or_else(|| panic!("{needle:?} does not match {haystack:?}"))
        .score
}

#[test]
fn fuzzy_matches_characters_in_order() {
    // The example of the ticket: the letters are in order, and not next to each other.
    assert!(fuzzy_match("mdsp", "mastering_display").is_some());
    // The same letters in another order do not match.
    assert!(fuzzy_match("pdsm", "mastering_display").is_none());
    // A letter that is not there does not match, and a letter cannot be used twice.
    assert!(fuzzy_match("mdspz", "mastering_display").is_none());
    assert!(fuzzy_match("aa", "alpha").is_some());
    assert!(fuzzy_match("aaa", "ab").is_none());
    // Case does not matter, on either side.
    assert!(fuzzy_match("MDSP", "mastering_display").is_some());
    assert!(fuzzy_match("mdsp", "Mastering_Display").is_some());
    // An empty needle matches everything and marks nothing.
    let all = fuzzy_match("", "anything").unwrap();
    assert!(all.positions.is_empty());
    // Spaces in the needle do not count.
    assert!(fuzzy_match("m d", "mastering_display").is_some());
    // An empty haystack matches nothing but the empty needle.
    assert!(fuzzy_match("a", "").is_none());
}

#[test]
fn fuzzy_ranks_contiguous_runs_above_scattered_ones() {
    assert!(score("disp", "xdisp") > score("disp", "xdxixsxp"));
    // Longer runs rank above shorter ones.
    assert!(score("rate", "frame_rate") > score("rate", "r_a_t_e_x"));
    assert!(score("abc", "xabc") > score("abc", "xabxc"));
    // A tighter match ranks above a looser one with the same letters.
    assert!(score("ab", "xaxbx") > score("ab", "xaxxxxbx"));
}

#[test]
fn fuzzy_ranks_word_starts_above_mid_word() {
    // Both match with a gap. The first has its letters at the start of a word.
    assert!(score("cr", "color_range") > score("cr", "xcxxxxrxxx"));
    assert!(score("ab", "alpha_beta") > score("ab", "xaxxxxbxxx"));
    // A word start after a space, a dot or a dash counts too.
    assert!(score("fr", "frame rate") > score("fr", "xfxxxrxx"));
    assert!(score("fr", "a.frame") > score("fr", "xfxrx"));
    // The start of the text counts as a word start.
    assert!(score("m", "mastering") > score("m", "xmastering"));
}

#[test]
fn fuzzy_returns_the_matched_positions() {
    let m = fuzzy_match("mdsp", "mastering_display").unwrap();
    // The best match takes the word starts, then the run "sp".
    assert_eq!(m.positions, [0, 10, 12, 13]);
    // Positions count characters, not bytes.
    let m = fuzzy_match("ab", "\u{e9}a\u{e9}b").unwrap();
    assert_eq!(m.positions, [1, 3]);
    // One position for each needle letter, ascending.
    let m = fuzzy_match("rate", "frame_rate").unwrap();
    assert_eq!(m.positions, [6, 7, 8, 9]);
    let m = fuzzy_match("aaa", "a_a_a").unwrap();
    assert_eq!(m.positions, [0, 2, 4]);
}

#[test]
fn fuzzy_handles_long_text() {
    let long = "x".repeat(10_000) + "needle";
    let m = fuzzy_match("needle", &long).expect("matches at the end");
    assert_eq!(m.positions.len(), 6);
    assert!(fuzzy_match("needle", &"x".repeat(10_000)).is_none());
}
