//! Which pieces of text the search cache files a note under.
//!
//! A note holds a term only if it holds each of the term's grams, so asking for
//! those narrows the notes to read. It is a superset: the scorer decides. Grams
//! of one, two and three characters let a term of any length be asked for.

use std::collections::{BTreeSet, HashSet};

const LONGEST: usize = 3;

/// Characters no term can hold, so no gram spans them: whitespace and ASCII
/// punctuation other than what a term keeps.
fn separates(ch: char) -> bool {
    ch.is_whitespace() || (ch.is_ascii() && !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'))
}

/// Every distinct gram of `fields`, lowercased, separated by spaces.
pub(super) fn of_note(fields: [&str; 3]) -> String {
    let lowered = fields.map(str::to_lowercase);
    // Words repeat far more than they differ, so each is cut up once. Words and
    // grams borrow from the lowered text: nothing is allocated for either.
    let words: HashSet<&str> = lowered.iter().flat_map(|field| field.split(separates)).collect();
    let mut grams = HashSet::new();
    for word in words {
        for (start, _) in word.char_indices() {
            let ends = word[start..].char_indices().map(|(at, ch)| start + at + ch.len_utf8());
            grams.extend(ends.take(LONGEST).map(|end| &word[start..end]));
        }
    }
    grams.into_iter().collect::<Vec<_>>().join(" ")
}

/// The FTS5 query for notes holding every one of the lowercased `terms`: a term
/// of up to three characters as itself, a longer one as its three-character
/// pieces.
pub(super) fn match_expression(terms: &[String]) -> String {
    let mut grams = BTreeSet::new();
    for term in terms {
        let chars: Vec<char> = term.chars().collect();
        if chars.len() <= LONGEST {
            grams.insert(term.clone());
        } else {
            grams.extend(chars.windows(LONGEST).map(|piece| piece.iter().collect::<String>()));
        }
    }
    grams.iter().map(|gram| format!("\"{gram}\"")).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(grams: &str) -> Vec<&str> {
        let mut grams: Vec<&str> = grams.split(' ').collect();
        grams.sort_unstable();
        grams
    }

    #[test]
    fn a_note_is_filed_under_every_short_piece_of_its_words() {
        assert_eq!(sorted(&of_note(["", "", "AbCd, ab"])), ["a", "ab", "abc", "b", "bc", "bcd", "c", "cd", "d"]);
    }

    #[test]
    fn a_long_term_is_asked_for_by_its_pieces_and_a_short_one_whole() {
        assert_eq!(match_expression(&["abcd".into(), "é".into()]), "\"abc\" \"bcd\" \"é\"");
    }
}
