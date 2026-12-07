//! The question a page asks as the pointer moves ([`Ask`]), put to a view's items ([`Scene`]), and
//! its answer: one snap for each place within reach, best first ([`Snap`]).
//!
//! **How the answer is found.** The items within reach of the pointer are found first (a shape's
//! box, its stored ends included, grown by the reach; a whole line, which has no box, when it
//! passes within reach and a step, for the rounding), leaving out the items of links switched
//! off; every kind the question switches on is asked for its points, in the order
//! of their ranks; each point, already the nearest grid step, is kept if it is within the kernel's
//! limit and within reach (its distance from the pointer, worked out in whole numbers, not above
//! the reach; for a point brought within reach by another, such as a centre by its circle under
//! the pointer, or a point stepped along a curve by where it was found, that other's distance).
//!
//! **One snap a place.** Every kind's points at one place are one snap: named by the kind that
//! ranks first there (its class, then its rank), with the others listed after it ([`Snap::also`]),
//! on every item and tracking line that gave it. A wall's corner is one snap, an endpoint that is
//! also an intersection and a nearest point, so Tab steps from place to place, not from name to
//! name.
//!
//! **Ranking.** Every particular point ([`Class::Point`]) comes before every point along a curve
//! ([`Class::Along`]): a corner within reach wins over the wall's nearest point, wherever the
//! pointer is. Within a class, the hovered element's snaps come first ([`Ask::hovered`]); then the
//! points found where they are, before those offered through another (a centre through its circle
//! under the pointer, [`crate::Found::add_by`]), so a corner within reach comes before a centre far
//! off; then the nearer to the pointer (by the point that brought it within reach), in whole
//! pixels when the question says how long one is ([`Ask::pixel`]), so two points the pointer cannot
//! tell apart, such as a wall's end a grid step from an apparent crossing, rank by their kinds;
//! then the naming kind's rank; then the point (x, then y), so the answer is the same on every
//! machine and run. The page draws the first and steps through the rest (Tab).

use crate::SnapError;
use crate::item::{Item, Track};
use crate::kind::{Class, Found, Kind, Kinds, Look};
use crate::shape::{Carrier, P, in_limit, line_near, point, steps};
use construct_grids::{LIMIT, Point};
use construct_params::{Angle, Length};
use std::collections::{BTreeMap, BTreeSet};

/// A view's items, checked, with their boxes: made once for a view, then asked as the pointer
/// moves.
#[derive(Clone, Debug)]
pub struct Scene {
    items: Vec<Item>,
}

/// What the page asks as the pointer moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// Where the pointer is, in the view's plane.
    pub pointer: Point,
    /// How far from the pointer a snap may be: the page's pick distance on screen, as a length at
    /// the view's zoom. Above zero.
    pub reach: Length,
    /// One screen pixel, as a length at the view's zoom, when the page says: distances to the
    /// pointer are then compared in whole pixels (the floor of each distance over it), so points
    /// closer together than the pointer can tell rank by their kinds. None compares them exactly.
    pub pixel: Option<Length>,
    /// The last point picked while drawing, which the perpendicular, tangent and parallel snaps
    /// draw from and points along curves are stepped from.
    pub from: Option<Point>,
    /// The first point of the chain being drawn, which the close snap returns to.
    pub first: Option<Point>,
    /// The tracking lines the page shows.
    pub tracks: Vec<Track>,
    /// The items a person has paused on, by their place in the scene: the parallel snap draws
    /// lines parallel to the straight ones through the last point.
    pub paused: Vec<usize>,
    /// The element under the pointer ([`crate::Item::of_element`]): its snaps come first.
    pub hovered: Option<String>,
    /// The view's turn from the model's x axis: its across and up, along which quadrants are found
    /// as well as along each circle's own frame.
    pub turn: Angle,
    /// The length increment points along curves step by from the last point
    /// ([`crate::Look::stepped`]): the one the page uses at this zoom
    /// ([`crate::Increments::length`]); none to leave them where they are found.
    pub increment: Option<Length>,
    /// The linked models whose items are not looked at.
    pub links_off: Vec<String>,
    /// The kinds switched on, by [`crate::Kind::id`]: the person's settings, or the one kind a key
    /// override asked for. A name that is no kind is refused.
    pub kinds: Vec<String>,
}

impl Ask {
    /// A question at `pointer` within `reach`, with every kind built in switched on, nothing drawn
    /// yet, no tracking lines, nothing hovered or paused on, an unturned view, no stepping, and
    /// every link's snaps on.
    #[must_use]
    pub fn new(pointer: Point, reach: Length) -> Self {
        Self {
            pointer,
            reach,
            pixel: None,
            from: None,
            first: None,
            tracks: Vec::new(),
            paused: Vec::new(),
            hovered: None,
            turn: Angle::from_units(0),
            increment: None,
            links_off: Vec::new(),
            kinds: Kinds::built_in()
                .list()
                .iter()
                .map(|kind| kind.id.to_owned())
                .collect(),
        }
    }
}

/// A snap: a point of the grid near the pointer, the kinds that found it, and what it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snap {
    /// The [`crate::Kind::id`] of the kind that names it: the first there by class, then rank.
    pub kind: &'static str,
    /// That kind's name, as the page shows it.
    pub name: &'static str,
    /// The other kinds that found this place, in the same order.
    pub also: Vec<&'static str>,
    /// The point: the nearest grid step to the true point (a half rounding up), worked out exactly;
    /// an arc's middle, and a point turned by an angle that is not a whole quarter turn, within half
    /// a step and a bound proved in construct-dimensions' `trig`.
    pub point: Point,
    /// How the naming kind found it.
    pub class: Class,
    /// The items it is on, by their place in the scene, rising.
    pub items: Vec<usize>,
    /// The tracking lines it is on, by their place in the question, rising.
    pub tracks: Vec<usize>,
    /// The linked models of the items it is on, each once, in order.
    pub links: Vec<String>,
    /// Whether it is on the hovered element.
    pub hovered: bool,
}

/// Whether an item comes within `reach` of `pointer`: its box (whose corners are whole steps, so a
/// point in it rounds to a step in it), or the whole line of a shape with none, within the reach
/// and a step.
fn within_reach(item: &Item, pointer: P, reach: i64) -> bool {
    match (item.bounds(), item.shape().carrier()) {
        (Some(bounds), _) => within_box(bounds, pointer, reach),
        (None, Some(Carrier::Line { through, direction })) => {
            line_near(through, direction, pointer, reach)
        }
        (None, Some(Carrier::Circle { .. }) | None) => false,
    }
}

/// Whether a box comes within `reach` of `pointer`. The box and the pointer are within the
/// kernel's limit and the reach not past it, so nothing saturates.
fn within_box([x0, y0, x1, y1]: [i64; 4], pointer: P, reach: i64) -> bool {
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

/// What the kinds found at one place, before ranking.
#[derive(Default)]
struct Place {
    /// Each kind there: its class, its rank, its id and its name.
    kinds: Vec<(Class, u16, &'static str, &'static str)>,
    /// How it was reached at best: whether only through another point, and the square of the
    /// least distance from the pointer (a place found where it is counts that way first).
    reached: (bool, u128),
    items: BTreeSet<usize>,
    tracks: BTreeSet<usize>,
}

/// Every point the kinds asked find within reach and within the kernel's limit, a place at a
/// time: the kinds there with their classes, how it was reached at best, and the items and
/// tracking lines it is on.
fn gather<'a>(
    look: &Look<'_>,
    kinds: impl Iterator<Item = &'a Kind>,
    reach2: u128,
) -> BTreeMap<P, Place> {
    let mut places: BTreeMap<P, Place> = BTreeMap::new();
    for kind in kinds {
        let mut found = Found::default();
        (kind.find)(look, &mut found);
        for candidate in found.found {
            if !in_limit(candidate.point) {
                continue;
            }
            // Both points are within 64 bits, so the distance's square fits.
            let Some(d2) = distance2(candidate.by.unwrap_or(candidate.point), look.pointer) else {
                continue;
            };
            if d2 > reach2 {
                continue;
            }
            let reached = (candidate.through, d2);
            let place = places.entry(candidate.point).or_insert_with(|| Place {
                reached,
                ..Place::default()
            });
            place.reached = place.reached.min(reached);
            match place.kinds.iter_mut().find(|(_, _, id, _)| *id == kind.id) {
                Some(entry) => entry.0 = entry.0.min(candidate.class),
                None => place
                    .kinds
                    .push((candidate.class, kind.rank, kind.id, kind.name)),
            }
            place.items.extend(candidate.items);
            place.tracks.extend(candidate.tracks);
        }
    }
    places
}

impl Scene {
    /// A view's items.
    #[must_use]
    pub fn new(items: Vec<Item>) -> Self {
        Self { items }
    }

    /// Its items, as given.
    #[must_use]
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Every snap within reach of the pointer by the kinds built in, best first (the module's
    /// header).
    ///
    /// # Errors
    ///
    /// As [`Scene::find_among`].
    pub fn find(&self, ask: &Ask) -> Result<Vec<Snap>, SnapError> {
        self.find_among(ask, &Kinds::built_in())
    }

    /// Every snap within reach of the pointer by the kinds of `kinds` the question switches on,
    /// best first (the module's header).
    ///
    /// # Errors
    ///
    /// [`SnapError::OutOfRange`] for a pointer, a last point or a first point past the kernel's
    /// limit; [`SnapError::NoReach`] for a reach not above zero or past the limit, or an increment
    /// not above zero or past it; [`SnapError::UnknownKind`] for a kind that is not one of
    /// `kinds`; [`SnapError::NoItem`] for a paused item that is not in the scene.
    pub fn find_among(&self, ask: &Ask, kinds: &Kinds) -> Result<Vec<Snap>, SnapError> {
        let pointer = steps(ask.pointer)?;
        let reach = ask.reach.steps();
        if reach <= 0 || reach > LIMIT.steps() {
            return Err(SnapError::NoReach);
        }
        let increment = ask.increment.map(Length::steps);
        if increment.is_some_and(|inc| inc <= 0 || inc > LIMIT.steps()) {
            return Err(SnapError::NoReach);
        }
        let from = ask.from.map(steps).transpose()?;
        let first = ask.first.map(steps).transpose()?;
        if let Some(&missing) = ask.paused.iter().find(|&&i| i >= self.items.len()) {
            return Err(SnapError::NoItem(missing));
        }
        let mut on_kinds = BTreeSet::new();
        for name in &ask.kinds {
            let place = kinds
                .list()
                .iter()
                .position(|kind| kind.id == name)
                .ok_or_else(|| SnapError::UnknownKind(name.clone()))?;
            on_kinds.insert(place);
        }
        let on: Vec<usize> = (0..self.items.len())
            .filter(|&i| {
                self.items.get(i).is_some_and(|item| {
                    item.link()
                        .is_none_or(|link| !ask.links_off.iter().any(|off| off == link))
                })
            })
            .collect();
        let near: Vec<usize> = on
            .iter()
            .copied()
            .filter(|&i| {
                self.items
                    .get(i)
                    .is_some_and(|item| within_reach(item, pointer, reach))
            })
            .collect();
        let paused: Vec<usize> = ask
            .paused
            .iter()
            .copied()
            .filter(|i| on.contains(i))
            .collect();
        let look = Look {
            items: &self.items,
            on: &on,
            near: &near,
            pointer,
            reach,
            from,
            first,
            turn: ask.turn.units(),
            tracks: &ask.tracks,
            paused: &paused,
            increment,
        };
        // The reach is at most the limit, 2^40 - 1, so its square fits.
        let reach2 = u128::from(reach.unsigned_abs())
            .checked_mul(u128::from(reach.unsigned_abs()))
            .ok_or(SnapError::NoReach)?;
        let asked = on_kinds.into_iter().filter_map(|i| kinds.list().get(i));
        let places = gather(&look, asked, reach2);
        Ok(self.ranked(ask, places))
    }

    /// One snap for each place, best first (the module's header).
    fn ranked(&self, ask: &Ask, places: BTreeMap<P, Place>) -> Vec<Snap> {
        // A distance as it is compared: in whole pixels when the question gives one (the floor of
        // the distance over it; a pixel of no length counts as one step), else its exact square.
        let pixel = ask
            .pixel
            .map(|length| u128::from(length.steps().unsigned_abs()).max(1));
        let compared = |(by, d2): (bool, u128)| {
            (
                by,
                pixel.map_or(d2, |px| d2.isqrt().checked_div(px).unwrap_or(d2)),
            )
        };
        let mut snaps: Vec<((bool, u128), u16, P, Snap)> = places
            .into_iter()
            .filter_map(|(at, mut place)| {
                place.kinds.sort_unstable();
                let mut kinds = place.kinds.into_iter();
                let (class, rank, kind, name) = kinds.next()?;
                let items: Vec<usize> = place.items.into_iter().collect();
                let on_items = || items.iter().filter_map(|&i| self.items.get(i));
                let hovered = ask
                    .hovered
                    .as_deref()
                    .is_some_and(|element| on_items().any(|item| item.element() == Some(element)));
                let links: BTreeSet<String> = on_items()
                    .filter_map(|item| item.link().map(str::to_owned))
                    .collect();
                Some((
                    compared(place.reached),
                    rank,
                    at,
                    Snap {
                        kind,
                        name,
                        also: kinds.map(|(_, _, id, _)| id).collect(),
                        point: point(at),
                        class,
                        items,
                        tracks: place.tracks.into_iter().collect(),
                        links: links.into_iter().collect(),
                        hovered,
                    },
                ))
            })
            .collect();
        snaps.sort_by(|(ad, ar, at_a, a), (bd, br, at_b, b)| {
            (a.class, !a.hovered, ad, ar, at_a).cmp(&(b.class, !b.hovered, bd, br, at_b))
        });
        snaps.into_iter().map(|(_, _, _, snap)| snap).collect()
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
    #![allow(
        clippy::unwrap_used,
        reason = "test code; the rules are for the crate's own code"
    )]

    use super::{within_box, within_reach};
    use crate::item::{Item, Of};
    use crate::shapes::{Circle, Line};
    use construct_grids::Point;
    use construct_params::Length;

    #[test]
    fn a_box_is_within_reach_up_to_the_reach_on_each_side_and_no_further() {
        let bounds = [10, 20, 30, 40];
        assert!(within_box(bounds, [20, 30], 0));
        for (inside, outside) in [
            ([7, 30], [6, 30]),
            ([33, 30], [34, 30]),
            ([20, 17], [20, 16]),
            ([20, 43], [20, 44]),
        ] {
            assert!(within_box(bounds, inside, 3), "{inside:?}");
            assert!(!within_box(bounds, outside, 3), "{outside:?}");
        }
    }

    #[test]
    fn a_whole_line_is_within_reach_where_it_passes_within_it() {
        let at = |x, y| Point::new(Length::from_steps(x), Length::from_steps(y));
        // The line x = y: (0, 4) is 2.83 steps from it, within a reach of 2 and the step for the
        // rounding, not of 1.
        let line = Item::new(Of::GRID, Line::new(at(0, 0), [1, 1]).unwrap());
        assert!(within_reach(&line, [0, 4], 2));
        assert!(!within_reach(&line, [0, 4], 1));
        assert!(within_reach(&line, [9_000, 9_000], 0));
        // A circle's box, its centre to its edge grown by the reach.
        let circle = Item::new(
            Of::ELEMENT,
            Circle::new(at(0, 0), Length::from_steps(10)).unwrap(),
        );
        assert!(within_reach(&circle, [13, 0], 3));
        assert!(!within_reach(&circle, [14, 0], 3));
    }
}
