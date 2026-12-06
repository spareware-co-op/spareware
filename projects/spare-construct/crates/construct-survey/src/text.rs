//! A file's text as UTF-8, whatever of UTF-8 and UTF-16 it is written in.
//!
//! What it promises: a file starting with a UTF-16 byte order mark (`FF FE`, little-endian, as a
//! spreadsheet's "Unicode text" and some survey programs write; `FE FF`, big-endian) is decoded
//! with the standard library's UTF-16 decoder, every line where it was; one that is not whole
//! UTF-16 is refused, never patched. Any other file is taken as it is.
//!
//! Depends on nothing outside the standard library. Nothing here is interim.

use crate::error::SurveyError;
use std::borrow::Cow;

/// The bytes of `bytes` as UTF-8: decoded from UTF-16 after its byte order mark, else as they are.
///
/// # Errors
/// [`SurveyError::Utf16`] for a file marked UTF-16 that is not whole UTF-16: an odd number of
/// bytes, or a surrogate without its pair.
pub fn utf8(bytes: &[u8]) -> Result<Cow<'_, [u8]>, SurveyError> {
    let (rest, big) = match bytes {
        [0xFF, 0xFE, rest @ ..] => (rest, false),
        [0xFE, 0xFF, rest @ ..] => (rest, true),
        _ => return Ok(Cow::Borrowed(bytes)),
    };
    let (pairs, odd) = rest.as_chunks::<2>();
    if !odd.is_empty() {
        return Err(SurveyError::Utf16);
    }
    let units = pairs.iter().map(|pair| {
        if big {
            u16::from_be_bytes(*pair)
        } else {
            u16::from_le_bytes(*pair)
        }
    });
    let text = char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .map_err(|_| SurveyError::Utf16)?;
    Ok(Cow::Owned(text.into_bytes()))
}
