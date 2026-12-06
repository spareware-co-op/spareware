//! Endpoint: the ends of each item near the pointer, exactly as stored.

use crate::{Class, Exact, Found, Kind, Look, Stroke};

/// The endpoint snap.
pub(crate) const KIND: Kind = Kind {
    id: "end",
    name: "Endpoint",
    keys: Some("se"),
    rank: 20,
    glyph: &[Stroke::Loop(&[[-6, -6], [6, -6], [6, 6], [-6, 6]])],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    for (i, item) in look.near() {
        for end in item.shape().ends() {
            found.add(&Exact::at(end), Class::Point, &[i], &[]);
        }
    }
}
