//! `docs/cli.md` says what every UI action becomes in the CLI. A command added
//! to the app without a row there fails this test.

use std::collections::BTreeSet;

const LIB: &str = include_str!("../lib.rs");
const PARITY_DOC: &str = include_str!("../../../docs/cli.md");

/// The last path segment of each entry in `tauri::generate_handler![…]`.
fn registered_commands() -> BTreeSet<String> {
    let after = LIB.split("generate_handler![").nth(1).expect("generate_handler! in lib.rs");
    let list = after.split(']').next().expect("end of the handler list");
    list.lines()
        .map(|line| line.trim().trim_end_matches(','))
        .filter(|line| !line.is_empty() && !line.starts_with("//"))
        .filter_map(|path| path.rsplit("::").next())
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_handler_list_was_read() {
    let commands = registered_commands();
    assert!(commands.len() > 100, "{} commands read", commands.len());
    assert!(commands.contains("document_export_pdf"));
}

#[test]
fn every_ui_command_has_a_row_in_the_parity_inventory() {
    let missing: Vec<String> = registered_commands()
        .into_iter()
        .filter(|command| !PARITY_DOC.contains(&format!("`{command}`")))
        .collect();
    assert!(missing.is_empty(), "docs/cli.md has no row for: {missing:?}");
}
