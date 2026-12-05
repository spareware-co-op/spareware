//! Grid: the point of a grid line nearest the pointer, so that a point can be put on it anywhere
//! along it (`kinds/along.rs`).

use crate::item::Of;
use crate::kind::{Found, Kind, Look, Stroke};

/// The grid snap.
pub(crate) const KIND: Kind = Kind {
    id: "grid",
    name: "Grid",
    keys: "sg",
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
    super::along::find(look, found, Of::Grid);
}
