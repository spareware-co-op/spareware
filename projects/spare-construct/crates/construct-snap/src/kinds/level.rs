//! Level: the point of a level, as a section or an elevation shows it, nearest the pointer, so that
//! a point can be put on it anywhere along it (`kinds/along.rs`).

use crate::item::Of;
use crate::kind::{Found, Kind, Look, Stroke};

/// The level snap.
pub(crate) const KIND: Kind = Kind {
    id: "level",
    name: "Level",
    keys: "sl",
    glyph: &[
        Stroke::Line(&[[-8, 0], [8, 0]]),
        Stroke::Loop(&[[-3, 0], [3, 0], [0, 5]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    super::along::find(look, found, Of::Level);
}
