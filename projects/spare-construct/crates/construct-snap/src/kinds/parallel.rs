//! Parallel: from the last point picked, the line parallel to each straight item a person has
//! paused on; the point of it nearest the pointer (stepped by the length increment from the last
//! point), and where it crosses an item near the pointer. The page says which items were paused
//! on, as it does for tracking lines.

use crate::shape::{Carrier, crossings};
use crate::shapes::Line;
use crate::{Class, Found, Kind, Look, Shape, Stroke};

/// The parallel snap.
pub(crate) const KIND: Kind = Kind {
    id: "parallel",
    name: "Parallel",
    keys: "sd",
    rank: 120,
    glyph: &[
        Stroke::Line(&[[-7, -7], [3, 7]]),
        Stroke::Line(&[[-3, -7], [7, 7]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    let Some(from) = look.from() else {
        return;
    };
    for (i, paused) in look.paused() {
        let Some(Carrier::Line { direction, .. }) = paused.shape().carrier() else {
            continue;
        };
        let Ok(line) = Line::of(from, direction) else {
            continue;
        };
        for (j, item) in look.near() {
            for point in crossings(&line, item.shape()) {
                found.add(&point, Class::Point, &[i, j], &[]);
            }
        }
        if let Some(point) = line.nearest(look.pointer()) {
            let stepped = look.stepped(&line, point.clone());
            found.add_stepped(&stepped, &point, Class::Along, &[i], &[]);
        }
    }
}
