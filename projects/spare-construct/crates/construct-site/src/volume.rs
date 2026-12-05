//! Cut and fill under a pad (job 14.16, piece A136): how much ground a pad at one elevation cuts
//! away and how much it fills, exactly.
//!
//! What it promises: [`face_volumes`] gives, for one triangle of the ground and a pad's elevation,
//! the ground above the elevation over the triangle (the cut) and the space between the elevation
//! and the ground below it (the fill), in cubic grid steps, as exact fractions. The ground over a
//! triangle is the plane through its three corners, so each is the integral over the triangle of
//! the part of a linear height on one side of zero. With `h1`, `h2` and `h3` the heights of the
//! corners above the pad and `a` the triangle's area in plan: with every corner on one side (or on
//! the pad), that side's volume is `a (h1 + h2 + h3) / 3` and the other's nothing; otherwise one
//! corner, say the first, is alone on its side, and that side's volume is the small triangle cut
//! off at that corner, whose sides reach `h1 / (h1 - h2)` and `h1 / (h1 - h3)` of the way along,
//! with the height `h1` at its corner: `a h1^3 / (3 (h1 - h2) (h1 - h3))`; the other side's is
//! that less the whole's signed volume, `a (h1 + h2 + h3) / 3`, above less below. Big integers
//! throughout: nothing is rounded, nothing overflows.
//!
//! [`Volumes::total`] adds them up, and [`Volumes::cubic_metres`] gives one as cubic metres to the
//! nearest thousandth (a half to even), worked from the exact fraction.
//!
//! Depends on num-bigint, num-integer, num-rational and num-traits, and on this crate's error.
//! Nothing here is interim.

use crate::error::SiteError;
use num_bigint::BigInt;
use num_integer::Integer as _;
use num_rational::BigRational;
use num_traits::{Signed as _, Zero as _};

/// Grid steps in a metre (6,400 to the millimetre).
const STEPS_PER_METRE: i64 = 6_400_000;

/// What a pad cuts and fills over some ground, in cubic grid steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volumes {
    /// The ground above the pad's elevation: cut away.
    pub cut: BigRational,
    /// The space between the pad's elevation and the ground below it: filled.
    pub fill: BigRational,
}

#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision integers and fractions cannot overflow; each division checks its \
              divisor beside it"
)]
impl Volumes {
    /// No cut and no fill.
    #[must_use]
    pub fn none() -> Self {
        Self {
            cut: BigRational::zero(),
            fill: BigRational::zero(),
        }
    }

    /// Each of `all` added up.
    #[must_use]
    pub fn total<'a>(all: impl IntoIterator<Item = &'a Self>) -> Self {
        let mut sum = Self::none();
        for one in all {
            sum.cut += &one.cut;
            sum.fill += &one.fill;
        }
        sum
    }

    /// The cut and fill a filled tile's entry for a pad in its `grounds` holds (`"cut"` and
    /// `"fill"`, each a fraction as [`crate::fill`] writes it); none for an entry without both.
    #[must_use]
    pub fn of_ground(ground: &serde_json::Value) -> Option<Self> {
        let read = |key: &str| ground.get(key)?.as_str()?.parse::<BigRational>().ok();
        Some(Self {
            cut: read("cut")?,
            fill: read("fill")?,
        })
    }

    /// `volume` (cubic grid steps) as cubic metres to the nearest thousandth, a half to even,
    /// written with three decimals: `"12.345"`, `"-0.500"`, `"0.000"`.
    #[must_use]
    pub fn cubic_metres(volume: &BigRational) -> String {
        let metre = BigInt::from(STEPS_PER_METRE);
        let per = &metre * &metre * &metre;
        // Thousandths of a cubic metre, exactly: numerator * 1000 / (denominator * per).
        let num = volume.numer() * BigInt::from(1_000);
        let den = volume.denom() * &per;
        let (whole, rest) = num.div_mod_floor(&den);
        let twice = &rest * BigInt::from(2);
        let up = twice > den || (twice == den && whole.is_odd());
        let thousandths = if up { whole + BigInt::from(1) } else { whole };
        let negative = thousandths.is_negative();
        let (units, part) = thousandths.abs().div_rem(&BigInt::from(1_000));
        let sign = if negative { "-" } else { "" };
        format!("{sign}{units}.{part:0>3}")
    }
}

/// The cut and fill of a pad at `level` over the triangle `face` of the ground (corners `[x, y, z]`
/// in grid steps, either way round), as the module header says.
///
/// # Errors
/// [`SiteError::Triangulation`] were a corner alone on its side level with another, which the
/// sides' counts rule out; kept so a refusal is a value, never a crash.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision integers and fractions cannot overflow; the one division checks \
              its divisor beside it"
)]
pub fn face_volumes(face: [[i64; 3]; 3], level: i64) -> Result<Volumes, SiteError> {
    let big = BigInt::from;
    let [c1, c2, c3] = face;
    let twice = ((big(c2[0]) - big(c1[0])) * (big(c3[1]) - big(c1[1]))
        - (big(c3[0]) - big(c1[0])) * (big(c2[1]) - big(c1[1])))
    .abs();
    let [h1, h2, h3] = face.map(|corner| big(corner[2]) - big(level));
    let whole = BigRational::new(&twice * (&h1 + &h2 + &h3), BigInt::from(6));
    let above = [&h1, &h2, &h3].iter().filter(|h| h.is_positive()).count();
    let below = [&h1, &h2, &h3].iter().filter(|h| h.is_negative()).count();
    if below == 0 {
        return Ok(Volumes {
            cut: whole,
            fill: BigRational::zero(),
        });
    }
    if above == 0 {
        return Ok(Volumes {
            cut: BigRational::zero(),
            fill: -whole,
        });
    }
    // The corner alone on its side: the one above when only one is, else the one below.
    let alone = |h: &BigInt| {
        if above == 1 {
            h.is_positive()
        } else {
            h.is_negative()
        }
    };
    let (one, two, three) = if alone(&h1) {
        (h1, h2, h3)
    } else if alone(&h2) {
        (h2, h3, h1)
    } else {
        (h3, h1, h2)
    };
    let divisor = BigInt::from(6) * (&one - &two) * (&one - &three);
    if divisor.is_zero() {
        return Err(SiteError::Triangulation(
            "a corner alone on its side of a pad is level with another".to_owned(),
        ));
    }
    let side = BigRational::new(&twice * one.pow(3), divisor);
    Ok(if above == 1 {
        Volumes {
            fill: &side - &whole,
            cut: side,
        }
    } else {
        Volumes {
            cut: &whole - &side,
            fill: -side,
        }
    })
}
