//! Quadrant: the points of a circle straight across and up from its centre, in the circle's own
//! frame (a turned family's) and in the view's (a turned view's), those on an arc
//! ([`crate::Shape::quadrants`]): exact at whole quarter turns, otherwise the nearest step within
//! the bound construct-dimensions' `trig` proves.

use crate::{Class, Found, Kind, Look, Stroke};

/// The quadrant snap.
pub(crate) const KIND: Kind = Kind {
    id: "quadrant",
    name: "Quadrant",
    keys: Some("sq"),
    rank: 50,
    glyph: &[Stroke::Loop(&[[0, -8], [8, 0], [0, 8], [-8, 0]])],
    find,
};

fn find(look: &Look<'_>, found: &mut Found) {
    for (i, item) in look.near() {
        for quarter in item.shape().quadrants(&[look.turn()]) {
            found.add(&quarter, Class::Point, &[i], &[]);
        }
    }
}
