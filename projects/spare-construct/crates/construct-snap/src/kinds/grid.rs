//! Grid: the point of a grid line nearest the pointer, so that a point can be put on it anywhere
//! along it ([`crate::Look::find_along`]).

use crate::{Found, Kind, Look, Of, Stroke};

/// The grid snap.
pub(crate) const KIND: Kind = Kind {
    id: "grid",
    name: "Grid",
    keys: Some("sj"),
    rank: 150,
    glyph: &[
        Stroke::Ring {
            centre: [0, 4],
            radius: 4,
        },
        Stroke::Line(&[[0, 0], [0, -8]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    look.find_along(&Of::GRID, found);
}
