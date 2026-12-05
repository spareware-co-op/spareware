//! Point: an item that is a point, such as a column's or a family's insertion point, exactly as
//! stored.

use crate::exact::Exact;
use crate::geom::Curve;
use crate::kind::{Class, Found, Kind, Look, Stroke};

/// The point snap.
pub(crate) const KIND: Kind = Kind {
    id: "point",
    name: "Point",
    keys: "sx",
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
    for (i, _, curve) in look.near() {
        if let Curve::Point(point) = *curve {
            found.add(&Exact::at(point), Class::Point, &[i], &[]);
        }
    }
}
