//! A solid rectangle, `width` along `u` by `depth` along `v`.

use crate::error::ProfileError;
use crate::kind::{Drawn, Field, Kind, Size, lengths, neg, rect};

/// Its sizes.
const FIELDS: &[Field] = &[Field::length("width"), Field::length("depth")];

/// The rectangle.
pub(crate) struct Rectangle;

impl Kind for Rectangle {
    fn word(&self) -> &'static str {
        "rectangle"
    }

    fn name(&self) -> &'static str {
        "Rectangle"
    }

    fn fields(&self) -> &'static [Field] {
        FIELDS
    }

    fn draw(&self, sizes: &[Size]) -> Result<Drawn, ProfileError> {
        let [width, depth] = lengths(FIELDS, sizes)?;
        let (hw, hd) = (width.half()?, depth.half()?);
        Drawn::solid(&rect(neg(hw)?, neg(hd)?, hw, hd))
    }
}
