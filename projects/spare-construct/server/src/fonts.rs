//! The fonts the server measures text in and gives the page to draw it in. One set, the same
//! files for both: the server lays a note out with the advances of these files
//! ([`construct_text::Fonts`], over the text engine), and the page loads them at
//! `/fonts/<Family>-<Regular|Bold|Italic|BoldItalic>.ttf` as its own fonts, so the lines the
//! server broke are the lines the page draws in the font that was measured.
//!
//! Today that is Roboto (Apache-2.0, bundled by `engine-text` with its licence and notice, the
//! owner's call of 29 Nov 2026). Another family is one more entry of [`fn@file`] and one more in
//! [`bundled`]; nothing else names a font. Simple Latin text only: the engine does not shape yet.

use construct_text::Fonts;
use std::sync::Arc;

/// The fonts text is measured in, from the bundled files.
///
/// # Errors
/// The words for a bundled file that cannot be read (never, while the engine's own test passes).
pub fn bundled() -> Result<Arc<Fonts<'static>>, String> {
    let mut fonts = Fonts::default();
    // Roboto registers itself here; any other family (an uploaded font, job 7.4b) is one more
    // `register` of the same kind.
    fonts.register(engine_text::roboto::family().map_err(|e| e.to_string())?);
    Ok(Arc::new(fonts))
}

/// A font file by the name the page asks for it by.
#[must_use]
pub fn file(name: &str) -> Option<&'static [u8]> {
    engine_text::roboto::FILES
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, bytes)| *bytes)
}
