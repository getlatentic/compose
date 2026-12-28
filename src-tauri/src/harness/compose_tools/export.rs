//! Notes as one PDF, saved in the workspace under a name nothing else has.

use std::path::{Path, PathBuf};

use serde_json::json;

use super::{Args, Tool, ToolScope};
use crate::cli::export_command::{self, ExportArgs, Format};
use crate::cli::note_texts::LeftOut;

/// How many `name N.pdf` are tried before giving up.
const MAX_NAMES: usize = 100;

pub(super) const TOOL: Tool = Tool {
    name: "export_pdf",
    description: "Make one PDF from notes or folders of notes (each note starts a page) and save it in the workspace. \
                  It never replaces a file. It uses the notes as saved: edits awaiting the writer's review are not in it.",
    params: || {
        (
            json!({
                "paths": { "type": "array", "items": { "type": "string" }, "description": "Relative notes or folders, in order" },
                "name": { "type": "string", "description": "File name for the PDF, such as book.pdf" },
                "title": { "type": "string" }
            }),
            &["paths"],
        )
    },
    run: export_pdf,
};

fn inputs(scope: &ToolScope, args: &Args) -> Result<Vec<PathBuf>, String> {
    let paths = args.0["paths"].as_array().filter(|paths| !paths.is_empty()).ok_or("give \"paths\"")?;
    paths
        .iter()
        .map(|path| {
            let name = path.as_str().ok_or("each path is a string")?;
            let found = ToolScope::within(&scope.root, name)?;
            found.exists().then_some(found).ok_or_else(|| format!("there is no note or folder {name}"))
        })
        .collect()
}

/// `name` as a PDF in the workspace's own folder that does not exist yet.
fn free_name(root: &Path, name: &str) -> Result<String, String> {
    if name.contains(['/', '\\']) || name.starts_with('.') {
        return Err("the name is a file name, with no folders".to_owned());
    }
    let stem = name.strip_suffix(".pdf").unwrap_or(name);
    (1..=MAX_NAMES)
        .map(|n| if n == 1 { format!("{stem}.pdf") } else { format!("{stem} {n}.pdf") })
        .find(|candidate| root.join(candidate).symlink_metadata().is_err())
        .ok_or_else(|| format!("there is no free name like {name}"))
}

fn export_pdf(scope: &ToolScope, args: &Args) -> Result<String, String> {
    let inputs = inputs(scope, args)?;
    let fallback = inputs[0].file_stem().map_or_else(|| "notes".to_owned(), |stem| stem.to_string_lossy().into_owned());
    let saved = free_name(&scope.root, args.text("name").unwrap_or(&fallback))?;
    let host = scope.host.main_thread.as_ref().ok_or("PDF export is not available here")?;
    let export = ExportArgs {
        inputs,
        output: Some(scope.root.join(&saved)),
        format: Format::Pdf,
        title: args.text("title").map(str::to_owned),
        card: Default::default(),
    };
    // Messages name files by their full path.
    let relative = |message: String| message.replace(&*scope.root.to_string_lossy(), ".");
    let exported = export_command::run(&export, host).map_err(relative)?;
    Ok(relative(saved_message(&saved, &exported.left_out)))
}

fn saved_message(saved: &str, left_out: &[LeftOut]) -> String {
    let mut message = format!("saved {saved} in the workspace");
    if !left_out.is_empty() {
        message.push_str("\nTell the writer these notes could not be read and are not in it:");
    }
    for note in left_out {
        message.push_str(&format!("\n{note}"));
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_is_told_which_notes_are_not_in_the_pdf() {
        let left_out = [LeftOut { path: "old/latin.md".into(), reason: "the file is not UTF-8 text".to_owned() }];
        assert_eq!(saved_message("book.pdf", &[]), "saved book.pdf in the workspace");
        assert!(saved_message("book.pdf", &left_out).ends_with("\nold/latin.md: the file is not UTF-8 text"));
    }

    #[test]
    fn a_pdf_never_takes_a_name_in_use_and_never_leaves_the_folder() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("book.pdf"), "").unwrap();
        assert_eq!(free_name(root.path(), "book"), Ok("book 2.pdf".to_owned()));
        assert_eq!(free_name(root.path(), "new.pdf"), Ok("new.pdf".to_owned()));
        assert!(free_name(root.path(), "../x.pdf").is_err());
        assert!(free_name(root.path(), ".hidden").is_err());
    }
}
