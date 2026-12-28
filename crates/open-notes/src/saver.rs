//! When a note is saved: a moment after the typing stops, and every so often
//! while it does not.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::note::locked;

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// How long after the last edit.
    pub quiet: Duration,
    /// How long after the first, however much is typed.
    pub longest: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self { quiet: Duration::from_secs(1), longest: Duration::from_secs(5) }
    }
}

/// The save one note waits for. A thread waits with it, and there is none while
/// nothing is to be saved.
#[derive(Debug, Default)]
pub(crate) struct Saver(Mutex<Waiting>);

#[derive(Debug, Default)]
struct Waiting {
    has_thread: bool,
    edits: Option<Edited>,
}

#[derive(Debug, Clone, Copy)]
struct Edited {
    first: Instant,
    last: Instant,
}

impl Saver {
    /// Whether the caller is to start a thread that runs [`wait`](Self::wait).
    pub(crate) fn edited(&self) -> bool {
        let now = Instant::now();
        let mut waiting = locked(&self.0);
        let first = waiting.edits.map_or(now, |edits| edits.first);
        waiting.edits = Some(Edited { first, last: now });
        !std::mem::replace(&mut waiting.has_thread, true)
    }

    /// Returns when it is time to save. `false` when there is nothing more to
    /// wait for, and the thread ends.
    pub(crate) fn wait(&self, timing: Timing) -> bool {
        loop {
            let due = {
                let mut waiting = locked(&self.0);
                let Some(edits) = waiting.edits else {
                    waiting.has_thread = false;
                    return false;
                };
                let due = (edits.last + timing.quiet).min(edits.first + timing.longest);
                if due <= Instant::now() {
                    waiting.edits = None;
                    return true;
                }
                due
            };
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
        }
    }
}
