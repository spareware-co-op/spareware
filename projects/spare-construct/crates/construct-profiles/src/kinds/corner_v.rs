//! A corner V: two legs `size` long and `thickness` thick at the outside corner, as a corner
//! angle's, each end cut square to the corner's bisector; the legs' inside faces are at least
//! 1 mm long.

use crate::error::ProfileError;
use crate::kind::{Drawn, Field, Kind, Size, add, lengths, neg, sub, thick};

/// Its sizes.
const FIELDS: &[Field] = &[Field::length("size"), Field::length("thickness")];

/// The corner V.
pub(crate) struct CornerV;

impl Kind for CornerV {
    fn word(&self) -> &'static str {
        "corner-v"
    }

    fn name(&self) -> &'static str {
        "Corner V"
    }

    fn fields(&self) -> &'static [Field] {
        FIELDS
    }

    fn is_corner(&self) -> bool {
        true
    }

    fn draw(&self, sizes: &[Size]) -> Result<Drawn, ProfileError> {
        let [leg, thickness] = lengths(FIELDS, sizes)?;
        let h = leg.half()?;
        let t = thickness.steps()?;
        thick(
            sub(leg.steps()?, add(t, t)?)?,
            "the legs must be thinner than half their length",
        )?;
        let inner = sub(h, t)?;
        let tip = add(neg(h)?, t)?;
        Drawn::solid(&[
            [h, neg(h)?],
            [h, h],
            [neg(h)?, h],
            [tip, inner],
            [inner, inner],
            [inner, tip],
        ])
    }
}
