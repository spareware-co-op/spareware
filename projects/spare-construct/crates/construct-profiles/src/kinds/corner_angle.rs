//! A corner angle: legs of one `thickness` along the box's high `v` side (`width` long) and down
//! its high `u` side (`depth` long), meeting at the outside corner; each stands at least 1 mm past
//! the other.

use crate::error::ProfileError;
use crate::kind::{Drawn, Field, Kind, Size, lengths, neg, sub, thick};

/// Its sizes.
const FIELDS: &[Field] = &[
    Field::length("width"),
    Field::length("depth"),
    Field::length("thickness"),
];

/// The corner angle.
pub(crate) struct CornerAngle;

impl Kind for CornerAngle {
    fn word(&self) -> &'static str {
        "corner-angle"
    }

    fn name(&self) -> &'static str {
        "Corner angle"
    }

    fn fields(&self) -> &'static [Field] {
        FIELDS
    }

    fn is_corner(&self) -> bool {
        true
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
        let (ut, vt) = (sub(hw, t)?, sub(hd, t)?);
        Drawn::solid(&[
            [hw, neg(hd)?],
            [hw, hd],
            [neg(hw)?, hd],
            [neg(hw)?, vt],
            [ut, vt],
            [ut, neg(hd)?],
        ])
    }
}
