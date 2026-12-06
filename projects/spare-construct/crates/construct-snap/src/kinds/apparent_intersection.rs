//! Apparent intersection: where the lines of two straight items cross when at least one of them
//! does not reach the crossing, so that a point can be put where two walls would meet if they
//! were drawn on. Each item whose line passes within reach of the pointer (and a step, for the
//! rounding) is looked at, wherever the item itself is; the crossing is rational, exact.

use crate::shape::{Carrier, line_near, meet};
use crate::{Class, Found, Kind, Look, Stroke};

/// The apparent intersection snap.
pub(crate) const KIND: Kind = Kind {
    id: "apparent-intersection",
    name: "Apparent intersection",
    keys: None,
    rank: 70,
    glyph: &[
        Stroke::Loop(&[[-7, -7], [7, -7], [7, 7], [-7, 7]]),
        Stroke::Line(&[[-4, -4], [4, 4]]),
        Stroke::Line(&[[-4, 4], [4, -4]]),
    ],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    let pointer = look.pointer();
    let lines: Vec<(usize, Carrier)> = look
        .all()
        .filter(|(_, item)| !item.shape().extensions().is_empty())
        .filter_map(|(i, item)| match item.shape().carrier()? {
            line @ Carrier::Line { through, direction }
                if line_near(through, direction, pointer, look.reach()) =>
            {
                Some((i, line))
            }
            Carrier::Line { .. } | Carrier::Circle { .. } => None,
        })
        .collect();
    for (k, (i, a)) in lines.iter().enumerate() {
        for (j, b) in lines.iter().skip(k.saturating_add(1)) {
            let (Some(first), Some(second)) = (look.item(*i), look.item(*j)) else {
                continue;
            };
            for point in meet(a, b) {
                if !(first.shape().holds(&point) && second.shape().holds(&point)) {
                    found.add(&point, Class::Point, &[*i, *j], &[]);
                }
            }
        }
    }
}
