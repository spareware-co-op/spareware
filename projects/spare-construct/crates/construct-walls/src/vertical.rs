//! A wall type's vertical structure (job 28.35, piece A260): its section cut into regions, each
//! owned by one layer, so that a layer can change up the wall's height, as the other program's
//! Edit Assembly makes it in its section preview with Split Region, Merge Regions and Assign
//! Layers (read in its 2027 on 12 Dec 2026 by its programming interface; construct-standard
//! 02-walls, "Vertical structure").
//!
//! A region is a rectangle of the section: across the wall from its exterior face (`across`, two
//! depths) and up it (`up`, two [`Rise`]s). A rise is measured up from the wall's base or down
//! from its top: the other program keeps a boundary drawn below the cut-off height (half the
//! type's Sample Height) at its distance from the base, and one drawn above it at its distance
//! from the top, whatever the wall's height (walls 3000, 3048, 3100, 6096 and 8000 high each kept
//! a split at 1000 from the base and one at 1096 from the top). A wall no taller than the farthest
//! rise from its base and the farthest from its top added is refused in its words ("Wall is
//! shorter than minimum height allowed by its type. It is 2000 and must be at least 2096."; a wall
//! 2096 high was refused too), [`WallError::ShorterThanType`].
//!
//! The regions tile the section, and four rules hold, each read on its programming interface's
//! check of a structure (12 Dec):
//! 1. a region is owned by its own layer or by one on its exterior side, never one on its interior
//!    side (the exterior finish's lower part given to the substrate: refused);
//! 2. at every height the owners run in order from the exterior face to the interior face (the
//!    structure's 0..1000 and the substrate's 0..500 both given to the finish: refused);
//! 3. every layer with a thickness keeps a region (a layer's only region given away: refused);
//! 4. every layer with a thickness is somewhere exactly its own width (the structure split up its
//!    whole height and its outer 100 given to the substrate: refused).
//!
//! A membrane has no region: it is 0 thick. A region touching the wall's top or base may extend
//! past it by the wall's Top or Base Extension Distance (piece A252; one region at a time here, as
//! the other program unlocks each region's edge). A type whose regions are its layers, one each
//! from base to top, is the plain type and is stored with none
//! ([`crate::Assembly::with_regions`]).

use crate::error::WallError;
use crate::layer::{Extends, Layer};
use crate::length::{ZERO, sum};
use construct_params::Length;
use std::cmp::Ordering;

/// The Sample Height of a new type: the other program's on a new metric type (read 11 Dec 2026 in
/// its Edit Assembly, 6000.0).
pub const SAMPLE: Length = Length::from_mm(6000);

/// The cut-off height of a new type: half its Sample Height ([`crate::Assembly::cutoff`]).
pub const CUTOFF: Length = Length::from_mm(3000);

/// Half a Sample Height, the cut-off height a type takes when its layers are set anew: down to the
/// length grid's step (1/6400 mm) where the half falls between two. It only sorts boundaries, each
/// on a step, so no boundary sorts otherwise than by the exact half.
#[must_use]
pub fn half(sample: Length) -> Length {
    Length::from_steps(sample.steps().div_euclid(2))
}

/// The farthest a boundary of `regions` is kept from the wall's top: 0 for none.
pub(crate) fn farthest_from_top(regions: &[Region]) -> Length {
    regions
        .iter()
        .flat_map(|region| region.up)
        .filter(|rise| rise.from == Edge::Top)
        .map(|rise| rise.by)
        .max()
        .unwrap_or(ZERO)
}

/// Whether the cut-off height `cutoff` sorts every boundary of `regions` as it is kept, drawn at
/// `sample`: each kept from the base below it, each kept from the top at it or above. The wall's
/// own base and top are no boundary.
pub(crate) fn sorted_by(regions: &[Region], sample: Length, cutoff: Length) -> bool {
    regions
        .iter()
        .flat_map(|region| region.up)
        .filter(|rise| rise.by > ZERO)
        .all(|rise| match rise.from {
            Edge::Base => rise.by < cutoff,
            Edge::Top => sample.checked_sub(rise.by).is_some_and(|at| at >= cutoff),
        })
}

/// Which edge of a wall a [`Rise`] is measured from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
    /// Up from the wall's base.
    Base,
    /// Down from the wall's top.
    Top,
}

/// A height up a wall: `by` up from its base or down from its top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rise {
    /// Which edge it is measured from.
    pub from: Edge,
    /// How far from that edge: never below 0.
    pub by: Length,
}

impl Rise {
    /// The wall's base.
    pub const BASE: Self = Self {
        from: Edge::Base,
        by: ZERO,
    };
    /// The wall's top.
    pub const TOP: Self = Self {
        from: Edge::Top,
        by: ZERO,
    };

    /// How far up from the base it is in a wall `height` tall; `None` if that does not fit.
    #[must_use]
    pub fn at(self, height: Length) -> Option<Length> {
        match self.from {
            Edge::Base => Some(self.by),
            Edge::Top => height.checked_sub(self.by),
        }
    }

    /// Its order up every wall its type allows: each rise from the base below each from the top.
    #[must_use]
    pub fn order(self, other: Self) -> Ordering {
        match (self.from, other.from) {
            (Edge::Base, Edge::Base) => self.by.cmp(&other.by),
            (Edge::Top, Edge::Top) => other.by.cmp(&self.by),
            (Edge::Base, Edge::Top) => Ordering::Less,
            (Edge::Top, Edge::Base) => Ordering::Greater,
        }
    }
}

/// One region of a wall type's section, owned by one layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Region {
    /// The owning layer's index from the exterior face.
    pub layer: usize,
    /// Its depths from the exterior face, the nearer first.
    pub across: [Length; 2],
    /// Its bottom and its top.
    pub up: [Rise; 2],
    /// Where it runs past the wall's top or base by the wall's Top and Base Extension Distance:
    /// only at an edge it touches.
    pub extends: Extends,
}

/// One region of a wall of a given height ([`crate::Assembly::pieces`]): its layer, its depths
/// from the exterior face, how high its bottom and its top are up from the wall's base, and where
/// it extends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// The owning layer's index from the exterior face.
    pub layer: usize,
    /// Its depths from the exterior face, the nearer first.
    pub across: [Length; 2],
    /// Its bottom and its top, up from the wall's base, before any extension.
    pub up: [Length; 2],
    /// Where it runs past the wall's top or base.
    pub extends: Extends,
}

/// How tall a wall of these regions must be, at least and not equal: the farthest rise from the
/// base and the farthest from the top, added. 0 for none.
pub(crate) fn least(regions: &[Region]) -> Option<Length> {
    let mut base = ZERO;
    let mut top = ZERO;
    for rise in regions.iter().flat_map(|region| region.up) {
        match rise.from {
            Edge::Base => base = base.max(rise.by),
            Edge::Top => top = top.max(rise.by),
        }
    }
    sum(base, top)
}

/// A refusal of the regions as a broken rule, naming `layer`.
fn broken(layer: usize, rule: &'static str) -> WallError {
    WallError::BadRegions { layer, rule }
}

/// Checks `regions` against the layers `layers` (with their face depths `depths`, `n + 1` of them)
/// by this module's rules, in a wall just taller than the least its rises allow (the order of the
/// rises, and so the shape, is the same in every wall the type allows).
///
/// # Errors
/// [`WallError::BadRegions`] naming the layer and the rule; [`WallError::NoSuchLayer`] for a
/// region of a layer the type does not have; [`WallError::TooThick`] when the rises do not fit.
pub(crate) fn check(
    layers: &[Layer],
    depths: &[Length],
    regions: &[Region],
) -> Result<(), WallError> {
    let total = depths.last().copied().unwrap_or(ZERO);
    let tall = least(regions)
        .and_then(|least| sum(least, Length::from_steps(1)))
        .ok_or(WallError::TooThick { layer: 0 })?;
    let mut boxes = Vec::with_capacity(regions.len());
    for region in regions {
        let at = region.layer;
        let layer = layers.get(at).ok_or(WallError::NoSuchLayer {
            layer: at,
            layers: layers.len(),
        })?;
        if layer.thickness == ZERO {
            return Err(broken(at, "a membrane is 0 thick and has no region"));
        }
        let [near, far] = region.across;
        let face = depths.get(at).copied().unwrap_or(ZERO);
        if near < face {
            return Err(broken(
                at,
                "a region is owned by its own layer or one on its exterior side, never one on its interior side",
            ));
        }
        if near >= far || far > total {
            return Err(broken(
                at,
                "a region lies inside the wall, wider than nothing",
            ));
        }
        if region.up.iter().any(|rise| rise.by < ZERO) {
            return Err(broken(at, "a region's rise is below 0"));
        }
        let [bottom, top] = region.up;
        let (Some(low), Some(high)) = (bottom.at(tall), top.at(tall)) else {
            return Err(WallError::TooThick { layer: at });
        };
        if low >= high {
            return Err(broken(
                at,
                "a region's bottom is below its top in every wall",
            ));
        }
        if region.extends.top() && top != Rise::TOP {
            return Err(broken(
                at,
                "only a region at the wall's top extends past it",
            ));
        }
        if region.extends.bottom() && bottom != Rise::BASE {
            return Err(broken(
                at,
                "only a region at the wall's base extends below it",
            ));
        }
        boxes.push((at, [near, far], [low, high]));
    }
    tiles(&boxes, total, tall)?;
    in_order(layers, depths, &boxes)
}

/// The cuts across and up that the boxes' edges make, each once, in order.
fn cuts(boxes: &[(usize, [Length; 2], [Length; 2])], index: usize) -> Vec<Length> {
    let mut out: Vec<Length> = boxes
        .iter()
        .flat_map(|(_, across, up)| if index == 0 { *across } else { *up })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The owner of the cell from `u` to the next cut across and `v` to the next cut up: the one box
/// holding it, or `None` for none or more than one.
fn owner(boxes: &[(usize, [Length; 2], [Length; 2])], u: Length, v: Length) -> Option<usize> {
    let mut found = None;
    for &(at, [near, far], [low, high]) in boxes {
        if near <= u && u < far && low <= v && v < high {
            if found.is_some() {
                return None;
            }
            found = Some(at);
        }
    }
    found
}

/// Whether the boxes tile the section, `total` deep and `tall` high, once and wholly.
fn tiles(
    boxes: &[(usize, [Length; 2], [Length; 2])],
    total: Length,
    tall: Length,
) -> Result<(), WallError> {
    let across = cuts(boxes, 0);
    let up = cuts(boxes, 1);
    let whole = across.first() == Some(&ZERO)
        && across.last() == Some(&total)
        && up.first() == Some(&ZERO)
        && up.last() == Some(&tall);
    let first = boxes.first().map_or(0, |b| b.0);
    if !whole {
        return Err(broken(first, "the regions cover the whole section"));
    }
    for &v in up.iter().take(up.len().saturating_sub(1)) {
        for &u in across.iter().take(across.len().saturating_sub(1)) {
            if owner(boxes, u, v).is_none() {
                return Err(broken(
                    first,
                    "the regions cover the whole section, each part once",
                ));
            }
        }
    }
    Ok(())
}

/// Rules 2, 3 and 4 of the module's header, slice by slice up the section.
fn in_order(
    layers: &[Layer],
    depths: &[Length],
    boxes: &[(usize, [Length; 2], [Length; 2])],
) -> Result<(), WallError> {
    let across = cuts(boxes, 0);
    let up = cuts(boxes, 1);
    let mut exact = vec![false; layers.len()];
    for &v in up.iter().take(up.len().saturating_sub(1)) {
        let mut last = 0;
        let mut spans: Vec<Option<[Length; 2]>> = vec![None; layers.len()];
        for pair in across.windows(2) {
            let (Some(&u), Some(&next)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            let at = owner(boxes, u, v).unwrap_or(last);
            if at < last {
                return Err(broken(
                    at,
                    "at every height the layers run in order from the exterior face to the interior face",
                ));
            }
            last = at;
            if let Some(span) = spans.get_mut(at) {
                *span = Some(match *span {
                    Some([from, _]) => [from, next],
                    None => [u, next],
                });
            }
        }
        for (at, span) in spans.iter().enumerate() {
            let own = (
                depths.get(at).copied(),
                depths.get(at.saturating_add(1)).copied(),
            );
            if let (Some([from, to]), (Some(face), Some(back))) = (span, own)
                && *from == face
                && *to == back
                && let Some(flag) = exact.get_mut(at)
            {
                *flag = true;
            }
        }
    }
    // Every unused layer is named before any layer that is never its own thickness, as the
    // other program's check names the layer left with no region (read 12 Dec).
    let thick = || {
        layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.thickness != ZERO)
    };
    if let Some((at, _)) = thick().find(|(at, _)| !boxes.iter().any(|b| b.0 == *at)) {
        return Err(broken(at, "every layer keeps a region"));
    }
    if let Some((at, _)) = thick().find(|(at, _)| !exact.get(*at).copied().unwrap_or(false)) {
        return Err(broken(
            at,
            "every layer is somewhere exactly its own thickness",
        ));
    }
    Ok(())
}

/// Whether `regions` are the plain type's: one per layer with a thickness, owned by it, its own
/// thickness from the wall's base to its top.
pub(crate) fn plain(layers: &[Layer], depths: &[Length], regions: &[Region]) -> bool {
    let thick = layers.iter().filter(|l| l.thickness != ZERO).count();
    regions.len() == thick
        && regions.iter().all(|region| {
            let own = (
                depths.get(region.layer).copied(),
                depths.get(region.layer.saturating_add(1)).copied(),
            );
            matches!(own, (Some(face), Some(back)) if region.across == [face, back])
                && region.up == [Rise::BASE, Rise::TOP]
        })
}

/// `regions` in their one order: by layer, then up, then across.
pub(crate) fn sorted(mut regions: Vec<Region>) -> Vec<Region> {
    regions.sort_by(|a, b| {
        a.layer
            .cmp(&b.layer)
            .then_with(|| {
                let [a0, _] = a.up;
                let [b0, _] = b.up;
                a0.order(b0)
            })
            .then_with(|| a.across.cmp(&b.across))
    });
    regions
}
