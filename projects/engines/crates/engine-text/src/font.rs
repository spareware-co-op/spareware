//! A font read from its file: what a line of text measures in it, and nothing else.
//!
//! [`Font`] reads a TrueType or OpenType font (`ttf-parser`, MIT OR Apache-2.0) and answers three
//! questions in whole numbers: the advance of a string in thousandths of the font's size, the
//! font's own line height in thousandths of its size, and its design units per em. The advance is
//! the sum of each character's horizontal advance plus the font's pair kerning (the GPOS `kern`
//! feature, lookup type 2) between neighbours, in font units, rounded up once to a thousandth, so
//! a box worked from it never holds less than the text. Nothing is a float and nothing is read
//! from the machine: the same file and the same text give the same number everywhere.
//!
//! Interim, by design: this is simple Latin text, one character to one glyph, left to right. It
//! does not shape (no ligatures, no marks, no scripts that join or reorder, no font fallback): a
//! character the font has no glyph for measures as the font's own missing-glyph box (glyph 0).
//! Shaping is a later job on this crate; [`Font::advance_thousandths`] is the call it replaces,
//! and every test written against it stays.

use std::fmt;
use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
use ttf_parser::{Face, GlyphId, Tag};

/// Why a font could not be read or used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontError {
    /// The bytes are not a font this reader understands.
    Unreadable(String),
    /// A glyph has no advance in the font, or a measure does not fit a number.
    OutOfRange(String),
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(why) => write!(f, "The font file can't be read: {why}"),
            Self::OutOfRange(what) => write!(f, "A font measure is out of range: {what}"),
        }
    }
}

impl std::error::Error for FontError {}

/// A font file, read once and kept for measuring.
#[derive(Clone, Debug)]
pub struct Font<'a> {
    face: Face<'a>,
    /// The lookups of the GPOS `kern` feature, in index order.
    kern: Vec<u16>,
}

impl<'a> Font<'a> {
    /// Reads the font in `data` (the first font of a collection).
    ///
    /// # Errors
    /// [`FontError::Unreadable`] when `data` is not a font.
    pub fn parse(data: &'a [u8]) -> Result<Self, FontError> {
        let face = Face::parse(data, 0).map_err(|e| FontError::Unreadable(e.to_string()))?;
        let mut kern = Vec::new();
        if let Some(gpos) = face.tables().gpos {
            let tag = Tag::from_bytes(b"kern");
            for feature in gpos.features {
                if feature.tag == tag {
                    kern.extend(feature.lookup_indices);
                }
            }
        }
        kern.sort_unstable();
        kern.dedup();
        Ok(Self { face, kern })
    }

    /// The font's design units to the em.
    #[must_use]
    pub fn units_per_em(&self) -> u16 {
        self.face.units_per_em()
    }

    /// Whether the font has a glyph for `c`.
    #[must_use]
    pub fn has_glyph(&self, c: char) -> bool {
        self.face.glyph_index(c).is_some()
    }

    fn glyph(&self, c: char) -> GlyphId {
        self.face.glyph_index(c).unwrap_or(GlyphId(0))
    }

    /// The kerning between two glyphs, in font units: the first pair the `kern` lookups hold.
    fn kerning(&self, first: GlyphId, second: GlyphId) -> i64 {
        let Some(gpos) = self.face.tables().gpos else {
            return 0;
        };
        let mut total = 0_i64;
        for index in &self.kern {
            let Some(lookup) = gpos.lookups.get(*index) else {
                continue;
            };
            for subtable in lookup.subtables.into_iter::<PositioningSubtable<'_>>() {
                let PositioningSubtable::Pair(pair) = subtable else {
                    continue;
                };
                if let Some(value) = pair_value(&pair, first, second) {
                    total = total.saturating_add(value);
                    break;
                }
            }
        }
        total
    }

    /// How wide `text` is on one line, in font units: each character's advance and the kerning
    /// between neighbours. It may be below zero only for a font that kerns past its own advances.
    ///
    /// # Errors
    /// [`FontError::OutOfRange`] for a glyph with no advance, or text too long to add up.
    pub fn advance_units(&self, text: &str) -> Result<i64, FontError> {
        let mut total = 0_i64;
        let mut before: Option<GlyphId> = None;
        for c in text.chars() {
            let glyph = self.glyph(c);
            let advance = self
                .face
                .glyph_hor_advance(glyph)
                .ok_or_else(|| FontError::OutOfRange(format!("no advance for {c:?}")))?;
            total = total
                .checked_add(i64::from(advance))
                .ok_or_else(|| FontError::OutOfRange("a line too long to measure".to_owned()))?;
            if let Some(first) = before {
                total = total.saturating_add(self.kerning(first, glyph));
            }
            before = Some(glyph);
        }
        Ok(total)
    }

    /// How wide `text` is on one line, in thousandths of the font's size, rounded up (never below
    /// zero).
    ///
    /// # Errors
    /// [`FontError::OutOfRange`] as [`Font::advance_units`].
    pub fn advance_thousandths(&self, text: &str) -> Result<u64, FontError> {
        let units = self.advance_units(text)?.max(0);
        thousandths(units, self.units_per_em())
    }

    /// The font's own line height, in thousandths of its size, rounded up: ascent, descent and
    /// line gap as the font's horizontal header gives them.
    ///
    /// # Errors
    /// [`FontError::OutOfRange`] for a font whose header does not give a positive height.
    pub fn line_height_thousandths(&self) -> Result<u64, FontError> {
        let out = || FontError::OutOfRange("the font's line height".to_owned());
        let height = i64::from(self.face.ascender())
            .checked_sub(i64::from(self.face.descender()))
            .and_then(|n| n.checked_add(i64::from(self.face.line_gap())))
            .filter(|n| *n > 0)
            .ok_or_else(out)?;
        thousandths(height, self.units_per_em())
    }
}

/// `units` font units as thousandths of the em, rounded up.
fn thousandths(units: i64, per_em: u16) -> Result<u64, FontError> {
    let out = || FontError::OutOfRange("a measure in thousandths".to_owned());
    let per_em = i64::from(per_em);
    if per_em == 0 {
        return Err(out());
    }
    let scaled = units.checked_mul(1000).ok_or_else(out)?;
    let up = scaled
        .checked_add(per_em.checked_sub(1).ok_or_else(out)?)
        .and_then(|n| n.checked_div(per_em))
        .ok_or_else(out)?;
    u64::try_from(up).map_err(|_| out())
}

/// The first glyph's x advance change a pair subtable gives for `first` then `second`, when it
/// holds the pair.
fn pair_value(pair: &PairAdjustment<'_>, first: GlyphId, second: GlyphId) -> Option<i64> {
    match pair {
        PairAdjustment::Format1 { coverage, sets } => {
            let set = sets.get(coverage.get(first)?)?;
            let (one, _) = set.get(second)?;
            Some(i64::from(one.x_advance))
        }
        PairAdjustment::Format2 {
            coverage,
            classes,
            matrix,
        } => {
            coverage.get(first)?;
            let (one, _) = matrix.get((classes.0.get(first), classes.1.get(second)))?;
            Some(i64::from(one.x_advance))
        }
    }
}
