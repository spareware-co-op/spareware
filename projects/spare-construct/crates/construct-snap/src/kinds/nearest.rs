//! Nearest: the point of a model element's item nearest the pointer, so that a point can be put on
//! it anywhere along it (`kinds/along.rs`).

use crate::item::Of;
use crate::kind::{Found, Kind, Look, Stroke};

/// The nearest snap.
pub(crate) const KIND: Kind = Kind {
    id: "nearest",
    name: "Nearest",
    keys: "sn",
    glyph: &[Stroke::Loop(&[[-7, 7], [7, 7], [-7, -7], [7, -7]])],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    super::along::find(look, found, Of::Element);
}
