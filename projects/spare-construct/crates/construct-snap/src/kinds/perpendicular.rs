//! Perpendicular: from the last point picked, the points of each item near the pointer where a
//! line from that point meets it square ([`crate::Shape::feet`]): on a segment, the foot of the
//! perpendicular when it falls on it (exact, rational); on a circle or an arc, both points of it
//! on the line through its centre and the last point, those on the arc. Nothing without a last
//! point; nothing within the model's tolerance of it ([`crate::TOLERANCE`]): a last point on an
//! item (a stored end, a nearest point rounded to the grid) is square to it only trivially.

use crate::{Class, Found, Kind, Look, Stroke, TOLERANCE};

/// The perpendicular snap.
pub(crate) const KIND: Kind = Kind {
    id: "perpendicular",
    name: "Perpendicular",
    keys: Some("sp"),
    rank: 80,
    glyph: &[
        Stroke::Line(&[[-7, -6], [7, -6]]),
        Stroke::Line(&[[0, -6], [0, 7]]),
        Stroke::Line(&[[0, -2], [4, -2], [4, -6]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    let Some(from) = look.from() else {
        return;
    };
    for (i, item) in look.near() {
        for foot in item.shape().feet(from) {
            if !foot.within(from, TOLERANCE.steps()) {
                found.add(&foot, Class::Point, &[i], &[]);
            }
        }
    }
}
