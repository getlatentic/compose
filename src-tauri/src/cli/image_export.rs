//! `compose export -f png|jpg`: one note drawn as an image card, the cover,
//! quote or page card of the app's image dialog.

use std::path::Path;

use super::export_command::Format;
use crate::export::card::{colors_on, CardContent, CardLayout, CardSize, CardSpec};
use crate::export::card_content::card_content_for;
use crate::export::card_image;
use crate::export::main_thread::MainThread;
use crate::export::snapshot::ImageFormat;
use crate::export::ExportTypefaces;

/// The yellow the image dialog starts on.
const DEFAULT_BACKGROUND: &str = "#f2cf4b";

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Layout {
    /// Label, title, author, subtitle and date.
    Cover,
    /// A passage with its author and source.
    Quote,
    /// The note's text.
    Page,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Size {
    /// 1600 x 900, X / Twitter.
    Landscape,
    /// 1080 x 1350.
    Portrait,
    /// 1080 x 1080.
    Square,
    /// 1080 x 1920.
    Story,
    /// 1200 x 627, LinkedIn.
    Wide,
}

/// Options that only mean something for an image.
#[derive(Debug, Default, clap::Args)]
pub struct CardArgs {
    /// Which card to draw (image formats only). Default: cover.
    #[arg(long, value_enum)]
    pub card: Option<Layout>,
    /// The card's size (image formats only). Default: landscape.
    #[arg(long, value_enum)]
    pub size: Option<Size>,
    /// The passage for a quote card (image formats only). Default: the note's first paragraph.
    #[arg(long)]
    pub quote: Option<String>,
    /// The card's colour as #rrggbb (image formats only). Default: yellow.
    #[arg(long, value_name = "COLOR")]
    pub background: Option<String>,
    /// Leave the small Compose mark off (image formats only).
    #[arg(long)]
    pub no_mark: bool,
}

impl CardArgs {
    pub fn is_set(&self) -> bool {
        self.card.is_some() || self.size.is_some() || self.quote.is_some() || self.background.is_some() || self.no_mark
    }
}

pub fn image_format(format: Format) -> Option<ImageFormat> {
    match format {
        Format::Png => Some(ImageFormat::Png),
        Format::Jpg => Some(ImageFormat::Jpeg),
        Format::Pdf | Format::Html => None,
    }
}

/// The note `input` drawn as a card, encoded as `format`.
pub fn render(input: &Path, title: Option<&str>, card: &CardArgs, format: ImageFormat, host: &MainThread) -> Result<Vec<u8>, String> {
    let markdown = std::fs::read_to_string(input).map_err(|error| format!("{}: {error}", input.display()))?;
    let spec = spec_for(&markdown, input, title, card)?;
    card_image::render(host, &spec, None, input.parent(), format)
}

fn spec_for(markdown: &str, input: &Path, title: Option<&str>, card: &CardArgs) -> Result<CardSpec, String> {
    let stem = input.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let background = card.background.as_deref().unwrap_or(DEFAULT_BACKGROUND);
    let colors = colors_on(background).ok_or_else(|| format!("{background:?} is not a #rrggbb colour"))?;
    let mut content: CardContent = card_content_for(markdown, &stem, card.quote.as_deref().unwrap_or(""));
    if let Some(title) = title {
        content.title = title.to_owned();
    }
    Ok(CardSpec {
        layout: match card.card.unwrap_or(Layout::Cover) {
            Layout::Cover => CardLayout::Cover,
            Layout::Quote => CardLayout::Quote,
            Layout::Page => CardLayout::Page,
        },
        size: match card.size.unwrap_or(Size::Landscape) {
            Size::Landscape => CardSize::Landscape,
            Size::Portrait => CardSize::Portrait,
            Size::Square => CardSize::Square,
            Size::Story => CardSize::Story,
            Size::Wide => CardSize::Wide,
        },
        content,
        colors,
        image: None,
        typefaces: ExportTypefaces::default(),
        show_mark: !card.no_mark,
        document: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(markdown: &str, card: &CardArgs) -> Result<CardSpec, String> {
        spec_for(markdown, Path::new("/notes/Plan for May.md"), None, card)
    }

    #[test]
    fn a_card_defaults_to_a_yellow_landscape_cover_titled_from_the_note() {
        let spec = spec("# Heading\n\nProse.", &CardArgs::default()).unwrap();
        assert_eq!((spec.layout, spec.size), (CardLayout::Cover, CardSize::Landscape));
        assert_eq!((spec.colors.background.as_str(), spec.colors.ink.as_str()), ("#f2cf4b", "#1f1d1a"));
        assert_eq!(spec.content.title, "Heading");
        assert!(spec.show_mark);
    }

    #[test]
    fn the_options_choose_the_card_and_the_title_flag_wins() {
        let card = CardArgs { card: Some(Layout::Quote), size: Some(Size::Story), quote: Some("A  line\nbroken".into()), background: Some("#101010".into()), no_mark: true };
        let spec = spec_for("# H\n\nProse.", Path::new("a.md"), Some("Given"), &card).unwrap();
        assert_eq!((spec.layout, spec.size, spec.show_mark), (CardLayout::Quote, CardSize::Story, false));
        assert_eq!((spec.content.title.as_str(), spec.content.quote.as_str()), ("Given", "A line broken"));
        assert_eq!(spec.colors.ink, "#f2efea");
    }

    #[test]
    fn a_background_that_is_not_a_hex_colour_is_refused() {
        let card = CardArgs { background: Some("yellow".into()), ..CardArgs::default() };
        assert!(spec("x", &card).is_err());
    }

    #[test]
    fn only_png_and_jpg_are_images() {
        assert_eq!(image_format(Format::Png), Some(ImageFormat::Png));
        assert_eq!(image_format(Format::Jpg), Some(ImageFormat::Jpeg));
        assert_eq!(image_format(Format::Pdf), None);
        assert_eq!(image_format(Format::Html), None);
    }
}
