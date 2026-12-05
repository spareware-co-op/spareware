//! The question a page asks as the pointer moves ([`Ask`]), put to a view's items ([`Scene`]), and
//! its answer: every snap within reach, best first ([`Snap`]).
//!
//! **How the answer is found.** The items whose box comes within reach of the pointer are found
//! first (a segment's box, a circle's or an arc's circle's box, grown by the reach); every kind
//! the question switches on is asked for its points on them, in the order of [`crate::KINDS`];
//! each point, already the nearest grid step, is kept if it is within reach (its distance from the
//! pointer, worked out in whole numbers, not above the reach) and within the kernel's limit. One
//! kind's points at one place are one snap, on every item and tracking line that gave it.
//!
//! **Ranking.** Every particular point ([`Class::Point`]) comes before every point along a curve
//! ([`Class::Along`]): a corner within reach wins over the wall's nearest point, wherever the
//! pointer is. Then the nearer to the pointer; then the kinds' order; then the point (x, then y)
//! and the items and tracking lines it is on, so the answer is the same on every machine and run.
//! The page draws the first and can step through the rest (Tab).

use crate::SnapError;
use crate::geom::{Curve, P};
use crate::item::{Item, Track, steps};
use crate::kind::{Class, Found, Look};
use crate::kinds::KINDS;
use construct_grids::{LIMIT, Point};
use construct_params::Length;
use std::collections::{BTreeMap, BTreeSet};

/// A view's items, checked, with their boxes: made once for a view, then asked as the pointer
/// moves.
#[derive(Clone, Debug)]
pub struct Scene {
    items: Vec<Item>,
    bounds: Vec<Option<[i64; 4]>>,
}

/// What the page asks as the pointer moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// Where the pointer is, in the view's plane.
    pub pointer: Point,
    /// How far from the pointer a snap may be: the page's pick distance on screen, as a length at
    /// the view's zoom. Above zero.
    pub reach: Length,
    /// The last point picked while drawing, which the perpendicular and tangent snaps draw from.
    pub from: Option<Point>,
    /// The tracking lines the page shows.
    pub tracks: Vec<Track>,
    /// The kinds switched on, by [`crate::Kind::id`]: the person's settings, or the one kind a key
    /// override asked for. A name that is no kind is refused.
    pub kinds: Vec<String>,
}

impl Ask {
    /// A question at `pointer` within `reach`, with every kind switched on, no last point and no
    /// tracking lines.
    #[must_use]
    pub fn new(pointer: Point, reach: Length) -> Self {
        Self {
            pointer,
            reach,
            from: None,
            tracks: Vec::new(),
            kinds: KINDS.iter().map(|kind| kind.id.to_owned()).collect(),
        }
    }
}

/// A snap: a point of the grid near the pointer, of one kind, and what it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snap {
    /// Its kind's [`crate::Kind::id`].
    pub kind: &'static str,
    /// Its kind's name, as the page shows it.
    pub name: &'static str,
    /// The point: the nearest grid step to the true point (a half rounding up), worked out exactly;
    /// an arc's middle within half a step and 2^-60 of a step (`kinds/middle.rs`).
    pub point: Point,
    /// How it was found.
    pub class: Class,
    /// The items it is on, by their place in the scene, rising.
    pub items: Vec<usize>,
    /// The tracking lines it is on, by their place in the question, rising.
    pub tracks: Vec<usize>,
}

/// Whether a box comes within `reach` of `pointer`. The box and the pointer are within the
/// kernel's limit and the reach not past it, so nothing saturates.
fn within_box(bounds: Option<&[i64; 4]>, pointer: P, reach: i64) -> bool {
    let Some(&[x0, y0, x1, y1]) = bounds else {
        return false;
    };
    let [x, y] = pointer;
    x >= x0.saturating_sub(reach)
        && x <= x1.saturating_add(reach)
        && y >= y0.saturating_sub(reach)
        && y <= y1.saturating_add(reach)
}

/// The square of the distance between two points, in 128 bits: each part is under 2^64 in size, so
/// each square is under 2^128 and their sum is checked.
fn distance2(a: P, b: P) -> Option<u128> {
    let [ax, ay] = a;
    let [bx, by] = b;
    let dx = i128::from(ax).checked_sub(i128::from(bx))?.unsigned_abs();
    let dy = i128::from(ay).checked_sub(i128::from(by))?.unsigned_abs();
    dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)
}

/// A snap as it is ranked: its class, the square of its distance from the pointer, its kind's
/// place in the list, its point, its items and its tracking lines.
type Ranked = (Class, u128, usize, P, Vec<usize>, Vec<usize>);

/// What one kind found at one place, before ranking.
struct Merged {
    class: Class,
    /// The square of its distance from the pointer.
    d2: u128,
    items: BTreeSet<usize>,
    tracks: BTreeSet<usize>,
}

impl Scene {
    /// A view's items.
    #[must_use]
    pub fn new(items: Vec<Item>) -> Self {
        let bounds = items.iter().map(|item| item.curve().bounds()).collect();
        Self { items, bounds }
    }

    /// Its items, as given.
    #[must_use]
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Every snap within reach of the pointer, best first (the module's header).
    ///
    /// # Errors
    ///
    /// [`SnapError::OutOfRange`] for a pointer or a last point past the kernel's limit;
    /// [`SnapError::NoReach`] for a reach not above zero or past the limit;
    /// [`SnapError::UnknownKind`] for a kind that is not one of [`crate::KINDS`].
    pub fn find(&self, ask: &Ask) -> Result<Vec<Snap>, SnapError> {
        let pointer = steps(ask.pointer)?;
        let reach = ask.reach.steps();
        if reach <= 0 || reach > LIMIT.steps() {
            return Err(SnapError::NoReach);
        }
        let from = ask.from.map(steps).transpose()?;
        let mut on = BTreeSet::new();
        for name in &ask.kinds {
            let place = KINDS
                .iter()
                .position(|kind| kind.id == name)
                .ok_or_else(|| SnapError::UnknownKind(name.clone()))?;
            on.insert(place);
        }
        let near: Vec<usize> = (0..self.items.len())
            .filter(|&i| within_box(self.bounds.get(i).and_then(Option::as_ref), pointer, reach))
            .collect();
        let tracks: Vec<Curve> = ask.tracks.iter().map(|track| *track.curve()).collect();
        let look = Look {
            items: &self.items,
            bounds: &self.bounds,
            near: &near,
            pointer,
            reach,
            from,
            tracks: &tracks,
        };
        let limit = LIMIT.steps().unsigned_abs();
        // The reach is at most the limit, 2^40 - 1, so its square fits.
        let reach2 = u128::from(reach.unsigned_abs())
            .checked_mul(u128::from(reach.unsigned_abs()))
            .ok_or(SnapError::NoReach)?;
        let mut merged: BTreeMap<(usize, P), Merged> = BTreeMap::new();
        for place in on {
            let Some(kind) = KINDS.get(place) else {
                continue;
            };
            let mut found = Found::default();
            (kind.find)(&look, &mut found);
            for candidate in found.found {
                let [x, y] = candidate.point;
                if x.unsigned_abs() > limit || y.unsigned_abs() > limit {
                    continue;
                }
                // Both points are within the limit, so the distance's square fits.
                let Some(d2) = distance2(candidate.point, pointer) else {
                    continue;
                };
                if d2 > reach2 {
                    continue;
                }
                let entry = merged
                    .entry((place, candidate.point))
                    .or_insert_with(|| Merged {
                        class: candidate.class,
                        d2,
                        items: BTreeSet::new(),
                        tracks: BTreeSet::new(),
                    });
                entry.class = entry.class.min(candidate.class);
                entry.items.extend(candidate.items);
                entry.tracks.extend(candidate.tracks);
            }
        }
        let mut ranked: Vec<Ranked> = merged
            .into_iter()
            .map(|((place, point), m)| {
                (
                    m.class,
                    m.d2,
                    place,
                    point,
                    m.items.into_iter().collect(),
                    m.tracks.into_iter().collect(),
                )
            })
            .collect();
        ranked.sort();
        Ok(ranked
            .into_iter()
            .filter_map(|(class, _, place, [x, y], items, tracks)| {
                let kind = KINDS.get(place)?;
                Some(Snap {
                    kind: kind.id,
                    name: kind.name,
                    point: Point::new(Length::from_steps(x), Length::from_steps(y)),
                    class,
                    items,
                    tracks,
                })
            })
            .collect())
    }

    /// The best snap within reach of the pointer, if there is one.
    ///
    /// # Errors
    ///
    /// As [`Scene::find`].
    pub fn best(&self, ask: &Ask) -> Result<Option<Snap>, SnapError> {
        Ok(self.find(ask)?.into_iter().next())
    }
}

#[cfg(test)]
mod tests {
    use super::within_box;

    #[test]
    fn a_box_is_within_reach_up_to_the_reach_on_each_side_and_no_further() {
        let bounds = [10, 20, 30, 40];
        assert!(within_box(Some(&bounds), [20, 30], 0));
        for (inside, outside) in [
            ([7, 30], [6, 30]),
            ([33, 30], [34, 30]),
            ([20, 17], [20, 16]),
            ([20, 43], [20, 44]),
        ] {
            assert!(within_box(Some(&bounds), inside, 3), "{inside:?}");
            assert!(!within_box(Some(&bounds), outside, 3), "{outside:?}");
        }
        // A curve with no box (a tracking line's) is never near by its box.
        assert!(!within_box(None, [20, 30], 3));
    }
}
