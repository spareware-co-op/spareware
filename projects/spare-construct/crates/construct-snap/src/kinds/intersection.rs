//! Intersection: where two items within reach cross or touch, each point on both (an end counts):
//! two segments, a segment and an arc or a circle, two arcs or circles, of any sort (a wall and a
//! grid line, two grid lines). Lines that lie along each other cross nowhere in particular; their
//! ends are the endpoint snap's. Worked out exactly ([`crate::geom::meet`]).

use crate::geom;
use crate::kind::{Class, Found, Kind, Look, Stroke};

/// The intersection snap.
pub(crate) const KIND: Kind = Kind {
    id: "intersection",
    name: "Intersection",
    keys: "si",
    glyph: &[
        Stroke::Line(&[[-7, -7], [7, 7]]),
        Stroke::Line(&[[-7, 7], [7, -7]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    for ((i, a), (j, b)) in look.pairs() {
        for point in geom::meet(a, b) {
            found.add(&point, Class::Point, &[i, j], &[]);
        }
    }
}
