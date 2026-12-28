//! `compose ls`, `compose read` and `compose new`: look at and add to a folder
//! of notes without opening the app.

use super::exit::missing;
use super::view::{self, pager};
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};

use super::gather::notes_in_folder;
use crate::document_kind::DocumentKind;
use crate::files::other_encodings::{read_text, FileText};
use crate::files::new_note::{candidate, file_stem, MAX_NAME_ATTEMPTS};

#[derive(Debug, clap::Args)]
pub struct LsArgs {
    /// The folder of notes.
    pub folder: PathBuf,
    /// Print one JSON array instead of one path per line.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, clap::Args)]
pub struct ReadArgs {
    pub note: PathBuf,
    /// Show the Markdown source in a terminal too. Piped output is always the source.
    #[arg(long)]
    pub raw: bool,
    /// Print straight to the terminal instead of through $PAGER.
    #[arg(long)]
    pub no_pager: bool,
}

#[derive(Debug, clap::Args)]
pub struct NewArgs {
    /// The folder to create the note in.
    pub folder: PathBuf,
    /// The note's title; it names the file and heads the note.
    pub title: String,
    /// Take the note's text from standard input, under the title.
    #[arg(long, conflicts_with = "text")]
    pub stdin: bool,
    /// The note's text, under the title.
    #[arg(long)]
    pub text: Option<String>,
}

/// The notes under a folder, in file-tree order, paths relative to it.
pub fn ls(args: &LsArgs) -> Result<String, String> {
    let notes = notes_in_folder(&args.folder)?;
    let relative: Vec<String> = notes
        .iter()
        .map(|note| note.path.strip_prefix(&args.folder).unwrap_or(&note.path).to_string_lossy().into_owned())
        .collect();
    if !args.json {
        return Ok(relative.join("\n"));
    }
    let rows: Vec<serde_json::Value> = notes
        .iter()
        .zip(&relative)
        .map(|(note, path)| serde_json::json!({ "path": path, "title": note.title }))
        .collect();
    serde_json::to_string_pretty(&rows).map_err(|error| error.to_string())
}

pub fn read(args: &ReadArgs) -> Result<String, String> {
    if DocumentKind::of(&args.note) != Some(DocumentKind::Markdown) {
        return Err(format!("{} is not a Markdown note", args.note.display()));
    }
    let FileText { text, conversion } = read_text(&args.note).map_err(|error| {
        let message = format!("{}: {error}", args.note.display());
        if error.kind() == std::io::ErrorKind::NotFound { missing(message) } else { message }
    })?;
    if let Some(conversion) = conversion {
        eprintln!("compose: converted {}: {conversion}", args.note.display());
    }
    Ok(text.trim_end_matches('\n').to_owned())
}

/// The widest a rendered note is laid out: longer lines are hard to read.
const MAX_COLUMNS: usize = 100;

/// `compose read`: the source when piped; in a terminal the note rendered (or
/// the source, with `--raw`), a screen at a time.
pub fn show(args: &ReadArgs) -> Result<String, String> {
    let source = read(args)?;
    if !std::io::stdout().is_terminal() {
        return Ok(source);
    }
    let text = if args.raw { source } else { rendered(&source) };
    let shown = if args.no_pager { pager::print(&mut std::io::stdout(), &text) } else { pager::show(&text) };
    shown.map_err(|error| format!("could not show the note: {error}"))?;
    Ok(String::new())
}

fn rendered(source: &str) -> String {
    let columns = terminal_size::terminal_size().map_or(80, |(width, _)| usize::from(width.0)).min(MAX_COLUMNS);
    let colour = std::env::var_os("NO_COLOR").is_none() && !pager::dumb_terminal();
    view::render(source, columns, colour)
}

/// Create the note and print its path. An existing note is never overwritten:
/// a taken name gets a number.
pub fn new_note(args: &NewArgs) -> Result<String, String> {
    let stem = file_stem(&args.title).ok_or_else(|| "the title has nothing a file name can use".to_owned())?;
    let mut body = args.text.clone().unwrap_or_default();
    if args.stdin {
        std::io::stdin().read_to_string(&mut body).map_err(|error| format!("could not read standard input: {error}"))?;
    }
    let content = note_text(args.title.trim(), &body);
    std::fs::create_dir_all(&args.folder).map_err(|error| format!("{}: {error}", args.folder.display()))?;
    create_numbered(&args.folder, &stem, &content).map(|path| path.display().to_string())
}

fn note_text(title: &str, body: &str) -> String {
    if body.trim().is_empty() {
        format!("# {title}\n")
    } else {
        format!("# {title}\n\n{}\n", body.trim_end())
    }
}

fn create_numbered(folder: &Path, stem: &str, content: &str) -> Result<PathBuf, String> {
    for attempt in 1..=MAX_NAME_ATTEMPTS {
        let path = folder.join(candidate(stem, attempt));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(content.as_bytes()).map_err(|error| format!("{}: {error}", path.display()))?;
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
    }
    Err(format!("no free name for a note named {stem}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn new_args(folder: &Path, title: &str) -> NewArgs {
        NewArgs { folder: folder.to_path_buf(), title: title.to_owned(), stdin: false, text: None }
    }

    #[test]
    fn a_new_note_is_named_after_its_title_and_numbered_when_taken() {
        let dir = tempdir().unwrap();
        let first = PathBuf::from(new_note(&new_args(dir.path(), "Trip: Plan?")).unwrap());
        let second = PathBuf::from(new_note(&new_args(dir.path(), "Trip: Plan?")).unwrap());
        assert_eq!(first.file_name().unwrap(), "Trip Plan.md");
        assert_eq!(second.file_name().unwrap(), "Trip Plan 2.md");
        assert_eq!(fs::read_to_string(first).unwrap(), "# Trip: Plan?\n");
    }

    #[test]
    fn a_new_note_never_overwrites() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("Keep.md"), "mine").unwrap();
        new_note(&new_args(dir.path(), "Keep")).unwrap();
        assert_eq!(fs::read_to_string(dir.path().join("Keep.md")).unwrap(), "mine");
    }

    #[test]
    fn a_title_with_no_usable_characters_is_refused() {
        let dir = tempdir().unwrap();
        assert!(new_note(&new_args(dir.path(), "///")).is_err());
    }

    #[test]
    fn note_text_puts_the_body_under_the_title() {
        assert_eq!(note_text("T", "  \n"), "# T\n");
        assert_eq!(note_text("T", "body\n\n"), "# T\n\nbody\n");
    }

    #[test]
    fn ls_lists_relative_paths_in_tree_order() {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        for file in ["b.md", "a.md", "sub/c.md"] {
            fs::write(dir.path().join(file), "x").unwrap();
        }
        let listed = ls(&LsArgs { folder: dir.path().to_path_buf(), json: false }).unwrap();
        assert_eq!(listed, "sub/c.md\na.md\nb.md");
        let json = ls(&LsArgs { folder: dir.path().to_path_buf(), json: true }).unwrap();
        assert!(json.contains("\"path\": \"sub/c.md\""), "{json}");
    }

    #[test]
    fn read_converts_a_note_in_an_older_encoding_and_leaves_the_file_alone() {
        let dir = tempdir().unwrap();
        let note = dir.path().join("a.md");
        fs::write(&note, b"Le caf\xe9 pr\xe9f\xe9r\xe9\n").unwrap();
        assert_eq!(read(&ReadArgs { note: note.clone(), raw: false, no_pager: false }).unwrap(), "Le café préféré");
        assert_eq!(fs::read(&note).unwrap(), b"Le caf\xe9 pr\xe9f\xe9r\xe9\n");
    }

    #[test]
    fn read_prints_a_note_and_refuses_other_files() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "# A\n\n").unwrap();
        fs::write(dir.path().join("b.png"), "x").unwrap();
        assert_eq!(read(&ReadArgs { note: dir.path().join("a.md"), raw: false, no_pager: false }).unwrap(), "# A");
        assert!(read(&ReadArgs { note: dir.path().join("b.png"), raw: false, no_pager: false }).is_err());
    }
}
