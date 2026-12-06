//! Nearest: the point of a model element's item nearest the pointer, so that a point can be put on
//! it anywhere along it ([`crate::Look::find_along`]).

use crate::{Found, Kind, Look, Of, Stroke};

/// The nearest snap.
pub(crate) const KIND: Kind = Kind {
    id: "nearest",
    name: "Nearest",
    keys: Some("sn"),
    rank: 140,
    glyph: &[Stroke::Loop(&[[-7, 7], [7, 7], [-7, -7], [7, -7]])],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    look.find_along(&Of::ELEMENT, found);
}
