//! Perpendicular: from the last point picked, the point of an item where a line from that point
//! meets it square. On a segment, the foot of the perpendicular when it falls on the segment
//! (exact, rational); on a circle or an arc, both points of it on the line through its centre and
//! the last point (the nearer and the further), those on the arc. Nothing without a last point;
//! nothing at the last point itself (a point on the item is square to it only trivially).

use crate::geom::{self, Curve};
use crate::kind::{Class, Found, Kind, Look, Stroke};

/// The perpendicular snap.
pub(crate) const KIND: Kind = Kind {
    id: "perpendicular",
    name: "Perpendicular",
    keys: "sp",
    glyph: &[
        Stroke::Line(&[[-7, -6], [7, -6]]),
        Stroke::Line(&[[0, -6], [0, 7]]),
        Stroke::Line(&[[0, -2], [4, -2], [4, -6]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    let Some(from) = look.from else {
        return;
    };
    for (i, _, curve) in look.near() {
        let feet = match *curve {
            Curve::Segment(..) => geom::foot(curve, from).into_iter().collect(),
            Curve::Arc { centre, radius, .. } | Curve::Circle { centre, radius } => {
                geom::radial(from, centre, radius).map_or_else(Vec::new, Vec::from)
            }
            Curve::Point(_) | Curve::Line { .. } => Vec::new(),
        };
        for foot in feet {
            if curve.holds(&foot) && foot.round() != Some(from) {
                found.add(&foot, Class::Point, &[i], &[]);
            }
        }
    }
}
