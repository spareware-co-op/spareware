//! A fill pattern's swatch: a small picture of the pattern as it prints, for a list of patterns.
//!
//! What it does: [`swatch`] lays a pattern over a rectangle 24 mm by 12 mm on paper and writes it
//! as an SVG document by the same code a drawing is written by ([`crate::hatch`] and
//! [`crate::svg`]), so a swatch shows exactly what the pattern prints. A drafting pattern is laid
//! at 1:1, since its lengths are paper lengths. A model pattern's lengths are real, so it is laid
//! at 1:50 over a rectangle of 1,200 mm by 600 mm of the model, which is the same 24 mm by 12 mm
//! of paper: a 75 mm brick course is 1.5 mm high in its swatch. The solid fill is one filled
//! rectangle. Lines print in the pattern's pen at that scale, in the colour given.
//!
//! Promises: the same pattern always gives the same bytes; nothing is stored.

use construct_styles::{Colour, FillKind, FillPattern, LineStyles, Scale};
use kit_core::Id;

use crate::DrawingError;
use crate::drawing::ViewPoint;
use crate::hatch::hatch;
use crate::over::{Over, OverFill, OverHatch};
use crate::picture::{Output, Picture};
use crate::svg::{PER_MM, Svg};

/// The width of a swatch on paper, in millimetres.
pub const WIDTH_MM: i128 = 24;
/// The height of a swatch on paper, in millimetres.
pub const HEIGHT_MM: i128 = 12;
/// The scale a model pattern's swatch is laid at: 1:50.
const MODEL_SCALE: u32 = 50;

/// `pattern` as an SVG document, in `colour`, its lines in the pen it names from `lines`.
///
/// # Errors
///
/// [`DrawingError::Style`] for a pen `lines` does not have; what [`hatch`] refuses (a number past
/// 128 bits, a budget); [`DrawingError::BadShape`] for a scale that cannot be made.
pub fn swatch(
    pattern: &FillPattern,
    lines: &LineStyles,
    colour: Colour,
) -> Result<String, DrawingError> {
    let denominator = match pattern.kind() {
        FillKind::Drafting => 1,
        FillKind::Model => MODEL_SCALE,
    };
    let scale = Scale::new(denominator).map_err(|why| DrawingError::BadShape(why.to_string()))?;
    // A millimetre of paper is `denominator` millimetres of the model, PER_MM steps each.
    let step = i128::from(denominator).saturating_mul(PER_MM);
    let corner = |x: i128, y: i128| -> ViewPoint {
        ViewPoint::grid(x.saturating_mul(step), y.saturating_mul(step))
    };
    let ring = vec![
        corner(0, 0),
        corner(WIDTH_MM, 0),
        corner(WIDTH_MM, HEIGHT_MM),
        corner(0, HEIGHT_MM),
    ];
    let element = Id::parse("swatch").map_err(|why| DrawingError::BadShape(why.to_string()))?;
    let mut over = Over::none();
    if pattern.is_solid() {
        over.fills.push(OverFill {
            outline: ring,
            colour,
            element,
        });
    } else {
        let width = lines
            .model_pens
            .width(pattern.pen, scale)
            .map_err(|why| DrawingError::Style(format!("{why:?}")))?;
        over.hatches.push(OverHatch {
            lines: hatch(&[ring], pattern, scale)?,
            width,
            colour,
            element,
        });
    }
    let picture = Picture {
        scale,
        solids: Vec::new(),
        hatches: Vec::new(),
        unhatched: Vec::new(),
        strokes: Vec::new(),
        over,
    };
    let bytes = Svg.write(&picture)?;
    String::from_utf8(bytes)
        .map_err(|_| DrawingError::BadShape("a swatch that is not text".to_owned()))
}
