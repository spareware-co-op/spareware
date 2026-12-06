//! An angle: two legs of one `thickness` at a right angle, one along the box's low `v` side
//! (`width` long) and one up its low `u` side (`depth` long), each standing at least 1 mm past
//! the other.

use crate::error::ProfileError;
use crate::kind::{Drawn, Field, Kind, Size, add, lengths, neg, sub, thick};

/// Its sizes.
const FIELDS: &[Field] = &[
    Field::length("width"),
    Field::length("depth"),
    Field::length("thickness"),
];

/// The angle.
pub(crate) struct Angle;

impl Kind for Angle {
    fn word(&self) -> &'static str {
        "angle"
    }

    fn name(&self) -> &'static str {
        "Angle"
    }

    fn fields(&self) -> &'static [Field] {
        FIELDS
    }

    fn draw(&self, sizes: &[Size]) -> Result<Drawn, ProfileError> {
        let [width, depth, thickness] = lengths(FIELDS, sizes)?;
        let (hw, hd) = (width.half()?, depth.half()?);
        let t = thickness.steps()?;
        thick(
            sub(width.steps()?, t)?,
            "each leg must be thinner than the angle is wide",
        )?;
        thick(
            sub(depth.steps()?, t)?,
            "each leg must be thinner than the angle is deep",
        )?;
        let (u0, v0) = (neg(hw)?, neg(hd)?);
        let (ut, vt) = (add(u0, t)?, add(v0, t)?);
        Drawn::solid(&[[u0, v0], [hw, v0], [hw, vt], [ut, vt], [ut, hd], [u0, hd]])
    }
}
