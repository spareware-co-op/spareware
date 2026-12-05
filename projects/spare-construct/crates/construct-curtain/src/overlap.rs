//! Whether two solids share any room, exactly (job 14.1c, piece A126). Where two curtain walls
//! meet at a corner, a part of one deeper than the corner member (a sill or a head, a deep mullion
//! beside the corner) can reach into the other's parts, so the corner rule ([`crate::corner`])
//! asks this of every part of the one and every part of the other.
//!
//! A solid is a prism ([`Prism`]): an outline in two of a wall's axes swept along the third
//! between two places. A panel and a box-shaped mullion are rectangles swept up; a vertical
//! mullion made from a profile is its outline (along and across) swept up, a horizontal one its
//! outline (up and across) swept along. Two share room when their insides do, so two that only
//! touch share none ([`share`]):
//!
//! - **Swept along one axis.** Where their sweeps overlap and their outlines' insides do.
//! - **Swept along two.** Where, at some place on the third axis, each one's outline cut there
//!   reaches into the other's sweep (each outline lies in the other's sweep's axis and the third).
//!
//! Either is asked by walking one axis: the places where what a cut holds can change (the
//! outlines' corners, and where an edge crosses an end of the other's sweep or an edge of the
//! other's outline) are found, and between each two neighbours the cut is asked once, at their
//! middle, where nothing changes. Every place is a fraction of whole numbers of any size
//! (num-rational), so nothing is rounded and no float is used. Written here rather than taken
//! from a polygon library because those work in floating point, which cannot say exactly whether
//! two outlines that touch overlap.

use crate::error::CurtainError;
use crate::grid::Direction;
use crate::layout::{FrameBox, Solid};
use crate::length::{self, ZERO};
use construct_params::Length;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{CheckedAdd, CheckedDiv, CheckedMul, CheckedSub};

/// One of a wall's three axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    /// Along the wall from its start.
    Along,
    /// Across it toward its exterior.
    Across,
    /// Up from its base.
    Up,
}

impl Axis {
    const ALL: [Axis; 3] = [Axis::Along, Axis::Across, Axis::Up];

    /// The first axis that is neither `self` nor `other`.
    fn besides(self, other: Axis) -> Axis {
        Axis::ALL
            .into_iter()
            .find(|&axis| axis != self && axis != other)
            .unwrap_or(self)
    }
}

/// A point in a wall's frame: along, across, up.
pub(crate) type Point = [Length; 3];

/// Where `point` is on `axis`.
fn on([along, across, up]: Point, axis: Axis) -> Length {
    match axis {
        Axis::Along => along,
        Axis::Across => across,
        Axis::Up => up,
    }
}

/// Where something reaches on each axis (along, across, up), each low then high.
type Reach = [[Length; 2]; 3];

/// Whether two reaches share no room: on some axis one ends where the other starts, or before.
fn apart(a: &Reach, b: &Reach) -> bool {
    a.iter()
        .zip(b)
        .any(|([a0, a1], [b0, b1])| a0.max(b0) >= a1.min(b1))
}

/// A solid as a prism: its outline in the two axes it is not swept along (where each corner is on
/// `axis` is not read), swept along `axis` from the first place of `run` to the second; and where
/// it reaches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Prism {
    axis: Axis,
    run: [Length; 2],
    ring: Vec<Point>,
    reach: Reach,
}

impl Prism {
    fn new(axis: Axis, run: [Length; 2], ring: Vec<Point>) -> Prism {
        let reach = Axis::ALL.map(|on_axis| {
            if on_axis == axis {
                return run;
            }
            let places = ring.iter().map(|&p| on(p, on_axis));
            [
                places.clone().min().unwrap_or(ZERO),
                places.max().unwrap_or(ZERO),
            ]
        });
        Prism {
            axis,
            run,
            ring,
            reach,
        }
    }

    /// The prism `solid` is: its box swept up, or a mullion made from a profile its outline about
    /// the middle of its box's cross-section ([`crate::MullionSection`]) swept along its run.
    ///
    /// # Errors
    /// [`CurtainError::OutOfRange`] for a box whose middle is not on the grid, which a laid-out
    /// wall's never is.
    pub(crate) fn of(solid: &Solid) -> Result<Prism, CurtainError> {
        let FrameBox { along, across, up } = solid.frame;
        let Some(section) = &solid.section else {
            let ([u0, u1], [v0, v1]) = (along, across);
            let ring = vec![
                [u0, v0, ZERO],
                [u1, v0, ZERO],
                [u1, v1, ZERO],
                [u0, v1, ZERO],
            ];
            return Ok(Prism::new(Axis::Up, up, ring));
        };
        let middle = |[a, b]: [Length; 2]| {
            length::sum(a, b)
                .and_then(length::half)
                .ok_or(CurtainError::OutOfRange)
        };
        let (axis, run, face) = match section.direction {
            Direction::Vertical => (Axis::Up, up, along),
            Direction::Horizontal => (Axis::Along, along, up),
        };
        let (mu, mv) = (middle(face)?, middle(across)?);
        let ring = section
            .outline
            .outer()
            .iter()
            .map(|&[u, v]| {
                let u = length::sum(mu, u).ok_or(CurtainError::OutOfRange)?;
                let v = length::sum(mv, v).ok_or(CurtainError::OutOfRange)?;
                Ok(match section.direction {
                    Direction::Vertical => [u, v, ZERO],
                    Direction::Horizontal => [ZERO, v, u],
                })
            })
            .collect::<Result<_, CurtainError>>()?;
        Ok(Prism::new(axis, run, ring))
    }

    /// The same solid in another frame, by `to`, which takes each axis to the axis `onto` says
    /// and each place on it to a place on that one.
    ///
    /// # Errors
    /// `to`'s.
    pub(crate) fn moved(
        &self,
        onto: impl Fn(Axis) -> Axis,
        to: impl Fn(Point) -> Result<Point, CurtainError>,
    ) -> Result<Prism, CurtainError> {
        let axis = onto(self.axis);
        let [low, high] = self.run.map(|l| to([l, l, l]).map(|p| on(p, axis)));
        let (low, high) = (low?, high?);
        let ring = self
            .ring
            .iter()
            .map(|&p| to(p))
            .collect::<Result<_, CurtainError>>()?;
        Ok(Prism::new(axis, [low.min(high), low.max(high)], ring))
    }
}

/// Where all of `prisms` reach together; none for no prisms.
fn whole<T>(prisms: &[(T, Prism)]) -> Option<Reach> {
    prisms.iter().map(|(_, p)| p.reach).reduce(|a, b| {
        let mut out = a;
        for ([low, high], [b0, b1]) in out.iter_mut().zip(b) {
            *low = (*low).min(b0);
            *high = (*high).max(b1);
        }
        out
    })
}

/// The first of `mine` that shares room with one of `theirs`, and that one, each first in its
/// list's order; none where none does. Only those of each that reach into where all of the other
/// reach are asked of each other, so two walls of many parts ask only those near where they meet.
///
/// # Errors
/// [`share`]'s.
pub(crate) fn first_shared<'a, T>(
    mine: &'a [(T, Prism)],
    theirs: &'a [(T, Prism)],
) -> Result<Option<(&'a T, &'a T)>, CurtainError> {
    let (Some(all_mine), Some(all_theirs)) = (whole(mine), whole(theirs)) else {
        return Ok(None);
    };
    let near: Vec<&(T, Prism)> = theirs
        .iter()
        .filter(|(_, p)| !apart(&p.reach, &all_mine))
        .collect();
    for (part, a) in mine.iter().filter(|(_, p)| !apart(&p.reach, &all_theirs)) {
        for (other, b) in &near {
            if share(a, b)? {
                return Ok(Some((part, other)));
            }
        }
    }
    Ok(None)
}

/// Whether `a` and `b` share any room, as the module header says.
///
/// # Errors
/// [`CurtainError::OutOfRange`] never: a fraction of whole numbers of any size holds every place.
pub(crate) fn share(a: &Prism, b: &Prism) -> Result<bool, CurtainError> {
    if apart(&a.reach, &b.reach) {
        return Ok(false);
    }
    if a.axis == b.axis {
        return outlines_share(a, b);
    }
    // Each one's outline lies in the other's sweep's axis and this third one.
    let third = a.axis.besides(b.axis);
    let mut places: Vec<BigRational> = corners(&a.ring, third)
        .chain(corners(&b.ring, third))
        .collect();
    places.extend(crossings(&a.ring, third, b.axis, b.run)?);
    places.extend(crossings(&b.ring, third, a.axis, a.run)?);
    for at in middles(places)? {
        if reaches(&cut(&a.ring, third, &at, b.axis)?, b.run)
            && reaches(&cut(&b.ring, third, &at, a.axis)?, a.run)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the insides of the outlines of `a` and `b`, swept along one axis (their sweeps
/// overlapping), meet: walked along the first other axis, cut along the second.
fn outlines_share(a: &Prism, b: &Prism) -> Result<bool, CurtainError> {
    let walk = a.axis.besides(a.axis);
    let along = walk.besides(a.axis);
    let mut places: Vec<BigRational> = corners(&a.ring, walk)
        .chain(corners(&b.ring, walk))
        .collect();
    for first in edges(&a.ring) {
        for second in edges(&b.ring) {
            places.extend(meeting(first, second, walk, along)?);
        }
    }
    for at in middles(places)? {
        let (first, second) = (
            cut(&a.ring, walk, &at, along)?,
            cut(&b.ring, walk, &at, along)?,
        );
        let (first, second) = (first.as_chunks::<2>().0, second.as_chunks::<2>().0);
        if first
            .iter()
            .any(|stretch| second.iter().any(|other| overlaps(stretch, other)))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A length as a fraction of grid steps.
fn fraction(l: Length) -> BigRational {
    BigRational::from_integer(BigInt::from(l.steps()))
}

fn plus(a: &BigRational, b: &BigRational) -> Result<BigRational, CurtainError> {
    a.checked_add(b).ok_or(CurtainError::OutOfRange)
}

fn minus(a: &BigRational, b: &BigRational) -> Result<BigRational, CurtainError> {
    a.checked_sub(b).ok_or(CurtainError::OutOfRange)
}

fn times(a: &BigRational, b: &BigRational) -> Result<BigRational, CurtainError> {
    a.checked_mul(b).ok_or(CurtainError::OutOfRange)
}

fn over(a: &BigRational, b: &BigRational) -> Result<BigRational, CurtainError> {
    a.checked_div(b).ok_or(CurtainError::OutOfRange)
}

/// An outline's edges, each from one corner to the next, the last back to the first.
fn edges(ring: &[Point]) -> impl Iterator<Item = [Point; 2]> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
        .map(|(from, to)| [from, to])
}

/// Where an outline's corners are on `axis`.
fn corners(ring: &[Point], axis: Axis) -> impl Iterator<Item = BigRational> + '_ {
    ring.iter().map(move |&p| fraction(on(p, axis)))
}

/// The place on `axis` where the edge from `p` to `q` is at `value` on `other`; none where `p`
/// and `q` are not either side of it there (one on it is a corner, whose place is had already).
fn crossing(
    [p, q]: [Point; 2],
    axis: Axis,
    other: Axis,
    value: &BigRational,
) -> Result<Option<BigRational>, CurtainError> {
    let (op, oq) = (fraction(on(p, other)), fraction(on(q, other)));
    if (op < *value) == (oq < *value) {
        return Ok(None);
    }
    let (ap, aq) = (fraction(on(p, axis)), fraction(on(q, axis)));
    let share = over(&minus(value, &op)?, &minus(&oq, &op)?)?;
    plus(&ap, &times(&minus(&aq, &ap)?, &share)?).map(Some)
}

/// Where on `axis` an outline's edges cross either end of `run` on `other`.
fn crossings(
    ring: &[Point],
    axis: Axis,
    other: Axis,
    run: [Length; 2],
) -> Result<Vec<BigRational>, CurtainError> {
    let mut out = Vec::new();
    for edge in edges(ring) {
        for end in run {
            out.extend(crossing(edge, axis, other, &fraction(end))?);
        }
    }
    Ok(out)
}

/// Where on `walk` the lines through two edges cross (in the plane of `walk` and `along`); none
/// for two that run the same way.
fn meeting(
    first: [Point; 2],
    second: [Point; 2],
    walk: Axis,
    along: Axis,
) -> Result<Option<BigRational>, CurtainError> {
    let at = |point: Point| (fraction(on(point, walk)), fraction(on(point, along)));
    // An edge as where it starts and how far it goes.
    let step = |[from, to]: [Point; 2]| -> Result<_, CurtainError> {
        let ((x0, y0), (x1, y1)) = (at(from), at(to));
        Ok(((minus(&x1, &x0)?, minus(&y1, &y0)?), (x0, y0)))
    };
    let (((dx, dy), (px, py)), ((ex, ey), (rx, ry))) = (step(first)?, step(second)?);
    let turn = minus(&times(&dx, &ey)?, &times(&dy, &ex)?)?;
    if turn == fraction(ZERO) {
        return Ok(None);
    }
    // The first's start plus `share` of its step lies on the second's line, where
    // share = ((second's start - first's start) x second's step) / (first's step x second's step).
    let (gx, gy) = (minus(&rx, &px)?, minus(&ry, &py)?);
    let share = over(&minus(&times(&gx, &ey)?, &times(&gy, &ex)?)?, &turn)?;
    plus(&px, &times(&share, &dx)?).map(Some)
}

/// The places between each two neighbouring `places`, in order.
fn middles(mut places: Vec<BigRational>) -> Result<Vec<BigRational>, CurtainError> {
    places.sort();
    places.dedup();
    let two = BigRational::from_integer(BigInt::from(2));
    places
        .iter()
        .zip(places.iter().skip(1))
        .map(|(a, b)| over(&plus(a, b)?, &two))
        .collect()
}

/// Where an outline's inside is on `axis` at `at` on `walk` (no corner's place there), in order:
/// the first two places bound one stretch of it, the next two the next.
fn cut(
    ring: &[Point],
    walk: Axis,
    at: &BigRational,
    axis: Axis,
) -> Result<Vec<BigRational>, CurtainError> {
    let mut out = Vec::new();
    for edge in edges(ring) {
        out.extend(crossing(edge, axis, walk, at)?);
    }
    out.sort();
    Ok(out)
}

/// Whether some stretch of a cut reaches inside `run`.
fn reaches(cut: &[BigRational], [low, high]: [Length; 2]) -> bool {
    let run = [fraction(low), fraction(high)];
    cut.as_chunks::<2>()
        .0
        .iter()
        .any(|stretch| overlaps(stretch, &run))
}

/// Whether two stretches, each low then high, share some length.
fn overlaps([a0, a1]: &[BigRational; 2], [b0, b1]: &[BigRational; 2]) -> bool {
    a0.max(b0) < a1.min(b1)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::*;

    fn mm(v: i64) -> Length {
        Length::from_steps(v.saturating_mul(6_400))
    }

    /// A prism swept along `axis` over `run`, its outline's corners each `[a, b]` on the two other
    /// axes in the frame's order (along, across, up), in millimetres.
    fn prism(axis: Axis, run: [i64; 2], ring: &[[i64; 2]]) -> Prism {
        let ring = ring
            .iter()
            .map(|&[a, b]| match axis {
                Axis::Along => [ZERO, mm(a), mm(b)],
                Axis::Across => [mm(a), ZERO, mm(b)],
                Axis::Up => [mm(a), mm(b), ZERO],
            })
            .collect();
        Prism::new(axis, run.map(mm), ring)
    }

    fn square(a: i64, b: i64, size: i64) -> Vec<[i64; 2]> {
        vec![[a, b], [a + size, b], [a + size, b + size], [a, b + size]]
    }

    /// Two boxes swept up share room where they overlap, and none where they only touch, by a
    /// face or an edge, or stand one above the other.
    #[test]
    fn boxes_share_room_only_where_their_insides_do() {
        let a = prism(Axis::Up, [0, 100], &square(0, 0, 100));
        let share = |b: &Prism| super::share(&a, b).unwrap();
        assert!(share(&prism(Axis::Up, [50, 150], &square(99, 99, 100))));
        assert!(!share(&prism(Axis::Up, [0, 100], &square(100, 0, 100))));
        assert!(!share(&prism(Axis::Up, [0, 100], &square(100, 100, 100))));
        assert!(!share(&prism(Axis::Up, [100, 200], &square(50, 50, 100))));
    }

    /// Two outlines whose boxes overlap share room only where their insides do: a band along a
    /// triangle's slope a step over it meets it, and one on the slope only touches it; two thin
    /// bars crossing near one end meet only between where their edges cross, away from the middle
    /// of their corners' places, where they lie apart.
    #[test]
    fn outlines_share_room_where_their_edges_cross() {
        let triangle = prism(Axis::Up, [0, 10], &[[0, 0], [100, 0], [0, 100]]);
        let band = |gap: i64| {
            prism(
                Axis::Up,
                [0, 10],
                &[[0, 100 + gap], [100, gap], [100, 100 + gap], [0, 200 + gap]],
            )
        };
        assert!(share(&triangle, &band(-1)).unwrap());
        assert!(!share(&triangle, &band(0)).unwrap());
        // The bars cross from 10 to 20 mm along; at 50 mm, the middle of 0 and 100, they are
        // 5 mm apart.
        let rise = prism(Axis::Up, [0, 10], &[[0, 0], [100, 10], [100, 11], [0, 1]]);
        let fall = prism(Axis::Up, [0, 10], &[[0, 3], [100, -7], [100, -6], [0, 4]]);
        assert!(share(&rise, &fall).unwrap());
        assert!(share(&fall, &rise).unwrap());
        let apart = prism(
            Axis::Up,
            [0, 10],
            &[[0, -3], [100, -13], [100, -12], [0, -2]],
        );
        assert!(!share(&rise, &apart).unwrap());
    }

    /// A sill swept along (its outline up and across) and a fin swept up (along and across) share
    /// room where the fin's outline reaches the sill's run and the sill's outline the fin's
    /// heights at one place across; a fin standing above the sill, or beside its end, shares
    /// none.
    #[test]
    fn prisms_swept_two_ways_share_room_where_both_cuts_reach() {
        // The sill: up 0 to 50, across -150 to 150, along 0 to 5850; its outline a triangle so
        // its height depends on where across it is cut.
        let sill = prism(Axis::Along, [0, 5850], &[[-150, 0], [150, 0], [-150, 50]]);
        let fin = |along: i64, up: [i64; 2]| {
            prism(
                Axis::Up,
                up,
                &[
                    [along, -175],
                    [along + 400, -175],
                    [along + 400, -125],
                    [along, -125],
                ],
            )
        };
        assert!(share(&sill, &fin(5800, [0, 3000])).unwrap());
        assert!(share(&fin(5800, [0, 3000]), &sill).unwrap());
        assert!(!share(&sill, &fin(5850, [0, 3000])).unwrap());
        assert!(!share(&sill, &fin(5800, [50, 3000])).unwrap());
        // The triangle's height across -150 to -125 is 50 down to 45.8: a fin from 46 mm up
        // meets it, one from 50 mm does not.
        assert!(share(&sill, &fin(5800, [46, 3000])).unwrap());
        // A fin across 100 to 150, where the triangle is 8.3 mm high at most, from 9 mm up.
        let high = prism(
            Axis::Up,
            [9, 3000],
            &[[5800, 100], [5900, 100], [5900, 150], [5800, 150]],
        );
        assert!(!share(&sill, &high).unwrap());
        // A sill crossing the other way, swept across, its outline along and up.
        let other = prism(
            Axis::Across,
            [-200, 200],
            &[[5800, 0], [5900, 0], [5900, 50], [5800, 50]],
        );
        assert!(share(&sill, &other).unwrap());
        assert!(share(&other, &sill).unwrap());
    }

    /// Where the two cuts reach each other only between where one's edges cross the other's run's
    /// ends, those crossings are places asked: a thin bar rising across and up meets a block swept
    /// up from 40 to 45 mm only from 39 to 45 mm across, where no middle of two corners' places
    /// falls (the corners are at 0 and 100 mm across, their middle at 50, where the bar is 50 mm
    /// up).
    #[test]
    fn prisms_swept_two_ways_are_asked_where_an_edge_crosses_a_runs_end() {
        // Swept along, its outline across and up: rising 100 mm over 100 mm across, 1 mm thick.
        let bar = prism(
            Axis::Along,
            [0, 1000],
            &[[0, 0], [100, 100], [100, 101], [0, 1]],
        );
        // Swept up over `up`, its outline along 400 to 600 and across 0 to 100.
        let block =
            |up: [i64; 2]| prism(Axis::Up, up, &[[400, 0], [600, 0], [600, 100], [400, 100]]);
        assert!(share(&bar, &block([40, 45])).unwrap());
        assert!(share(&block([40, 45]), &bar).unwrap());
        assert!(!share(&bar, &block([102, 110])).unwrap());
    }

    /// A prism moved a quarter turn onto another frame keeps its room: a box moved by the turn
    /// that takes along to across meets what its image meets.
    #[test]
    fn a_moved_prism_is_the_same_solid_turned() {
        let fin = prism(Axis::Up, [0, 100], &[[0, 0], [400, 0], [400, 50], [0, 50]]);
        let axes = |axis: Axis| match axis {
            Axis::Along => Axis::Across,
            Axis::Across => Axis::Along,
            Axis::Up => Axis::Up,
        };
        let turn = |[u, v, z]: Point| Ok([length::negated(v).unwrap(), u, z]);
        let turned = fin.moved(axes, turn).unwrap();
        assert_eq!(turned.reach[0], [mm(-50), mm(0)]);
        assert_eq!(turned.reach[1], [mm(0), mm(400)]);
        assert_eq!(turned.reach[2], [mm(0), mm(100)]);
        let sill = prism(
            Axis::Along,
            [-1000, 1000],
            &[[0, 0], [400, 0], [400, 50], [0, 50]],
        );
        let swept = sill.moved(axes, turn).unwrap();
        assert_eq!(swept.reach[1], [mm(-1000), mm(1000)]);
        assert_eq!(swept.reach[0], [mm(-400), mm(0)]);
        assert_eq!(swept.reach[2], [mm(0), mm(50)]);
    }
}
