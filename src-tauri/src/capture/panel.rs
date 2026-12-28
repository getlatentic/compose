//! Quick capture as a non-activating panel, the kind of window Spotlight uses.
//! It is the only kind macOS shows over another app's full-screen Space, and it
//! takes the keyboard without making Compose the active app: the app the user
//! was in stays in front, and has the keyboard back the moment the panel goes.
//!
//! Tauri builds every window as a `TaoWindow`, so the capture window becomes a
//! panel by changing its class. That is sound only while both classes lay out
//! an instance the same way — `NSPanel` adds nothing to `NSWindow`, and the
//! panel class sets aside the bytes tao's window keeps its state in — so the
//! layout is checked first, and a window that fails the check stays an ordinary
//! one. `tests/capture_panel.rs` runs the check on a window tao made.

use std::ffi::{CStr, CString};
use std::sync::OnceLock;

use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, NSObjectProtocol, Sel};
use objc2::{msg_send, sel, ClassType, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSPanel, NSWindow, NSWindowStyleMask};

/// Turn `window` into a non-activating panel. `false` when that cannot be done
/// safely, and the window is left as it was.
pub(super) fn make_panel(window: &NSWindow) -> bool {
    let changed = without_content(window, || change_class(window));
    if changed {
        window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);
        stop_clicks_activating(window);
    }
    changed
}

/// Runs `change` with the page out of the window. WebKit observes the window
/// its page is in, which puts the window in a hidden subclass that a change of
/// class would undo, and WebKit's leaving would then raise. Out of the window
/// it observes nothing, and it starts again when the page returns.
fn without_content(window: &NSWindow, change: impl FnOnce() -> bool) -> bool {
    let content = window.contentView();
    let first_responder = window.firstResponder();
    window.setContentView(None);
    let changed = change();
    window.setContentView(content.as_deref());
    window.makeFirstResponder(first_responder.as_deref());
    changed
}

fn change_class(window: &NSWindow) -> bool {
    let object: &AnyObject = window.as_ref();
    // An observed window is in a hidden subclass that adds nothing to its size;
    // `class` answers the class the window was made with.
    // SAFETY: every object implements `- (Class)class`.
    let made_with: &AnyClass = unsafe { msg_send![object, class] };
    let panel = panel_class(made_with);
    if object.class().instance_size() != made_with.instance_size() || !same_layout(made_with, panel) {
        return false;
    }
    // SAFETY: `same_layout` found both classes one step from NSWindow's own
    // layout and of one size, so every byte keeps its meaning. The only methods
    // lost are TaoWindow's overrides: `sendEvent:`, which serves windows movable
    // by their background (this one is not); `setStyleMask:`, which looks after
    // the zoom button (hidden here); and the key/main checks, which NSPanel
    // answers itself — key when titled, never main.
    unsafe { AnyObject::set_class(object, panel) };
    true
}

/// AppKit marks a panel's clicks as leaving the active app alone when it creates
/// the panel with the non-activating style; adding the style to a window that
/// exists, as here, does not. So the mark is set directly. Without it the panel
/// still opens over full-screen apps and takes typing, but a click in it makes
/// Compose the active app.
fn stop_clicks_activating(window: &NSWindow) {
    let prevents_activation = sel!(_setPreventsActivation:);
    if window.respondsToSelector(prevents_activation) {
        // SAFETY: AppKit's NSWindow implements it as `- (void)_setPreventsActivation:(BOOL)`
        // (type encoding `v@:B`); present, as checked above.
        unsafe {
            let _: () = msg_send![window, _setPreventsActivation: true];
        }
    }
}

/// Both classes start as an `NSWindow` and end at the same size, so what follows
/// AppKit's part in either is the one block that tao's state lives in.
fn same_layout(window_class: &AnyClass, panel_class: &AnyClass) -> bool {
    window_class.superclass() == Some(NSWindow::class())
        && panel_class.superclass() == Some(NSPanel::class())
        && NSPanel::class().instance_size() == NSWindow::class().instance_size()
        && window_class.instance_size() == panel_class.instance_size()
}

/// The panel class for the capture window, which is of `window_class`.
fn panel_class(window_class: &AnyClass) -> &'static AnyClass {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    CLASS.get_or_init(|| {
        let mut builder = panel_as_large_as(window_class, c"ComposeCapturePanel");
        // SAFETY: the function matches `- (BOOL)performKeyEquivalent:(NSEvent *)event`.
        unsafe {
            builder.add_method(
                sel!(performKeyEquivalent:),
                perform_key_equivalent as unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut NSEvent) -> Bool,
            );
        }
        builder.register()
    })
}

/// A subclass of `NSPanel` with room for what `window_class` adds to `NSWindow`.
/// How much that is differs between macOS versions: tao's two bytes take a word
/// of their own, or fit in the padding at the end of `NSWindow`. Only tao reads
/// or writes them, by the offset it noted for its own class.
fn panel_as_large_as(window_class: &AnyClass, name: &CStr) -> ClassBuilder {
    let mut builder = ClassBuilder::new(name, NSPanel::class()).expect("the panel class is registered once");
    let added = window_class.instance_size().saturating_sub(NSWindow::class().instance_size());
    for word in 0..added / size_of::<usize>() {
        let variable = CString::new(format!("windowState{word}")).expect("no zero bytes in the name");
        builder.add_ivar::<usize>(&variable);
    }
    builder
}

/// The panel's own editing shortcuts. They are the menu bar's, and while the
/// panel is over another app the menu bar is that app's: without this, ⌘V would
/// paste nothing. Cut, copy and paste go straight to the page as the menu's
/// actions would; select-all and undo reach the page's editor first, which
/// keeps its own undo history, and act natively only when it leaves them.
unsafe extern "C-unwind" fn perform_key_equivalent(this: *mut AnyObject, _cmd: Sel, event: *mut NSEvent) -> Bool {
    // SAFETY: AppKit calls this with the panel and a live key event.
    let (this, event) = unsafe { (&*this, &*event) };
    let shortcut = editing_shortcut(event);
    if let Some((action, true)) = shortcut {
        if send_action(this, action) {
            return Bool::YES;
        }
    }
    // SAFETY: NSPanel implements it, with the same signature.
    let handled: Bool = unsafe { msg_send![super(this, NSPanel::class()), performKeyEquivalent: event] };
    match shortcut {
        Some((action, false)) if !handled.as_bool() => Bool::new(send_action(this, action)),
        _ => handled,
    }
}

fn editing_shortcut(event: &NSEvent) -> Option<(Sel, bool)> {
    editing_action(event.modifierFlags(), &event.charactersIgnoringModifiers()?.to_string())
}

/// The editing action a key equivalent names, and whether it goes to the page
/// directly (`true`) or only when the page does not take the key itself.
fn editing_action(flags: NSEventModifierFlags, key: &str) -> Option<(Sel, bool)> {
    let flags = flags & NSEventModifierFlags::DeviceIndependentFlagsMask;
    let shifted = flags.contains(NSEventModifierFlags::Shift);
    if !flags.contains(NSEventModifierFlags::Command) || flags.intersects(NSEventModifierFlags::Control | NSEventModifierFlags::Option) {
        return None;
    }
    match (key.to_lowercase().as_str(), shifted) {
        ("x", false) => Some((sel!(cut:), true)),
        ("c", false) => Some((sel!(copy:), true)),
        ("v", false) => Some((sel!(paste:), true)),
        ("a", false) => Some((sel!(selectAll:), false)),
        ("z", false) => Some((sel!(undo:), false)),
        ("z", true) => Some((sel!(redo:), false)),
        _ => None,
    }
}

fn send_action(sender: &AnyObject, action: Sel) -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    // SAFETY: a nil target sends `action` along the responder chain from the key
    // window's first responder, as a menu item does; AppKit calls this method
    // on the main thread.
    unsafe { NSApplication::sharedApplication(mtm).sendAction_to_from(action, None, Some(sender)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window class of tao's kind, keeping `state` words of its own.
    fn window_class_with(name: &CStr, superclass: &AnyClass, state: &[&CStr]) -> &'static AnyClass {
        let mut builder = ClassBuilder::new(name, superclass).expect("unique test class");
        for variable in state {
            builder.add_ivar::<usize>(variable);
        }
        builder.register()
    }

    /// Gone in some future macOS, clicks in quick capture activate Compose again.
    #[test]
    fn appkit_can_still_stop_a_window_activating_its_app() {
        let method = NSWindow::class()
            .instance_method(sel!(_setPreventsActivation:))
            .expect("NSWindow implements _setPreventsActivation:");
        assert_eq!(method.name(), sel!(_setPreventsActivation:));
        assert_eq!(method.arguments_count(), 3, "self, _cmd and one BOOL");
    }

    #[test]
    fn cut_copy_and_paste_go_straight_to_the_page() {
        let command = NSEventModifierFlags::Command;
        assert_eq!(editing_action(command, "v"), Some((sel!(paste:), true)));
        assert_eq!(editing_action(command, "c"), Some((sel!(copy:), true)));
        assert_eq!(editing_action(command, "x"), Some((sel!(cut:), true)));
    }

    #[test]
    fn select_all_and_undo_are_the_editors_first() {
        let command = NSEventModifierFlags::Command;
        assert_eq!(editing_action(command, "a"), Some((sel!(selectAll:), false)));
        assert_eq!(editing_action(command, "z"), Some((sel!(undo:), false)));
        assert_eq!(editing_action(command | NSEventModifierFlags::Shift, "Z"), Some((sel!(redo:), false)));
    }

    #[test]
    fn other_shortcuts_are_left_alone() {
        assert_eq!(editing_action(NSEventModifierFlags::Command, "b"), None, "the editor's bold");
        assert_eq!(editing_action(NSEventModifierFlags::Command | NSEventModifierFlags::Control, "v"), None);
        assert_eq!(editing_action(NSEventModifierFlags::Command | NSEventModifierFlags::Option, "v"), None);
        assert_eq!(editing_action(NSEventModifierFlags::empty(), "v"), None, "typing a v");
    }

    #[test]
    fn the_panel_has_the_size_of_the_window_whatever_state_it_keeps() {
        let windows = [
            (c"LayoutTestNone", c"LayoutTestNonePanel", &[][..]),
            (c"LayoutTestOne", c"LayoutTestOnePanel", &[c"one"]),
            (c"LayoutTestTwo", c"LayoutTestTwoPanel", &[c"one", c"two"]),
        ];
        for (window_name, panel_name, state) in windows {
            let window = window_class_with(window_name, NSWindow::class(), state);
            assert!(same_layout(window, panel_as_large_as(window, panel_name).register()), "{window_name:?}");
        }
    }

    #[test]
    fn a_window_laid_out_differently_is_refused() {
        let window = window_class_with(c"LayoutTestWindow", NSWindow::class(), &[c"one"]);
        let panel = panel_as_large_as(window, c"LayoutTestPanel").register();
        let larger = window_class_with(c"LayoutTestLarger", NSWindow::class(), &[c"one", c"two"]);
        let further_from_nswindow = window_class_with(c"LayoutTestGrandchild", window, &[]);
        assert!(!same_layout(larger, panel));
        assert!(!same_layout(further_from_nswindow, panel));
    }
}
