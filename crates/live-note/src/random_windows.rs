//! Several windows, another program and the save, in random order, with the
//! rules the design's TLA+ model checks: nothing typed is lost, nothing another
//! program wrote is lost, and once all is quiet every window and the file agree.
//!
//! Moving edits over other edits is the editor's work. Here it is done for one
//! insertion at a time, which is all these windows type.

use std::collections::VecDeque;

use crate::edits::{Edits, Replacement};
use crate::random::Random;
use crate::{Choice, LiveNote, Outside, Pushed, Saved, Saving, Update, ViewId};

/// Text put at a place in the body, in UTF-16 units.
#[derive(Clone, Debug)]
struct Insertion {
    at: usize,
    text: String,
}

struct Window {
    view: ViewId,
    version: u64,
    /// What the live copy is known to have.
    known: String,
    typed: VecDeque<Insertion>,
}

fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

fn applied(text: &str, edits: &Edits) -> String {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    for change in edits.replacements().unwrap().0.into_iter().rev() {
        units.splice(change.from..change.to, change.insert.encode_utf16());
    }
    String::from_utf16(&units).unwrap()
}

/// Where a place is once `edits` are made. Text put in at the place comes first.
fn moved(at: usize, edits: &Edits) -> usize {
    let mut now = at;
    for change in edits.replacements().unwrap().0 {
        if change.from <= at {
            now = now + length(&change.insert) - (change.to.min(at) - change.from);
        }
    }
    now
}

impl Window {
    fn open(note: &mut LiveNote) -> Self {
        let (view, snapshot) = note.attach();
        Self { view, version: snapshot.version, known: snapshot.body, typed: VecDeque::new() }
    }

    fn shown(&self) -> String {
        self.typed.iter().fold(self.known.clone(), |text, typed| applied(&text, &typed.edits(length(&text))))
    }

    fn type_word(&mut self, random: &mut Random, word: &str) {
        let shown = self.shown();
        let starts: Vec<usize> = shown.char_indices().filter(|(_, char)| *char == '<').map(|(at, _)| length(&shown[..at])).collect();
        // Between words, so each can be found whole.
        let at = if starts.is_empty() || random.chance(3) { length(&shown) } else { *random.pick(&starts) };
        self.typed.push_back(Insertion { at, text: word.to_owned() });
    }

    fn push(&mut self, note: &mut LiveNote) {
        let mut size = length(&self.known);
        let edits = self
            .typed
            .iter()
            .map(|typed| {
                let edits = typed.edits(size);
                size += length(&typed.text);
                edits
            })
            .collect();
        match note.push(self.view, self.version, edits).expect("edits that fit") {
            // Told of its own edits like any other window.
            Pushed::Taken { .. } => {}
            Pushed::Behind { updates } => self.receive(updates),
            Pushed::TooFarBehind { .. } => panic!("the history is far from full"),
        }
    }

    fn catch_up(&mut self, note: &mut LiveNote) {
        match note.since(self.view, self.version) {
            Pushed::Behind { updates } => self.receive(updates),
            other => panic!("{other:?}"),
        }
    }

    fn receive(&mut self, updates: Vec<Update>) {
        for Update { by, edits } in updates {
            self.known = applied(&self.known, &edits);
            self.version += 1;
            if by == Some(self.view) {
                self.typed.pop_front().expect("its own edit");
                continue;
            }
            // Each was typed after the ones before it, so the update must be
            // moved over those to say where it is for the next.
            let mut edits = edits;
            for typed in &mut self.typed {
                let at = moved(typed.at, &edits);
                edits = over(&edits, typed);
                typed.at = at;
            }
        }
    }
}

/// `edits` as they are once `typed` is in the text.
fn over(edits: &Edits, typed: &Insertion) -> Edits {
    let (replacements, size) = edits.replacements().unwrap();
    let added = length(&typed.text);
    let mut result = Vec::new();
    for Replacement { from, to, insert } in replacements {
        if from <= typed.at && typed.at < to {
            // Typed in what was replaced: it stays, after what took its place.
            result.push(Replacement { from, to: typed.at, insert });
            result.push(Replacement { from: typed.at + added, to: to + added, insert: String::new() });
        } else {
            let by = if from > typed.at { added } else { 0 };
            result.push(Replacement { from: from + by, to: to + by, insert });
        }
    }
    Edits::new(size + added, result)
}

impl Insertion {
    fn edits(&self, size: usize) -> Edits {
        Edits::new(size, vec![Replacement { from: self.at, to: self.at, insert: self.text.clone() }])
    }
}

/// The note's file, and a save that may be stopped between any two steps.
struct File {
    text: String,
    writing: Option<Saving>,
}

impl File {
    fn save_step(&mut self, note: &mut LiveNote) {
        let Some(saving) = self.writing.take() else {
            self.writing = note.to_save();
            return;
        };
        let replaced = std::mem::replace(&mut self.text, saving.text().to_owned());
        if note.saved(saving, &replaced) == Saved::PutBack {
            self.text = replaced;
        }
    }
}

fn run(seed: u64) -> bool {
    let mut random = Random::new(seed);
    let mut file = File { text: "<start😀>\n<middle>\n<end>\n".to_owned(), writing: None };
    let mut note = LiveNote::open(file.text.clone());
    let mut windows: Vec<Window> = (0..1 + random.below(3)).map(|_| Window::open(&mut note)).collect();
    let mut words: Vec<String> = Vec::new();
    let mut dropped: Vec<String> = Vec::new();
    let mut asked = false;
    for step in 0..60 {
        let at = random.below(windows.len());
        match random.below(12) {
            0..=2 => {
                words.push(format!("<w{step}ẹ\u{301}>{}", if random.chance(4) { "\n" } else { "" }));
                windows[at].type_word(&mut random, &words[words.len() - 1]);
            }
            3..=5 => windows[at].push(&mut note),
            6 => windows[at].catch_up(&mut note),
            7 => {
                words.push(format!("<app{step}>\n"));
                let place = random.below(1 + file.text.matches('\n').count());
                let start: usize = file.text.split_inclusive('\n').take(place).map(str::len).sum();
                file.text.insert_str(start, &words[words.len() - 1]);
            }
            8 => asked |= note.outside(&file.text) == Outside::Conflict,
            9..=10 => file.save_step(&mut note),
            _ => dropped.extend(note.resolve(if random.chance(2) { Choice::Mine } else { Choice::Theirs })),
        }
    }
    // Quiet: all that is on its way arrives, and the user answers.
    for _ in 0..6 {
        for window in &mut windows {
            window.push(&mut note);
            window.catch_up(&mut note);
            window.push(&mut note);
            window.catch_up(&mut note);
        }
        file.save_step(&mut note);
        asked |= note.outside(&file.text) == Outside::Conflict;
        dropped.extend(note.resolve(Choice::Mine));
        file.save_step(&mut note);
    }
    assert_eq!(file.text, note.file_text(), "seed {seed}: the file");
    for window in &windows {
        assert_eq!(window.shown(), note.snapshot().body, "seed {seed}: a window");
    }
    for word in &words {
        let word = word.trim_end();
        let live = file.text.matches(word).count();
        assert!(live <= 1, "seed {seed}: {word} is there {live} times\n{}", file.text);
        assert!(live == 1 || dropped.iter().any(|text| text.contains(word)), "seed {seed}: {word} is lost\n{}", file.text);
    }
    for window in windows {
        note.detach(window.view);
    }
    assert!(note.is_done(), "seed {seed}");
    asked
}

#[test]
fn nothing_typed_or_written_by_another_program_is_lost() {
    let asked = (0..2000).filter(|seed| run(*seed)).count();
    assert!(asked > 200 && asked < 1800, "both must be tried: the user was asked in {asked} of 2000");
}
