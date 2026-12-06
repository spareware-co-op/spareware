//! Close: the first point of the chain being drawn, so that its last segment ends where the first
//! began; none while the first segment is drawn, when the first point is the last.

use crate::{Class, Exact, Found, Kind, Look, Stroke};

/// The close snap.
pub(crate) const KIND: Kind = Kind {
    id: "close",
    name: "Close",
    keys: Some("sz"),
    rank: 10,
    glyph: &[
        Stroke::Ring {
            centre: [0, 0],
            radius: 7,
        },
        Stroke::Ring {
            centre: [0, 0],
            radius: 3,
        },
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    // While the first segment is drawn, the first point is the last: nothing to close.
    if let Some(first) = look.first()
        && look.from() != Some(first)
    {
        found.add(&Exact::at(first), Class::Point, &[], &[]);
    }
}
