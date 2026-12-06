//! Centre: the centre of a circle or an arc, exactly as stored, offered when the pointer is near
//! the centre and when it is on the circle or the arc itself (ranked then by how near the pointer
//! is to the curve), as a person finds a centre by hovering the curve.

use crate::{Class, Exact, Found, Kind, Look, Stroke};

/// The centre snap.
pub(crate) const KIND: Kind = Kind {
    id: "centre",
    name: "Centre",
    keys: Some("sc"),
    rank: 40,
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
    for (i, item) in look.near() {
        let shape = item.shape();
        let Some(centre) = shape.centre() else {
            continue;
        };
        let centre = Exact::at(centre);
        found.add(&centre, Class::Point, &[i], &[]);
        if let Some(on) = shape.nearest(look.pointer()) {
            found.add_by(&centre, &on, Class::Point, &[i]);
        }
    }
}
