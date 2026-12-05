//! Tangent: from the last point picked, the points where a line from that point touches a circle
//! or an arc (those on the arc): two for a point outside the circle, none for a point on it or
//! inside. Each point shares one square root (`sqrt(q - r^2)`, `q` the square of the distance to
//! the centre) and is rounded once, exactly ([`crate::geom::tangents`]). Nothing without a last
//! point.

use crate::geom::{self, Curve};
use crate::kind::{Class, Found, Kind, Look, Stroke};

/// The tangent snap.
pub(crate) const KIND: Kind = Kind {
    id: "tangent",
    name: "Tangent",
    keys: "st",
    glyph: &[
        Stroke::Ring {
            centre: [0, -2],
            radius: 5,
        },
        Stroke::Line(&[[-8, 3], [8, 3]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    let Some(from) = look.from else {
        return;
    };
    for (i, _, curve) in look.near() {
        if let Curve::Arc { centre, radius, .. } | Curve::Circle { centre, radius } = *curve {
            for touch in geom::tangents(from, centre, radius) {
                if curve.holds(&touch) {
                    found.add(&touch, Class::Point, &[i], &[]);
                }
            }
        }
    }
}
