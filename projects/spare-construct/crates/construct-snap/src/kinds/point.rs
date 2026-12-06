//! Point: an item that is a point, such as a column's or a family's insertion point, exactly as
//! stored.

use crate::{Class, Exact, Found, Kind, Look, Stroke};

/// The point snap.
pub(crate) const KIND: Kind = Kind {
    id: "point",
    name: "Point",
    keys: Some("sx"),
    rank: 100,
    glyph: &[
        Stroke::Line(&[[-5, -5], [5, 5]]),
        Stroke::Line(&[[-5, 5], [5, -5]]),
        Stroke::Ring {
            centre: [0, 0],
            radius: 7,
        },
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    for (i, item) in look.near() {
        if let Some(point) = item.shape().point() {
            found.add(&Exact::at(point), Class::Point, &[i], &[]);
        }
    }
}
