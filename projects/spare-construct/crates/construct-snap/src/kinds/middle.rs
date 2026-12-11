//! Midpoint: half way along each item near the pointer ([`crate::Shape::middle`]): a segment's
//! exactly, an arc's within half a step and 2^-60 of a step (`shapes/arc.rs`).

use crate::{Class, Found, Kind, Look, Stroke};

/// The midpoint snap.
pub(crate) const KIND: Kind = Kind {
    id: "middle",
    name: "Midpoint",
    keys: Some("sm"),
    rank: 30,
    glyph: &[Stroke::Loop(&[[-7, -5], [7, -5], [0, 7]])],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    for (i, item) in look.near() {
        if let Some(middle) = item.shape().middle() {
            found.add(&middle, Class::Point, &[i], &[]);
        }
    }
}
