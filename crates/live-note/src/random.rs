//! Random texts and edits, the same ones for the same seed.

use crate::edits::{Edits, Replacement};
use crate::{Format, LiveNote};

pub(crate) fn open_note(text: String) -> LiveNote {
    LiveNote::open(Format::Markdown, text)
}

pub(crate) struct Random(u64);

impl Random {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Less than `limit`, or 0.
    pub(crate) fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit.max(1) as u64) as usize
    }

    pub(crate) fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }

    pub(crate) fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len())]
    }

    /// Yoruba with its tone marks apart, Arabic, emoji in one and many parts.
    pub(crate) fn typed(&mut self) -> String {
        const TYPED: &[&str] = &["a", "word ", "\n", "\n\n", "ẹ\u{301}", "o\u{323}\u{300}", "مرحبا", "😀", "👩🏽‍🌾", "- item\n", "é"];
        (0..1 + self.below(3)).map(|_| *self.pick(TYPED)).collect()
    }

    /// One to three replacements in `text`, at places between its chars.
    pub(crate) fn edits(&mut self, text: &str) -> Edits {
        let mut places = vec![0];
        for char in text.chars() {
            places.push(places[places.len() - 1] + char.len_utf16());
        }
        let mut replacements = Vec::new();
        let mut first = 0;
        for _ in 0..1 + self.below(3) {
            let from = first + self.below(places.len() - first);
            let to = (from + self.below(2) * self.below(6)).min(places.len() - 1);
            let insert = if self.chance(4) { String::new() } else { self.typed() };
            replacements.push(Replacement { from: places[from], to: places[to], insert });
            first = to;
        }
        Edits::new(places[places.len() - 1], replacements)
    }
}
