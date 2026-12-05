//! Quadrant: the four points of a circle straight across and up the view from its centre, and
//! those of them that lie on an arc. Each is the centre plus or minus the radius along one axis:
//! whole steps, exact.

use crate::exact::Exact;
use crate::geom::Curve;
use crate::kind::{Class, Found, Kind, Look, Stroke};

/// The quadrant snap.
pub(crate) const KIND: Kind = Kind {
    id: "quadrant",
    name: "Quadrant",
    keys: "sq",
    glyph: &[Stroke::Loop(&[[0, -8], [8, 0], [0, 8], [-8, 0]])],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    for (i, _, curve) in look.near() {
        let (Curve::Arc {
            centre: [x, y],
            radius,
            ..
        }
        | Curve::Circle {
            centre: [x, y],
            radius,
        }) = *curve
        else {
            continue;
        };
        // Within the kernel's limit, checked where the item was made, so nothing saturates.
        let quarters = [
            [x.saturating_add(radius), y],
            [x, y.saturating_add(radius)],
            [x.saturating_sub(radius), y],
            [x, y.saturating_sub(radius)],
        ];
        for quarter in quarters {
            let at = Exact::at(quarter);
            if curve.holds(&at) {
                found.add(&at, Class::Point, &[i], &[]);
            }
        }
    }
}
