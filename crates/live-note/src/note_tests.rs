use crate::edits::Edits;
use crate::random::open_note;
use crate::{Choice, Format, LiveNote, Outside, Pushed};

fn edits(sent: &str) -> Vec<Edits> {
    vec![serde_json::from_str(sent).expect("edits")]
}

/// A save no other program came near.
fn save(note: &mut LiveNote) -> Option<String> {
    let text = note.to_save()?;
    let before = note.known_file().to_owned();
    assert_eq!(note.saved(before), Outside::Same);
    Some(text)
}

impl LiveNote {
    /// `text` found in the file, with nothing else going on.
    pub(crate) fn found(&mut self, text: &str) -> Outside {
        self.outside(self.start_reading(), text.to_owned())
    }
}

#[test]
fn a_plain_text_file_is_shown_whole() {
    let mut note = LiveNote::open(Format::PlainText, "\u{feff}---\nk: v\n---\nbody\n".to_owned());
    assert_eq!(note.snapshot().body, "---\nk: v\n---\nbody\n");
    assert_eq!(note.file_text(), "\u{feff}---\nk: v\n---\nbody\n");
    note.set_head("---\nk: w\n---\n".to_owned()).unwrap_err();
    assert_eq!(note.found("---\nk: w\n---\nbody\n"), Outside::Merged);
    assert_eq!(note.snapshot().body, "---\nk: w\n---\nbody\n");
}

#[test]
fn front_matter_another_program_adds_to_a_plain_text_file_is_in_its_body() {
    let mut note = LiveNote::open(Format::PlainText, "body\n".to_owned());
    assert_eq!(note.found("---\nk: v\n---\nbody\n"), Outside::Merged);
    assert_eq!(note.snapshot().head, "");
    assert_eq!(note.snapshot().body, "---\nk: v\n---\nbody\n");
}

#[test]
fn opening_a_note_changes_nothing_in_it() {
    for text in ["", "a", "a\r\nb\nc\rd", "\u{feff}---\r\nk: v\r\n---\r\n\r\nbody\r\n", "---\nk: v\n---\n\n\n", "\n\n---\nk: v\n---\n"] {
        let mut note = open_note(text.to_owned());
        assert_eq!(note.file_text(), text);
        assert_eq!(note.to_save(), None);
    }
}

#[test]
fn a_view_written_against_an_older_text_is_sent_what_it_lacks() {
    let mut note = open_note("ab\n".to_owned());
    let (one, _) = note.attach();
    let (two, _) = note.attach();
    assert_eq!(note.push(one, 0, edits(r#"[1,[0,"X"],2]"#)), Ok(Pushed::Taken { version: 1 }));
    let Ok(Pushed::Behind { updates }) = note.push(two, 0, edits(r#"[2,[0,"Y"],1]"#)) else { panic!("taken") };
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].by, Some(one));
    assert_eq!(note.snapshot().body, "aXb\n");
    assert_eq!(note.push(two, 1, edits(r#"[3,[0,"Y"],1]"#)), Ok(Pushed::Taken { version: 2 }));
    assert_eq!(note.snapshot().body, "aXbY\n");
}

#[test]
fn what_is_typed_while_a_save_writes_is_saved_next() {
    let mut note = open_note("a\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[1,[0,"b"],1]"#)).unwrap();
    note.to_save().expect("unsaved");
    note.push(view, 1, edits(r#"[2,[0,"c"],1]"#)).unwrap();
    assert_eq!(note.saved("a\n".to_owned()), Outside::Same);
    assert_eq!(save(&mut note).as_deref(), Some("abc\n"));
    assert_eq!(note.to_save(), None);
}

#[test]
fn an_edit_replaced_by_a_save_is_merged_and_saved_next() {
    let mut note = open_note("a\nb\nc\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[[0,"my "],6]"#)).unwrap();
    note.to_save().expect("unsaved");
    assert_eq!(note.saved("a\nb\ntheir c\n".to_owned()), Outside::Merged);
    assert_eq!(save(&mut note).as_deref(), Some("my a\nb\ntheir c\n"));
}

#[test]
fn a_save_that_replaced_a_change_to_the_same_line_asks() {
    let mut note = open_note("a\nb\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[[0,"my "],4]"#)).unwrap();
    note.to_save().expect("unsaved");
    assert_eq!(note.saved("their a\nb\n".to_owned()), Outside::Conflict);
    assert_eq!(note.to_save(), None, "asked first");
    // Another program goes on from the text saved here.
    assert_eq!(note.found("my a\nb!\n"), Outside::Merged);
    assert!(note.is_asking(), "still");
    assert_eq!(note.resolve(Choice::Mine).as_deref(), Some("their a\nb!\n"));
    assert_eq!(note.file_text(), "my a\nb!\n");
    assert_eq!(note.to_save(), None, "the file has it");
}

/// The watcher, the save and another program each take their time.
#[test]
fn a_read_that_a_save_overlapped_is_done_again() {
    let mut note = open_note("a\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[1,[0," typed"],1]"#)).unwrap();
    let before = note.start_reading();
    let text = note.to_save().expect("unsaved");
    let during = note.start_reading();
    assert_eq!(note.outside(during, text.clone()), Outside::ReadAgain, "its own write");
    assert_eq!(note.outside(during, "a\nAPP\n".to_owned()), Outside::ReadAgain, "written before it, or after?");
    assert_eq!(note.saved("a\n".to_owned()), Outside::Same);
    assert_eq!(note.outside(before, "a\n".to_owned()), Outside::ReadAgain, "read before the save");
    assert_eq!(note.outside(during, "a\n".to_owned()), Outside::ReadAgain, "read during the save");
    assert_eq!(note.found("a typed\nAPP\n"), Outside::Merged);
    assert_eq!(note.file_text(), "a typed\nAPP\n");
}

#[test]
fn a_failed_save_is_tried_again() {
    let mut note = open_note("a\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[1,[0,"b"],1]"#)).unwrap();
    note.to_save().expect("unsaved");
    assert_eq!(note.to_save(), None, "one at a time");
    note.not_saved();
    assert_eq!(save(&mut note).as_deref(), Some("ab\n"));
}

#[test]
fn a_newer_outside_text_takes_the_place_of_the_one_asked_about() {
    let mut note = open_note("a\nb\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[[0,"my "],4]"#)).unwrap();
    assert_eq!(note.found("their a\nb\n"), Outside::Conflict);
    // The other program undid its change to that line, and changed another.
    assert_eq!(note.found("a\ntheir b\n"), Outside::Merged);
    assert_eq!(save(&mut note).as_deref(), Some("my a\ntheir b\n"));
}

#[test]
fn an_outside_change_touches_only_what_differs() {
    let mut note = open_note("one\nthe old word\nthree\n".to_owned());
    let (view, before) = note.attach();
    assert_eq!(note.found("one\nthe new word\nthree\n"), Outside::Merged);
    let Pushed::Behind { updates } = note.since(view, before.version) else { panic!("gone") };
    assert_eq!(serde_json::to_string(&updates[0].edits).unwrap(), r#"[8,[3,"new"],12]"#);
}

#[test]
fn front_matter_and_text_change_apart() {
    let mut note = open_note("---\nk: 1\n---\nbody\n".to_owned());
    let (view, snapshot) = note.attach();
    assert_eq!(snapshot.body, "body\n");
    note.push(view, 0, edits(r#"[[0,"my "],5]"#)).unwrap();
    assert_eq!(note.found("---\nk: 2\n---\nbody\n"), Outside::Merged);
    assert_eq!(note.file_text(), "---\nk: 2\n---\nmy body\n");
    note.set_head("---\nk: 3\n---\n".to_owned()).unwrap();
    assert_eq!(note.found("---\nk: 4\n---\nbody\n"), Outside::Conflict);
    assert!(note.set_head("not front matter".to_owned()).is_err());
}

#[test]
fn line_endings_changed_outside_are_kept() {
    let mut note = open_note("a\nb\n".to_owned());
    let (view, _) = note.attach();
    assert_eq!(note.found("a\r\nb\r\n"), Outside::Merged);
    note.push(view, 0, edits(r#"[4,[0,"c",""]]"#)).unwrap();
    assert_eq!(save(&mut note).as_deref(), Some("a\r\nb\r\nc\r\n"));
}

#[test]
fn a_note_is_let_go_only_when_saved_and_shown_nowhere() {
    let mut note = open_note("a\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[1,[0,"b"],1]"#)).unwrap();
    assert!(!note.is_done());
    note.detach(view);
    assert!(!note.is_done(), "not saved yet");
    save(&mut note);
    assert!(note.is_done());
}

#[test]
fn what_is_typed_at_the_top_of_the_body_stays_in_the_body() {
    let mut note = open_note("---\nk: 1\n---\nbody\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[[0,"",""],5]"#)).unwrap();
    save(&mut note);
    assert_eq!(note.found("---\nk: 2\n---\n\nbody\n"), Outside::Merged);
    assert_eq!(note.snapshot().body, "\nbody\n");
    assert_eq!(note.found("---\nk: 2\n---\nbody\n"), Outside::Merged);
    assert_eq!(note.snapshot().body, "body\n");

    let mut note = open_note("body\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[[0,"---","k: 1","---",""],5]"#)).unwrap();
    save(&mut note);
    assert_eq!(note.found("---\nk: 2\n---\nbody\n"), Outside::Merged);
    assert_eq!(note.snapshot().head, "");
    assert_eq!(note.found("body\n"), Outside::Merged);
    assert_eq!(note.file_text(), "body\n");
}

#[test]
fn text_never_runs_into_the_front_matter() {
    let mut note = open_note("---\r\nk: v\r\n---".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[[0,"body"]]"#)).unwrap();
    assert_eq!(note.file_text(), "---\r\nk: v\r\n---\r\nbody");
    note.set_head("---\nk: w\n---".to_owned()).unwrap();
    assert_eq!(note.file_text(), "---\nk: w\n---\nbody");
}

#[test]
fn two_breaks_never_join_into_one() {
    for (before, sent, after) in [
        ("a\rb\nc\nd\n", r#"[2,[0,"",""],6]"#, "a\n\nb\nc\nd\n"),
        ("a\r\rb\nc\nd\ne\n", r#"[3,[1],7]"#, "a\n\n\nc\nd\ne\n"),
        ("a\nb\rc\rd\r", r#"[1,[0,"",""],7]"#, "a\r\rb\rc\rd\r"),
    ] {
        let mut note = open_note(before.to_owned());
        let (view, _) = note.attach();
        note.push(view, 0, edits(sent)).unwrap();
        assert_eq!(note.file_text(), after, "{before:?}");
        assert_eq!(open_note(note.file_text()).snapshot().body, note.snapshot().body);
    }
}

#[test]
fn a_new_head_reaches_every_view() {
    let mut note = open_note("body\n".to_owned());
    let (view, _) = note.attach();
    note.set_head("---\nk: 1\n---\n".to_owned()).unwrap();
    let Pushed::Behind { updates } = note.since(view, 0) else { panic!("gone") };
    assert_eq!(serde_json::to_string(&updates).unwrap(), r#"[{"by":null,"edits":[5],"head":"---\nk: 1\n---\n"}]"#);
}

#[test]
fn a_view_too_far_behind_learns_which_of_its_edits_were_taken() {
    let mut note = open_note(String::new());
    let (view, _) = note.attach();
    let paste = format!(r#"[[0,"{}"]]"#, "x".repeat(9 * 1024 * 1024));
    assert_eq!(note.push(view, 0, edits(&paste)), Ok(Pushed::Taken { version: 1 }));
    let Pushed::TooFarBehind { taken, .. } = note.since(view, 0) else { panic!("kept") };
    assert_eq!(taken, 1);
}

/// `my a` is saved over `their a`, and the user is asked.
fn asked_about_a_replaced_text() -> LiveNote {
    let mut note = open_note("a\nb\nc\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[[0,"my "],6]"#)).unwrap();
    note.to_save().expect("unsaved");
    assert_eq!(note.saved("their a\nb\nc\n".to_owned()), Outside::Conflict);
    note
}

#[test]
fn another_program_writing_its_text_again_does_not_answer_the_question() {
    let mut note = asked_about_a_replaced_text();
    assert_eq!(note.found("their a\nb\nc\n"), Outside::Conflict);
    assert_eq!(note.resolve(Choice::Mine).as_deref(), Some("their a\nb\nc\n"));
    assert_eq!(save(&mut note).as_deref(), Some("my a\nb\nc\n"));
}

#[test]
fn a_change_made_while_asking_is_in_either_answer() {
    for (choice, kept) in [(Choice::Mine, "my a\nb\nc\nd\n"), (Choice::Theirs, "their a\nb\nc\nd\n")] {
        let mut note = asked_about_a_replaced_text();
        assert_eq!(note.found("my a\nb\nc\nd\n"), Outside::Merged);
        note.resolve(choice).expect("asked");
        assert_eq!(note.file_text(), kept);
    }
}

#[test]
fn another_program_that_wrote_the_same_text_is_no_question() {
    let mut note = open_note("a\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[1,[0,"b"],1]"#)).unwrap();
    note.to_save().expect("unsaved");
    note.push(view, 1, edits(r#"[2,[0,"c"],1]"#)).unwrap();
    assert_eq!(note.saved("ab\n".to_owned()), Outside::Same);
    assert_eq!(save(&mut note).as_deref(), Some("abc\n"));
}

#[test]
fn a_body_added_below_the_front_matter_is_taken_as_it_is() {
    for ending in ["\n", "\r\n"] {
        let head = format!("---{ending}k: 1{ending}---");
        let mut note = open_note(head.clone());
        let found = format!("{head}{ending}body{ending}");
        assert_eq!(note.found(&found), Outside::Merged);
        assert_eq!((note.file_text(), note.to_save()), (found, None));
    }
}

#[test]
fn a_head_put_above_cr_lines_is_still_a_head() {
    let mut note = open_note("---\nk: 1\n---\na\rb\r".to_owned());
    note.set_head("---\nk: 2\n---".to_owned()).unwrap();
    let again = open_note(note.file_text()).snapshot();
    assert_eq!((again.head, again.body), (note.snapshot().head, note.snapshot().body));
}

#[test]
fn a_line_ending_changed_outside_stays_while_typing() {
    let mut note = open_note("a\nb\nc\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[1,[0,"x"],5]"#)).unwrap();
    assert_eq!(note.found("a\nb\nnew\r\nc\r\n"), Outside::Merged);
    assert_eq!(save(&mut note).as_deref(), Some("ax\nb\nnew\r\nc\r\n"));
}

#[test]
fn what_was_typed_is_not_put_in_twice_after_a_question() {
    let mut note = open_note("a\nb\n\nc\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[2,[0,"my "],5]"#)).unwrap();
    note.to_save().expect("unsaved");
    assert_eq!(note.saved("a\nb\ntheir\n\nc\n".to_owned()), Outside::Conflict);
    note.push(view, 1, edits(r#"[[1,"A"],4,[0,"more",""],5]"#)).unwrap();
    // Built on the text saved here, which has "my " in it.
    assert_eq!(note.found("a\nmy b\nx\n\nc\n"), Outside::Conflict);
    assert_eq!(note.found("a\nmy b\nx\ny\n\nc\n"), Outside::Conflict);
    assert_eq!(note.snapshot().body, "A\nmy more\nb\n\nc\n");
}

#[test]
fn a_text_given_back_keeps_its_front_matter() {
    let mut note = open_note("---\nk: 1\n---\n".to_owned());
    note.set_head("---\nk: 3\n---\n".to_owned()).unwrap();
    note.to_save().expect("unsaved");
    assert_eq!(note.saved("---\nk: 2\n---".to_owned()), Outside::Conflict);
    assert_eq!(note.found("---\nk: 3\n---\nd\n"), Outside::Merged);
    assert_eq!(note.resolve(Choice::Mine).as_deref(), Some("---\nk: 2\n---\nd\n"));
}

#[test]
fn a_line_only_here_keeps_its_ending_while_others_still_have_it() {
    let mut note = open_note("a\r\nb\r\nc\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[1,[0,"x"],5]"#)).unwrap();
    assert_eq!(note.found("a\r\nb\r\nc\nd\ne\n"), Outside::Merged);
    assert_eq!(note.file_text(), "ax\r\nb\r\nc\nd\ne\n");
}
