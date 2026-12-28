//! Random edits, each made both to a live note and to a plain list of units,
//! where a line break is one unit that knows its ending.

use crate::edits::Edits;
use crate::random::Random;
use crate::{LiveNote, Pushed};

#[derive(Clone, Debug, PartialEq)]
enum Unit {
    Utf16(u16),
    /// `None` for a break typed here, which gets the usual ending.
    Break(Option<&'static str>),
}

fn units(lines: &[(&str, &'static str)]) -> Vec<Unit> {
    lines
        .iter()
        .flat_map(|(line, ending)| line.encode_utf16().map(Unit::Utf16).chain([Unit::Break(Some(ending))]))
        .collect()
}

fn typed(text: &str) -> Vec<Unit> {
    text.encode_utf16().map(|unit| if unit == 10 { Unit::Break(None) } else { Unit::Utf16(unit) }).collect()
}

/// With each break as the file has it when `usual` is given, and "\n" if not.
fn text(units: &[Unit], usual: Option<&str>) -> String {
    let mut text = Vec::new();
    let mut after_cr = false;
    for unit in units {
        let ending = match (unit, usual) {
            (Unit::Utf16(unit), _) => {
                text.push(*unit);
                after_cr = false;
                continue;
            }
            (Unit::Break(_), None) => "\n",
            // The two would be read as one break.
            (Unit::Break(Some("\n")), Some("\r")) if after_cr => "\r",
            (Unit::Break(ending), Some(usual)) => ending.unwrap_or(usual),
        };
        text.extend(ending.encode_utf16());
        after_cr = ending == "\r";
    }
    String::from_utf16(&text).expect("whole chars")
}

fn edit(units: &mut Vec<Unit>, edits: &Edits) {
    for change in edits.replacements().unwrap().0.into_iter().rev() {
        units.splice(change.from..change.to, typed(&change.insert));
    }
}

#[test]
fn a_live_note_is_the_plain_text_with_the_same_edits() {
    for (seed, usual) in (0..120).zip(["\n", "\r\n", "\r"].into_iter().cycle()) {
        let mut random = Random::new(seed);
        let odd = if usual == "\n" { "\r\n" } else { "\n" };
        // Enough usual breaks that they stay the most common.
        let lines = [("# Plàn", usual), ("ẹ\u{301} 😀", odd), ("", usual), ("last one", usual)];
        let mut plain = units(&lines);
        let mut note = LiveNote::open(text(&plain, Some(usual)));
        let (view, _) = note.attach();
        for version in 0..60 {
            let edits = random.edits(&text(&plain, None));
            // The edit as it crosses from the window.
            let sent = serde_json::to_string(&edits).unwrap();
            let received = serde_json::from_str(&sent).unwrap();
            edit(&mut plain, &edits);
            assert_eq!(note.push(view, version, vec![received]), Ok(Pushed::Taken { version: version + 1 }));
            assert_eq!(note.snapshot().body, text(&plain, None), "seed {seed}, edit {version}: {sent}");
            assert_eq!(note.file_text(), text(&plain, Some(usual)), "seed {seed}, edit {version}: {sent}");
        }
    }
}

#[test]
fn edits_that_do_not_fit_change_nothing() {
    let mut note = LiveNote::open("a😀b\n".to_owned());
    let (view, before) = note.attach();
    // Too short, too long, inside the emoji, and good ones before a bad one.
    for sent in ["[[4]]", "[9]", "[2,[1],2]", "[2,[0,\"x\"],3]"] {
        let good = serde_json::from_str("[1,[0,\"z\"],4]").unwrap();
        let bad: Edits = serde_json::from_str(sent).unwrap();
        assert!(note.push(view, 0, vec![good, bad.clone()]).is_err(), "{sent}");
        assert!(note.push(view, 0, vec![bad]).is_err(), "{sent}");
        assert_eq!(note.snapshot(), before);
        assert!(!note.is_unsaved());
    }
}

#[test]
fn a_saved_note_opens_with_the_lines_it_was_saved_with() {
    for seed in 0..300 {
        let mut random = Random::new(seed);
        let text: String = (0..12).map(|_| random.pick(&["a", "", "b"]).to_string() + random.pick(&["\n", "\r\n", "\r"])).collect();
        let mut note = LiveNote::open(text);
        let (view, _) = note.attach();
        for version in 0..20 {
            let body = note.snapshot().body;
            note.push(view, version, vec![random.edits(&body)]).unwrap();
            let body = note.snapshot().body;
            let saved = note.file_text();
            assert_eq!(LiveNote::open(saved.clone()).snapshot().body, body, "seed {seed}, edit {version}: {saved:?}");
        }
    }
}
