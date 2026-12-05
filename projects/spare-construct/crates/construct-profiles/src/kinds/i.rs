//! An I: a `flange` thick across each of the box's low and high `v` sides, `width` long, joined by
//! a `web` thick centred on `u`; each flange stands at least 1 mm past the web on each side.

use crate::error::ProfileError;
use crate::kind::{Drawn, Field, Kind, Size, add, lengths, neg, sub, thick};

/// Its sizes.
const FIELDS: &[Field] = &[
    Field::length("width"),
    Field::length("depth"),
    Field::length("flange"),
    Field::length("web"),
];

/// The I.
pub(crate) struct I;

impl Kind for I {
    fn word(&self) -> &'static str {
        "i"
    }

    fn name(&self) -> &'static str {
        "I section"
    }

    fn fields(&self) -> &'static [Field] {
        FIELDS
    }

    fn draw(&self, sizes: &[Size]) -> Result<Drawn, ProfileError> {
        let [width, depth, flange, web] = lengths(FIELDS, sizes)?;
        let (hw, hd) = (width.half()?, depth.half()?);
        let f = flange.steps()?;
        let hweb = web.half()?;
        thick(
            sub(depth.steps()?, add(f, f)?)?,
            "the two flanges must leave room for the web between them",
        )?;
        thick(
            sub(hw, hweb)?,
            "each flange must stand at least 1 mm past the web on each side",
        )?;
        let (low, high) = (add(neg(hd)?, f)?, sub(hd, f)?);
        let (uw0, uw1) = (neg(hweb)?, hweb);
        Drawn::solid(&[
            [neg(hw)?, neg(hd)?],
            [hw, neg(hd)?],
            [hw, low],
            [uw1, low],
            [uw1, high],
            [hw, high],
            [hw, hd],
            [neg(hw)?, hd],
            [neg(hw)?, high],
            [uw0, high],
            [uw0, low],
            [neg(hw)?, low],
        ])
    }
}
