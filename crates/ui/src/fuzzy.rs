//! Fuzzy matching for the FIND box: the letters of the needle must be in the text in order, with
//! other letters between them. Pure, with no UI and no libmpv.

/// A match: a score (higher is better) and the character positions of the needle's letters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub score: i32,
    /// Character (not byte) positions in the text, ascending, one for each needle letter.
    pub positions: Vec<usize>,
}

const MATCH: i32 = 16;
/// A letter at the start of a word: after a separator, or a lower to upper case change.
const WORD_START: i32 = 14;
/// A letter right after the previous matched letter.
const RUN: i32 = 20;
const GAP_OPEN: i32 = 3;
const GAP_EXTEND: i32 = 1;
/// The first letter far from the start costs a little, up to this many characters.
const LEAD_MAX: i32 = 6;
/// Text past this many characters is not searched: values can be long, rows are many.
pub const MAX_CHARS: usize = 16_384;

const NONE: i32 = i32::MIN / 2;

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn is_word_start(text: &[char], i: usize) -> bool {
    if i == 0 {
        return true;
    }
    let (prev, c) = (text[i - 1], text[i]);
    !prev.is_alphanumeric() || (prev.is_lowercase() && c.is_uppercase())
}

/// Matches `needle` in `text`. `None` when a letter is missing. Spaces in the needle are ignored.
pub fn fuzzy_match(needle: &str, text: &str) -> Option<Match> {
    let needle: Vec<char> = needle
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(lower)
        .collect();
    if needle.is_empty() {
        return Some(Match {
            score: 0,
            positions: Vec::new(),
        });
    }
    let text: Vec<char> = text.chars().take(MAX_CHARS).collect();
    let folded: Vec<char> = text.iter().copied().map(lower).collect();
    // Cheap test first: the letters in order, taking the earliest each time.
    let mut at = 0;
    for &n in &needle {
        at += folded[at..].iter().position(|&c| c == n)? + 1;
    }

    let (n, m) = (needle.len(), text.len());
    // score[i][j]: best score with needle letter i on text letter j. `from` is the text
    // position of letter i-1 on that best path.
    let mut score = vec![vec![NONE; m]; n];
    let mut from = vec![vec![usize::MAX; m]; n];
    for i in 0..n {
        // Best of `score[i-1][k] - gap` over k <= j-2, built as j goes up.
        let (mut carry, mut carry_from) = (NONE, usize::MAX);
        for j in 0..m {
            if i > 0 && j >= 2 {
                let (open, extend) = (score[i - 1][j - 2] - GAP_OPEN, carry - GAP_EXTEND);
                if open >= extend {
                    (carry, carry_from) = (open, j - 2);
                } else {
                    carry = extend;
                }
            }
            if folded[j] != needle[i] {
                continue;
            }
            let here = MATCH
                + if is_word_start(&text, j) {
                    WORD_START
                } else {
                    0
                };
            if i == 0 {
                score[0][j] = here - (j as i32).min(LEAD_MAX);
                continue;
            }
            let run = if j >= 1 && score[i - 1][j - 1] > NONE {
                (score[i - 1][j - 1] + RUN, j - 1)
            } else {
                (NONE, usize::MAX)
            };
            let best = if run.0 >= carry {
                run
            } else {
                (carry, carry_from)
            };
            if best.0 > NONE {
                score[i][j] = best.0 + here;
                from[i][j] = best.1;
            }
        }
    }
    let (mut j, best) = (0..m)
        .map(|j| (j, score[n - 1][j]))
        .filter(|(_, s)| *s > NONE)
        // The earliest of equal scores, so the marks sit toward the start.
        .max_by_key(|(j, s)| (*s, std::cmp::Reverse(*j)))?;
    let mut positions = vec![0; n];
    for i in (0..n).rev() {
        positions[i] = j;
        if i > 0 {
            j = from[i][j];
        }
    }
    Some(Match {
        score: best,
        positions,
    })
}
