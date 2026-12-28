//! A note's body: the text the editor shows, and the line endings of its file.

use std::ops::Range;

use ropey::Rope;

use crate::edits::{BadEdits, Edits, Replacement};
use crate::line_endings::{Ending, LineEndings};
use crate::merge::{same_lines, LineChange};

/// Cloning shares the text, so keeping one to go back to costs nothing.
#[derive(Debug, Clone)]
pub(crate) struct Body {
    text: Rope,
    endings: LineEndings,
}

impl Body {
    pub(crate) fn read(file_text: &str, usual: Ending) -> Self {
        let (text, endings) = LineEndings::read(file_text, usual);
        Self { text: Rope::from(text), endings }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.text.len_chars() == 0
    }

    pub(crate) fn text(&self) -> String {
        self.text.to_string()
    }

    pub(crate) fn file_text(&self) -> String {
        self.endings.write(&self.text)
    }

    pub(crate) fn endings(&self) -> &LineEndings {
        &self.endings
    }

    pub(crate) fn set_endings(&mut self, endings: LineEndings) {
        self.endings = endings;
    }

    /// Ends each line that `theirs` has too the way it does there, and new lines
    /// in its usual way. A line only here changes with the others when no line
    /// there has its ending any more.
    pub(crate) fn take_endings(&mut self, theirs: &Body) {
        if self.endings.are_all_the_same_as(&theirs.endings) {
            return;
        }
        let was_usual = self.endings.usual;
        let usual = theirs.endings.usual;
        let mut breaks = self.endings.all(&self.text);
        let their_breaks = theirs.endings.all(&theirs.text);
        if their_breaks.iter().all(|(_, ending)| *ending != was_usual) {
            for (_, ending) in breaks.iter_mut().filter(|(_, ending)| *ending == was_usual) {
                *ending = usual;
            }
        }
        for (mine, their) in same_lines(&self.text(), &theirs.text()) {
            if let (Some(mine), Some(their)) = (breaks.get_mut(mine), their_breaks.get(their)) {
                mine.1 = their.1;
            }
        }
        self.endings = LineEndings::new(usual, breaks.into_iter());
    }

    /// Takes the edits whole, or leaves the text as it was.
    pub(crate) fn apply(&mut self, edits: &Edits) -> Result<(), BadEdits> {
        let (replacements, length) = edits.replacements()?;
        if length != self.text.len_utf16_cu() {
            return Err(BadEdits);
        }
        let places = replacements
            .iter()
            .map(|Replacement { from, to, .. }| Ok(self.char_at(*from)?..self.char_at(*to)?))
            .collect::<Result<Vec<Range<usize>>, BadEdits>>()?;
        // From the last, so the places of the ones before it stay right.
        for (range, Replacement { insert, .. }) in places.into_iter().zip(&replacements).rev() {
            self.text.remove(range.clone());
            self.text.insert(range.start, insert);
            self.endings.replace(range, insert.chars().count());
        }
        Ok(())
    }

    /// The char at a UTF-16 place, which must not be inside one.
    fn char_at(&self, utf16: usize) -> Result<usize, BadEdits> {
        let at = self.text.utf16_cu_to_char(utf16);
        if self.text.char_to_utf16_cu(at) == utf16 {
            Ok(at)
        } else {
            Err(BadEdits)
        }
    }

    /// Changes of whole lines as edits, without the words at either end of each
    /// that stay the same: a caret in them does not move.
    pub(crate) fn edits_for(&self, changes: Vec<LineChange>) -> Edits {
        let replacements = changes
            .into_iter()
            .map(|LineChange { lines, insert }| {
                let from = self.line_start(lines.start);
                let to = self.line_start(lines.end);
                self.trimmed(from..to, &insert)
            })
            .collect();
        Edits::new(self.text.len_utf16_cu(), replacements)
    }

    /// The end of the text, for the line after the last.
    fn line_start(&self, line: usize) -> usize {
        if line >= self.text.len_lines() {
            self.text.len_chars()
        } else {
            self.text.line_to_char(line)
        }
    }

    fn trimmed(&self, chars: Range<usize>, insert: &str) -> Replacement {
        let old: Vec<char> = self.text.slice(chars.clone()).chars().collect();
        let new: Vec<char> = insert.chars().collect();
        let before = same_words(old.iter(), new.iter());
        let after = same_words(old[before..].iter().rev(), new[before..].iter().rev());
        Replacement {
            from: self.text.char_to_utf16_cu(chars.start + before),
            to: self.text.char_to_utf16_cu(chars.end - after),
            insert: new[before..new.len() - after].iter().collect(),
        }
    }
}

/// How many chars two texts start with that are the same, in whole words. Half
/// a word left in place could be parted from the rest by typing that arrives
/// with the change, and a letter from its accent.
fn same_words<'a>(mut a: impl Iterator<Item = &'a char>, mut b: impl Iterator<Item = &'a char>) -> usize {
    let mut whole = 0;
    let mut same = 0;
    loop {
        let (next_a, next_b) = (a.next(), b.next());
        let ends = |next: Option<&char>| next.is_none_or(|char| char.is_whitespace());
        if ends(next_a) && ends(next_b) {
            whole = same;
        }
        match (next_a, next_b) {
            (Some(a), Some(b)) if a == b => {
                same += 1;
                if a.is_whitespace() {
                    whole = same;
                }
            }
            _ => return whole,
        }
    }
}
