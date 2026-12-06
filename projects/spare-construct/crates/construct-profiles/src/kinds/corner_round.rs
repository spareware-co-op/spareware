//! A corner quarter round: a quarter disc of `radius` about the box's low `u`, low `v` corner, its
//! arc round the outside corner. Interim, as a circle's: its arc is 12 edges (`round.rs`).

use crate::error::ProfileError;
use crate::kind::{Drawn, Field, Kind, Size, lengths, neg};
use crate::round;

/// Its sizes.
const FIELDS: &[Field] = &[Field::length("radius")];

/// The corner quarter round.
pub(crate) struct CornerRound;

impl Kind for CornerRound {
    fn word(&self) -> &'static str {
        "corner-round"
    }

    fn name(&self) -> &'static str {
        "Corner round"
    }

    fn fields(&self) -> &'static [Field] {
        FIELDS
    }

    fn is_corner(&self) -> bool {
        true
    }

    fn draw(&self, sizes: &[Size]) -> Result<Drawn, ProfileError> {
        let [radius] = lengths(FIELDS, sizes)?;
        let h = radius.half()?;
        let r = radius.steps()?;
        let centre = [neg(h)?, neg(h)?];
        Drawn::solid(&round::quarter(centre, r).ok_or(ProfileError::OutOfRange)?)
    }
}
