use crate::edits::Edits;
use crate::{Choice, LiveNote, Outside, Pushed, Saved};

fn edits(sent: &str) -> Vec<Edits> {
    vec![serde_json::from_str(sent).expect("edits")]
}

fn save(note: &mut LiveNote) -> Option<String> {
    let saving = note.to_save()?;
    let text = saving.text().to_owned();
    let replaced = note.known_file().to_owned();
    assert_eq!(note.saved(saving, &replaced), Saved::Done);
    Some(text)
}

#[test]
fn opening_a_note_changes_nothing_in_it() {
    for text in ["", "a", "a\r\nb\nc\rd", "\u{feff}---\r\nk: v\r\n---\r\n\r\nbody\r\n", "---\nk: v\n---\n\n\n", "\n\n---\nk: v\n---\n"] {
        let mut note = LiveNote::open(text.to_owned());
        assert_eq!(note.file_text(), text);
        assert_eq!(note.to_save(), None);
    }
}

#[test]
fn a_view_written_against_an_older_text_is_sent_what_it_lacks() {
    let mut note = LiveNote::open("ab\n".to_owned());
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
    let mut note = LiveNote::open("a\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[1,[0,"b"],1]"#)).unwrap();
    let saving = note.to_save().expect("unsaved");
    note.push(view, 1, edits(r#"[2,[0,"c"],1]"#)).unwrap();
    assert_eq!(note.saved(saving, "a\n"), Saved::Done);
    assert_eq!(save(&mut note).as_deref(), Some("abc\n"));
    assert_eq!(note.to_save(), None);
}

#[test]
fn an_edit_replaced_by_a_save_is_merged_and_saved_next() {
    let mut note = LiveNote::open("a\nb\nc\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[[0,"my "],6]"#)).unwrap();
    let saving = note.to_save().expect("unsaved");
    assert_eq!(note.saved(saving, "a\nb\ntheir c\n"), Saved::Done);
    assert_eq!(save(&mut note).as_deref(), Some("my a\nb\ntheir c\n"));
}

#[test]
fn a_save_that_replaced_a_change_to_the_same_line_is_put_back() {
    let mut note = LiveNote::open("a\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[[0,"my "],2]"#)).unwrap();
    let saving = note.to_save().expect("unsaved");
    assert_eq!(note.saved(saving, "their a\n"), Saved::PutBack);
    assert_eq!(note.to_save(), None, "asked first");
    assert_eq!(note.resolve(Choice::Mine).as_deref(), Some("their a\n"));
    assert_eq!(save(&mut note).as_deref(), Some("my a\n"));
}

#[test]
fn a_save_under_way_when_the_user_is_asked_is_put_back() {
    let mut note = LiveNote::open("a\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[[0,"my "],2]"#)).unwrap();
    let saving = note.to_save().expect("unsaved");
    assert_eq!(note.outside("their a\n"), Outside::Conflict);
    assert_eq!(note.saved(saving, "their a\n"), Saved::PutBack);
    assert_eq!(note.resolve(Choice::Theirs).as_deref(), Some("my a\n"));
    assert_eq!(note.file_text(), "their a\n");
    assert_eq!(note.to_save(), None);
}

#[test]
fn a_newer_outside_text_takes_the_place_of_the_one_asked_about() {
    let mut note = LiveNote::open("a\nb\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[[0,"my "],4]"#)).unwrap();
    assert_eq!(note.outside("their a\nb\n"), Outside::Conflict);
    // The other program undid its change to that line, and changed another.
    assert_eq!(note.outside("a\ntheir b\n"), Outside::Merged);
    assert_eq!(save(&mut note).as_deref(), Some("my a\ntheir b\n"));
}

#[test]
fn an_outside_change_touches_only_what_differs() {
    let mut note = LiveNote::open("one\nthe old word\nthree\n".to_owned());
    let (view, before) = note.attach();
    assert_eq!(note.outside("one\nthe new word\nthree\n"), Outside::Merged);
    let Pushed::Behind { updates } = note.since(view, before.version) else { panic!("gone") };
    assert_eq!(serde_json::to_string(&updates[0].edits).unwrap(), r#"[8,[3,"new"],12]"#);
}

#[test]
fn front_matter_and_text_change_apart() {
    let mut note = LiveNote::open("---\nk: 1\n---\nbody\n".to_owned());
    let (view, snapshot) = note.attach();
    assert_eq!(snapshot.body, "body\n");
    note.push(view, 0, edits(r#"[[0,"my "],5]"#)).unwrap();
    assert_eq!(note.outside("---\nk: 2\n---\nbody\n"), Outside::Merged);
    assert_eq!(note.file_text(), "---\nk: 2\n---\nmy body\n");
    note.set_head("---\nk: 3\n---\n".to_owned()).unwrap();
    assert_eq!(note.outside("---\nk: 4\n---\nbody\n"), Outside::Conflict);
    assert!(note.set_head("not front matter".to_owned()).is_err());
}

#[test]
fn line_endings_changed_outside_are_kept() {
    let mut note = LiveNote::open("a\nb\n".to_owned());
    let (view, _) = note.attach();
    assert_eq!(note.outside("a\r\nb\r\n"), Outside::Merged);
    note.push(view, 0, edits(r#"[4,[0,"c",""]]"#)).unwrap();
    assert_eq!(save(&mut note).as_deref(), Some("a\r\nb\r\nc\r\n"));
}

#[test]
fn a_note_is_let_go_only_when_saved_and_shown_nowhere() {
    let mut note = LiveNote::open("a\n".to_owned());
    let (view, _) = note.attach();
    note.push(view, 0, edits(r#"[1,[0,"b"],1]"#)).unwrap();
    assert!(!note.is_done());
    note.detach(view);
    assert!(!note.is_done(), "not saved yet");
    save(&mut note);
    assert!(note.is_done());
}
