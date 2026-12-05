//! Centre: the centre of a circle or an arc, exactly as stored.

use crate::exact::Exact;
use crate::geom::Curve;
use crate::kind::{Class, Found, Kind, Look, Stroke};

/// The centre snap.
pub(crate) const KIND: Kind = Kind {
    id: "centre",
    name: "Centre",
    keys: "sc",
    glyph: &[
        Stroke::Ring {
            centre: [0, 0],
            radius: 7,
        },
        Stroke::Line(&[[-2, 0], [2, 0]]),
        Stroke::Line(&[[0, -2], [0, 2]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    for (i, _, curve) in look.near() {
        if let Curve::Arc { centre, .. } | Curve::Circle { centre, .. } = *curve {
            found.add(&Exact::at(centre), Class::Point, &[i], &[]);
        }
    }
}
