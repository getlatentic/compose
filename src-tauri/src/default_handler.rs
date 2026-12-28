//! "Make Compose the default Markdown editor": reads and sets the
//! LaunchServices default-role handler for the Markdown content type.

use serde::Serialize;
use tauri::AppHandle;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MarkdownHandlerStatus {
    pub is_default: bool,
    /// The name of the app that opens Markdown now, if one is installed.
    pub current_app_name: Option<String>,
}

#[cfg(target_os = "macos")]
mod macos {
    use objc2_app_kit::NSWorkspace;
    use objc2_core_foundation::{CFRetained, CFString};
    use objc2_foundation::{NSFileManager, NSString};
    use std::ptr::NonNull;

    /// The de-facto UTI for Markdown documents (declared by CoreTypes).
    ///
    /// No hyphen. The blog is "Daring Fireball" and the reverse-DNS identifier
    /// is not — `net.daring-fireball.markdown` is a UTI that has never existed,
    /// and passing it made LaunchServices reject the call with `paramErr`,
    /// which the UI reported as an unexplained "could not set the default app".
    const MARKDOWN_UTI: &str = "net.daringfireball.markdown";
    const K_LS_ROLES_ALL: u32 = 0xFFFF_FFFF;

    // Deprecated since 12.0 in favor of NSWorkspace's async API, but still
    // present and synchronous — the right size for a settings toggle.
    #[link(name = "CoreServices", kind = "framework")]
    extern "C" {
        fn LSCopyDefaultRoleHandlerForContentType(
            content_type: &CFString,
            role: u32,
        ) -> *mut CFString;
        fn LSSetDefaultRoleHandlerForContentType(
            content_type: &CFString,
            role: u32,
            handler_bundle_id: &CFString,
        ) -> i32;
    }

    pub fn current_handler() -> Option<String> {
        let uti = CFString::from_str(MARKDOWN_UTI);
        let raw = unsafe { LSCopyDefaultRoleHandlerForContentType(&uti, K_LS_ROLES_ALL) };
        let retained = NonNull::new(raw).map(|ptr| unsafe { CFRetained::from_raw(ptr) })?;
        Some(retained.to_string())
    }

    /// An installed app's name as Finder shows it.
    pub fn app_name(bundle_id: &str) -> Option<String> {
        let app = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id))?;
        let name = NSFileManager::defaultManager().displayNameAtPath(&*app.path()?).to_string();
        // Finder can be set to show every file extension.
        Some(name.strip_suffix(".app").unwrap_or(&name).to_owned())
    }

    pub fn set_handler(bundle_id: &str) -> Result<(), String> {
        let uti = CFString::from_str(MARKDOWN_UTI);
        let handler = CFString::from_str(bundle_id);
        let status =
            unsafe { LSSetDefaultRoleHandlerForContentType(&uti, K_LS_ROLES_ALL, &handler) };
        if status == 0 {
            return Ok(());
        }
        // -10814 = app unknown to LaunchServices (e.g. an unbundled dev build).
        Err(format!(
            "LaunchServices could not set the default app (OSStatus {status}). \
             In Finder: Get Info on a .md file → Open with → Compose → Change All."
        ))
    }

    #[cfg(test)]
    mod tests {
        use super::{app_name, CFString, MARKDOWN_UTI};

        #[link(name = "CoreServices", kind = "framework")]
        extern "C" {
            fn UTTypeIsDeclared(uti: &CFString) -> u8;
        }

        #[test]
        fn an_app_is_named_as_finder_shows_it() {
            assert_eq!(app_name("com.apple.TextEdit").as_deref(), Some("TextEdit"));
            assert_eq!(app_name("no.such.app"), None);
        }

        /// The constant has to name a UTI the system actually declares. A typo
        /// is invisible everywhere except at runtime, where LaunchServices
        /// answers `paramErr` and the UI can only report the number — which is
        /// exactly how a hyphenated `net.daring-fireball.markdown` shipped and
        /// made the feature fail for every user on every machine.
        #[test]
        fn markdown_uti_is_one_the_system_declares() {
            let uti = CFString::from_str(MARKDOWN_UTI);
            assert_eq!(
                unsafe { UTTypeIsDeclared(&uti) },
                1,
                "{MARKDOWN_UTI} is not declared on this system",
            );
        }
    }
}

// `(async)` keeps the LaunchServices database round-trips off the main
// thread — a cold LS cache can take long enough to stall the event loop.
#[tauri::command(async)]
pub fn markdown_handler_status(app: AppHandle) -> Result<MarkdownHandlerStatus, String> {
    #[cfg(target_os = "macos")]
    {
        let ours = app.config().identifier.clone();
        let current = macos::current_handler();
        Ok(MarkdownHandlerStatus {
            is_default: current
                .as_deref()
                .is_some_and(|handler| handler.eq_ignore_ascii_case(&ours)),
            current_app_name: current.as_deref().and_then(macos::app_name),
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Err("the default Markdown app is only managed on macOS".to_owned())
    }
}

#[tauri::command(async)]
pub fn set_default_markdown_handler(app: AppHandle) -> Result<MarkdownHandlerStatus, String> {
    #[cfg(target_os = "macos")]
    {
        macos::set_handler(&app.config().identifier)?;
        markdown_handler_status(app)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Err("setting the default Markdown app is only supported on macOS".to_owned())
    }
}
