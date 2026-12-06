//! Tracking: points on the tracking lines the page draws through points and along lines a person
//! has paused on. Where two tracking lines cross, and where one crosses an item near the pointer
//! (a point level with a corner on a wall), are particular points; the point of a tracking line
//! nearest the pointer is a point along it, stepped by the length increment from the last point.
//! Worked out exactly; which lines to draw is the page's.

use crate::shape::crossings;
use crate::{Class, Found, Kind, Look, Shape, Stroke};

/// The tracking snap.
pub(crate) const KIND: Kind = Kind {
    id: "tracking",
    name: "Tracking",
    keys: None,
    rank: 110,
    glyph: &[
        Stroke::Line(&[[-7, 0], [7, 0]]),
        Stroke::Line(&[[0, -7], [0, 7]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    let tracks = look.tracks();
    for (t, track) in tracks.iter().enumerate() {
        let line = track.line();
        for (u, other) in tracks.iter().enumerate().skip(t.saturating_add(1)) {
            for point in crossings(line, other.line()) {
                found.add(&point, Class::Point, &[], &[t, u]);
            }
        }
        for (i, item) in look.near() {
            for point in crossings(line, item.shape()) {
                found.add(&point, Class::Point, &[i], &[t]);
            }
        }
        if let Some(point) = line.nearest(look.pointer()) {
            let stepped = look.stepped(line, point.clone());
            found.add_stepped(&stepped, &point, Class::Along, &[], &[t]);
        }
    }
}
