//! An attached wall's face on its location line (the module header's attached wall): where the
//! line crosses its parts' sides, as exact fractions, and each part's rise along it, exact where
//! its top or base slopes (piece A238).

#![allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision fractions of whole numbers, which never overflow; the one division halves by two"
)]

use super::{MeasureError, parts_of};
use crate::wall_plan::{Attachments, Layered};
use construct_params::{Area, Length};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{ToPrimitive, Zero};

/// Where the segment from `start` along `d` (from t = 0 to 1) lies inside the convex
/// counter-clockwise polygon `corners`: its t from and to, exactly; `None` when it does not cross
/// it or only touches it.
fn clipped(
    corners: &[[i64; 2]],
    start: [i64; 2],
    d: [i64; 2],
) -> Option<(BigRational, BigRational)> {
    let big = |v: i64| BigInt::from(v);
    let mut low = BigRational::zero();
    let mut high = BigRational::from_integer(BigInt::from(1));
    for (at, a) in corners.iter().enumerate() {
        let b = corners
            .get(at.checked_add(1)?.checked_rem(corners.len())?)
            .copied()?;
        let side = [big(b[0]) - big(a[0]), big(b[1]) - big(a[1])];
        let from_a = [big(start[0]) - big(a[0]), big(start[1]) - big(a[1])];
        // Inside where side × (start + t d - a) >= 0: num + t den >= 0.
        let num = &side[0] * &from_a[1] - &side[1] * &from_a[0];
        let den = &side[0] * big(d[1]) - &side[1] * big(d[0]);
        if den.is_zero() {
            if num < BigInt::zero() {
                return None;
            }
            continue;
        }
        let t = BigRational::new(-num, den.clone());
        if den > BigInt::zero() {
            low = low.max(t);
        } else {
            high = high.min(t);
        }
    }
    (low < high).then_some((low, high))
}

/// The face on the location line of a wall whose top or base is attached (this module's header):
/// over each stretch of the line inside one of its outline's parts, that part's rise there, the
/// taller part's where the line runs along a side two parts share; a sloped part's rise changes
/// along the line in a straight line, so its stretch is its length times the mean of the rises at
/// its ends, exactly. The sum is rounded once to the nearest half square step.
pub(super) fn face(
    wall: &Layered,
    attached: &Attachments,
    length: Length,
) -> Result<Area, MeasureError> {
    let (exterior, interior) = wall.outer();
    let (corners, _) = wall
        .plan
        .strip(exterior, interior)
        .map_err(|_| MeasureError::Degenerate)?;
    along(
        wall,
        attached,
        &corners,
        [wall.plan.start(), wall.plan.end()],
        length,
    )
}

/// The face over the segment `[start, end]` (`length` long) of a wall whose top or base is
/// attached, its parts made of the plan polygon `corners`: [`face`]'s sum along any segment, so
/// a joined wall's outer face is measured along each of its edges as built (piece A259).
pub(super) fn along(
    wall: &Layered,
    attached: &Attachments,
    corners: &[[i64; 2]],
    [start, end]: [[i64; 2]; 2],
    length: Length,
) -> Result<Area, MeasureError> {
    let parts = parts_of(wall, attached, corners)?;
    let d = [
        end[0]
            .checked_sub(start[0])
            .ok_or(MeasureError::OutOfRange)?,
        end[1]
            .checked_sub(start[1])
            .ok_or(MeasureError::OutOfRange)?,
    ];
    let mut spans = Vec::new();
    let mut cuts = vec![
        BigRational::zero(),
        BigRational::from_integer(BigInt::from(1)),
    ];
    for part in &parts {
        if let Some((low, high)) = clipped(&part.corners, start, d) {
            cuts.push(low.clone());
            cuts.push(high.clone());
            spans.push((low, high, part));
        }
    }
    cuts.sort();
    cuts.dedup();
    let big = |v: i64| BigRational::from_integer(BigInt::from(v));
    // A part's rise at the point `t` along the line, exactly.
    let rise_at = |part: &construct_walls::Part, t: &BigRational| -> Option<BigRational> {
        let x = big(start[0]) + t * big(d[0]);
        let y = big(start[1]) + t * big(d[1]);
        Some(part.top.at_exact(&x, &y)? - part.base.at_exact(&x, &y)?)
    };
    let two = big(2);
    let mut sum = BigRational::zero();
    for pair in cuts.windows(2) {
        let [a, b] = pair else { continue };
        let middle = (a + b) / &two;
        let mut taller: Option<(BigRational, &construct_walls::Part)> = None;
        for (low, high, part) in &spans {
            let part: &construct_walls::Part = part;
            if *low <= middle && middle <= *high {
                let rise = rise_at(part, &middle).ok_or(MeasureError::OutOfRange)?;
                if taller.as_ref().is_none_or(|(most, _)| rise > *most) {
                    taller = Some((rise, part));
                }
            }
        }
        if let Some((_, part)) = taller {
            let ends = rise_at(part, a).ok_or(MeasureError::OutOfRange)?
                + rise_at(part, b).ok_or(MeasureError::OutOfRange)?;
            sum += (b - a) * ends / &two;
        }
    }
    // Twice the area in square steps: 2 × the line's length × the sum of (span × rise).
    let twice = (sum * two * BigRational::from_integer(BigInt::from(length.steps()))).round();
    twice
        .to_integer()
        .to_i128()
        .map(Area::from_half_square_steps)
        .ok_or(MeasureError::OutOfRange)
}
