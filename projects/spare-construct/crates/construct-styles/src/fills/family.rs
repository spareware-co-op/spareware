//! A line family: the parallel lines a pattern is made of.
//!
//! **The lines, exactly.** A family has a `direction`, a whole vector with no common factor, never
//! zero, written so that it runs to the right (`x` above zero), or straight up when it has no
//! `x`. That is the angle of the lines, held exactly: 0 degrees is `[1, 0]`, 45 is `[1, 1]`, 90 is
//! `[0, 1]`, 135 is `[1, -1]`, and any other angle whose tangent is a ratio of whole numbers is
//! `[run, rise]`. (An angle that is not such a ratio is not held: no whole vector is exactly along
//! it, and nothing here is rounded.)
//!
//! The family's *run axis* is the sheet's x axis, or the y axis for a family that runs straight
//! up; the *cross axis* is the other one. Line number `k` (any whole number, either way) passes
//! through the point `origin + k (shift along the run axis, offset along the cross axis)`, with
//! the line's direction. So `offset` is the distance from one line to the next measured along the
//! cross axis (for lines at 0 or 90 degrees, the distance between them), and `shift` is how far
//! each line's start is moved along the run axis from the line before (the running bond of brick
//! courses). Every length is measured along an axis, never along a slanted line, so that every
//! point of the family is a ratio of whole numbers: a 45 degree line's dash of length `l` is `l`
//! along x, which is `l` times the square root of two along the line, and its lines are the
//! offset's `1 / sqrt 2` apart.
//!
//! **Dashes.** `marks` is one cycle of dashes, gaps and dots, laid along each line from that
//! line's start (the point above) and repeated both ways; its lengths are measured along the run
//! axis too. No marks is a continuous line. A dot is a mark of no length.

use crate::error::StyleError;
use crate::fills::unit::FillLength;
use serde::de::{Deserialize, Deserializer};
use serde::ser::{Serialize, Serializer};

/// The most marks one family's cycle may have.
pub const MOST_MARKS: usize = 32;

/// The largest value either part of a direction may have.
pub const MOST_DIRECTION: i32 = 1_000_000;

/// One part of a family's cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark<L> {
    /// A drawn stretch of this length, above zero.
    Dash(L),
    /// An undrawn stretch of this length, above zero.
    Gap(L),
    /// A mark as wide as the line and of no length.
    Dot,
}

/// A mark is stored as one whole number: above zero a dash, below zero a gap, zero a dot.
impl<L: FillLength> Serialize for Mark<L> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i64(match self {
            Self::Dash(length) => length.units(),
            Self::Gap(length) => length.units().checked_neg().unwrap_or(i64::MIN),
            Self::Dot => 0,
        })
    }
}

impl<'de, L: FillLength> Deserialize<'de> for Mark<L> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let units = i64::deserialize(deserializer)?;
        let long = |units: i64| L::from_units(units).map_err(serde::de::Error::custom);
        Ok(match units.cmp(&0) {
            std::cmp::Ordering::Greater => Self::Dash(long(units)?),
            std::cmp::Ordering::Less => Self::Gap(long(
                units
                    .checked_neg()
                    .ok_or_else(|| serde::de::Error::custom("a gap too long"))?,
            )?),
            std::cmp::Ordering::Equal => Self::Dot,
        })
    }
}

/// One family of parallel lines of a fill pattern.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    bound(serialize = "L: FillLength", deserialize = "L: FillLength")
)]
pub struct LineFamily<L: FillLength> {
    /// The lines' direction: see the module header.
    pub direction: [i32; 2],
    /// A point the family's line number 0 passes through.
    pub origin: [L; 2],
    /// How far each line's start moves along the run axis from the line before.
    pub shift: L,
    /// How far each line lies from the line before along the cross axis, either way, never zero
    /// on its own: the family's lines must not lie on one another (see [`LineFamily::check`]).
    pub offset: L,
    /// One cycle of dashes, gaps and dots; empty for a continuous line.
    pub marks: Vec<Mark<L>>,
}

/// The greatest common divisor of two whole numbers.
fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a.checked_rem(b).unwrap_or(0));
    }
    a
}

impl<L: FillLength> LineFamily<L> {
    /// Whether the lines run straight up: the run axis is then y, and x is the cross axis.
    #[must_use]
    pub fn is_vertical(&self) -> bool {
        self.direction[0] == 0
    }

    /// The step from one line's anchor point to the next, as `(along x, along y)`, in the
    /// family's own units.
    #[must_use]
    pub fn step(&self) -> [i64; 2] {
        if self.is_vertical() {
            [self.offset.units(), self.shift.units()]
        } else {
            [self.shift.units(), self.offset.units()]
        }
    }

    /// The length of one cycle of marks along the run axis, in the family's own units: its dashes
    /// and gaps added up, zero for no marks or for dots alone.
    #[must_use]
    pub fn cycle(&self) -> i64 {
        self.marks.iter().fold(0_i64, |total, mark| match mark {
            Mark::Dash(length) | Mark::Gap(length) => total.saturating_add(length.units()),
            Mark::Dot => total,
        })
    }

    /// How far apart two neighbouring lines are across the lines, as the whole number `c` where
    /// the lines are `-dy x + dx y = c0 + k c` for the family's direction `(dx, dy)`: the
    /// distance along the cross axis times the run component of the direction, less the shift's
    /// share. Never zero in a checked family.
    ///
    /// # Errors
    /// [`StyleError::BadFillFamily`] if the number does not fit.
    pub fn cross_step(&self) -> Result<i128, StyleError> {
        let [sx, sy] = self.step();
        let [dx, dy] = self.direction;
        i128::from(dx)
            .checked_mul(i128::from(sy))
            .zip(i128::from(dy).checked_mul(i128::from(sx)))
            .and_then(|(left, right)| left.checked_sub(right))
            .ok_or(StyleError::BadFillFamily(
                "the lines' spacing does not fit".to_owned(),
            ))
    }

    /// Checks the family: the direction is written the one way, the marks are in order and draw
    /// something, and the lines do not lie on one another.
    ///
    /// # Errors
    /// [`StyleError::BadFillFamily`], in words.
    pub fn check(&self) -> Result<(), StyleError> {
        let bad = |why: &str| Err(StyleError::BadFillFamily(why.to_owned()));
        let [dx, dy] = self.direction;
        if dx == 0 && dy == 0 {
            return bad("a direction of no length");
        }
        if dx.unsigned_abs() > MOST_DIRECTION.unsigned_abs()
            || dy.unsigned_abs() > MOST_DIRECTION.unsigned_abs()
        {
            return bad("a direction part above 1,000,000");
        }
        if gcd(dx.unsigned_abs(), dy.unsigned_abs()) != 1 {
            return bad("a direction with a common factor: write it in lowest terms");
        }
        if dx < 0 || (dx == 0 && dy < 0) {
            return bad("a direction must run to the right, or straight up: turn it round");
        }
        if self.marks.len() > MOST_MARKS {
            return bad("too many marks in a cycle");
        }
        if !self.marks.is_empty() {
            if !self
                .marks
                .iter()
                .any(|mark| matches!(mark, Mark::Dash(_) | Mark::Dot))
            {
                return bad("marks that draw nothing: a cycle needs a dash or a dot");
            }
            if self.cycle() == 0 {
                return bad("a cycle of no length: dots alone fall on one point");
            }
        }
        if self.cross_step()? == 0 {
            return bad("lines that lie on one another: the offset and shift give no spacing");
        }
        Ok(())
    }
}
