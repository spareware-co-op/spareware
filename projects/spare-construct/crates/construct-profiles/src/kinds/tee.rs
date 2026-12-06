//! A tee: a `flange` thick across the box's high `v` side, `width` long, and a `web` thick centred
//! on `u` below it, the whole `depth` deep; the flange stands at least 1 mm past the web on each
//! side.

use crate::error::ProfileError;
use crate::kind::{Drawn, Field, Kind, Size, lengths, neg, sub, thick};

/// Its sizes.
const FIELDS: &[Field] = &[
    Field::length("width"),
    Field::length("depth"),
    Field::length("flange"),
    Field::length("web"),
];

/// The tee.
pub(crate) struct Tee;

impl Kind for Tee {
    fn word(&self) -> &'static str {
        "tee"
    }

    fn name(&self) -> &'static str {
        "Tee"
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
            sub(depth.steps()?, f)?,
            "the flange must be thinner than the tee is deep",
        )?;
        thick(
            sub(hw, hweb)?,
            "the flange must stand at least 1 mm past the web on each side",
        )?;
        let below = sub(hd, f)?;
        Drawn::solid(&[
            [neg(hweb)?, neg(hd)?],
            [hweb, neg(hd)?],
            [hweb, below],
            [hw, below],
            [hw, hd],
            [neg(hw)?, hd],
            [neg(hw)?, below],
            [neg(hweb)?, below],
        ])
    }
}
