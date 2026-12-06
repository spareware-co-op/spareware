//! A solid round of `diameter`: interim, a polygon of 48 corners on its circle (`round.rs`).

use crate::error::ProfileError;
use crate::kind::{Drawn, Field, Kind, Size, lengths};
use crate::round;

/// Its sizes.
const FIELDS: &[Field] = &[Field::length("diameter")];

/// The circle.
pub(crate) struct Circle;

impl Kind for Circle {
    fn word(&self) -> &'static str {
        "circle"
    }

    fn name(&self) -> &'static str {
        "Circle"
    }

    fn fields(&self) -> &'static [Field] {
        FIELDS
    }

    fn draw(&self, sizes: &[Size]) -> Result<Drawn, ProfileError> {
        let [diameter] = lengths(FIELDS, sizes)?;
        let r = diameter.half()?;
        Drawn::solid(&round::circle(r).ok_or(ProfileError::OutOfRange)?)
    }
}
