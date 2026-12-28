//! Random changes to a note's lines, made by two programs from the same text.
//! Every line is different, so what a right merge gives is known.

use crate::edits::{Edits, Replacement};
use crate::random::Random;
use crate::{Choice, LiveNote, Outside};

/// What one program did to each line, and put before it.
struct Side {
    /// `None` when the line was deleted.
    lines: Vec<Option<String>>,
    before: Vec<Option<String>>,
}

impl Side {
    fn new(random: &mut Random, name: &str, lines: &[String]) -> Self {
        let changed = lines
            .iter()
            .map(|line| match random.below(12) {
                0 => None,
                1 => Some(format!("{name} changed {line}")),
                _ => Some(line.clone()),
            })
            .collect();
        let mut side = Self { lines: changed, before: vec![None; lines.len() + 1] };
        // A line put in beside one that is gone could be read as taking its
        // place, so a program does only one of the two there.
        for at in 0..=lines.len() {
            if random.chance(8) && !side.touches_beside(at, lines) {
                side.before[at] = Some(format!("{name} new {at}\n"));
            }
        }
        side
    }

    fn touches_beside(&self, at: usize, original: &[String]) -> bool {
        (at > 0 && self.touches(at - 1, original)) || (at < original.len() && self.touches(at, original))
    }

    fn text(&self) -> String {
        (0..self.before.len())
            .flat_map(|at| [self.before[at].clone(), self.lines.get(at).cloned().flatten()])
            .flatten()
            .collect()
    }

    fn touches(&self, line: usize, original: &[String]) -> bool {
        self.lines[line].as_ref() != Some(&original[line])
    }
}

/// The text with both changes, or `None` when they are to one place.
fn expected(original: &[String], theirs: &Side, mine: &Side) -> Option<String> {
    let mut both = String::new();
    for at in 0..=original.len() {
        match (&theirs.before[at], &mine.before[at]) {
            (Some(_), Some(_)) => return None,
            (Some(_), None) if mine.touches_beside(at, original) => return None,
            (None, Some(_)) if theirs.touches_beside(at, original) => return None,
            (new, None) | (None, new) => both.extend(new.clone()),
        }
        if at < original.len() {
            match (theirs.touches(at, original), mine.touches(at, original)) {
                (true, true) => return None,
                (true, false) => both.extend(theirs.lines[at].clone()),
                (false, _) => both.extend(mine.lines[at].clone()),
            }
        }
    }
    Some(both)
}

/// A note whose file has `original`, edited here to say `mine`.
fn edited(original: &str, mine: &str) -> LiveNote {
    let mut note = LiveNote::open(original.to_owned());
    let (view, _) = note.attach();
    let size = original.encode_utf16().count();
    let whole = Replacement { from: 0, to: size, insert: mine.to_owned() };
    note.push(view, 0, vec![Edits::new(size, vec![whole])]).unwrap();
    note
}

#[test]
fn changes_to_different_lines_both_stay_and_others_are_asked_about() {
    let (mut merged, mut asked) = (0, 0);
    for seed in 0..4000 {
        let mut random = Random::new(seed);
        let original: Vec<String> = (0..2 + random.below(14)).map(|at| format!("line {at} ẹ\u{301}😀\n")).collect();
        let theirs = Side::new(&mut random, "their", &original);
        let mut mine = Side::new(&mut random, "my", &original);
        for (line, mine) in mine.lines.iter_mut().enumerate() {
            // Both deleting one line is one change, and has its own test.
            if theirs.lines[line].is_none() && mine.is_none() {
                *mine = Some(format!("my changed {}", original[line]));
            }
        }
        let mut note = edited(&original.concat(), &mine.text());
        let outcome = note.outside(&theirs.text());
        match expected(&original, &theirs, &mine) {
            _ if theirs.text() == original.concat() => assert_eq!(outcome, Outside::Same, "seed {seed}"),
            Some(both) => {
                merged += 1;
                assert_eq!(outcome, Outside::Merged, "seed {seed}");
                assert_eq!(note.file_text(), both, "seed {seed}");
            }
            None => {
                asked += 1;
                assert_eq!(outcome, Outside::Conflict, "seed {seed}");
                assert_eq!(note.file_text(), mine.text(), "nothing changes until the answer, seed {seed}");
                assert_eq!(note.to_save(), None, "nothing is written until the answer, seed {seed}");
                let kept = if random.chance(2) { Choice::Mine } else { Choice::Theirs };
                let other = note.resolve(kept).expect("the other text");
                let (now, dropped) = match kept {
                    Choice::Mine => (mine.text(), theirs.text()),
                    Choice::Theirs => (theirs.text(), mine.text()),
                };
                assert_eq!((note.file_text(), other), (now, dropped), "seed {seed}");
            }
        }
    }
    assert!(merged > 500 && asked > 500, "both must be tried: {merged} merged, {asked} asked");
}

#[test]
fn the_same_change_made_twice_is_one_change() {
    let mut note = edited("a\nb\nc\nd\n", "a\nc\nx\nd!\n");
    assert_eq!(note.outside("a\nc\nx\nd!\n"), Outside::Merged);
    assert_eq!(note.to_save(), None, "the file has it");
    let mut note = edited("a\nb\nc\nd\n", "a\nc\nd!\n");
    assert_eq!(note.outside("A\nc\nd\n"), Outside::Conflict, "one of the two changed more there");
    let mut note = edited("a\nb\nc\nd\n", "a\nc\nd!\n");
    assert_eq!(note.outside("a\nc\nd\ne\n"), Outside::Conflict, "a line put in beside a change");
    let mut note = edited("a\nb\nc\nd\n", "a\nc\nd\n");
    assert_eq!(note.outside("a\nc\nD\n"), Outside::Merged);
    assert_eq!(note.file_text(), "a\nc\nD\n");
}
