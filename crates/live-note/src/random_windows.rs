//! Several windows, another program, the save and the file watcher, their steps
//! in random order, with the rules the design's TLA+ model checks: nothing typed
//! is lost, nothing another program wrote is lost, nothing deleted comes back,
//! and once all is quiet every window and the file agree.
//!
//! Moving edits over other edits is the editor's work. Here it is done for one
//! insertion at a time, which is all these windows type.

use std::collections::VecDeque;

use crate::edits::{Edits, Replacement};
use crate::random::{open_note, Random};
use crate::{head, Choice, LiveNote, Outside, Pushed, Reading, Snapshot, Update, ViewId};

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
    head: String,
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
        Self { view, version: snapshot.version, known: snapshot.body, head: snapshot.head, typed: VecDeque::new() }
    }

    fn shown(&self) -> String {
        self.typed.iter().fold(self.known.clone(), |text, typed| applied(&text, &typed.edits(length(&text))))
    }

    fn type_word(&mut self, random: &mut Random, word: &str, at_end: bool) {
        let shown = self.shown();
        let starts: Vec<usize> = shown.char_indices().filter(|(_, char)| *char == '<').map(|(at, _)| length(&shown[..at])).collect();
        // Between words, so each can be found whole.
        let at = if at_end || starts.is_empty() || random.chance(3) { length(&shown) } else { *random.pick(&starts) };
        self.typed.push_back(Insertion { at, text: word.to_owned() });
    }

    /// Deletes a word every window can see. `None` when the note moved on first.
    fn delete_word(&mut self, note: &mut LiveNote, random: &mut Random) -> Option<String> {
        if !self.typed.is_empty() {
            return None;
        }
        let words: Vec<&str> = self.known.split_inclusive('>').filter_map(|part| part.get(part.find('<')?..)).collect();
        if words.is_empty() {
            return None;
        }
        let word = random.pick(&words).to_string();
        let from = length(&self.known[..self.known.find(&word)?]);
        let gone = Replacement { from, to: from + length(&word), insert: String::new() };
        let edits = Edits::new(length(&self.known), vec![gone]);
        match note.push(self.view, self.version, vec![edits.clone()]).expect("edits that fit") {
            Pushed::Taken { .. } => {
                // It stands for the edit until that comes back.
                self.typed.push_back(Insertion { at: 0, text: String::new() });
                self.catch_up(note);
                Some(word)
            }
            _ => None,
        }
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
        for Update { by, edits, head } in updates {
            self.head = head.unwrap_or_else(|| self.head.clone());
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

/// The note's file, and what is under way with it.
struct File {
    text: String,
    save: Save,
    read: Read,
    /// Texts the caller put in the history.
    history: Vec<String>,
    asked: bool,
    /// The text a save replaced, while the user is asked about it.
    asked_about: Option<String>,
    /// Words that came in while the user was asked about others.
    while_asking: Vec<String>,
}

/// The words of `text` that start with `start`, up to their ">".
fn words_in<'a>(text: &'a str, start: &'a str) -> impl Iterator<Item = &'a str> {
    text.match_indices(start).filter_map(|(at, _)| text[at..].split_inclusive('>').next())
}

enum Save {
    Idle,
    Writing(String),
    Written { replaced: String },
}

enum Read {
    Idle,
    Started(Reading),
    Ended(Reading, String),
}

impl File {
    fn save_step(&mut self, note: &mut LiveNote, fails: bool) {
        self.save = match std::mem::replace(&mut self.save, Save::Idle) {
            Save::Idle => note.to_save().map_or(Save::Idle, Save::Writing),
            Save::Writing(_) if fails => {
                note.not_saved();
                Save::Idle
            }
            Save::Writing(text) => Save::Written { replaced: std::mem::replace(&mut self.text, text) },
            Save::Written { replaced } => {
                self.history.push(replaced.clone());
                self.tell(note, |note| note.saved(replaced.clone()));
                self.asked_about = note.is_asking().then_some(replaced);
                Save::Idle
            }
        };
    }

    fn read_step(&mut self, note: &mut LiveNote) {
        self.read = match std::mem::replace(&mut self.read, Read::Idle) {
            Read::Idle => Read::Started(note.start_reading()),
            Read::Started(reading) => Read::Ended(reading, self.text.clone()),
            Read::Ended(reading, text) => {
                self.tell(note, |note| note.outside(reading, text));
                Read::Idle
            }
        };
    }

    /// The other program only adds lines, so nothing it does takes a typed word
    /// out of the live copy.
    fn tell(&mut self, note: &mut LiveNote, what: impl FnOnce(&mut LiveNote) -> Outside) {
        let before = note.file_text();
        let was_asking = note.is_asking();
        let meant = what(note);
        self.asked |= meant == Outside::Conflict;
        let after = note.file_text();
        if meant == Outside::Conflict {
            self.while_asking.clear();
            self.asked_about = None;
        } else if was_asking && note.is_asking() {
            self.while_asking.extend(words_in(&after, "<app").filter(|word| !before.contains(word)).map(str::to_owned));
        }
        for word in words_in(&before, "<w") {
            assert!(after.contains(word), "{word} went without an answer\n{before}\n{after}");
        }
    }

    /// Another program that did not see the save writes its own text again, while
    /// the user is asked about it.
    fn write_again(&mut self, note: &mut LiveNote) {
        if !note.is_asking() || !matches!(self.read, Read::Idle) {
            return;
        }
        if let Some(asked_about) = self.asked_about.take() {
            // What it had added since goes by its own doing.
            self.history.push(std::mem::replace(&mut self.text, asked_about));
            for _ in 0..3 {
                self.read_step(note);
            }
        }
    }

    /// Another program puts a line of its own anywhere in the body.
    fn add_line(&mut self, random: &mut Random, line: &str, at_start: bool) {
        let (head, body) = head::split(&self.text);
        let place = if at_start { 0 } else { random.below(1 + body.matches('\n').count()) };
        let start: usize = body.split_inclusive('\n').take(place).map(str::len).sum();
        self.text.insert_str(head.len() + start, line);
    }

    fn answer(&mut self, note: &mut LiveNote, choice: Choice) {
        let mine = note.file_text();
        let Some(other) = note.resolve(choice) else { return };
        self.history.push(other);
        let kept = note.file_text();
        if choice == Choice::Mine {
            assert_eq!(kept, mine);
        }
        for word in self.while_asking.drain(..) {
            assert!(choice == Choice::Mine || kept.contains(&word), "{word} was not in question\n{kept}");
        }
    }
}

const FILES: &[&str] = &[
    "<start😀>\n<middle>\n<end>\n",
    "---\nk: 1\n---\n<start😀>\n<middle>\n<end>\n",
    "\u{feff}---\r\nk: 1\r\n---\r\n\r\n<start😀>\r\n<middle>\r\n<end>\r\n",
    "<start😀>\r<middle>\n\n<end>\n<after>\n",
];

fn run(seed: u64) -> bool {
    let mut random = Random::new(seed);
    let text = random.pick(FILES).to_string();
    let mut note = open_note(text.clone());
    let mut file = File { text, save: Save::Idle, read: Read::Idle, history: Vec::new(), asked: false, asked_about: None, while_asking: Vec::new() };
    let mut windows: Vec<Window> = (0..1 + random.below(3)).map(|_| Window::open(&mut note)).collect();
    let mut words: Vec<String> = Vec::new();
    let mut deleted: Vec<String> = Vec::new();
    // In half the runs the other program and the windows keep to the two ends of
    // the note, so the user is seldom asked and everything must be there.
    let apart = random.chance(2);
    for step in 0..90 {
        let at = random.below(windows.len());
        match random.below(24) {
            0..=3 => {
                words.push(format!("<w{step}ẹ\u{301}>"));
                let end = if random.chance(4) { "\n" } else { "" };
                windows[at].type_word(&mut random, &format!("{}{end}", words[words.len() - 1]), apart);
            }
            4 if !apart => windows[at].typed.push_back(Insertion { at: 0, text: "\n".to_owned() }),
            5 if !apart || random.chance(8) => deleted.extend(windows[at].delete_word(&mut note, &mut random)),
            6..=8 => windows[at].push(&mut note),
            9..=10 => windows[at].catch_up(&mut note),
            11 if windows[at].typed.is_empty() => {
                note.detach(windows[at].view);
                windows[at] = Window::open(&mut note);
            }
            12..=13 if !apart || random.chance(4) => {
                words.push(format!("<app{step}>"));
                file.add_line(&mut random, &format!("{}\n", words[words.len() - 1]), apart);
            }
            14 if random.chance(3) => note.set_head(format!("---\nk: {step}\n---\n")).expect("a head"),
            15 if !apart && random.chance(3) => file.text = file.text.replacen("k: ", "k: 9", 1),
            16 if random.chance(3) => file.write_again(&mut note),
            16..=18 => file.read_step(&mut note),
            19..=22 => file.save_step(&mut note, random.chance(16)),
            23 => file.answer(&mut note, *random.pick(&[Choice::Mine, Choice::Theirs])),
            _ => {}
        }
    }
    // Quiet: all that is on its way arrives, and the user answers.
    for _ in 0..12 {
        for window in &mut windows {
            window.catch_up(&mut note);
            window.push(&mut note);
            window.catch_up(&mut note);
        }
        file.read_step(&mut note);
        file.answer(&mut note, Choice::Mine);
        file.save_step(&mut note, false);
    }
    assert_eq!(file.text, note.file_text(), "seed {seed}: the file");
    let Snapshot { head, body, .. } = note.snapshot();
    for window in &windows {
        assert_eq!((&window.head, &window.shown()), (&head, &body), "seed {seed}: a window");
    }
    for word in words.iter().filter(|word| !deleted.contains(word)) {
        let live = file.text.matches(word).count();
        assert!(live <= 1, "seed {seed}: {word} is there {live} times\n{}", file.text);
        assert!(live == 1 || file.history.iter().any(|text| text.contains(word)), "seed {seed}: {word} is lost\n{}", file.text);
        assert!(live == 1 || file.asked, "seed {seed}: {word} went without a question\n{}", file.text);
    }
    for word in &deleted {
        assert!(file.asked || !file.text.contains(word), "seed {seed}: {word} came back\n{}", file.text);
    }
    for window in windows {
        note.detach(window.view);
    }
    assert!(note.is_done(), "seed {seed}");
    file.asked
}

#[test]
fn nothing_typed_or_written_by_another_program_is_lost() {
    let asked = (0..2000).filter(|seed| run(*seed)).count();
    assert!(asked > 200 && asked < 1800, "both must be tried: the user was asked in {asked} of 2000");
}
