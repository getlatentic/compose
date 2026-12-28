//! What ends the lines of a note's file. The live text ends every line with one
//! "\n", as the editor does. Kept beside it are the ending most lines have,
//! which new lines get too, and the breaks that have another one.

use std::ops::Range;

use ropey::Rope;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Ending {
    #[default]
    Lf,
    CrLf,
    Cr,
}

impl Ending {
    const ALL: [Ending; 3] = [Ending::Lf, Ending::CrLf, Ending::Cr];

    pub(crate) fn text(self) -> &'static str {
        match self {
            Ending::Lf => "\n",
            Ending::CrLf => "\r\n",
            Ending::Cr => "\r",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct LineEndings {
    pub(crate) usual: Ending,
    /// In order, each at the place of its "\n", in chars of the live text.
    others: Vec<(usize, Ending)>,
}

impl LineEndings {
    /// `file_text` with every line ending in "\n", and what they ended in.
    /// `usual` is for a text with no line break of its own.
    pub(crate) fn read(file_text: &str, usual: Ending) -> (String, LineEndings) {
        if !file_text.contains('\r') {
            let usual = if file_text.contains('\n') { Ending::Lf } else { usual };
            return (file_text.to_owned(), LineEndings { usual, others: Vec::new() });
        }
        let mut text = String::with_capacity(file_text.len());
        let mut breaks = Vec::new();
        let mut chars = file_text.chars().peekable();
        let mut at = 0;
        while let Some(char) = chars.next() {
            let ending = match char {
                '\n' => Some(Ending::Lf),
                '\r' if chars.next_if_eq(&'\n').is_some() => Some(Ending::CrLf),
                '\r' => Some(Ending::Cr),
                _ => None,
            };
            if let Some(ending) = ending {
                breaks.push((at, ending));
            }
            text.push(if ending.is_some() { '\n' } else { char });
            at += 1;
        }
        let usual = most_common(&breaks);
        breaks.retain(|(_, ending)| *ending != usual);
        (text, LineEndings { usual, others: breaks })
    }

    /// Moves with `inserted` chars put in place of `range`.
    pub(crate) fn replace(&mut self, range: Range<usize>, inserted: usize) {
        let from = self.others.partition_point(|(at, _)| *at < range.start);
        let to = self.others.partition_point(|(at, _)| *at < range.end);
        self.others.drain(from..to);
        for (at, _) in &mut self.others[from..] {
            *at = *at - range.len() + inserted;
        }
    }

    /// `text` as its file has it.
    pub(crate) fn write(&self, text: &Rope) -> String {
        let mut file_text = String::with_capacity(text.len_bytes());
        let mut done = 0;
        for (at, ending) in &self.others {
            self.push_usual(&mut file_text, text, done..*at);
            file_text.push_str(ending.text());
            done = at + 1;
        }
        self.push_usual(&mut file_text, text, done..text.len_chars());
        file_text
    }

    fn push_usual(&self, file_text: &mut String, text: &Rope, range: Range<usize>) {
        for chunk in text.slice(range).chunks() {
            if self.usual == Ending::Lf {
                file_text.push_str(chunk);
            } else {
                file_text.push_str(&chunk.replace('\n', self.usual.text()));
            }
        }
    }
}

/// The first of them, when two are as common.
fn most_common(breaks: &[(usize, Ending)]) -> Ending {
    let count = |of: Ending| breaks.iter().filter(|(_, ending)| *ending == of).count();
    let first = breaks.first().map_or(Ending::Lf, |(_, ending)| *ending);
    Ending::ALL.into_iter().fold(first, |most, ending| if count(ending) > count(most) { ending } else { most })
}
