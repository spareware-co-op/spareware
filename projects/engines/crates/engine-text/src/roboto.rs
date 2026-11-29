//! Roboto, the font family text uses (the owner's call, 29 Nov 2026), bundled in the binary.
//!
//! The files are the four faces of the release v2.138 of Roboto (googlefonts/roboto on GitHub,
//! `roboto-unhinted.zip`), kept unchanged in `fonts/roboto/` with their licence (Apache License
//! 2.0, the same as this repository's) and the checksums they were checked against when fetched
//! (`fonts/README.md`). `fonts/NOTICE` names the font and its licence.

use crate::family::Family;
use crate::font::FontError;

/// The family's name, as a text style names its font.
pub const NAME: &str = "Roboto";

/// The regular face's file.
pub const REGULAR: &[u8] = include_bytes!("../fonts/roboto/Roboto-Regular.ttf");
/// The bold face's file.
pub const BOLD: &[u8] = include_bytes!("../fonts/roboto/Roboto-Bold.ttf");
/// The italic face's file.
pub const ITALIC: &[u8] = include_bytes!("../fonts/roboto/Roboto-Italic.ttf");
/// The bold italic face's file.
pub const BOLD_ITALIC: &[u8] = include_bytes!("../fonts/roboto/Roboto-BoldItalic.ttf");

/// Every file, by the name it is served under: a page loads these as its own fonts, so what it
/// draws is the font that was measured.
pub const FILES: [(&str, &[u8]); 4] = [
    ("Roboto-Regular.ttf", REGULAR),
    ("Roboto-Bold.ttf", BOLD),
    ("Roboto-Italic.ttf", ITALIC),
    ("Roboto-BoldItalic.ttf", BOLD_ITALIC),
];

/// The family, read from the bundled files.
///
/// # Errors
/// [`FontError::Unreadable`] if a bundled file were damaged (a test reads them all).
pub fn family() -> Result<Family<'static>, FontError> {
    Family::new(NAME, REGULAR, BOLD, ITALIC, BOLD_ITALIC)
}
