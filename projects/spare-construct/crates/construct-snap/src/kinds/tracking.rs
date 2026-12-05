//! Tracking: points on the tracking lines the page draws through points and along lines a person
//! has paused on. Where two tracking lines cross, and where one crosses an item within reach (a
//! point level with a corner on a wall), are particular points; the point of a tracking line
//! nearest the pointer is a point along it. Worked out exactly ([`crate::geom::meet`],
//! [`crate::geom::nearest`]); which lines to draw is the page's.

use crate::geom;
use crate::kind::{Class, Found, Kind, Look, Stroke};

/// The tracking snap.
pub(crate) const KIND: Kind = Kind {
    id: "tracking",
    name: "Tracking",
    keys: "sk",
    glyph: &[
        Stroke::Line(&[[-7, 0], [7, 0]]),
        Stroke::Line(&[[0, -7], [0, 7]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    for (t, line) in look.tracks.iter().enumerate() {
        for (u, other) in look.tracks.iter().enumerate().skip(t.saturating_add(1)) {
            for point in geom::meet(line, other) {
                found.add(&point, Class::Point, &[], &[t, u]);
            }
        }
        for (i, _, curve) in look.near() {
            for point in geom::meet(line, curve) {
                found.add(&point, Class::Point, &[i], &[t]);
            }
        }
        if let Some(point) = geom::nearest(line, look.pointer) {
            found.add(&point, Class::Along, &[], &[t]);
        }
    }
}
