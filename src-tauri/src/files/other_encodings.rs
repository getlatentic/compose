//! Text that is not valid UTF-8, read as what it most likely is.

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, UTF_16BE, UTF_16LE, UTF_8};
use std::io;
use std::path::Path;

/// A file's text, and how it was converted if the file is not UTF-8.
#[derive(Debug, PartialEq, Eq)]
pub struct FileText {
    pub text: String,
    pub conversion: Option<Conversion>,
}

/// How a file that is not UTF-8 was read. Shown as a sentence for the writer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conversion {
    encoding: &'static str,
    damaged: bool,
}

impl std::fmt::Display for Conversion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "read as {}; ", self.encoding)?;
        formatter.write_str(if self.damaged {
            "characters that could not be read show as \u{fffd}"
        } else {
            "check that its letters look right"
        })
    }
}

/// The text of the file at `path`, converted if it is in another encoding. A
/// file that is not text is an `InvalidData` error.
pub fn read_text(path: &Path) -> io::Result<FileText> {
    text_of(std::fs::read(path)?).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "the file is not text"))
}

/// A file's `bytes` as text, or `None` when they are not text.
pub fn text_of(bytes: Vec<u8>) -> Option<FileText> {
    let bytes = match String::from_utf8(bytes) {
        Ok(text) => return Some(FileText { text, conversion: None }),
        Err(error) => error.into_bytes(),
    };
    let Decoded { text, encoding, damaged } = decode(&bytes)?;
    Some(FileText { text, conversion: Some(Conversion { encoding, damaged }) })
}

/// Text, and how it was read.
#[derive(Debug, PartialEq, Eq)]
pub struct Decoded {
    pub text: String,
    /// The encoding's name, such as `windows-1252`.
    pub encoding: &'static str,
    /// Some bytes meant nothing in that encoding and are `�` in the text.
    pub damaged: bool,
}

/// `bytes` as text, or `None` when they are not text. The encoding is a guess
/// unless the bytes start with a byte order mark.
pub fn decode(bytes: &[u8]) -> Option<Decoded> {
    if let Some((encoding, _)) = Encoding::for_bom(bytes) {
        return Some(read_as(encoding, bytes));
    }
    // UTF-16 is the only encoding whose text holds zero bytes.
    if bytes.contains(&0) {
        return utf16_without_mark(bytes);
    }
    if is_mostly_utf8(bytes) {
        return Some(read_as(UTF_8, bytes));
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(bytes, true);
    Some(read_as(detector.guess(None, Utf8Detection::Deny), bytes))
}

/// `bytes` read as the encoding `name`, or `None` when there is no such
/// encoding or the bytes are not text in it.
pub fn decode_as(name: &str, bytes: &[u8]) -> Option<Decoded> {
    let encoding = Encoding::for_label(name.as_bytes())?;
    let zero_is_text = encoding == UTF_16LE || encoding == UTF_16BE;
    (zero_is_text || !bytes.contains(&0)).then(|| read_as(encoding, bytes))
}

/// UTF-16 text in either byte order, or `None` when the bytes are something
/// else. A plain character's zero byte is its second in little-endian order
/// and its first in big-endian. Other files hold control characters or
/// impossible pairs when read this way.
fn utf16_without_mark(bytes: &[u8]) -> Option<Decoded> {
    let zeros_at = |position: usize| bytes.iter().skip(position).step_by(2).filter(|byte| **byte == 0).count();
    let encoding = match (zeros_at(0), zeros_at(1)) {
        (first, second) if second > 10 * first => UTF_16LE,
        (first, second) if first > 10 * second => UTF_16BE,
        _ => return None,
    };
    let decoded = read_as(encoding, bytes);
    let is_text = !decoded.damaged && !decoded.text.chars().any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'));
    is_text.then_some(decoded)
}

fn read_as(encoding: &'static Encoding, bytes: &[u8]) -> Decoded {
    let (text, damaged) = encoding.decode_with_bom_removal(bytes);
    Decoded { text: text.into_owned(), encoding: encoding.name(), damaged }
}

/// Whether these bytes are UTF-8 with some damage: other encodings seldom make
/// a valid UTF-8 letter by chance, so valid ones outnumber the invalid parts.
fn is_mostly_utf8(bytes: &[u8]) -> bool {
    let (mut letters, mut invalid) = (0usize, 0usize);
    for chunk in bytes.utf8_chunks() {
        letters += chunk.valid().chars().filter(|c| !c.is_ascii()).count();
        invalid += usize::from(!chunk.invalid().is_empty());
    }
    letters > invalid
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_and_encoding(bytes: &[u8]) -> (String, &'static str) {
        let decoded = decode(bytes).unwrap();
        assert!(!decoded.damaged, "{decoded:?}");
        (decoded.text, decoded.encoding)
    }

    #[test]
    fn older_encodings_are_recognised_from_their_letters() {
        let cases = [
            (encoding_rs::WINDOWS_1252, "Le café où l'élève préféré a déjeuné, “très” bien"),
            (encoding_rs::WINDOWS_1251, "Привет, это обычная заметка о работе"),
            (encoding_rs::SHIFT_JIS, "これは日本語で書かれたメモです。"),
        ];
        for (encoding, text) in cases {
            let (bytes, _, _) = encoding.encode(text);
            assert_eq!(text_and_encoding(&bytes), (text.to_owned(), encoding.name()));
        }
    }

    #[test]
    fn a_byte_order_mark_says_the_encoding_and_is_not_text() {
        let utf16: Vec<u8> = "\u{feff}Ọjọ́ dára".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(text_and_encoding(&utf16), ("Ọjọ́ dára".to_owned(), "UTF-16LE"));
    }

    #[test]
    fn utf16_without_a_byte_order_mark_is_recognised_either_way_round() {
        let text = "Le café, déjà vu\n";
        let little: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let big: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert_eq!(text_and_encoding(&little), (text.to_owned(), "UTF-16LE"));
        assert_eq!(text_and_encoding(&big), (text.to_owned(), "UTF-16BE"));
    }

    #[test]
    fn one_damaged_letter_does_not_spoil_the_other_letters_of_a_utf8_note() {
        let mut bytes = "Ọjọ́ dára púpọ̀ ".as_bytes().to_vec();
        bytes.push(0xe1);
        let decoded = decode(&bytes).unwrap();
        assert_eq!(decoded, Decoded { text: "Ọjọ́ dára púpọ̀ \u{fffd}".to_owned(), encoding: "UTF-8", damaged: true });
    }

    #[test]
    fn a_file_that_is_not_text_is_not_decoded() {
        for bytes in [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], b"\xff\0\0", b"\xff\0\0\0", b"\x00\xd8a\0", b"a\0\x01\0"] {
            assert_eq!(decode(bytes), None, "{bytes:?}");
        }
    }
}
