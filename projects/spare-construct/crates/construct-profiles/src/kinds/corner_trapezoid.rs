//! A corner trapezoid: the box `size` square with its outside corner cut off `cut` back along each
//! side and its inside half cut away along the diagonal, so its outside and inside faces are
//! square to the corner's bisector and its sides lie along the box's high `u` and high `v` sides.
//! Its two faces are at least 1 mm apart, measured square to them.

use crate::error::ProfileError;
use crate::kind::{Drawn, Field, Kind, Size, lengths, neg, sub, thick_on_diagonal};

/// Its sizes.
const FIELDS: &[Field] = &[Field::length("size"), Field::length("cut")];

/// The corner trapezoid.
pub(crate) struct CornerTrapezoid;

impl Kind for CornerTrapezoid {
    fn word(&self) -> &'static str {
        "corner-trapezoid"
    }

    fn name(&self) -> &'static str {
        "Corner trapezoid"
    }

    fn fields(&self) -> &'static [Field] {
        FIELDS
    }

    fn is_corner(&self) -> bool {
        true
    }

    fn draw(&self, sizes: &[Size]) -> Result<Drawn, ProfileError> {
        let [side, cut] = lengths(FIELDS, sizes)?;
        let h = side.half()?;
        let c = cut.steps()?;
        // The outside face is on u + v = size - cut and the inside face on u + v = 0.
        thick_on_diagonal(
            sub(side.steps()?, c)?,
            "the cut must leave at least 1 mm between the outside and inside faces",
        )?;
        let back = sub(h, c)?;
        Drawn::solid(&[[h, neg(h)?], [h, back], [back, h], [neg(h)?, h]])
    }
}
