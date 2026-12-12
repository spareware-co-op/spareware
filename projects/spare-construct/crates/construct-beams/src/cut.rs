//! Where a beam's ends meet columns and other beams, and how far each end is cut back.
//!
//! **What an end meets.** A member ([`Member`]) is an outline in plan (convex: a column's ring, or
//! another beam's footprint) and how high it stands. A beam's end meets it when the end's point in
//! plan is inside the outline or on it, and the beam's section at that end and the member share
//! some height. A beam meets another beam this way only where it frames into it: when neither of
//! the other's own ends is inside this beam's footprint or on it. Two beams that end at one point
//! (a corner, or one running on from the other) run to that point as they are drawn.
//!
//! **How far it is cut back.** The end is cut back square to its line, to the nearest place along
//! it where its band in plan (the strip between its two sides, as its section's box sets them out)
//! is clear of every outline it meets: the place along the line of the outline's furthest point
//! inside the band, as a fraction of the line, worked out exactly in fractions of grid steps from
//! the corners as they stand. A rectangular column met square on is met face to face; a round
//! column or a member met at an angle is touched at its nearest point across the band, and a
//! wedge of room is left beside it (a shaped end is not built yet). The new end is then rounded
//! once to the grid step, halves away from zero, so it is within half a step of clear. A beam cut
//! back from both ends until nothing is left is refused ([`BeamError::CutToNothing`]).

use crate::error::BeamError;
use crate::sweep::{Line, Sweep};
use kit_core::Id;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{CheckedAdd, CheckedDiv, CheckedMul, CheckedSub, ToPrimitive, Zero};

/// Something a beam's end can meet (the module header): its ID, its outline in plan (convex, in
/// grid steps, either way round), how high it stands (`[low, high]` z above the beam's base) and,
/// for another beam, where its own line's ends are in plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// Its ID.
    pub id: Id,
    /// Its outline in plan.
    pub outline: Vec<[i64; 2]>,
    /// How high it stands, z above the beam's base.
    pub span: [i64; 2],
    /// For another beam, its line's ends in plan; none for a column.
    pub ends: Option<[[i64; 2]; 2]>,
}

/// A beam's line cut back, and what each end met.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    /// The line once cut back.
    pub line: Line,
    /// What its start met, by ID, in the order given.
    pub start: Vec<Id>,
    /// What its end met, by ID, in the order given.
    pub end: Vec<Id>,
}

type Point = [BigRational; 2];

fn whole(v: i64) -> BigRational {
    BigRational::from_integer(BigInt::from(v))
}

fn exact([x, y]: [i64; 2]) -> Point {
    [whole(x), whole(y)]
}

fn sub(a: &BigRational, b: &BigRational) -> Result<BigRational, BeamError> {
    a.checked_sub(b).ok_or(BeamError::OutOfRange)
}

fn add(a: &BigRational, b: &BigRational) -> Result<BigRational, BeamError> {
    a.checked_add(b).ok_or(BeamError::OutOfRange)
}

fn mul(a: &BigRational, b: &BigRational) -> Result<BigRational, BeamError> {
    a.checked_mul(b).ok_or(BeamError::OutOfRange)
}

fn div(a: &BigRational, b: &BigRational) -> Result<BigRational, BeamError> {
    a.checked_div(b).ok_or(BeamError::OutOfRange)
}

/// The cross product of `b - a` and `p - a`: above zero when `p` is to the left of `a` to `b`.
fn cross(a: &Point, b: &Point, p: &Point) -> Result<BigRational, BeamError> {
    let [ax, ay] = a;
    let [bx, by] = b;
    let [px, py] = p;
    sub(
        &mul(&sub(bx, ax)?, &sub(py, ay)?)?,
        &mul(&sub(by, ay)?, &sub(px, ax)?)?,
    )
}

/// The edges of a ring, each corner to the next, the last back to the first.
fn edges<T: Clone>(ring: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    ring.iter()
        .cloned()
        .zip(ring.iter().cloned().cycle().skip(1))
}

/// Whether `point` is inside the convex `ring` (either way round) or on it.
fn inside(point: [i64; 2], ring: &[[i64; 2]]) -> Result<bool, BeamError> {
    let p = exact(point);
    let (mut left, mut right) = (false, false);
    for (a, b) in edges(ring) {
        let side = cross(&exact(a), &exact(b), &p)?;
        left |= side > BigRational::zero();
        right |= side < BigRational::zero();
    }
    Ok(!(left && right) && ring.len() >= 3)
}

/// Whether two heights share some room.
fn share([a0, a1]: [i64; 2], [b0, b1]: [i64; 2]) -> bool {
    a0.max(b0) < a1.min(b1)
}

/// The part of `ring` on the left of `a` to `b` or on it (one step of Sutherland and Hodgman's
/// clipping, exact).
fn keep_left(ring: &[Point], a: &Point, b: &Point) -> Result<Vec<Point>, BeamError> {
    let mut out = Vec::new();
    for (p, q) in edges(ring) {
        let (sp, sq) = (cross(a, b, &p)?, cross(a, b, &q)?);
        let zero = BigRational::zero();
        if sp >= zero {
            out.push(p.clone());
        }
        // p and q strictly either side of the line: where p to q crosses it, p + t (q - p),
        // t = sp / (sp - sq).
        if mul(&sp, &sq)? < zero {
            let t = div(&sp, &sub(&sp, &sq)?)?;
            let [px, py] = &p;
            let [qx, qy] = &q;
            out.push([
                add(px, &mul(&t, &sub(qx, px)?)?)?,
                add(py, &mul(&t, &sub(qy, py)?)?)?,
            ]);
        }
    }
    Ok(out)
}

/// How far back from `from` toward `toward` (a fraction of the line, 0 at `from`) the band set out
/// by `footprint` is clear of `ring`: the furthest place along the line of the ring's part inside
/// the band, and 0 when none of it is past `from`.
fn clear(
    from: [i64; 2],
    toward: [i64; 2],
    footprint: &[[i64; 2]; 4],
    ring: &[[i64; 2]],
) -> Result<BigRational, BeamError> {
    let [right_start, right_end, left_end, left_start] = footprint.map(exact);
    let ring: Vec<Point> = ring.iter().copied().map(exact).collect();
    let ring = keep_left(&ring, &right_start, &right_end)?;
    let ring = keep_left(&ring, &left_end, &left_start)?;
    let [fx, fy] = exact(from);
    let [tx, ty] = exact(toward);
    let (ax, ay) = (sub(&tx, &fx)?, sub(&ty, &fy)?);
    let length = add(&mul(&ax, &ax)?, &mul(&ay, &ay)?)?;
    ring.iter().try_fold(BigRational::zero(), |most, [px, py]| {
        let along = add(&mul(&sub(px, &fx)?, &ax)?, &mul(&sub(py, &fy)?, &ay)?)?;
        Ok(most.max(div(&along, &length)?))
    })
}

/// The whole step nearest `from + t (toward - from)` on each axis, halves away from zero.
fn along(from: [i64; 3], toward: [i64; 3], t: &BigRational) -> Result<[i64; 3], BeamError> {
    let mut out = [0_i64; 3];
    for ((slot, f), g) in out.iter_mut().zip(from).zip(toward) {
        let (f, g) = (whole(f), whole(g));
        let at = add(&f, &mul(t, &sub(&g, &f)?)?)?;
        *slot = at
            .round()
            .to_integer()
            .to_i64()
            .ok_or(BeamError::OutOfRange)?;
    }
    Ok(out)
}

fn plan([x, y, _]: [i64; 3]) -> [i64; 2] {
    [x, y]
}

/// `line` cut back where its ends meet `members` (the module header), with the IDs each end met.
///
/// # Errors
/// [`BeamError::CutToNothing`] for a beam cut back to nothing; [`BeamError::OutOfRange`] for a
/// sum past what a step count holds; the cut line's refusals ([`Line::check`]).
pub fn cut(line: &Line, sweep: &Sweep, members: &[Member]) -> Result<Cut, BeamError> {
    let (start, end) = (plan(line.start), plan(line.end));
    let spans = [sweep.span_at(line, false)?, sweep.span_at(line, true)?];
    let mut fractions = [BigRational::zero(), BigRational::zero()];
    let mut met: [Vec<Id>; 2] = [Vec::new(), Vec::new()];
    for member in members {
        if let Some(ends) = member.ends {
            let mut framed = true;
            for at in ends {
                framed &= !inside(at, &sweep.footprint)?;
            }
            if !framed {
                continue;
            }
        }
        for (which, (point, other)) in [(start, end), (end, start)].into_iter().enumerate() {
            let span = spans.get(which).copied().ok_or(BeamError::OutOfRange)?;
            if !inside(point, &member.outline)? || !share(span, member.span) {
                continue;
            }
            let back = clear(point, other, &sweep.footprint, &member.outline)?;
            let slot = fractions.get_mut(which).ok_or(BeamError::OutOfRange)?;
            *slot = slot.clone().max(back);
            met.get_mut(which)
                .ok_or(BeamError::OutOfRange)?
                .push(member.id.clone());
        }
    }
    let [from_start, from_end] = fractions;
    let [met_start, met_end] = met;
    let nothing = || BeamError::CutToNothing {
        start: met_start.clone(),
        end: met_end.clone(),
    };
    if add(&from_start, &from_end)? >= whole(1) {
        return Err(nothing());
    }
    let cut = Line {
        start: along(line.start, line.end, &from_start)?,
        end: along(line.end, line.start, &from_end)?,
    };
    let [dx, dy, _] = line.run()?;
    let [cx, cy, _] = cut.run()?;
    let forward = i128::from(dx)
        .checked_mul(i128::from(cx))
        .zip(i128::from(dy).checked_mul(i128::from(cy)))
        .and_then(|(a, b)| a.checked_add(b))
        .ok_or(BeamError::OutOfRange)?;
    if forward <= 0 {
        return Err(nothing());
    }
    cut.check()?;
    Ok(Cut {
        line: cut,
        start: met_start,
        end: met_end,
    })
}
