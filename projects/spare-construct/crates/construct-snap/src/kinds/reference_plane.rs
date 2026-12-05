//! Reference plane: the point of a reference plane, as a view shows it, nearest the pointer, so
//! that a point can be put on it anywhere along it (`kinds/along.rs`).

use crate::item::Of;
use crate::kind::{Found, Kind, Look, Stroke};

/// The reference plane snap.
pub(crate) const KIND: Kind = Kind {
    id: "reference-plane",
    name: "Reference plane",
    keys: "sr",
    glyph: &[
        Stroke::Line(&[[-8, -8], [-3, -3]]),
        Stroke::Line(&[[-1, -1], [1, 1]]),
        Stroke::Line(&[[3, 3], [8, 8]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    super::along::find(look, found, Of::ReferencePlane);
}
