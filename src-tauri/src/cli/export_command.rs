//! `compose export`: notes combined into one PDF (or HTML) file.

use std::path::{Path, PathBuf};

use super::gather::gather_notes;
use super::image_export::{self, CardArgs};
use super::note_texts::{read_note_texts, NoteText, Remarks};
use crate::export::main_thread::MainThread;
use crate::export::{html_to_pdf, render_collection, ExportTypefaces, Section};

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    Pdf,
    Html,
    /// One note as an image card.
    Png,
    /// One note as an image card.
    Jpg,
}

/// What the writer asked to export.
#[derive(Debug, clap::Args)]
pub struct ExportArgs {
    /// Notes or folders of notes. A folder stands for every note inside it, in
    /// file-tree order; several inputs are joined in the order given.
    #[arg(required = true)]
    pub inputs: Vec<PathBuf>,
    /// Where to write the file. Defaults to the first input's name, in the
    /// current folder.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    /// Defaults to what the output's name ends in, or PDF.
    #[arg(short, long, value_enum)]
    pub format: Option<Format>,
    /// The document's title. Defaults to the first input's name.
    #[arg(short, long)]
    pub title: Option<String>,
    #[command(flatten)]
    pub card: CardArgs,
}

impl ExportArgs {
    pub fn needs_main_loop(&self) -> bool {
        self.format().is_ok_and(|format| format != Format::Html)
    }

    /// The format asked for, or the one the output's name ends in.
    fn format(&self) -> Result<Format, String> {
        if let Some(format) = self.format {
            return Ok(format);
        }
        let Some(extension) = self.output.as_deref().and_then(Path::extension) else {
            return Ok(Format::Pdf);
        };
        match extension.to_string_lossy().to_lowercase().as_str() {
            "pdf" => Ok(Format::Pdf),
            "html" | "htm" => Ok(Format::Html),
            "png" => Ok(Format::Png),
            "jpg" | "jpeg" => Ok(Format::Jpg),
            other => Err(format!(
                "export makes PDF, HTML, PNG and JPG files, not .{other}; to write {} anyway, say which with -f",
                self.output.as_deref().unwrap_or(Path::new("")).display()
            )),
        }
    }
}

/// The file written, and the notes the writer should look at.
#[derive(Debug)]
pub struct Exported {
    pub path: PathBuf,
    pub remarks: Remarks,
}

impl Exported {
    /// What a caller of `compose api call` gets.
    pub fn json(&self) -> String {
        let Remarks { converted, left_out } = &self.remarks;
        serde_json::json!({ "path": self.path, "converted": converted, "left_out": left_out }).to_string()
    }
}

/// Combine and write. `host` is used for PDF and images.
pub fn run(args: &ExportArgs, host: &MainThread) -> Result<Exported, String> {
    let format = args.format()?;
    let name = default_name(&args.inputs[0]);
    let output = args.output.clone().unwrap_or_else(|| PathBuf::from(format!("{name}.{}", extension(format))));
    let (bytes, remarks) = match image_export::image_format(format) {
        Some(image) => card_bytes(args, image, host)?,
        None => document_bytes(args, format, &name, host)?,
    };
    crate::files::write_file_atomic(&output, &bytes)
        .map_err(|error| format!("could not write {}: {error}", output.display()))?;
    Ok(Exported { path: output, remarks })
}

fn document_bytes(args: &ExportArgs, format: Format, name: &str, host: &MainThread) -> Result<(Vec<u8>, Remarks), String> {
    if args.card.is_set() {
        return Err("--card, --size, --quote, --background and --no-mark are for -f png or -f jpg".to_owned());
    }
    let notes = read_note_texts(gather_notes(&args.inputs)?)?;
    let title = args.title.clone().unwrap_or_else(|| name.to_owned());
    let html = combined_html(&notes.texts, &title);
    let bytes = match format {
        Format::Html => html.into_bytes(),
        _ => html_to_pdf(host, &html)?,
    };
    Ok((bytes, notes.remarks))
}

fn card_bytes(args: &ExportArgs, image: crate::export::snapshot::ImageFormat, host: &MainThread) -> Result<(Vec<u8>, Remarks), String> {
    let [input] = args.inputs.as_slice() else {
        return Err("an image card is drawn from one note; give one file".to_owned());
    };
    if input.is_dir() {
        return Err("an image card is drawn from one note; give one file, not a folder".to_owned());
    }
    let notes = read_note_texts(gather_notes(std::slice::from_ref(input))?)?;
    let bytes = image_export::render(&notes.texts[0], args.title.as_deref(), &args.card, image, host)?;
    Ok((bytes, notes.remarks))
}

fn combined_html(notes: &[NoteText], title: &str) -> String {
    let sections: Vec<Section<'_>> = notes
        .iter()
        .map(|NoteText { note, markdown }| Section {
            title: &note.title,
            markdown,
            dir: note.path.parent().unwrap_or_else(|| Path::new(".")),
        })
        .collect();
    render_collection(title, &sections, &ExportTypefaces::default())
}

fn extension(format: Format) -> &'static str {
    match format {
        Format::Pdf => "pdf",
        Format::Html => "html",
        Format::Png => "png",
        Format::Jpg => "jpg",
    }
}

/// A folder's name, or a note's name without its extension; resolved through
/// `.` and `..` so `compose export .` is named after the folder it is in.
fn default_name(first_input: &Path) -> String {
    let resolved = std::fs::canonicalize(first_input).unwrap_or_else(|_| first_input.to_path_buf());
    let stem = if resolved.is_dir() { resolved.file_name() } else { resolved.file_stem() };
    stem.map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "export".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn args(inputs: Vec<PathBuf>, output: PathBuf, format: Format) -> ExportArgs {
        ExportArgs { inputs, output: Some(output), format: Some(format), title: None, card: CardArgs::default() }
    }

    #[test]
    fn a_folder_exports_to_one_html_file_in_tree_order_each_note_titled() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("b.md"), "second note").unwrap();
        fs::write(dir.path().join("a.md"), "# Own Title\n\nfirst note").unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/c.md"), "inside").unwrap();
        let out = dir.path().join("out.html");

        let written = run(&args(vec![dir.path().to_path_buf()], out.clone(), Format::Html), &MainThread::new(|_| Ok(())));

        assert_eq!(written.unwrap().path, out);
        let html = fs::read_to_string(&out).unwrap();
        let at = |needle: &str| html.find(needle).unwrap_or_else(|| panic!("{needle} missing"));
        assert!(at("<h1>c</h1>") < at("Own Title") && at("Own Title") < at("<h1>b</h1>"), "{html}");
    }

    #[test]
    fn every_note_that_can_be_read_is_exported_and_the_others_reported() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("good.md"), "kept words").unwrap();
        fs::write(dir.path().join("latin.md"), b"Le caf\xe9 pr\xe9f\xe9r\xe9").unwrap();
        fs::write(dir.path().join("image.md"), b"\xff\0\0").unwrap();
        let out = dir.path().join("out.html");

        let written = run(&args(vec![dir.path().to_path_buf()], out.clone(), Format::Html), &MainThread::new(|_| Ok(())));

        let json: serde_json::Value = serde_json::from_str(&written.unwrap().json()).unwrap();
        assert!(json["converted"][0]["path"].as_str().unwrap().ends_with("latin.md"), "{json}");
        assert!(json["left_out"][0]["path"].as_str().unwrap().ends_with("image.md"), "{json}");
        let html = fs::read_to_string(&out).unwrap();
        assert!(html.contains("kept words") && html.contains("Le café préféré"));
    }

    #[test]
    fn image_options_with_a_document_format_are_refused() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "x").unwrap();
        let mut asked = args(vec![dir.path().join("a.md")], dir.path().join("o.html"), Format::Html);
        asked.card.no_mark = true;
        assert!(run(&asked, &MainThread::new(|_| Ok(()))).is_err());
        assert!(!dir.path().join("o.html").exists());
    }

    #[test]
    fn a_card_is_drawn_from_one_note_not_a_folder_or_several() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "x").unwrap();
        fs::write(dir.path().join("b.md"), "y").unwrap();
        let host = MainThread::new(|_| Ok(()));
        let out = dir.path().join("o.png");
        assert!(run(&args(vec![dir.path().to_path_buf()], out.clone(), Format::Png), &host).is_err());
        assert!(run(&args(vec![dir.path().join("a.md"), dir.path().join("b.md")], out.clone(), Format::Png), &host).is_err());
        assert!(!out.exists());
    }

    #[test]
    fn the_format_follows_the_output_name_unless_it_is_given() {
        let format = |output: Option<&str>, format| {
            let output = output.map(PathBuf::from);
            ExportArgs { inputs: vec!["notes".into()], output, format, title: None, card: CardArgs::default() }.format()
        };
        let named = [("a.html", Format::Html), ("a.HTM", Format::Html), ("a.pdf", Format::Pdf), ("a.png", Format::Png), ("a.jpeg", Format::Jpg)];
        for (name, expected) in named {
            assert_eq!(format(Some(name), None), Ok(expected), "{name}");
        }
        assert_eq!(format(None, None), Ok(Format::Pdf));
        assert_eq!(format(Some("report"), None), Ok(Format::Pdf));
        assert_eq!(format(Some("a.html"), Some(Format::Pdf)), Ok(Format::Pdf));
        assert_eq!(format(Some("a.docx"), Some(Format::Pdf)), Ok(Format::Pdf));
    }

    #[test]
    fn a_name_no_format_goes_by_is_refused_and_its_file_left_alone() {
        let dir = tempdir().unwrap();
        let note = dir.path().join("a.md");
        fs::write(&note, "my words").unwrap();
        let mut asked = args(vec![note.clone()], note.clone(), Format::Html);
        asked.format = None;
        let refused = run(&asked, &MainThread::new(|_| Ok(()))).unwrap_err();
        assert!(refused.contains("a.md") && refused.contains("-f"), "{refused}");
        assert!(!asked.needs_main_loop());
        assert_eq!(fs::read_to_string(&note).unwrap(), "my words");
    }

    #[test]
    fn the_default_name_is_the_folder() {
        let dir = tempdir().unwrap();
        let nested = dir.path().join("Thesis Notes");
        fs::create_dir(&nested).unwrap();
        assert_eq!(default_name(&nested), "Thesis Notes");
        fs::write(nested.join("one.md"), "x").unwrap();
        assert_eq!(default_name(&nested.join("one.md")), "one");
    }
}
