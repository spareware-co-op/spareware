//! Endpoint: the two ends of a segment and of an arc, exactly as stored.

use crate::exact::Exact;
use crate::geom::Curve;
use crate::kind::{Class, Found, Kind, Look, Stroke};

/// The endpoint snap.
pub(crate) const KIND: Kind = Kind {
    id: "end",
    name: "Endpoint",
    keys: "se",
    glyph: &[Stroke::Loop(&[[-6, -6], [6, -6], [6, 6], [-6, 6]])],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    for (i, _, curve) in look.near() {
        let ends = match *curve {
            Curve::Segment(from, to) => [from, to],
            Curve::Arc { start, end, .. } => [start, end],
            Curve::Point(_) | Curve::Line { .. } | Curve::Circle { .. } => continue,
        };
        for end in ends {
            found.add(&Exact::at(end), Class::Point, &[i], &[]);
        }
    }
}
