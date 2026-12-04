//! Where a part of a curtain wall meets a mullion's material (job 14.1c, piece A126): a panel, or
//! a mullion that stops at a crossing, ends where the mullion it meets holds material, not at that
//! mullion's box.
//!
//! The rule ([`touch`]): the part lies on one side of the mullion along the mullion's `u` (along
//! the wall for a vertical mullion, up it for a horizontal one) and fills a strip of the
//! mullion's `v` (across the wall): its own thickness, within the mullion's box. It ends on the
//! plane of one `u` through the point of the mullion's material inside that strip nearest the
//! part, so the two touch there and never overlap. That is a face of the outline where one reaches
//! across the strip (a tee's web, a box's side, a corner profile's straight side); a flange's tip
//! where a flange reaches into the strip (a stopped member as deep as a through member's flange);
//! on a slanted face (a corner trapezoid's inside) the point where it crosses the strip's edge;
//! and on a round the plane through its point nearest the part: the tangent plane at the part's
//! line where the strip holds the round's furthest point, as a panel centred on a round mullion's
//! line does, the corner or the chord there of the polygon a round is drawn as
//! (construct-profiles' round module, interim).
//!
//! Exact on whole numbers. Where the nearest point lies on a slanted edge between two grid steps,
//! the part ends at the step on its own side of it: the two never overlap, and the air between
//! them is under one grid step (1/6,400 mm), far inside the model's tolerance. Nothing here is
//! interim.
//!
//! Two mullions side by side are clear of each other ([`clear`]) when, at every `v` both reach,
//! the first's material lies wholly at or before the second's along `u`: they may touch, never
//! overlap. Worked on their outlines exactly, not their boxes, so a tee's flange is caught where
//! it reaches into its neighbour's though the panel between their webs has room. Written here
//! rather than taken from a polygon library because it must be exact on the length grid, as
//! [`touch`] is, with no rounding at all.

use crate::error::CurtainError;
use crate::length;
use construct_params::Length;
use std::cmp::Ordering;

/// Which side of a mullion a part lies on, along the mullion's `u`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    /// At lower `u`: the part ends at the mullion's material nearest low `u`.
    Before,
    /// At higher `u`.
    After,
}

/// The `u` where a part lying `side` of an outline whose outer ring is `ring`, filling the open
/// strip `low < v < high`, ends, as the module header says; none when none of the outline's
/// material lies inside the strip. The outer ring holds every point nearest the part (a hole lies
/// inside it).
///
/// # Errors
/// [`CurtainError::OutOfRange`] never, for an outline within construct-profiles' sizes.
pub(crate) fn touch(
    ring: &[[Length; 2]],
    strip: [Length; 2],
    side: Side,
) -> Result<Option<Length>, CurtainError> {
    let mut nearest: Option<Length> = None;
    for (p, q) in ring
        .iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
    {
        for u in reach(p, q, strip, side)? {
            nearest = Some(match (nearest, side) {
                (None, _) => u,
                (Some(n), Side::Before) => n.min(u),
                (Some(n), Side::After) => n.max(u),
            });
        }
    }
    Ok(nearest)
}

/// The `u` at each end of what of the edge from `p` to `q` lies inside the open strip, to the step
/// on the part's side: one of them is that part of the edge's nearest point to the part. None when
/// nothing of the edge lies inside the strip.
fn reach(
    p: [Length; 2],
    q: [Length; 2],
    [low, high]: [Length; 2],
    side: Side,
) -> Result<Vec<Length>, CurtainError> {
    let ([pu, pv], [qu, qv]) = (p, q);
    if pv == qv {
        // An edge along u is inside the strip only if its v is.
        return Ok(if low < pv && pv < high {
            vec![pu, qu]
        } else {
            Vec::new()
        });
    }
    let (from, to) = (pv.min(qv).max(low), pv.max(qv).min(high));
    if from >= to {
        return Ok(Vec::new());
    }
    [from, to]
        .into_iter()
        .map(|v| length::edge_at(p, q, v, side == Side::After).ok_or(CurtainError::OutOfRange))
        .collect()
}

/// Whether the material of the outline whose outer ring is `first` lies wholly at or before the
/// material of the one whose outer ring is `second`, along `u`, at every `v` both reach, as the
/// module header says. Between two neighbouring `v` where either ring has a corner, each ring's
/// edge nearest the other is one straight edge, so the two are compared at that band's ends; a
/// band one of them does not reach asks nothing.
///
/// # Errors
/// [`CurtainError::OutOfRange`] never, for outlines within construct-profiles' sizes.
pub(crate) fn clear(first: &[[Length; 2]], second: &[[Length; 2]]) -> Result<bool, CurtainError> {
    let mut cuts: Vec<Length> = first.iter().chain(second).map(|&[_, v]| v).collect();
    cuts.sort_unstable();
    cuts.dedup();
    for band in cuts.windows(2) {
        let &[from, to] = band else { continue };
        let (Some(far), Some(near)) = (
            furthest(first, [from, to], Side::After)?,
            furthest(second, [from, to], Side::Before)?,
        ) else {
            continue;
        };
        for v in [from, to] {
            let order = length::edges_at(far, near, v).ok_or(CurtainError::OutOfRange)?;
            if order == Ordering::Greater {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// The edge of `ring` across the whole band `from < v < to` that lies furthest toward `side`
/// along `u` there (the last for [`Side::After`], the first for [`Side::Before`]): edges of one
/// outline do not cross, so the one that is so at the band's low end, or on it there and so at its
/// high end, is so across it. None when no edge crosses the band.
fn furthest(
    ring: &[[Length; 2]],
    [from, to]: [Length; 2],
    side: Side,
) -> Result<Option<[[Length; 2]; 2]>, CurtainError> {
    let mut found: Option<[[Length; 2]; 2]> = None;
    for (p, q) in ring
        .iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
    {
        let ([_, pv], [_, qv]) = (p, q);
        if pv.min(qv) > from || pv.max(qv) < to {
            continue;
        }
        let edge = [p, q];
        let Some(best) = found else {
            found = Some(edge);
            continue;
        };
        let mut order = Ordering::Equal;
        for v in [from, to] {
            if order == Ordering::Equal {
                order = length::edges_at(edge, best, v).ok_or(CurtainError::OutOfRange)?;
            }
        }
        let wanted = match side {
            Side::After => Ordering::Greater,
            Side::Before => Ordering::Less,
        };
        if order == wanted {
            found = Some(edge);
        }
    }
    Ok(found)
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::*;
    use construct_profiles::{Outline, Profile, Shape, Size};

    fn mm(v: i64) -> Length {
        Length::from_steps(v * 6_400)
    }

    fn at(u: i64, v: i64) -> [Length; 2] {
        [mm(u), mm(v)]
    }

    fn outline(word: &str, sizes: &[(&str, i64)]) -> Outline {
        let sizes: Vec<(&str, Length)> = sizes.iter().map(|&(n, v)| (n, mm(v))).collect();
        Profile::new(Shape::of_lengths(word, &sizes).unwrap())
            .unwrap()
            .outline()
            .clone()
    }

    fn touches(outline: &Outline, low: i64, high: i64, side: Side) -> Option<Length> {
        touch(outline.outer(), [mm(low), mm(high)], side).unwrap()
    }

    /// A tee's web is the face a pane meets on either side; its flange, met only at the strip's
    /// edge, is not in the way, but reaching into the strip its tip is what a part meets.
    #[test]
    fn a_tee_is_met_at_its_web_or_its_flanges_tip() {
        let tee = outline(
            "tee",
            &[("width", 60), ("depth", 120), ("flange", 10), ("web", 8)],
        );
        assert_eq!(touches(&tee, -12, 12, Side::Before), Some(mm(-4)));
        assert_eq!(touches(&tee, -12, 12, Side::After), Some(mm(4)));
        assert_eq!(touches(&tee, -50, 50, Side::Before), Some(mm(-4)));
        assert_eq!(touches(&tee, -50, 50, Side::After), Some(mm(4)));
        // A stopped member as deep as the tee reaches its flange: it ends at the flange's tip.
        assert_eq!(touches(&tee, -50, 51, Side::Before), Some(mm(-30)));
        assert_eq!(touches(&tee, -60, 60, Side::After), Some(mm(30)));
    }

    /// An I's web, met between its flanges exactly: the flanges' inside faces lie on the strip's
    /// edges, not in it; a strip reaching past them meets the flanges' tips.
    #[test]
    fn an_i_is_met_at_its_web_between_its_flanges() {
        let i = outline(
            "i",
            &[("width", 100), ("depth", 200), ("flange", 10), ("web", 6)],
        );
        assert_eq!(touches(&i, -90, 90, Side::Before), Some(mm(-3)));
        assert_eq!(touches(&i, -90, 90, Side::After), Some(mm(3)));
        assert_eq!(touches(&i, -91, 90, Side::Before), Some(mm(-50)));
        assert_eq!(touches(&i, -90, 91, Side::After), Some(mm(50)));
    }

    /// An angle is met at its upright leg's outside on one side and its inside on the other, or at
    /// its other leg's end where the strip reaches that leg.
    #[test]
    fn an_angle_is_met_at_either_side_of_its_leg() {
        let angle = outline("angle", &[("width", 100), ("depth", 60), ("thickness", 10)]);
        assert_eq!(touches(&angle, -12, 12, Side::Before), Some(mm(-50)));
        assert_eq!(touches(&angle, -12, 12, Side::After), Some(mm(-40)));
        // The inside face runs from the other leg, at -20, to the top, at 30: exactly the strip.
        assert_eq!(touches(&angle, -20, 30, Side::After), Some(mm(-40)));
        assert_eq!(touches(&angle, -21, 30, Side::After), Some(mm(50)));
        assert_eq!(touches(&angle, -30, 30, Side::Before), Some(mm(-50)));
    }

    /// A hollow box is met at its outside, its hole's edges inside the strip lying beyond.
    #[test]
    fn a_hollow_box_is_met_at_its_outside() {
        let hollow = outline("box", &[("width", 60), ("depth", 100), ("wall", 5)]);
        assert_eq!(touches(&hollow, -12, 12, Side::Before), Some(mm(-30)));
        assert_eq!(touches(&hollow, -50, 50, Side::After), Some(mm(30)));
    }

    /// A round is met on the tangent plane at the part's line when the strip holds its furthest
    /// point, and where its drawn edge crosses the strip's edge when not.
    #[test]
    fn a_round_is_met_at_its_point_nearest_the_part() {
        let round = outline("circle", &[("diameter", 60)]);
        assert_eq!(touches(&round, -12, 12, Side::Before), Some(mm(-30)));
        assert_eq!(touches(&round, -12, 12, Side::After), Some(mm(30)));
        // A strip wholly above the middle: the nearest point is where the drawn edge from 0 to
        // 7.5 degrees crosses v = 2 mm, between two steps; the part ends at the step past it.
        let outer = round.outer();
        let first = outer
            .iter()
            .position(|&corner| corner == at(30, 0))
            .unwrap();
        let [u1, v1] = outer[(first + 1) % outer.len()];
        let wide = |l: Length| i128::from(l.steps());
        // On that edge at v: u * v1 = 30 mm * v1 + (u1 - 30 mm) * v, v1 above zero.
        let exact = |v: Length| wide(mm(30)) * wide(v1) + (wide(u1) - wide(mm(30))) * wide(v);
        let after = wide(touches(&round, 2, 12, Side::After).unwrap());
        assert!(after * wide(v1) >= exact(mm(2)), "{after}");
        assert!((after - 1) * wide(v1) < exact(mm(2)), "{after}");
        assert!(after < wide(mm(30)) && after > wide(mm(29)), "{after}");
        // The other side, mirrored: the step at or before it.
        let before = wide(touches(&round, 2, 12, Side::Before).unwrap());
        assert_eq!(before, -after);
    }

    /// A corner trapezoid's inside face is slanted: a part is met where it crosses the strip's
    /// edge nearest the part; its straight sides are faces.
    #[test]
    fn a_corner_trapezoid_is_met_where_its_slant_crosses_the_strip() {
        let trapezoid = outline("corner-trapezoid", &[("size", 80), ("cut", 20)]);
        // The inside face runs on u + v = 0: across the strip -12 to 12, nearest low u at v = 12.
        assert_eq!(touches(&trapezoid, -12, 12, Side::Before), Some(mm(-12)));
        assert_eq!(touches(&trapezoid, -12, 12, Side::After), Some(mm(40)));
        // Past the outside face's corner at v = 20 the outside face slants back: at v = 25 it is at
        // u = 35, its nearest point to a part after it.
        assert_eq!(touches(&trapezoid, 25, 35, Side::After), Some(mm(35)));
    }

    /// A corner quarter round is met at its straight side toward the member, and its arc where
    /// the strip crosses it.
    #[test]
    fn a_corner_round_is_met_at_its_straight_side_or_its_arc() {
        let round = outline("corner-round", &[("radius", 60)]);
        assert_eq!(touches(&round, -12, 12, Side::Before), Some(mm(-30)));
        // About (-30, -30) with radius 60: at v = -30 the arc starts at u = 30.
        assert_eq!(touches(&round, -30, -29, Side::After), Some(mm(30)));
        // Its corner at 30 degrees lies on v = 0 exactly (60 sin 30 = 30): a strip just above
        // meets the arc there.
        let [corner, _] = *round
            .outer()
            .iter()
            .find(|&&[u, v]| v == mm(0) && u > mm(0))
            .unwrap();
        assert!(corner > mm(21) && corner < mm(22), "{corner:?}");
        assert_eq!(touches(&round, 0, 10, Side::After), Some(corner));
    }

    /// Nothing of the outline inside the strip: no end.
    #[test]
    fn a_strip_beside_the_outline_meets_nothing() {
        let tee = outline(
            "tee",
            &[("width", 60), ("depth", 120), ("flange", 10), ("web", 8)],
        );
        assert_eq!(touches(&tee, 60, 70, Side::Before), None);
        assert_eq!(touches(&tee, -70, -60, Side::After), None);
    }

    /// What of an edge lies inside the strip counts; what only touches its edge from outside does
    /// not, on a slanted edge or one along u.
    #[test]
    fn only_what_is_inside_the_strip_counts() {
        let strip = [mm(-10), mm(10)];
        let reached = |p, q, side| reach(p, q, strip, side).unwrap();
        // A slanted edge touching the strip's high edge only.
        assert_eq!(
            reached(at(-8, 20), at(-3, 10), Side::Before),
            Vec::<Length>::new()
        );
        // An edge into the strip: its ends inside are 5 mm and 10 mm up, either way along it.
        assert_eq!(
            reached(at(-9, 20), at(-3, 5), Side::Before),
            vec![mm(-3), mm(-5)]
        );
        assert_eq!(
            reached(at(-3, 5), at(-9, 20), Side::After),
            vec![mm(-3), mm(-5)]
        );
        // An edge along u on the strip's edge is outside; inside, both its ends count.
        assert_eq!(
            reached(at(-5, 10), at(5, 10), Side::Before),
            Vec::<Length>::new()
        );
        assert_eq!(
            reached(at(-5, -10), at(5, -10), Side::Before),
            Vec::<Length>::new()
        );
        assert_eq!(
            reached(at(5, 9), at(-5, 9), Side::After),
            vec![mm(5), mm(-5)]
        );
        // A slanted edge wholly outside the strip, and one across it.
        assert_eq!(
            reached(at(-20, 11), at(-30, 40), Side::Before),
            Vec::<Length>::new()
        );
        assert_eq!(
            reached(at(0, -20), at(40, 20), Side::Before),
            vec![mm(10), mm(30)]
        );
    }

    /// A point between two steps is taken to the step on the part's side, either way along the
    /// edge; an edge along u has no one place at a v.
    #[test]
    fn a_point_between_steps_goes_to_the_parts_side() {
        let (p, q) = (
            [mm(0), mm(0)],
            [Length::from_steps(1), Length::from_steps(3)],
        );
        let one = Length::from_steps(1);
        // At v = 1 step the edge's u is 1/3 of a step.
        assert_eq!(
            length::edge_at(p, q, one, false),
            Some(Length::from_steps(0))
        );
        assert_eq!(length::edge_at(p, q, one, true), Some(one));
        assert_eq!(
            length::edge_at(q, p, one, false),
            Some(Length::from_steps(0))
        );
        assert_eq!(length::edge_at(q, p, one, true), Some(one));
        // Below zero: -1/3 of a step.
        let (r, s) = (
            [mm(0), mm(0)],
            [Length::from_steps(-1), Length::from_steps(3)],
        );
        assert_eq!(
            length::edge_at(r, s, one, false),
            Some(Length::from_steps(-1))
        );
        assert_eq!(
            length::edge_at(r, s, one, true),
            Some(Length::from_steps(0))
        );
        // On a step exactly, either way.
        let three = Length::from_steps(3);
        assert_eq!(length::edge_at(p, q, three, false), Some(one));
        assert_eq!(length::edge_at(p, q, three, true), Some(one));
        assert_eq!(length::edge_at(p, [mm(5), mm(0)], one, true), None);
        // A whole own outline: the slanted side's point at the strip's edge, to the part's side.
        let own = Profile::new(
            Shape::new(
                "own",
                vec![(
                    "outline",
                    Size::Corners(vec![
                        [Length::from_steps(0), Length::from_steps(0)],
                        [Length::from_steps(9_000), Length::from_steps(0)],
                        [Length::from_steps(0), Length::from_steps(27_000)],
                    ]),
                )],
            )
            .unwrap(),
        )
        .unwrap();
        // Kept about its box's middle: from (-4500, -13500) to (4500, -13500) to (-4500, 13500),
        // its slanted side at u = 4500 - (v + 13500) / 3.
        let strip = [Length::from_steps(-13_500), one];
        assert_eq!(
            touch(own.outline().outer(), strip, Side::After).unwrap(),
            Some(Length::from_steps(4_500))
        );
        // At v = 1 step the slanted side is at u = -1/3 of a step: a part after it starts at 0.
        let high = [one, Length::from_steps(2)];
        assert_eq!(
            touch(own.outline().outer(), high, Side::After).unwrap(),
            Some(Length::from_steps(0))
        );
        assert_eq!(
            touch(own.outline().outer(), high, Side::Before).unwrap(),
            Some(Length::from_steps(-4_500))
        );
    }
}
