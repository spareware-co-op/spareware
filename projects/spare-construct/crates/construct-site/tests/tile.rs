//! A site's tiles: each the ground over one cell, worked from the cells near it, checked here
//! against the whole site's ground by sums of our own: the tiles of a cell edge put the same
//! corners along it, together they cover the outline, every triangle of the ground wholly in a
//! cell is in its tile exactly, and the tiles' contours are the site's contours cut at the cells.
//! Run as property tests in `cargo test`, and under libFuzzer with
//! `cargo bolero test <name> --package construct-site`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names,
    reason = "test code; the rules are for the crate's own code, and points are named as \
              geometry names them"
)]

mod common;

use bolero::check;
use common::{MM, defaults, mm, orient, points_mm};
use construct_site::{
    Cell, ContourRule, LEAST_CELL, Points, Site, SiteError, Step, Surface, Tile, contours,
    first_cells, tile,
};
use std::collections::{BTreeMap, BTreeSet};

/// Pieces of contour by elevation and ends, each with how many times it is drawn.
type Pieces = BTreeMap<(i64, ([i64; 2], [i64; 2])), usize>;

/// Each cell's points.
fn chunks(points: &Points, width: i64) -> BTreeMap<Cell, Points> {
    let mut by_cell: BTreeMap<Cell, Vec<_>> = BTreeMap::new();
    for p in points.points() {
        by_cell.entry(Cell::of(p.at, width)).or_default().push(*p);
    }
    by_cell
        .into_iter()
        .map(|(cell, list)| (cell, Points::new(list).unwrap()))
        .collect()
}

/// Every tile of `site`, worked as the regenerator works it: from the cells [`first_cells`]
/// names that hold points, then each round the cells [`tile`] asks for, none twice and each
/// holding points. With how many rounds the most asking tile took, and how many cells it loaded.
fn tiles(site: &Site, points: &Points) -> (BTreeMap<Cell, Tile>, usize, usize) {
    let width = site.cell().steps();
    let chunks = chunks(points, width);
    let load = |loaded: &mut BTreeMap<Cell, Points>, cell: Cell| {
        assert!(!loaded.contains_key(&cell), "{cell:?} asked for twice");
        let held = chunks.get(&cell).cloned();
        assert!(held.is_some(), "{cell:?} holds no point but was asked for");
        loaded.insert(cell, held.unwrap_or_default());
    };
    let held: BTreeSet<Cell> = chunks.keys().copied().collect();
    assert_eq!(&held, site.held());
    let mut out = BTreeMap::new();
    let mut most = 0;
    let mut most_loaded = 0;
    for cell in site.tiles().unwrap() {
        let mut loaded = BTreeMap::new();
        for near in first_cells(site.outline(), width, cell) {
            if held.contains(&near) {
                load(&mut loaded, near);
            }
        }
        let mut rounds = 0;
        loop {
            rounds += 1;
            match tile(
                site.outline(),
                width,
                cell,
                &loaded,
                &held,
                site.contour_rule(),
            )
            .unwrap_or_else(|e| panic!("{cell:?}: {e}"))
            {
                Step::Built(built) => {
                    out.insert(cell, built);
                    break;
                }
                Step::Need(cells) => {
                    assert!(!cells.is_empty());
                    for near in cells {
                        load(&mut loaded, near);
                    }
                }
            }
        }
        most = most.max(rounds);
        most_loaded = most_loaded.max(loaded.len());
    }
    (out, most, most_loaded)
}

/// Twice the area of a ring in plan, above zero anticlockwise.
fn area(ring: &[[i64; 3]]) -> i128 {
    (0..ring.len())
        .map(|k| orient(ring[0], ring[k], ring[(k + 1) % ring.len()]))
        .sum()
}

/// `n / d` to the nearest whole number, a half to the even one (`d` above zero).
fn nearest(n: i128, d: i128) -> i64 {
    let below = n.div_euclid(d);
    let twice = 2 * n.rem_euclid(d);
    let up = twice > d || (twice == d && below.rem_euclid(2) == 1);
    i64::try_from(if up { below + 1 } else { below }).unwrap()
}

/// The piece of the segment `p`-`q` in the cell of `square` (left and bottom edges its own, right
/// and top the next cell's), its ends rounded, worked from the lesser end: our own sums, by
/// fractions `n / d` of the way along.
fn piece(p: [i64; 2], q: [i64; 2], square: [i64; 4]) -> Option<([i64; 2], [i64; 2])> {
    let (a, b) = if p <= q { (p, q) } else { (q, p) };
    let [x0, y0, x1, y1] = square.map(i128::from);
    let (ax, ay) = (i128::from(a[0]), i128::from(a[1]));
    let (dx, dy) = (i128::from(b[0]) - ax, i128::from(b[1]) - ay);
    if (dx == 0 && ax == x1) || (dy == 0 && ay == y1) {
        return None;
    }
    // t = n / d; keep the greatest lower and least upper bound.
    let (mut lo, mut hi) = ((0_i128, 1_i128), (1_i128, 1_i128));
    for (step, room) in [(-dx, ax - x0), (dx, x1 - ax), (-dy, ay - y0), (dy, y1 - ay)] {
        if step == 0 {
            if room < 0 {
                return None;
            }
            continue;
        }
        let (n, d) = if step < 0 {
            (-room, -step)
        } else {
            (room, step)
        };
        if step < 0 {
            if n * lo.1 > lo.0 * d {
                lo = (n, d);
            }
        } else if n * hi.1 < hi.0 * d {
            hi = (n, d);
        }
    }
    if lo.0 * hi.1 >= hi.0 * lo.1 {
        return None;
    }
    let at = |(n, d): (i128, i128)| [nearest(ax * d + n * dx, d), nearest(ay * d + n * dy, d)];
    let (from, to) = (at(lo), at(hi));
    if from == to {
        return None;
    }
    Some(if p <= q { (from, to) } else { (to, from) })
}

/// The contour pieces of a line, as directed pairs of points.
fn pairs(points: &[[i64; 2]], closed: bool) -> Vec<([i64; 2], [i64; 2])> {
    let mut out: Vec<_> = points.windows(2).map(|w| (w[0], w[1])).collect();
    if closed && points.len() > 2 {
        out.push((points[points.len() - 1], points[0]));
    }
    out
}

/// Every promise of the module header, over the points `at` (millimetres) in cells `cell_mm`
/// across, contours every `interval_mm`.
fn holds(at: &[[i64; 3]], cell_mm: i64, interval_mm: i64) {
    let points = points_mm(at);
    let mut settings = defaults();
    settings.cell = mm(cell_mm);
    settings.contours = ContourRule::new(mm(interval_mm), 5).unwrap();
    let site = Site::of_points(settings, &points).unwrap();
    let ground = Surface::of(&points).unwrap();
    assert_eq!(site.outline(), ground.outline());
    let width = site.cell().steps();
    let (tiles, _, _) = tiles(&site, &points);
    assert_eq!(
        tiles.keys().copied().collect::<BTreeSet<_>>(),
        site.tiles().unwrap().into_iter().collect::<BTreeSet<_>>()
    );
    let (low, high) = site.range();
    let mut covered = 0_i128;
    for (cell, t) in &tiles {
        let [x0, y0, x1, y1] = cell.square(width).unwrap();
        assert_eq!(t.square, [x0, y0, x1, y1]);
        let within = |p: &[i64; 3]| x0 <= p[0] && p[0] <= x1 && y0 <= p[1] && p[1] <= y1;
        // Its faces anticlockwise, in the cell, between the lowest and highest elevations, and
        // filling its outline exactly.
        let mut faces_area = 0_i128;
        for f in &t.faces {
            let [a, b, c] = f.corners;
            assert!(orient(a, b, c) > 0, "{cell:?}: {f:?} is not anticlockwise");
            assert!(
                f.corners.iter().all(within),
                "{cell:?}: {f:?} leaves the cell"
            );
            assert!(
                f.corners
                    .iter()
                    .all(|p| low.steps() <= p[2] && p[2] <= high.steps())
            );
            faces_area += orient(a, b, c);
        }
        assert!(t.outline.iter().all(within));
        assert_eq!(
            faces_area,
            area(&t.outline),
            "{cell:?}: faces and outline differ"
        );
        covered += faces_area;
        // Each face after the first shares an edge with one before it.
        let mut seen: BTreeSet<([i64; 3], [i64; 3])> = BTreeSet::new();
        for (n, f) in t.faces.iter().enumerate() {
            let edges: Vec<_> = (0..3)
                .map(|k| (f.corners[k], f.corners[(k + 1) % 3]))
                .collect();
            if n > 0 {
                assert!(
                    edges.iter().any(|(p, q)| seen.contains(&(*q, *p))),
                    "{cell:?}: face {n} shares no edge with one before it"
                );
            }
            seen.extend(edges);
        }
        // Every triangle of the ground wholly in the cell is in the tile.
        let own: BTreeSet<[[i64; 3]; 3]> = t.faces.iter().map(|f| f.corners).collect();
        for f in ground.faces() {
            if f.corners.iter().all(within) {
                assert!(own.contains(&f.corners), "{cell:?}: {f:?} is missing");
            }
        }
    }
    // Together they cover the outline, and only a sliver more where it crosses a cell's edge
    // between grid steps (under a step deep along at most a cell's diagonal, twice a tile).
    let hull = area(site.outline());
    assert!(covered >= hull, "the tiles do not cover the outline");
    let diagonal = i128::from(width) * 2;
    let tiles_count = i128::try_from(tiles.len()).unwrap();
    assert!(covered - hull <= 8 * tiles_count * diagonal);
    // The tiles of a cell edge put the same corners along it.
    for (cell, t) in &tiles {
        let [_, _, x1, y1] = t.square;
        for (next, on) in [
            (
                Cell {
                    i: cell.i + 1,
                    j: cell.j,
                },
                0,
            ),
            (
                Cell {
                    i: cell.i,
                    j: cell.j + 1,
                },
                1,
            ),
        ] {
            let Some(other) = tiles.get(&next) else {
                continue;
            };
            let line = if on == 0 { x1 } else { y1 };
            let mine: BTreeSet<[i64; 3]> = t
                .outline
                .iter()
                .copied()
                .filter(|p| p[on] == line)
                .collect();
            let theirs: BTreeSet<[i64; 3]> = other
                .outline
                .iter()
                .copied()
                .filter(|p| p[on] == line)
                .collect();
            assert_eq!(
                mine, theirs,
                "{cell:?} and {next:?} differ along their edge"
            );
        }
    }
    // The tiles' contours are the site's, cut at the cells.
    let whole = contours(&ground, site.contour_rule()).unwrap();
    for (cell, t) in &tiles {
        let mut expected: Pieces = BTreeMap::new();
        for line in &whole {
            for (p, q) in pairs(&line.points, line.closed) {
                if let Some(cut) = piece(p, q, t.square) {
                    *expected.entry((line.elevation.steps(), cut)).or_default() += 1;
                }
            }
        }
        let mut found: Pieces = BTreeMap::new();
        for line in &t.contours {
            for pair in pairs(&line.points, line.closed) {
                *found.entry((line.elevation.steps(), pair)).or_default() += 1;
            }
        }
        assert_eq!(found, expected, "{cell:?}: its contours are not the site's");
    }
}

/// A survey grid 2.5 m square over four cells 10 m across, many points on the cells' edges and
/// many fours on one circle: the ground's ties settle the same in every tile as in the whole.
#[test]
fn a_grid_over_cell_edges() {
    let mut at = Vec::new();
    for i in -4..=4 {
        for j in -4..=4 {
            at.push([i * 2500, j * 2500, (i * 37 + j * 11) % 7 * 100]);
        }
    }
    holds(&at, 10_000, 100);
}

/// A site wholly inside one cell is one tile, its outline the site's.
#[test]
fn a_site_inside_one_cell() {
    let at = [
        [1000, 1000, 0],
        [6000, 2000, 500],
        [3000, 7000, 900],
        [4000, 4000, 300],
    ];
    holds(&at, 10_000, 100);
    let points = points_mm(&at);
    let site = Site::of_points(defaults(), &points).unwrap();
    let (tiles, rounds, _) = tiles(&site, &points);
    assert_eq!(tiles.len(), 1);
    assert_eq!(rounds, 1);
    let only = tiles.values().next().unwrap();
    assert_eq!(only.outline, site.outline());
}

/// An outline corner on a cell's corner, the outline otherwise inside the cell: the tile's
/// outline goes all the way round it.
#[test]
fn an_outline_corner_on_a_cell_corner() {
    let at = [
        [0, 0, 0],
        [8000, 2000, 400],
        [2000, 8000, 800],
        [3000, 3000, 200],
    ];
    holds(&at, 10_000, 100);
    let points = points_mm(&at);
    let mut settings = defaults();
    settings.cell = LEAST_CELL;
    let site = Site::of_points(settings, &points).unwrap();
    assert_eq!(site.tiles().unwrap(), [Cell { i: 0, j: 0 }]);
}

/// Long thin triangles whose circles reach far: the tile asks for more cells than the nine round
/// it, and is the whole ground's.
#[test]
fn far_circles_ask_for_more_cells() {
    let mut at = Vec::new();
    for k in 0..12 {
        at.push([k * 9_000, 0, k * 100]);
        at.push([k * 9_000 + 4_500, 1_000, 0]);
    }
    holds(&at, 10_000, 100);
    let points = points_mm(&at);
    let mut settings = defaults();
    settings.cell = LEAST_CELL;
    let site = Site::of_points(settings, &points).unwrap();
    let (_, rounds, _) = tiles(&site, &points);
    assert!(rounds > 1, "no tile asked for more cells");
}

/// A long, gently curved edge with a point a millimetre inside each pair of its corners, as a
/// survey along a fence has them: each such point makes a triangle a millimetre high over the
/// pair, whose circle is kilometres across, reaching right over the site. The ground inside the
/// circle is a sliver along the edge, so the tiles along it load the cells round them, never the
/// whole site, and are still the whole ground's.
#[test]
fn slivers_along_an_edge_ask_only_for_cells_near_it() {
    let mut at = Vec::new();
    // The edge: corners 5 m apart on y = 2 mm · (k - 20)², a point 1 mm inside each pair.
    for k in 0..=40_i64 {
        let x = k * 2_500;
        let z = (k * 37) % 7 * 100;
        if k % 2 == 0 {
            at.push([x, 2 * (k - 20).pow(2), z]);
        } else {
            at.push([x, 2 * ((k - 20).pow(2) + 1) + 1, z]);
        }
    }
    // The ground behind it, every 5 m up to 60 m.
    for i in 0..=20 {
        for j in 1..=12 {
            at.push([i * 5_000, j * 5_000, (i * 11 + j * 13) % 5 * 100]);
        }
    }
    holds(&at, 10_000, 100);
    let points = points_mm(&at);
    let mut settings = defaults();
    settings.cell = LEAST_CELL;
    let site = Site::of_points(settings, &points).unwrap();
    let all = site.held().len();
    assert!(all >= 70, "{all}");
    let (_, _, loaded) = tiles(&site, &points);
    assert!(loaded <= 12, "a tile loaded {loaded} of the {all} cells");
}

/// A long outline edge: a survey every 5 m over 100 m by 60 m and one point 3 m out at the bottom
/// right, so the right of the outline is one edge 60 m long past the last column. The tiles along
/// it ask for the cell holding its far end at once, never ring after ring of cells across the
/// site, and are still the whole ground's.
#[test]
fn a_long_outline_edge_is_reached_in_one_step() {
    let mut at = Vec::new();
    for i in 0..=20 {
        for j in 0..=12 {
            at.push([i * 5_000, j * 5_000, (i * 11 + j * 13) % 5 * 100]);
        }
    }
    at.push([103_000, 0, 200]);
    holds(&at, 10_000, 100);
    let points = points_mm(&at);
    let mut settings = defaults();
    settings.cell = LEAST_CELL;
    let site = Site::of_points(settings, &points).unwrap();
    let all = site.held().len();
    let (_, _, loaded) = tiles(&site, &points);
    assert!(loaded <= 17, "a tile loaded {loaded} of the {all} cells");
}

/// Points far either side of the origin, in cells of every sign.
#[test]
fn cells_either_side_of_the_origin() {
    let at = [
        [-23_000, -17_000, 100],
        [21_000, -19_000, -200],
        [19_000, 24_000, 300],
        [-22_000, 18_000, 0],
        [-500, 300, 1200],
        [7_000, -9_000, 450],
        [-12_000, 11_000, 800],
    ];
    holds(&at, 10_000, 100);
}

/// Points along a cell's edge, collinear with it, and an outline edge along it.
#[test]
fn points_along_a_cell_edge() {
    let at = [
        [10_000, 0, 0],
        [10_000, 3_000, 200],
        [10_000, 6_000, 500],
        [10_000, 9_000, 300],
        [2_000, 4_000, 100],
        [17_000, 5_000, 900],
        [14_000, 1_000, 400],
    ];
    holds(&at, 10_000, 100);
}

/// A cell the outline does not reach into has no tile, in words.
#[test]
fn a_cell_with_no_ground_is_refused() {
    let points = points_mm(&[[1000, 1000, 0], [6000, 2000, 0], [3000, 7000, 0]]);
    let site = Site::of_points(defaults(), &points).unwrap();
    let width = site.cell().steps();
    let refused = tile(
        site.outline(),
        width,
        Cell { i: 3, j: 3 },
        &BTreeMap::new(),
        site.held(),
        site.contour_rule(),
    );
    assert_eq!(refused, Err(SiteError::NoGround));
    assert_eq!(
        SiteError::NoGround.to_string(),
        "the site's ground does not reach into that cell"
    );
}

/// Any small set of points on a 2.5 m grid, over cells 10 m across, keeps every promise.
#[test]
fn any_points_keep_every_promise() {
    check!()
        .with_type::<Vec<(u8, u8, u8)>>()
        .for_each(|picks: &Vec<(u8, u8, u8)>| {
            let mut places = BTreeMap::new();
            for (x, y, z) in picks.iter().take(40) {
                let at = [
                    (i64::from(*x % 13) - 6) * 2_500,
                    (i64::from(*y % 13) - 6) * 2_500,
                ];
                places.entry(at).or_insert(i64::from(*z % 9) * 100);
            }
            let at: Vec<[i64; 3]> = places.iter().map(|(p, z)| [p[0], p[1], *z]).collect();
            let points = points_mm(&at);
            if Surface::of(&points).is_err() {
                return;
            }
            holds(&at, 10_000, 100);
        });
}

/// Any small set of points anywhere over a few cells, crossings between grid steps everywhere,
/// keeps every promise.
#[test]
fn any_scattered_points_keep_every_promise() {
    check!()
        .with_type::<Vec<(u16, u16, u8)>>()
        .for_each(|picks: &Vec<(u16, u16, u8)>| {
            let mut places = BTreeMap::new();
            for (x, y, z) in picks.iter().take(40) {
                let at = [
                    i64::from(*x % 50_000) - 25_000,
                    i64::from(*y % 50_000) - 25_000,
                ];
                places.entry(at).or_insert(i64::from(*z) * 37);
            }
            let at: Vec<[i64; 3]> = places.iter().map(|(p, z)| [p[0], p[1], *z]).collect();
            let points = points_mm(&at);
            if Surface::of(&points).is_err() {
                return;
            }
            holds(&at, 10_000, 100);
        });
}

/// Grid steps in one millimetre, as the points are written.
#[test]
fn the_grid_is_the_crates() {
    assert_eq!(mm(1).steps(), MM);
}
