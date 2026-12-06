//! Tangent: from the last point picked, the points where a line from that point touches a circle
//! or an arc near the pointer, those on the arc ([`crate::Shape::tangents`]): two for a point
//! outside the circle by more than the model's tolerance, none for a point on it (within the
//! tolerance) or inside. Each point shares one square root (`sqrt(q - r^2)`, `q` the square of the
//! distance to the centre) and is rounded once, exactly. Nothing without a last point.

use crate::{Class, Found, Kind, Look, Stroke};

/// The tangent snap.
pub(crate) const KIND: Kind = Kind {
    id: "tangent",
    name: "Tangent",
    keys: Some("st"),
    rank: 90,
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
    let Some(from) = look.from() else {
        return;
    };
    for (i, item) in look.near() {
        for touch in item.shape().tangents(from) {
            found.add(&touch, Class::Point, &[i], &[]);
        }
    }
}
