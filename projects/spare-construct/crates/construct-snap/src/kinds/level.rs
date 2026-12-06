//! Level: the point of a level, as a section or an elevation shows it, nearest the pointer, so that
//! a point can be put on it anywhere along it ([`crate::Look::find_along`]).

use crate::{Found, Kind, Look, Of, Stroke};

/// The level snap.
pub(crate) const KIND: Kind = Kind {
    id: "level",
    name: "Level",
    keys: Some("sv"),
    rank: 160,
    glyph: &[
        Stroke::Line(&[[-8, 0], [8, 0]]),
        Stroke::Loop(&[[-3, 0], [3, 0], [0, 5]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    look.find_along(&Of::LEVEL, found);
}
