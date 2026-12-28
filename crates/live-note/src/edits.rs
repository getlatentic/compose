//! One edit of a note's body, in the form CodeMirror sends a `ChangeSet`: a run
//! of sections over the whole text. `5` keeps five units, `[2]` deletes two, and
//! `[0,"a","b"]` inserts two lines. Lengths are in UTF-16 units, and a line
//! break is one.

use std::fmt;

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Section {
    Keep(usize),
    Change { delete: usize, insert: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edits(Vec<Section>);

/// The edits do not fit the text they were sent for: nothing was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadEdits;

impl fmt::Display for BadEdits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the edits do not fit the note's text")
    }
}

impl std::error::Error for BadEdits {}

/// `insert` in place of `[from, to)`, in UTF-16 units of the text before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Replacement {
    pub from: usize,
    pub to: usize,
    pub insert: String,
}

impl Edits {
    /// `replacements` are in order and do not overlap.
    pub(crate) fn new(length: usize, replacements: Vec<Replacement>) -> Self {
        let mut sections = Vec::with_capacity(replacements.len() * 2 + 1);
        let mut at = 0;
        for Replacement { from, to, insert } in replacements {
            if from > at {
                sections.push(Section::Keep(from - at));
            }
            sections.push(Section::Change { delete: to - from, insert });
            at = to;
        }
        if length > at {
            sections.push(Section::Keep(length - at));
        }
        Self(sections)
    }

    /// The replacements, and the length of the text they are for.
    pub(crate) fn replacements(&self) -> Result<(Vec<Replacement>, usize), BadEdits> {
        let mut found = Vec::new();
        let mut at: usize = 0;
        for section in &self.0 {
            let end = |by: usize| at.checked_add(by).ok_or(BadEdits);
            match section {
                Section::Keep(length) => at = end(*length)?,
                Section::Change { delete, insert } => {
                    let to = end(*delete)?;
                    found.push(Replacement { from: at, to, insert: insert.clone() });
                    at = to;
                }
            }
        }
        Ok((found, at))
    }

    /// About how much memory this holds.
    pub(crate) fn size(&self) -> usize {
        let text: usize = self
            .0
            .iter()
            .map(|section| match section {
                Section::Keep(_) => 0,
                Section::Change { insert, .. } => insert.len(),
            })
            .sum();
        text + self.0.len() * std::mem::size_of::<Section>()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Part {
    Length(usize),
    Line(String),
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Wire {
    Keep(usize),
    Change(Vec<Part>),
}

impl Serialize for Edits {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|section| match section {
            Section::Keep(length) => Wire::Keep(*length),
            Section::Change { delete, insert } => {
                let mut parts = vec![Part::Length(*delete)];
                if !insert.is_empty() {
                    parts.extend(insert.split('\n').map(|line| Part::Line(line.to_owned())));
                }
                Wire::Change(parts)
            }
        }))
    }
}

impl<'de> Deserialize<'de> for Edits {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<Wire>::deserialize(deserializer)?
            .into_iter()
            .map(|section| match section {
                Wire::Keep(length) => Ok(Section::Keep(length)),
                Wire::Change(parts) => change(parts).ok_or_else(|| de::Error::custom("not an edit")),
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

/// `[delete, line, line…]`. A line with a break in it would make every later
/// position mean another place than it does in the window that sent it.
fn change(parts: Vec<Part>) -> Option<Section> {
    let mut parts = parts.into_iter();
    let Some(Part::Length(delete)) = parts.next() else { return None };
    let lines: Vec<String> = parts
        .map(|part| match part {
            Part::Line(line) if !line.contains(['\n', '\r']) => Some(line),
            _ => None,
        })
        .collect::<Option<_>>()?;
    Some(Section::Change { delete, insert: lines.join("\n") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_what_codemirror_sends() {
        let sent = r#"[5,[2],[0,"one","two"],3,[1,"","x"]]"#;
        let edits: Edits = serde_json::from_str(sent).expect("edits");
        assert_eq!(serde_json::to_string(&edits).unwrap(), sent);
        let (found, length) = edits.replacements().unwrap();
        assert_eq!(length, 11);
        assert_eq!(found[1], Replacement { from: 7, to: 7, insert: "one\ntwo".into() });
        assert_eq!(found[2], Replacement { from: 10, to: 11, insert: "\nx".into() });
    }

    #[test]
    fn refuses_what_is_not_an_edit() {
        for sent in ["[[]]", r#"[["a"]]"#, r#"[[0,1]]"#, "[-1]", r#"[[0,"a\nb"]]"#, r#"[[0,"a\rb"]]"#] {
            assert!(serde_json::from_str::<Edits>(sent).is_err(), "{sent}");
        }
    }

    #[test]
    fn lengths_past_the_end_of_memory_are_refused() {
        let edits = Edits(vec![Section::Keep(usize::MAX), Section::Keep(1)]);
        assert_eq!(edits.replacements(), Err(BadEdits));
    }
}
