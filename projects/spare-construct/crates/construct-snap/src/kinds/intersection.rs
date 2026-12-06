//! Intersection: where two items near the pointer cross or touch, each point on both (an end
//! counts), of any shapes and any sorts (a wall and a grid line, two grid lines). Lines that lie
//! along each other cross nowhere in particular; their ends are the endpoint snap's. Worked out
//! exactly ([`crate::Shape::crossings`]).

use crate::shape::crossings;
use crate::{Class, Found, Kind, Look, Stroke};

/// The intersection snap.
pub(crate) const KIND: Kind = Kind {
    id: "intersection",
    name: "Intersection",
    keys: Some("si"),
    rank: 60,
    glyph: &[
        Stroke::Line(&[[-7, -7], [7, 7]]),
        Stroke::Line(&[[-7, 7], [7, -7]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    for (i, j) in look.pairs() {
        let (Some(a), Some(b)) = (look.item(i), look.item(j)) else {
            continue;
        };
        for point in crossings(a.shape(), b.shape()) {
            found.add(&point, Class::Point, &[i, j], &[]);
        }
    }
}
