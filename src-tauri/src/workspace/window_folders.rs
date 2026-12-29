//! The folders one main window shows together.

use serde::{Deserialize, Serialize};

/// In the order they were added, with the one the user is in. Never empty.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WindowFolders {
    shown: Vec<String>,
    active: String,
}

impl WindowFolders {
    pub fn only(id: &str) -> Self {
        Self { shown: vec![id.to_owned()], active: id.to_owned() }
    }

    pub fn shown(&self) -> &[String] {
        &self.shown
    }

    pub fn active(&self) -> &str {
        &self.active
    }

    /// Goes to the folder: one not shown yet takes the place of them all.
    pub fn switch_to(&mut self, id: &str) {
        if !self.shown.iter().any(|shown| shown == id) {
            self.shown = vec![id.to_owned()];
        }
        self.active = id.to_owned();
    }

    /// Shows the folder beside the others. The user stays in theirs.
    pub fn add(&mut self, id: &str) {
        if !self.shown.iter().any(|shown| shown == id) {
            self.shown.push(id.to_owned());
        }
    }

    /// Those that `stays` says are still shown, or none. Without the one the user
    /// was in, they are in the first.
    pub fn keeping(mut self, stays: impl Fn(&str) -> bool) -> Option<Self> {
        self.shown.retain(|id| stays(id));
        if !self.shown.contains(&self.active) {
            self.active = self.shown.first()?.clone();
        }
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes_and_thesis() -> WindowFolders {
        let mut folders = WindowFolders::only("notes");
        folders.add("thesis");
        folders
    }

    #[test]
    fn adding_a_folder_keeps_the_ones_there() {
        let mut folders = notes_and_thesis();
        assert_eq!((folders.shown(), folders.active()), (&["notes".to_owned(), "thesis".to_owned()][..], "notes"));
        folders.add("thesis");
        assert_eq!((folders.shown().len(), folders.active()), (2, "notes"), "it is not shown twice");
    }

    #[test]
    fn switching_replaces_the_folders_only_for_one_not_shown() {
        let mut folders = notes_and_thesis();
        folders.switch_to("notes");
        assert_eq!((folders.shown().len(), folders.active()), (2, "notes"));
        folders.switch_to("letters");
        assert_eq!(folders, WindowFolders::only("letters"));
    }

    #[test]
    fn a_folder_taken_out_leaves_the_others() {
        let left = notes_and_thesis().keeping(|id| id != "thesis");
        assert_eq!(left, Some(WindowFolders::only("notes")));
        assert_eq!(notes_and_thesis().keeping(|id| id != "notes").expect("one left").active(), "thesis");
        assert_eq!(notes_and_thesis().keeping(|_| false), None);
    }
}
