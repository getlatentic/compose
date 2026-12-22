//! How a command ends, as a number a script or an agent can act on.

use std::sync::atomic::{AtomicBool, Ordering};

pub const DONE: i32 = 0;
pub const FAILED: i32 = 1;
/// Not a command, or not its arguments.
pub const USAGE: i32 = 2;
/// What was named is not there, or names more than one thing.
pub const MISSING: i32 = 3;

/// One command runs per process, so one flag records what kind of failure it was.
static NAMED_NOTHING: AtomicBool = AtomicBool::new(false);

/// `message`, marked as being about something named that could not be found.
pub fn missing(message: String) -> String {
    NAMED_NOTHING.store(true, Ordering::Relaxed);
    message
}

pub fn failure_code() -> i32 {
    if NAMED_NOTHING.load(Ordering::Relaxed) {
        MISSING
    } else {
        FAILED
    }
}
