//! Shared engine: text.
//!
//! Font loading, shaping, line breaking and paragraph layout.
//! Used by Spare Construct annotation and Spare Studio layout (piece S05).
//!
//! What has code so far (piece A78, the font half): [`Font`] reads a font file and measures text
//! in it exactly (advances with pair kerning, and the font's line height, in whole thousandths of
//! the size), [`Family`] picks one of a name's four faces, and [`roboto`] bundles Roboto, the
//! family text uses, with its licence. Depends on `ttf-parser` (MIT OR Apache-2.0, pinned).
//!
//! Interim: simple Latin text only, one character to one glyph, left to right. Shaping, scripts
//! that join or reorder, marks and font fallback are later jobs on this crate; paragraph layout
//! is still the program's (construct-text's `lay_out`), over the measures here.

mod family;
mod font;
pub mod roboto;

pub use family::Family;
pub use font::{Font, FontError};
