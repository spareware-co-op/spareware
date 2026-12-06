//! Extension: past the end of a straight item (a wall's line, a line), along its line, wherever the
//! item is: the point of the ray past its end nearest the pointer, stepped by the length increment
//! from the last point when it stays past the end. Each item whose line passes within reach of the
//! pointer (and a step, for the rounding) is looked at, so this kind reaches items far from the
//! pointer; the architects' remote-objects key.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow"
)]

use crate::shape::{foot_at, line_near, wide};
use crate::shapes::Line;
use crate::{Class, Found, Kind, Look, Stroke};
use std::cmp::Ordering;

/// The extension snap.
pub(crate) const KIND: Kind = Kind {
    id: "extension",
    name: "Extension",
    keys: Some("sh"),
    rank: 130,
    glyph: &[
        Stroke::Line(&[[-8, -3], [-8, 3]]),
        Stroke::Line(&[[-5, 0], [-2, 0]]),
        Stroke::Line(&[[1, 0], [4, 0]]),
        Stroke::Line(&[[7, 0], [8, 0]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    let pointer = look.pointer();
    for (i, item) in look.all() {
        for ray in item.shape().extensions() {
            if !line_near(ray.from, ray.direction, pointer, look.reach()) {
                continue;
            }
            let d = wide(ray.direction);
            let Some((foot, true)) = foot_at(pointer, ray.from, &d) else {
                continue;
            };
            let Ok(line) = Line::of(ray.from, ray.direction) else {
                continue;
            };
            // Past the end: (q - end).D above zero.
            let [dx, dy] = &d;
            let [ex, ey] = wide(ray.from);
            let past_end = |point: &crate::Exact| {
                point.sign_of(dx, dy, &-(dx * &ex + dy * &ey)) == Ordering::Greater
            };
            let stepped = look.stepped(&line, foot.clone());
            let point = if past_end(&stepped) { &stepped } else { &foot };
            found.add_stepped(point, &foot, Class::Along, &[i], &[]);
        }
    }
}
