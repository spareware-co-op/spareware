//! A hollow box (its word is `box`): a rectangle `width` along `u` by `depth` along `v` with walls
//! `wall` thick all round, leaving a hollow each way. Its convex pieces are its four sides.

use crate::error::ProfileError;
use crate::kind::{Drawn, Field, Kind, Size, add, lengths, neg, rect, sub, thick};

/// Its sizes.
const FIELDS: &[Field] = &[
    Field::length("width"),
    Field::length("depth"),
    Field::length("wall"),
];

/// The hollow box.
pub(crate) struct Hollow;

impl Kind for Hollow {
    fn word(&self) -> &'static str {
        "box"
    }

    fn name(&self) -> &'static str {
        "Box"
    }

    fn fields(&self) -> &'static [Field] {
        FIELDS
    }

    fn draw(&self, sizes: &[Size]) -> Result<Drawn, ProfileError> {
        let [width, depth, wall] = lengths(FIELDS, sizes)?;
        let (hw, hd) = (width.half()?, depth.half()?);
        let t = wall.steps()?;
        thick(
            sub(width.steps()?, add(t, t)?)?,
            "the two side walls must leave a hollow between them",
        )?;
        thick(
            sub(depth.steps()?, add(t, t)?)?,
            "the top and bottom walls must leave a hollow between them",
        )?;
        let (u0, v0) = (neg(hw)?, neg(hd)?);
        let (iu, iv) = (sub(hw, t)?, sub(hd, t)?);
        let mut hole = rect(neg(iu)?, neg(iv)?, iu, iv);
        hole.reverse();
        let (vt, vb) = (add(v0, t)?, sub(hd, t)?);
        let pieces = vec![
            rect(u0, v0, hw, vt),
            rect(u0, vb, hw, hd),
            rect(u0, vt, add(u0, t)?, vb),
            rect(sub(hw, t)?, vt, hw, vb),
        ];
        Ok(Drawn::holed(rect(u0, v0, hw, hd), vec![hole], pieces))
    }
}
