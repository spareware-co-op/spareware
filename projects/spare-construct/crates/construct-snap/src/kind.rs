//! What a kind of snap is ([`Kind`]: its name, its keys, its rank, its glyph and the one function
//! that finds its points); what that function is given ([`Look`]) and hands back ([`Found`]); and
//! the set of kinds a question is put to ([`Kinds`]): the crate's own, and any a caller adds.
//!
//! A kind built in lives in its own file under `kinds/` as one constant [`Kind`] named `KIND`; the
//! build script lists the files ([`crate::KINDS`]). A caller (a pack) adds its own kinds to
//! [`Kinds::built_in`] with [`Kinds::with`], which refuses one whose name, keys or rank another
//! has. The page reads the kinds (names, keys and glyphs) and asks for the ones a person has
//! switched on, so a new kind needs nothing in the page.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "whole numbers of any size cannot overflow; fixed-width steps are checked methods"
)]

use crate::SnapError;
use crate::exact::{self, Exact, big};
use crate::item::{Item, Of, Track};
use crate::kinds::KINDS;
use crate::shape::{P, Shape, crossings, distance2};
use crate::shapes::Circle;
use num_bigint::BigInt;
use serde::Serialize;
use std::sync::OnceLock;

/// How a snap's point was found, which decides between two snaps within reach: every
/// [`Class::Point`] comes before every [`Class::Along`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Class {
    /// A particular point: an end, a middle, a centre, a quadrant, a crossing, a perpendicular's
    /// foot, a tangent's point, an insertion point, the first point of the chain.
    Point,
    /// The point of a curve nearest the pointer: wherever the pointer is along it.
    Along,
}

/// One stroke of a kind's glyph, drawn at the snap's point, in a box from -8 to 8 each way with y
/// up; the page scales it to the size it draws glyphs at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stroke {
    /// A line through these points, in order.
    Line(&'static [[i8; 2]]),
    /// A closed outline through these points.
    Loop(&'static [[i8; 2]]),
    /// A circle.
    Ring {
        /// Its centre.
        centre: [i8; 2],
        /// Its radius.
        radius: u8,
    },
}

/// The keys no kind may take, each kept for what an architect's hands already type it for: `so`
/// switches every snap off for the next pick, `ss` turns an override off, `s2` snaps midway
/// between two points picked, `sr` switches snapping to far-off elements, and `sg` snaps to the
/// points and lines of an element being edited.
pub const RESERVED_KEYS: &[&str] = &["so", "ss", "s2", "sr", "sg"];

/// A kind of snap.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    /// Its name in code and in the page's settings: lower case letters, digits and `-`, unique.
    pub id: &'static str,
    /// Its name as a person reads it beside the glyph.
    pub name: &'static str,
    /// The two letters that, typed while drawing, make it the only snap for the next pick: `s`
    /// and a letter, unique, none of [`RESERVED_KEYS`]; `None` for a kind with no keys of its
    /// own, which is switched on and off only in the settings.
    pub keys: Option<&'static str>,
    /// Where it comes among kinds when two snaps of one class are as near the pointer, and which
    /// names a place several kinds find: the lower first. Unique.
    pub rank: u16,
    /// What the page draws at its point.
    pub glyph: &'static [Stroke],
    /// Finds its points.
    pub find: fn(&Look<'_>, &mut Found),
}

/// Whether a kind's id, name, keys and glyph are as [`Kind`] says.
fn usable(kind: &Kind) -> Result<(), SnapError> {
    let id = kind.id;
    let id_ok = id.starts_with(|c: char| c.is_ascii_lowercase())
        && !id.ends_with('-')
        && !id.contains("--")
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !id_ok {
        return Err(SnapError::BadKind(format!(
            "{id:?} is not lower case letters, digits and single dashes"
        )));
    }
    if let Some(given) = kind.keys {
        let mut keys = given.chars();
        let keys_ok = keys.next() == Some('s')
            && keys.next().is_some_and(|c| c.is_ascii_lowercase())
            && keys.next().is_none();
        if !keys_ok || RESERVED_KEYS.contains(&given) {
            return Err(SnapError::BadKind(format!(
                "{id}'s keys {given:?} are not s and a letter, or are kept for another use"
            )));
        }
    }
    if kind.name.trim().is_empty() || kind.glyph.is_empty() {
        return Err(SnapError::BadKind(format!("{id} has no name or no glyph")));
    }
    Ok(())
}

/// The kinds a question can be put to, in the order of their ranks.
#[derive(Clone, Debug)]
pub struct Kinds {
    list: Vec<Kind>,
}

impl Kinds {
    /// No kinds: for a caller that offers only its own ([`Kinds::with`]).
    #[must_use]
    pub fn none() -> Self {
        Self { list: Vec::new() }
    }

    /// The crate's own kinds ([`crate::KINDS`]), in the order of their ranks. The crate's tests
    /// add each to [`Kinds::none`], so each is usable and no two share an id, keys or a rank.
    #[must_use]
    pub fn built_in() -> Self {
        static BUILT_IN: OnceLock<Kinds> = OnceLock::new();
        BUILT_IN
            .get_or_init(|| {
                let mut list = KINDS.to_vec();
                list.sort_by_key(|kind| kind.rank);
                Self { list }
            })
            .clone()
    }

    /// These kinds and `kind`, a caller's own.
    ///
    /// # Errors
    ///
    /// [`SnapError::BadKind`] for a kind whose id, keys, name or glyph are not as [`Kind`] says,
    /// or whose id, keys or rank one of these already has.
    pub fn with(mut self, kind: Kind) -> Result<Self, SnapError> {
        usable(&kind)?;
        if let Some(other) = self
            .list
            .iter()
            .find(|other| other.id == kind.id
                    || (kind.keys.is_some() && other.keys == kind.keys)
                    || other.rank == kind.rank)
        {
            return Err(SnapError::BadKind(format!(
                "{} has the id, keys or rank of {}",
                kind.id, other.id
            )));
        }
        // No two ranks are the same (refused above), so the search gives the place it goes.
        let (Ok(place) | Err(place)) = self
            .list
            .binary_search_by_key(&kind.rank, |other| other.rank);
        self.list.insert(place, kind);
        Ok(self)
    }

    /// The kinds, in the order of their ranks.
    #[must_use]
    pub fn list(&self) -> &[Kind] {
        &self.list
    }
}

impl Default for Kinds {
    fn default() -> Self {
        Self::built_in()
    }
}

/// What a kind is given to look at: the view's items (those near the pointer and all of them),
/// the pointer and the reach, the points of the chain being drawn, the tracking lines, the items
/// paused on, the view's turn, and the length increment to step along curves by.
#[derive(Clone, Copy, Debug)]
pub struct Look<'a> {
    pub(crate) items: &'a [Item],
    /// Every item whose link is not switched off, by its place in `items`, rising.
    pub(crate) on: &'a [usize],
    /// Of those, the items whose box comes within reach of the pointer.
    pub(crate) near: &'a [usize],
    pub(crate) pointer: P,
    pub(crate) reach: i64,
    pub(crate) from: Option<P>,
    pub(crate) first: Option<P>,
    pub(crate) turn: i64,
    pub(crate) tracks: &'a [Track],
    pub(crate) paused: &'a [usize],
    pub(crate) increment: Option<i64>,
}

impl<'a> Look<'a> {
    /// The pointer, in steps.
    #[must_use]
    pub fn pointer(&self) -> [i64; 2] {
        self.pointer
    }

    /// How far from the pointer a snap may be, in steps.
    #[must_use]
    pub fn reach(&self) -> i64 {
        self.reach
    }

    /// The last point picked while drawing, which the perpendicular, tangent and parallel snaps
    /// draw from.
    #[must_use]
    pub fn from(&self) -> Option<[i64; 2]> {
        self.from
    }

    /// The first point of the chain being drawn, which the close snap returns to.
    #[must_use]
    pub fn first(&self) -> Option<[i64; 2]> {
        self.first
    }

    /// The view's turn, in angle units anticlockwise from the model's x axis: its across and up.
    #[must_use]
    pub fn turn(&self) -> i64 {
        self.turn
    }

    /// The tracking lines, by their place in the question's list.
    #[must_use]
    pub fn tracks(&self) -> &'a [Track] {
        self.tracks
    }

    /// The item at a place in the view's list.
    #[must_use]
    pub fn item(&self, place: usize) -> Option<&'a Item> {
        self.items.get(place)
    }

    fn listed(&self, places: &'a [usize]) -> impl Iterator<Item = (usize, &'a Item)> + 'a {
        let items = self.items;
        places
            .iter()
            .filter_map(move |&i| items.get(i).map(|item| (i, item)))
    }

    /// Each item whose box comes within reach of the pointer, with its place in the view's list.
    pub fn near(&self) -> impl Iterator<Item = (usize, &'a Item)> + 'a {
        self.listed(self.near)
    }

    /// Every item whose link is not switched off, with its place: for the kinds whose points lie
    /// off an item's box (the extensions of its lines).
    pub fn all(&self) -> impl Iterator<Item = (usize, &'a Item)> + 'a {
        self.listed(self.on)
    }

    /// The items a person has paused on (the page's), with their places.
    pub fn paused(&self) -> impl Iterator<Item = (usize, &'a Item)> + 'a {
        self.listed(self.paused)
    }

    /// The box within reach of the pointer: lowest corner then highest.
    fn reach_box(&self) -> [i64; 4] {
        let [x, y] = self.pointer;
        // The pointer and the reach are within the kernel's limit, so nothing saturates.
        [
            x.saturating_sub(self.reach),
            y.saturating_sub(self.reach),
            x.saturating_add(self.reach),
            y.saturating_add(self.reach),
        ]
    }

    /// Each two items near the pointer whose boxes share some of the box within reach of the
    /// pointer, where a point both hold could be, by their places: the earlier first. A whole line
    /// has no box; it is near only where it passes within reach, so the box within reach stands
    /// for its box.
    #[must_use]
    pub fn pairs(&self) -> Vec<(usize, usize)> {
        let reach = self.reach_box();
        let shared = |a: &Item, b: &Item| {
            let a = a.bounds().unwrap_or(reach);
            let b = b.bounds().unwrap_or(reach);
            let [ax0, ay0, ax1, ay1] = a;
            let [bx0, by0, bx1, by1] = b;
            let [rx0, ry0, rx1, ry1] = reach;
            ax0.max(bx0).max(rx0) <= ax1.min(bx1).min(rx1)
                && ay0.max(by0).max(ry0) <= ay1.min(by1).min(ry1)
        };
        let near: Vec<(usize, &Item)> = self.near().collect();
        let mut pairs = Vec::new();
        for (k, &(i, a)) in near.iter().enumerate() {
            for &(j, b) in near.iter().skip(k.saturating_add(1)) {
                if shared(a, b) {
                    pairs.push((i, j));
                }
            }
        }
        pairs
    }

    /// A point found along `shape`, stepped by the length increment from the last point: the
    /// point of the shape at the nearest whole number of increments from the last point (a half
    /// rounding up) to the point found, the one nearest it, measured to its grid step (of two as
    /// near, the lower: x, then y). The point as found when there is no last point or increment,
    /// when it is within half an increment of the last point, when no point of the shape is at
    /// that distance, or when the nearest such point is further than half an increment and one
    /// grid step from the point found: a step moves a point along its shape by less than an
    /// increment, never to another part of it.
    #[must_use]
    pub fn stepped(&self, shape: &dyn Shape, point: Exact) -> Exact {
        let (Some(from), Some(inc)) = (self.from, self.increment) else {
            return point;
        };
        let Some(at) = point.round() else {
            return point;
        };
        let q = distance2(at, from);
        let step = big(inc);
        // The nearest whole number of increments to sqrt(q): the floor of (inc + 2 sqrt(q)) / 2 inc.
        let Some(count) = exact::floor(&step, &big(2), &q, &(&step * big(2))) else {
            return point;
        };
        if count <= BigInt::ZERO {
            return point;
        }
        let Some(ring) = i64::try_from(count * step)
            .ok()
            .and_then(|radius| Circle::of(from, radius).ok())
        else {
            return point;
        };
        // Within half an increment and a step of the point found: 2 d <= inc + 2, squared.
        let bound = (&step + big(2)) * (&step + big(2));
        crossings(shape, &ring)
            .into_iter()
            .filter_map(|on| on.round().map(|there| ((distance2(there, at), there), on)))
            .min_by(|(a, _), (b, _)| a.cmp(b))
            .filter(|((d2, _), _)| big(4) * d2 <= bound)
            .map_or(point, |(_, on)| on)
    }

    /// What the nearest, grid, level and reference-plane snaps share: the point nearest the
    /// pointer of each item near it that is part of `of` ([`crate::Shape::nearest`]), stepped
    /// from the last point ([`Look::stepped`], [`Found::add_stepped`]). A pack's own kind for its
    /// own items calls this with its own [`Of`].
    pub fn find_along(&self, of: &Of, found: &mut Found) {
        for (i, item) in self.near() {
            if item.of() != of {
                continue;
            }
            if let Some(point) = item.shape().nearest(self.pointer) {
                let stepped = self.stepped(item.shape(), point.clone());
                found.add_stepped(&stepped, &point, Class::Along, &[i], &[]);
            }
        }
    }
}

/// A point a kind found, rounded to the grid, before it is ranked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    /// The nearest grid step to the point found.
    pub(crate) point: P,
    /// The point that brought it within reach, when that is not the point itself: a centre is
    /// offered when the pointer is on its circle, and a point stepped along a curve where it was
    /// found.
    pub(crate) by: Option<P>,
    /// Whether it is offered through another point ([`Found::add_by`]): it comes after the points
    /// of its class found where they are.
    pub(crate) through: bool,
    /// How it was found.
    pub(crate) class: Class,
    /// The items it is on, by their place in the view's list.
    pub(crate) items: Vec<usize>,
    /// The tracking lines it is on, by their place in the question's list.
    pub(crate) tracks: Vec<usize>,
}

/// What a kind hands back: the points it found.
#[derive(Debug, Default)]
pub struct Found {
    pub(crate) found: Vec<Candidate>,
}

impl Found {
    /// A point found, on these items and tracking lines (by their places). It is rounded to the
    /// nearest grid step here, once; a point past 64 bits, which can never be within reach, is
    /// left out.
    pub fn add(&mut self, at: &Exact, class: Class, items: &[usize], tracks: &[usize]) {
        if let Some(point) = at.round() {
            self.found.push(Candidate {
                point,
                by: None,
                through: false,
                class,
                items: items.to_vec(),
                tracks: tracks.to_vec(),
            });
        }
    }

    /// A point offered through another, `by`, as a circle's centre is when the pointer is on the
    /// circle: within reach when `by` is, ranked by how near `by` is to the pointer, and after
    /// every point of its class found where it is, so a centre far off never comes before a
    /// corner within reach.
    pub fn add_by(&mut self, at: &Exact, by: &Exact, class: Class, items: &[usize]) {
        if let (Some(point), Some(by)) = (at.round(), by.round()) {
            self.found.push(Candidate {
                point,
                by: Some(by),
                through: true,
                class,
                items: items.to_vec(),
                tracks: Vec::new(),
            });
        }
    }

    /// A point found along a curve, at `found`, and stepped from the last point to `stepped`
    /// ([`Look::stepped`]): within reach, and ranked, by where it was found, so a step never takes
    /// a point out of reach.
    pub fn add_stepped(
        &mut self,
        stepped: &Exact,
        found: &Exact,
        class: Class,
        items: &[usize],
        tracks: &[usize],
    ) {
        if let (Some(point), Some(by)) = (stepped.round(), found.round()) {
            self.found.push(Candidate {
                point,
                by: Some(by),
                through: false,
                class,
                items: items.to_vec(),
                tracks: tracks.to_vec(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "test code; the rules are for the crate's own code"
    )]

    use super::{Item, Look};
    use crate::item::Of;
    use crate::shapes::Segment;
    use construct_grids::Point;
    use construct_params::Length;

    fn segment(from: [i64; 2], to: [i64; 2]) -> Item {
        let at = |[x, y]: [i64; 2]| Point::new(Length::from_steps(x), Length::from_steps(y));
        Item::new(Of::ELEMENT, Segment::new(at(from), at(to)).unwrap())
    }

    /// The pairs of items `near` whose boxes meet each other and the box within `reach` of
    /// `pointer`, by their places.
    fn pairs(items: &[Item], near: &[usize], pointer: [i64; 2], reach: i64) -> Vec<(usize, usize)> {
        let on: Vec<usize> = (0..items.len()).collect();
        let look = Look {
            items,
            on: &on,
            near,
            pointer,
            reach,
            from: None,
            first: None,
            turn: 0,
            tracks: &[],
            paused: &[],
            increment: None,
        };
        look.pairs()
    }

    #[test]
    fn a_pair_is_two_near_items_whose_boxes_meet_within_reach() {
        // A wall along x, one along y crossing it at (50, 0) and reaching the third, along x above.
        let items = [
            segment([0, 0], [100, 0]),
            segment([50, -50], [50, 100]),
            segment([0, 80], [100, 80]),
        ];
        let all = [0, 1, 2];
        assert_eq!(pairs(&items, &all, [50, 0], 5), vec![(0, 1)]);
        // Only the items near are paired.
        assert_eq!(
            pairs(&items, &[0, 2], [50, 0], 5),
            Vec::<(usize, usize)>::new()
        );
        // The boxes meet, but not within reach of the pointer, along x or along y.
        assert_eq!(
            pairs(&items, &all, [90, 0], 5),
            Vec::<(usize, usize)>::new()
        );
        assert_eq!(
            pairs(&items, &all, [50, 40], 5),
            Vec::<(usize, usize)>::new()
        );
        // The upright wall reaches the high one's box only where the reach takes in both.
        assert_eq!(pairs(&items, &all, [50, 60], 30), vec![(1, 2)]);
        assert_eq!(pairs(&items, &all, [50, 25], 30), vec![(0, 1)]);
    }
}
