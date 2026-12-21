//! Whether the Compose app is running, for the commands that change state the
//! app holds in memory and saves whole.

/// True when another process is running as this bundle (the app, as the
/// command line has no window of its own).
#[cfg(target_os = "macos")]
pub fn another_copy_is_running() -> bool {
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::NSString;

    let id = NSString::from_str(crate::app_identity::running_bundle_id());
    let mine = std::process::id() as i32;
    let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&id);
    (0..running.count()).any(|at| running.objectAtIndex(at).processIdentifier() != mine)
}

#[cfg(not(target_os = "macos"))]
pub fn another_copy_is_running() -> bool {
    false
}
