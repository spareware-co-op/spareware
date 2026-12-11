//! Whether two floors' areas overlap in plan (piece A249; construct-standard 04, K). The other
//! program's 2027 (read 12 Dec 2026, through its own interface for code) warns "Highlighted floors
//! overlap." for two floors whose solids share some volume, whatever their levels: two floors over
//! the same area with their heights apart, or sharing only an edge or a face, are not warned of. A
//! floor's solid is its area in plan between two heights, so the volume test is this area test
//! and a test of the heights, which construct-api makes.
//!
//! Exact on the grid: every test is an orientation or a dot product of grid points in 128 bits
//! ([`orient`], [`dot`]), and every point asked of is a corner or the middle of two corners,
//! taken in doubled coordinates so it is a grid point too. Two areas overlap when the outline of
//! one crosses the outline of the other, or when a stretch of one's outline, between the places
//! the other's corners touch it, has the other's area on the side its own area is on: its middle
//! strictly inside the other's area, or on the other's outline with both areas on one side. Each
//! piece of the plane both areas cover is bounded by such a stretch of one outline or the other.

use crate::boundary::{dot, inside, orient};
use construct_solver::Point;

/// An area: its outer loop's corners first, then each hole's, each loop at least three corners and
/// simple (construct-slabs' [`Boundary`](crate::Boundary) checks), turned as a floor's builder
/// takes them: the outer loop anticlockwise seen from above, each hole clockwise, so the area lies
/// to the left of every edge walked in its corners' order.
pub type Area = [Vec<Point>];

/// One loop of an area, its corners doubled.
type Ring = Vec<Point>;

/// Whether the areas `a` and `b` overlap: some part of the plane, however small, lies inside
/// both. Areas that only touch, along an edge or at a corner, and an area inside a hole of the
/// other, do not. A loop of fewer than three corners, or with a corner beyond 2^62 steps, is no
/// area and overlaps nothing.
#[must_use]
pub fn areas_overlap(a: &Area, b: &Area) -> bool {
    let (Some(a), Some(b)) = (rings(a), rings(b)) else {
        return false;
    };
    crossing(&a, &b) || shares_side(&a, &b) || shares_side(&b, &a)
}

/// The area's loops in doubled coordinates.
fn rings(area: &Area) -> Option<Vec<Ring>> {
    let double = |p: &Point| {
        Some(Point {
            x: p.x.checked_mul(2)?,
            y: p.y.checked_mul(2)?,
        })
    };
    let mut out = Vec::new();
    for corners in area {
        if corners.len() < 3 {
            return None;
        }
        out.push(corners.iter().map(double).collect::<Option<Ring>>()?);
    }
    (!out.is_empty()).then_some(out)
}

/// The edges of a ring, each with its corners in order.
fn edges(ring: &Ring) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| (*a, *b))
}

/// Whether an edge of `a` and an edge of `b` cross at a point inside both.
fn crossing(a: &[Ring], b: &[Ring]) -> bool {
    a.iter().flat_map(edges).any(|(p, q)| {
        b.iter().flat_map(edges).any(|(r, s)| {
            let opposite = |u: i128, v: i128| u.signum().saturating_mul(v.signum()) < 0;
            opposite(orient(r, s, p), orient(r, s, q)) && opposite(orient(p, q, r), orient(p, q, s))
        })
    })
}

/// Whether `m` lies on the segment `p` to `q`, ends included.
fn on(m: Point, (p, q): (Point, Point)) -> bool {
    orient(p, q, m) == 0 && dot(p, q, m) >= 0 && dot(q, p, m) >= 0
}

/// Whether two edges along one line run the same way: their runs along x and along y have the
/// same signs.
fn same_way(one: (Point, Point), other: (Point, Point)) -> bool {
    let signs = |(from, to): (Point, Point)| {
        (
            to.x.saturating_sub(from.x).signum(),
            to.y.saturating_sub(from.y).signum(),
        )
    };
    signs(one) == signs(other)
}

/// Whether `m`, on no edge of `area`, is inside it: inside its outer loop and in no hole.
fn within(m: Point, area: &[Ring]) -> bool {
    let mut loops = area.iter().map(|ring| inside(m, ring));
    loops.next().unwrap_or(false) && !loops.any(|hole| hole)
}

/// Whether a stretch of an edge of `a` has `b`'s area on the side `a`'s area is on.
fn shares_side(a: &[Ring], b: &[Ring]) -> bool {
    let b_edges: Vec<(Point, Point)> = b.iter().flat_map(edges).collect();
    for ring in a {
        for (p, q) in edges(ring) {
            // The places along p to q that b's corners touch, strictly between its ends.
            let mut stops: Vec<Point> = b
                .iter()
                .flat_map(|ring| ring.iter().copied())
                .filter(|c| orient(p, q, *c) == 0 && dot(p, q, *c) > 0 && dot(q, p, *c) > 0)
                .collect();
            stops.sort_by_key(|c| dot(p, q, *c));
            stops.dedup();
            let mut from = p;
            for to in stops.into_iter().chain([q]) {
                // Doubled corners make every middle a grid point.
                let m = Point {
                    x: from.x.midpoint(to.x),
                    y: from.y.midpoint(to.y),
                };
                let along = b_edges.iter().find(|edge| on(m, **edge));
                let shared = match along {
                    // Along an edge of b: both areas on its left, so both edges run one way.
                    Some(edge) => same_way((p, q), *edge),
                    None => within(m, b),
                };
                if shared {
                    return true;
                }
                from = to;
            }
        }
    }
    false
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::areas_overlap;
    use construct_solver::Point;

    fn square(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<Point> {
        [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            .into_iter()
            .map(|(x, y)| Point { x, y })
            .collect()
    }

    fn both_ways(a: &[Vec<Point>], b: &[Vec<Point>]) -> bool {
        let (one, other) = (areas_overlap(a, b), areas_overlap(b, a));
        assert_eq!(one, other, "the same either way round");
        one
    }

    /// The other program's cases (read 12 Dec 2026): overlapping, one inside the other, and the
    /// same outline twice overlap; side by side sharing an edge, touching at a corner, and apart
    /// do not.
    #[test]
    fn areas_overlap_as_the_other_programs_floors() {
        let a = vec![square(0, 0, 4000, 3000)];
        assert!(both_ways(&a, &[square(2000, 1000, 6000, 4000)]));
        assert!(both_ways(&a, &[square(1000, 1000, 2000, 2000)]));
        assert!(both_ways(&a, &a.clone()));
        assert!(!both_ways(&a, &[square(4000, 0, 6000, 3000)]));
        assert!(!both_ways(&a, &[square(4000, 3000, 6000, 5000)]));
        assert!(!both_ways(&a, &[square(5000, 0, 6000, 3000)]));
    }

    /// Two long strips crossing away from their middles: no stretch of either outline has its
    /// middle inside the other, so only the outlines' crossing finds it. Two triangles, the
    /// fewest corners an area has, overlapping and apart.
    #[test]
    fn a_crossing_far_from_the_middles_and_triangles() {
        let strip = vec![square(0, 0, 100_000, 2000)];
        assert!(both_ways(
            &strip,
            &[square(10_000, -100_000, 12_000, 50_000)]
        ));
        assert!(!both_ways(&strip, &[square(10_000, 3000, 12_000, 50_000)]));
        let triangle = |corners: [(i64, i64); 3]| {
            vec![
                corners
                    .into_iter()
                    .map(|(x, y)| Point { x, y })
                    .collect::<Vec<_>>(),
            ]
        };
        let one = triangle([(0, 0), (4000, 0), (0, 3000)]);
        assert!(both_ways(
            &one,
            &triangle([(1000, 500), (5000, 500), (1000, 3500)])
        ));
        assert!(both_ways(&one, &one.clone()));
        assert!(!both_ways(
            &one,
            &triangle([(4000, 0), (8000, 0), (4000, 3000)])
        ));
    }

    /// An area in a hole of the other, or filling it exactly, does not overlap it; one over the
    /// hole's edge, or with a corner in the other's solid part, does.
    #[test]
    fn a_hole_is_not_the_area() {
        let mut hole = square(1000, 1000, 3000, 2000);
        hole.reverse();
        let ring = vec![square(0, 0, 4000, 3000), hole];
        assert!(!both_ways(&ring, &[square(1500, 1200, 2500, 1800)]));
        assert!(!both_ways(&ring, &[square(1000, 1000, 3000, 2000)]));
        assert!(both_ways(&ring, &[square(500, 1200, 2500, 1800)]));
        assert!(both_ways(&ring, &[square(-500, -500, 4500, 3500)]));
    }

    /// Partly sharing an edge: along the shared part both areas lie on one side, so they overlap;
    /// on opposite sides they only touch. A T: one's corner on the other's edge, the rest outside.
    #[test]
    fn a_shared_stretch_of_edge() {
        let a = vec![square(0, 0, 4000, 3000)];
        assert!(both_ways(&a, &[square(1000, 0, 2000, 1000)]));
        assert!(!both_ways(&a, &[square(1000, -1000, 2000, 0)]));
        let t = vec![
            [(2000, 3000), (2500, 4000), (1500, 4000)]
                .into_iter()
                .map(|(x, y)| Point { x, y })
                .collect(),
        ];
        assert!(!both_ways(&a, &t));
    }

    /// A slanted crossing, an L shape round another, and no area at all.
    #[test]
    fn slants_shapes_and_nothing() {
        let a = vec![square(0, 0, 4000, 3000)];
        let diamond = vec![
            [(4500, 1500), (5500, 500), (6500, 1500), (5500, 2500)]
                .into_iter()
                .map(|(x, y)| Point { x, y })
                .collect(),
        ];
        assert!(!both_ways(&a, &diamond));
        let poking = vec![
            [(3500, 1500), (5500, 500), (6500, 1500), (5500, 2500)]
                .into_iter()
                .map(|(x, y)| Point { x, y })
                .collect(),
        ];
        assert!(both_ways(&a, &poking));
        let l = vec![
            [
                (4000, 0),
                (8000, 0),
                (8000, 5000),
                (0, 5000),
                (0, 3000),
                (4000, 3000),
            ]
            .into_iter()
            .map(|(x, y)| Point { x, y })
            .collect(),
        ];
        assert!(!both_ways(&a, &l));
        assert!(!areas_overlap(&a, &[]));
        assert!(!areas_overlap(&a, &[square(0, 0, 1, 1)[..2].to_vec()]));
    }
}
