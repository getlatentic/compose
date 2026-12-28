//! The edits taken lately, for the views that have not seen them.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::edits::Edits;

/// One window, pane or tab showing the note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ViewId(pub(crate) u64);

/// One edit the live copy took, which raised its version by one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Update {
    /// The view it was typed in. `None` when no view has it already: another
    /// program's edit, or a new head.
    pub by: Option<ViewId>,
    pub edits: Edits,
    /// The head from now on, when it changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
}

impl Update {
    fn size(&self) -> usize {
        self.edits.size() + self.head.as_ref().map_or(0, String::len)
    }
}

/// How much is kept for a view that falls behind. One further behind is sent
/// the whole text.
const MOST_KEPT: usize = 8 * 1024 * 1024;

#[derive(Debug, Default)]
pub(crate) struct History {
    /// How many edits were ever taken.
    version: u64,
    recent: VecDeque<Update>,
    size: usize,
}

impl History {
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    pub(crate) fn push(&mut self, update: Update) {
        self.version += 1;
        self.size += update.size();
        self.recent.push_back(update);
        while self.size > MOST_KEPT {
            self.drop_oldest();
        }
    }

    /// What came after `version`, or `None` when some of it is gone.
    pub(crate) fn since(&self, version: u64) -> Option<Vec<Update>> {
        let behind = usize::try_from(self.version.checked_sub(version)?).ok()?;
        let first = self.recent.len().checked_sub(behind)?;
        Some(self.recent.range(first..).cloned().collect())
    }

    /// Lets go of what every view has.
    pub(crate) fn forget_before(&mut self, version: u64) {
        while self.version - (self.recent.len() as u64) < version && !self.recent.is_empty() {
            self.drop_oldest();
        }
    }

    fn drop_oldest(&mut self) {
        if let Some(update) = self.recent.pop_front() {
            self.size -= update.size();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::Replacement;

    fn typed(length: usize) -> Update {
        let insert = "x".repeat(length);
        Update { by: None, edits: Edits::new(0, vec![Replacement { from: 0, to: 0, insert }]), head: None }
    }

    #[test]
    fn keeps_only_what_a_view_may_still_need() {
        let mut history = History::default();
        for _ in 0..5 {
            history.push(typed(1));
        }
        history.forget_before(3);
        assert_eq!(history.since(3).unwrap().len(), 2);
        assert_eq!(history.since(5), Some(Vec::new()));
        assert_eq!(history.since(2), None, "gone");
        assert_eq!(history.since(6), None, "not yet");
    }

    #[test]
    fn never_holds_more_than_its_limit() {
        let mut history = History::default();
        for _ in 0..12 {
            history.push(typed(1024 * 1024));
        }
        assert!(history.size <= MOST_KEPT);
        assert_eq!(history.version(), 12);
        assert_eq!(history.since(0), None);
        assert_eq!(history.since(11).unwrap().len(), 1);
    }
}
