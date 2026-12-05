//! What a kind of snap is: its name, its keys, its glyph, how its points are ranked, and the one
//! function that finds them; and what that function is given ([`Look`]) and hands back
//! ([`Found`]).
//!
//! A kind lives in its own file under `kinds/` and is one constant [`Kind`]; the ordered list
//! [`crate::KINDS`] names each once. The page reads the list (its names, keys and glyphs) and asks
//! for the kinds a person has switched on, so a new kind needs nothing in the page.

use crate::exact::Exact;
use crate::geom::{Curve, P};
use crate::item::{Item, Of};
use serde::Serialize;

/// How a snap's point was found, which decides between two snaps within reach: every
/// [`Class::Point`] comes before every [`Class::Along`], then the nearer to the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Class {
    /// A particular point: an end, a middle, a centre, a quadrant, a crossing, a perpendicular's
    /// foot, a tangent's point, an insertion point.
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

/// A kind of snap.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    /// Its name in code and in the page's settings: lower case, words joined by `-`, unique.
    pub id: &'static str,
    /// Its name as a person reads it beside the glyph.
    pub name: &'static str,
    /// The two letters that, typed while drawing, make it the only snap for the next pick.
    pub keys: &'static str,
    /// What the page draws at its point.
    pub glyph: &'static [Stroke],
    /// Finds its points.
    pub(crate) find: fn(&Look<'_>, &mut Found),
}

/// What a kind is given to look at: the view's items within reach of the pointer, the pointer, the
/// last point picked and the tracking lines.
pub(crate) struct Look<'a> {
    /// Every item of the view, as given.
    pub(crate) items: &'a [Item],
    /// Each item's box, as [`Curve::bounds`] gives it.
    pub(crate) bounds: &'a [Option<[i64; 4]>],
    /// The items whose box comes within reach of the pointer, by their place in `items`, rising.
    pub(crate) near: &'a [usize],
    /// The pointer, in steps.
    pub(crate) pointer: P,
    /// How far from the pointer a snap may be, in steps.
    pub(crate) reach: i64,
    /// The last point picked, for the perpendicular and tangent snaps.
    pub(crate) from: Option<P>,
    /// The tracking lines, as given.
    pub(crate) tracks: &'a [Curve],
}

/// Two items, each by its place in the view's list and its curve.
pub(crate) type Pair<'a> = ((usize, &'a Curve), (usize, &'a Curve));

impl Look<'_> {
    /// Each item within reach: its place in the view's list, what it is part of, and its curve.
    pub(crate) fn near(&self) -> impl Iterator<Item = (usize, Of, &Curve)> + '_ {
        self.near
            .iter()
            .filter_map(|&i| self.items.get(i).map(|item| (i, item.of(), item.curve())))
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

    /// Each two items within reach whose boxes share some of the box within reach of the pointer,
    /// where a point both hold could be: the earlier item of the list first.
    pub(crate) fn pairs(&self) -> Vec<Pair<'_>> {
        let reach = self.reach_box();
        let shared = |i: usize, j: usize| {
            let (Some(Some(a)), Some(Some(b))) = (self.bounds.get(i), self.bounds.get(j)) else {
                return false;
            };
            let [ax0, ay0, ax1, ay1] = *a;
            let [bx0, by0, bx1, by1] = *b;
            let [rx0, ry0, rx1, ry1] = reach;
            ax0.max(bx0).max(rx0) <= ax1.min(bx1).min(rx1)
                && ay0.max(by0).max(ry0) <= ay1.min(by1).min(ry1)
        };
        let near: Vec<(usize, &Curve)> = self.near().map(|(i, _, curve)| (i, curve)).collect();
        let mut pairs = Vec::new();
        for (k, &(i, a)) in near.iter().enumerate() {
            for &(j, b) in near.iter().skip(k.saturating_add(1)) {
                if shared(i, j) {
                    pairs.push(((i, a), (j, b)));
                }
            }
        }
        pairs
    }
}

/// A point a kind found, rounded to the grid, before it is ranked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    /// The nearest grid step to the point found.
    pub(crate) point: P,
    /// How it was found.
    pub(crate) class: Class,
    /// The items it is on, by their place in the view's list.
    pub(crate) items: Vec<usize>,
    /// The tracking lines it is on, by their place in the question's list.
    pub(crate) tracks: Vec<usize>,
}

/// What a kind hands back: the points it found.
#[derive(Default)]
pub(crate) struct Found {
    pub(crate) found: Vec<Candidate>,
}

impl Found {
    /// A point found, on these items and tracking lines. It is rounded to the nearest grid step
    /// here, once; a point past 64 bits, which can never be within reach, is left out.
    pub(crate) fn add(&mut self, at: &Exact, class: Class, items: &[usize], tracks: &[usize]) {
        if let Some(point) = at.round() {
            self.found.push(Candidate {
                point,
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

    use super::{Curve, Item, Look};
    use crate::item::{Of, Shape};
    use construct_grids::Point;
    use construct_params::Length;

    fn segment(from: [i64; 2], to: [i64; 2]) -> Item {
        let at = |[x, y]: [i64; 2]| Point::new(Length::from_steps(x), Length::from_steps(y));
        Item::new(
            Of::Element,
            Shape::Segment {
                from: at(from),
                to: at(to),
            },
        )
        .unwrap()
    }

    /// The pairs of items `near` whose boxes meet each other and the box within `reach` of
    /// `pointer`, by their places.
    fn pairs(items: &[Item], near: &[usize], pointer: [i64; 2], reach: i64) -> Vec<(usize, usize)> {
        let bounds: Vec<Option<[i64; 4]>> = items.iter().map(|i| i.curve().bounds()).collect();
        let tracks: [Curve; 0] = [];
        let look = Look {
            items,
            bounds: &bounds,
            near,
            pointer,
            reach,
            from: None,
            tracks: &tracks,
        };
        look.pairs()
            .into_iter()
            .map(|((i, _), (j, _))| (i, j))
            .collect()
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
