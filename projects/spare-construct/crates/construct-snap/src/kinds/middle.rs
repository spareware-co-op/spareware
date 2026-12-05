//! Midpoint: half way along a segment or an arc.
//!
//! A segment's middle is `(a + b) / 2`, exact, its nearest grid step a half rounding up. An arc's
//! middle is on its circle half way round from the direction of its start to that of its end:
//! each direction is worked out in radians by construct-dimensions' `trig` (whole numbers of any
//! size, 128 bits after the point, within 2^-115 of a radian), and the point at the middle
//! direction with its proved sine and cosine, each coordinate the nearest step: within half a step
//! and 2^-60 of a step of the true middle for any arc within the kernel's limit (a radius under
//! 2^41 steps turns an angle's error of 2^-115 into 2^-74 of a step). An arc's middle is never
//! claimed to be exact.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow"
)]

use crate::exact::{Exact, big};
use crate::geom::{Curve, P};
use crate::kind::{Class, Found, Kind, Look, Stroke};
use construct_dimensions::trig;

/// The midpoint snap.
pub(crate) const KIND: Kind = Kind {
    id: "middle",
    name: "Midpoint",
    keys: "sm",
    glyph: &[Stroke::Loop(&[[-7, -5], [7, -5], [0, 7]])],
    find,
};

/// The middle of the arc about `centre` of `radius` steps, anticlockwise from the direction of
/// `start` to that of `end`; `None` past 64 bits.
fn arc_middle(centre: P, radius: i64, start: P, end: P) -> Option<P> {
    let [cx, cy] = centre;
    let [sx, sy] = start;
    let [ex, ey] = end;
    let from = trig::direction_of([sx.checked_sub(cx)?, sy.checked_sub(cy)?])?;
    let mut to = trig::direction_of([ex.checked_sub(cx)?, ey.checked_sub(cy)?])?;
    if to <= from {
        to += trig::radians_of(trig::FULL_TURN)?;
    }
    trig::point_at_radians(centre, radius, &((from + to) >> 1u32))
}

fn find(look: &Look<'_>, found: &mut Found) {
    for (i, _, curve) in look.near() {
        let middle = match *curve {
            Curve::Segment([ax, ay], [bx, by]) => {
                Exact::over(big(ax) + big(bx), big(ay) + big(by), big(2))
            }
            Curve::Arc {
                centre,
                radius,
                start,
                end,
            } => arc_middle(centre, radius, start, end).map(Exact::at),
            Curve::Point(_) | Curve::Line { .. } | Curve::Circle { .. } => None,
        };
        if let Some(middle) = middle {
            found.add(&middle, Class::Point, &[i], &[]);
        }
    }
}
