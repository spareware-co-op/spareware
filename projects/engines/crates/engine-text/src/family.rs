//! A font family: one name and its four faces, regular, bold, italic and bold italic, picked by
//! the weight and slant a style asks for.

use crate::font::{Font, FontError};

/// A family of fonts under one name.
#[derive(Clone, Debug)]
pub struct Family<'a> {
    name: String,
    regular: Font<'a>,
    bold: Font<'a>,
    italic: Font<'a>,
    bold_italic: Font<'a>,
}

impl<'a> Family<'a> {
    /// A family named `name` from the four font files' bytes.
    ///
    /// # Errors
    /// [`FontError::Unreadable`] for a file that is not a font.
    pub fn new(
        name: &str,
        regular: &'a [u8],
        bold: &'a [u8],
        italic: &'a [u8],
        bold_italic: &'a [u8],
    ) -> Result<Self, FontError> {
        Ok(Self {
            name: name.to_owned(),
            regular: Font::parse(regular)?,
            bold: Font::parse(bold)?,
            italic: Font::parse(italic)?,
            bold_italic: Font::parse(bold_italic)?,
        })
    }

    /// The family's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The face for a weight and a slant.
    #[must_use]
    pub fn face(&self, bold: bool, italic: bool) -> &Font<'a> {
        match (bold, italic) {
            (false, false) => &self.regular,
            (true, false) => &self.bold,
            (false, true) => &self.italic,
            (true, true) => &self.bold_italic,
        }
    }
}
