//! What the nearest, grid, level and reference-plane snaps share: the point of each item of one
//! sort, within reach, nearest the pointer ([`crate::geom::nearest`]: a segment's foot or nearer
//! end, a circle's point towards the pointer, an arc's when it is on the arc, otherwise its nearer
//! end). A point item has no point along it; the point snap finds it.

use crate::geom;
use crate::item::Of;
use crate::kind::{Class, Found, Look};

/// The point nearest the pointer of each item within reach that is part of `of`.
pub(super) fn find(look: &Look<'_>, found: &mut Found, of: Of) {
    for (i, sort, curve) in look.near() {
        if sort != of {
            continue;
        }
        if let Some(point) = geom::nearest(curve, look.pointer) {
            found.add(&point, Class::Along, &[i], &[]);
        }
    }
}
