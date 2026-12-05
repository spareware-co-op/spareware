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
use construct_params::Length;
use construct_site::{
    Block, Breaks, Cell, Class, ContourRule, Known, LEAST_CELL, LEAST_LONGEST, MOST_LONGEST, Marks,
    Point, Points, Segment, Site, SiteError, Step, Surface, Tile, cells_of_segment, check_breaks,
    class_of, contours, kept_edge, segment, tile,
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

/// A site's records as its tiles read them: each cell's points (none for a cell only breaklines
/// meet), each cell's breaklines, each block's marks, the outline and the blocks holding points.
struct Records<'a> {
    site: &'a Site,
    chunks: BTreeMap<Cell, Points>,
    breaks: BTreeMap<Cell, Breaks>,
    marks: BTreeMap<Block, Marks>,
    held: BTreeSet<Block>,
}

impl<'a> Records<'a> {
    fn of(site: &'a Site, points: &Points) -> Self {
        Self::with(site, points, &Breaks::default())
    }

    /// With the breaklines `breaks`, each segment in every cell its line meets.
    fn with(site: &'a Site, points: &Points, breaks: &Breaks) -> Self {
        let width = site.cell().steps();
        let mut chunks = chunks(points, width);
        let mut by_cell: BTreeMap<Cell, Vec<Segment>> = BTreeMap::new();
        for s in breaks.segments() {
            for cell in cells_of_segment(*s, width) {
                by_cell.entry(cell).or_default().push(*s);
            }
        }
        let breaks: BTreeMap<Cell, Breaks> = by_cell
            .into_iter()
            .map(|(cell, list)| (cell, Breaks::new(list).unwrap()))
            .collect();
        for cell in breaks.keys() {
            chunks.entry(*cell).or_default();
        }
        let cells: BTreeSet<Cell> = chunks.keys().copied().collect();
        Self {
            site,
            marks: site.marks(&cells),
            held: cells.iter().map(|c| Block::of(*c)).collect(),
            chunks,
            breaks,
        }
    }
}

/// How one tile was worked: in how many rounds, how many cells' points it read, whether it read
/// a cell beyond the eight round its own, and whether it read the outline and the summary.
#[derive(Clone, Copy, Debug, Default)]
struct Worked {
    rounds: usize,
    cells: usize,
    far: bool,
    outline: bool,
    summary: bool,
}

/// The tile of `cell`, worked as the regenerator works it: from nothing read, then each round
/// what [`tile`] asks for, never anything twice, every cell asked for holding points; a block with
/// no cell reached reads as every cell outside.
fn work(records: &Records<'_>, cell: Cell) -> Result<(Tile, Worked), SiteError> {
    let site = records.site;
    let mut points: BTreeMap<Cell, Points> = BTreeMap::new();
    let mut breaks: BTreeMap<Cell, Breaks> = BTreeMap::new();
    let mut blocks: BTreeMap<Block, Marks> = BTreeMap::new();
    let mut outline: Option<Vec<[i64; 3]>> = None;
    let mut held: Option<BTreeSet<Block>> = None;
    let mut rounds = 0;
    loop {
        rounds += 1;
        let known = Known {
            points: &points,
            breaks: &breaks,
            blocks: &blocks,
            outline: outline.as_deref(),
            held: held.as_ref(),
            subdivided: false,
            index: &BTreeMap::new(),
            listed: None,
            subdivisions: &BTreeMap::new(),
        };
        match tile(
            &known,
            site.cell().steps(),
            cell,
            site.contour_rule(),
            site.settings().longest,
        )? {
            Step::Built(built) => {
                let worked = Worked {
                    rounds,
                    cells: points.len(),
                    far: points
                        .keys()
                        .any(|c| (c.i - cell.i).abs() > 1 || (c.j - cell.j).abs() > 1),
                    outline: outline.is_some(),
                    summary: held.is_some(),
                };
                return Ok((built, worked));
            }
            Step::Need(need) => {
                assert!(!need.is_empty(), "{cell:?} asked for nothing");
                for near in need.cells {
                    assert!(!points.contains_key(&near), "{near:?} asked for twice");
                    let found = records.chunks.get(&near).cloned();
                    assert!(
                        found.is_some(),
                        "{near:?} holds no point and no breakline but was asked for"
                    );
                    points.insert(near, found.unwrap_or_default());
                    if let Some(held) = records.breaks.get(&near) {
                        breaks.insert(near, held.clone());
                    }
                }
                for block in need.blocks {
                    assert!(!blocks.contains_key(&block), "{block:?} asked for twice");
                    let found = records.marks.get(&block).cloned();
                    blocks.insert(block, found.unwrap_or_else(|| Marks::outside(block)));
                }
                if need.outline {
                    assert!(outline.is_none(), "the outline asked for twice");
                    outline = Some(site.outline().to_vec());
                }
                if need.summary {
                    assert!(held.is_none(), "the summary asked for twice");
                    held = Some(records.held.clone());
                }
            }
        }
    }
}

/// Every tile of `site` ([`work`]), with how each was worked.
fn tiles(site: &Site, points: &Points) -> BTreeMap<Cell, (Tile, Worked)> {
    let records = Records::of(site, points);
    site.tiles()
        .unwrap()
        .into_iter()
        .map(|cell| {
            let worked = work(&records, cell).unwrap_or_else(|e| panic!("{cell:?}: {e}"));
            (cell, worked)
        })
        .collect()
}

/// The most rounds any tile took, and the most cells' points any read.
fn most(tiles: &BTreeMap<Cell, (Tile, Worked)>) -> (usize, usize) {
    tiles
        .values()
        .fold((0, 0), |(r, c), (_, w)| (r.max(w.rounds), c.max(w.cells)))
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

/// Where the segment `p`-`q` meets the line on which coordinate `k` (0 for x) is `across`, as a
/// fraction `n / d` (`d` above 0) of the other coordinate; none where it lies along the line or
/// does not reach it.
fn meet_at(p: [i64; 2], q: [i64; 2], k: usize, across: i64) -> Option<(i128, i128)> {
    let (pk, qk, c) = (i128::from(p[k]), i128::from(q[k]), i128::from(across));
    if pk == qk || c < pk.min(qk) || c > pk.max(qk) {
        return None;
    }
    let (pa, qa) = (i128::from(p[1 - k]), i128::from(q[1 - k]));
    let (n, d) = (pa * (qk - pk) + (c - pk) * (qa - pa), qk - pk);
    Some(if d < 0 { (-n, -d) } else { (n, d) })
}

/// The least and greatest places the outline `ring` meets the line of [`meet_at`] at.
fn outline_span(ring: &[[i64; 3]], k: usize, across: i64) -> Option<((i128, i128), (i128, i128))> {
    let mut span: Option<((i128, i128), (i128, i128))> = None;
    for (n, u) in ring.iter().enumerate() {
        let v = ring[(n + 1) % ring.len()];
        let Some(at) = meet_at([u[0], u[1]], [v[0], v[1]], k, across) else {
            continue;
        };
        span = Some(match span {
            None => (at, at),
            Some((lo, hi)) => (
                if at.0 * lo.1 < lo.0 * at.1 { at } else { lo },
                if at.0 * hi.1 > hi.0 * at.1 { at } else { hi },
            ),
        });
    }
    span
}

/// [`piece`] as a tile holds a breakline: an end where the segment leaves the cell through the
/// site's `outline`'s own crossing of that side is rounded outward along it (down at the
/// outline's least crossing, up at its greatest), as the tile's corner there is.
fn held_piece(
    p: [i64; 2],
    q: [i64; 2],
    square: [i64; 4],
    outline: &[[i64; 3]],
) -> Option<([i64; 2], [i64; 2])> {
    let (from, to) = piece(p, q, square)?;
    let [x0, y0, x1, y1] = square;
    let outward = |end: [i64; 2]| {
        for (k, across) in [(0, x0), (0, x1), (1, y0), (1, y1)] {
            if end[k] != across {
                continue;
            }
            let (Some(at), Some((lo, hi))) =
                (meet_at(p, q, k, across), outline_span(outline, k, across))
            else {
                continue;
            };
            let mut out = end;
            if at.0 * lo.1 == lo.0 * at.1 {
                out[1 - k] = i64::try_from(lo.0.div_euclid(lo.1)).unwrap();
                return out;
            }
            if at.0 * hi.1 == hi.0 * at.1 {
                out[1 - k] = i64::try_from(-(-hi.0).div_euclid(hi.1)).unwrap();
                return out;
            }
        }
        end
    };
    Some((outward(from), outward(to)))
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
    let tiles: BTreeMap<Cell, Tile> = tiles(&site, &points)
        .into_iter()
        .map(|(cell, (t, _))| (cell, t))
        .collect();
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
    // Each tile passes through the ground's crossings of its sides: where an edge of the ground
    // not along the outline crosses a side strictly inside the cell, the tile's outline has a
    // corner at the crossing rounded to the nearest step, at the ground's elevation there rounded
    // too, wherever no point, other crossing or end of the run is put at that place.
    let mut edges: BTreeSet<([i64; 3], [i64; 3])> = BTreeSet::new();
    for f in ground.faces() {
        for k in 0..3 {
            let (p, q) = (f.corners[k], f.corners[(k + 1) % 3]);
            edges.insert((p.min(q), p.max(q)));
        }
    }
    let rim = site.outline();
    let along_rim = |p: [i64; 3], q: [i64; 3]| {
        (0..rim.len()).any(|k| {
            let (a, b) = (rim[k], rim[(k + 1) % rim.len()]);
            orient(a, b, p) == 0 && orient(a, b, q) == 0
        })
    };
    let places: BTreeSet<[i64; 2]> = points
        .points()
        .iter()
        .map(|p| {
            let [x, y, _] = p.corner();
            [x, y]
        })
        .collect();
    for (cell, t) in &tiles {
        let [x0, y0, x1, y1] = t.square;
        for (on, line, lo, hi) in [
            (0, x0, y0, y1),
            (0, x1, y0, y1),
            (1, y0, x0, x1),
            (1, y1, x0, x1),
        ] {
            let other = 1 - on;
            let l = i128::from(line);
            let mut found: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
            for &(u, v) in &edges {
                let (ua, va) = (i128::from(u[on]), i128::from(v[on]));
                if along_rim(u, v) || !((ua < l && l < va) || (va < l && l < ua)) {
                    continue;
                }
                let mut d = va - ua;
                let mut n = i128::from(u[other]) * d
                    + (i128::from(v[other]) - i128::from(u[other])) * (l - ua);
                let mut nz =
                    i128::from(u[2]) * d + (i128::from(v[2]) - i128::from(u[2])) * (l - ua);
                if d < 0 {
                    (d, n, nz) = (-d, -n, -nz);
                }
                if n <= i128::from(lo) * d || n >= i128::from(hi) * d {
                    continue;
                }
                found.entry(nearest(n, d)).or_default().push(nearest(nz, d));
            }
            let mine: BTreeMap<i64, i64> = t
                .outline
                .iter()
                .filter(|p| p[on] == line)
                .map(|p| (p[other], p[2]))
                .collect();
            let ends = (mine.keys().next().copied(), mine.keys().last().copied());
            for (along, zs) in &found {
                let place = if on == 0 {
                    [line, *along]
                } else {
                    [*along, line]
                };
                let z = mine.get(along);
                assert!(
                    z.is_some(),
                    "{cell:?}: no corner where the ground crosses its side, at {place:?}"
                );
                let end = ends.0 == Some(*along) || ends.1 == Some(*along);
                if zs.len() == 1 && !end && !places.contains(&place) {
                    assert_eq!(
                        z,
                        Some(&zs[0]),
                        "{cell:?}: the crossing at {place:?} is not at the ground's elevation"
                    );
                }
            }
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

/// A site wholly inside one cell is one tile, its outline the site's, worked in four rounds: the
/// blocks round it, the outline (its cell is on the edge), the cell's points, then the tile.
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
    let tiles = tiles(&site, &points);
    assert_eq!(tiles.len(), 1);
    let (only, worked) = tiles.values().next().unwrap();
    assert_eq!(worked.rounds, 4);
    assert!(worked.outline);
    assert!(!worked.summary);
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
    let far = tiles(&site, &points).values().any(|(_, worked)| worked.far);
    assert!(far, "no tile asked for more cells");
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
    let all = Records::of(&site, &points).chunks.len();
    assert!(all >= 70, "{all}");
    let (_, loaded) = most(&tiles(&site, &points));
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
    let all = Records::of(&site, &points).chunks.len();
    let (_, loaded) = most(&tiles(&site, &points));
    assert!(loaded <= 17, "a tile loaded {loaded} of the {all} cells");
}

/// A survey every 2.5 m over 200 m square in cells 10 m across: a tile whose cell and eight
/// neighbours are clear of the outline's edge never reads the outline nor the summary, and is
/// worked in three rounds (its blocks, its nine cells' points, the tile); those near the edge read
/// the outline, and still never the summary.
#[test]
fn tiles_inside_never_read_the_outline() {
    let mut at = Vec::new();
    for i in 0..=80 {
        for j in 0..=80 {
            at.push([i * 2_500, j * 2_500, (i * 37 + j * 11) % 7 * 100]);
        }
    }
    let points = points_mm(&at);
    let mut settings = defaults();
    settings.cell = LEAST_CELL;
    let site = Site::of_points(settings, &points).unwrap();
    let width = site.cell().steps();
    let tiles = tiles(&site, &points);
    assert_eq!(tiles.len(), 400);
    let mut inner = 0;
    for (cell, (_, worked)) in &tiles {
        let clear = class_of(site.outline(), width, *cell) == Class::Inside
            && (-1..=1).all(|dj| {
                (-1..=1).all(|di| {
                    let near = cell.beside(di, dj).unwrap();
                    class_of(site.outline(), width, near) != Class::Edge
                })
            });
        assert!(!worked.summary, "{cell:?} read the summary");
        if clear {
            inner += 1;
            assert!(!worked.outline, "{cell:?} read the outline");
            assert_eq!(worked.rounds, 3, "{cell:?}");
            assert!(worked.cells <= 9, "{cell:?} read {} cells", worked.cells);
        }
    }
    // The 16 by 16 cells whose neighbours are all inside too.
    assert_eq!(inner, 16 * 16);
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
    let refused = work(&Records::of(&site, &points), Cell { i: 3, j: 3 });
    assert_eq!(refused.map(|_| ()), Err(SiteError::NoGround));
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

/// The promises of a site with a longest side kept, `longest_mm`: each tile's faces run
/// anticlockwise in its cell; every triangle of the ground wholly in the cell is a face exactly
/// when it is kept (no side longer); no face lies in a triangle not kept; the tile's rings are
/// its faces' sides with no face across, enclosing what the faces cover; and a place on a cell's
/// edge that two tiles both have is at one elevation. Gives twice the area the tiles cover.
fn holds_trimmed(at: &[[i64; 3]], cell_mm: i64, longest_mm: i64) -> i128 {
    let points = points_mm(at);
    let mut settings = defaults();
    settings.cell = mm(cell_mm);
    settings.longest = Some(mm(longest_mm));
    let site = Site::of_points(settings, &points).unwrap();
    let ground = Surface::of(&points).unwrap();
    let longest = i128::from(mm(longest_mm).steps());
    let short = |t: &[[i64; 3]; 3]| {
        (0..3).all(|k| {
            let (p, q) = (t[k], t[(k + 1) % 3]);
            let (dx, dy) = (i128::from(q[0] - p[0]), i128::from(q[1] - p[1]));
            dx * dx + dy * dy <= longest * longest
        })
    };
    let all: Vec<[[i64; 3]; 3]> = ground.faces().iter().map(|f| f.corners).collect();
    let kept: Vec<[[i64; 3]; 3]> = all.iter().copied().filter(|t| short(t)).collect();
    let dropped: Vec<[[i64; 3]; 3]> = all.iter().copied().filter(|t| !short(t)).collect();
    let width = site.cell().steps();
    let mut covered = 0_i128;
    let mut heights: BTreeMap<[i64; 2], i64> = BTreeMap::new();
    for (cell, (t, _)) in &tiles(&site, &points) {
        let [x0, y0, x1, y1] = cell.square(width).unwrap();
        let within = |p: &[i64; 3]| x0 <= p[0] && p[0] <= x1 && y0 <= p[1] && p[1] <= y1;
        let own: BTreeSet<[[i64; 3]; 3]> = t.faces.iter().map(|f| f.corners).collect();
        let mut faces_area = 0_i128;
        let mut sides: BTreeSet<([i64; 2], [i64; 2])> = BTreeSet::new();
        for f in &t.faces {
            let [a, b, c] = f.corners;
            assert!(orient(a, b, c) > 0, "{cell:?}: {f:?} is not anticlockwise");
            assert!(
                f.corners.iter().all(within),
                "{cell:?}: {f:?} leaves the cell"
            );
            faces_area += orient(a, b, c);
            let middle = [a[0] + b[0] + c[0], a[1] + b[1] + c[1], 0];
            for d in &dropped {
                let [p, q, r] = d.map(|p| [3 * p[0], 3 * p[1], 0]);
                assert!(
                    !(orient(p, q, middle) > 0
                        && orient(q, r, middle) > 0
                        && orient(r, p, middle) > 0),
                    "{cell:?}: {f:?} lies in {d:?}, which is not kept"
                );
            }
            for k in 0..3 {
                let (p, q) = (f.corners[k], f.corners[(k + 1) % 3]);
                sides.insert(([p[0], p[1]], [q[0], q[1]]));
            }
            for p in f.corners {
                if (p[0] == x0 || p[0] == x1 || p[1] == y0 || p[1] == y1)
                    && let Some(z) = heights.insert([p[0], p[1]], p[2])
                {
                    assert_eq!(z, p[2], "{cell:?}: {p:?} is at another elevation beside it");
                }
            }
        }
        for g in &kept {
            if g.iter().all(within) {
                assert!(own.contains(g), "{cell:?}: kept {g:?} is missing");
            }
        }
        for g in &dropped {
            if g.iter().all(within) {
                assert!(
                    !own.contains(g),
                    "{cell:?}: {g:?} is not kept but is a face"
                );
            }
        }
        let rings_area: i128 = t.rings.iter().map(|r| area(r)).sum();
        assert_eq!(faces_area, rings_area, "{cell:?}: faces and rings differ");
        let rim: BTreeSet<([i64; 2], [i64; 2])> = sides
            .iter()
            .filter(|(p, q)| !sides.contains(&(*q, *p)))
            .copied()
            .collect();
        let ring_sides: BTreeSet<([i64; 2], [i64; 2])> = t
            .rings
            .iter()
            .flat_map(|r| {
                (0..r.len()).map(move |k| {
                    let (p, q) = (r[k], r[(k + 1) % r.len()]);
                    ([p[0], p[1]], [q[0], q[1]])
                })
            })
            .collect();
        assert_eq!(
            rim, ring_sides,
            "{cell:?}: the rings are not the faces' edge"
        );
        if t.rings.len() == 1 && area(&t.rings[0]) > 0 {
            assert_eq!(t.outline, t.rings[0]);
        } else {
            assert_eq!(t.outline, [] as [[i64; 3]; 0]);
        }
        covered += faces_area;
    }
    covered
}

/// Twice an area of `mm2` square millimetres, in square grid steps.
fn twice_mm2(mm2: i128) -> i128 {
    2 * mm2 * i128::from(MM) * i128::from(MM)
}

/// A survey every 2.5 m over an L, 40 m square without its top right 20 m square: with a longest
/// side of 4 m kept, the long triangles across the notch go, and the tiles cover the L and the one
/// small triangle at the notch's inner corner, whose sides (2.5 m, 2.5 m and 3.5 m) are kept.
#[test]
fn a_longest_side_kept_cuts_the_notch_of_an_l() {
    let mut at = Vec::new();
    for i in 0..=16 {
        for j in 0..=16 {
            if i > 8 && j > 8 {
                continue;
            }
            at.push([i * 2_500, j * 2_500, (i * 37 + j * 11) % 7 * 100]);
        }
    }
    let covered = holds_trimmed(&at, 10_000, 4_000);
    assert_eq!(
        covered,
        twice_mm2(40_000 * 40_000 - 20_000 * 20_000 + 2_500 * 2_500 / 2)
    );
    // With every side kept, the same site covers its points' hull.
    let covered = holds_trimmed(&at, 10_000, 100_000);
    assert!(covered > twice_mm2(40_000 * 40_000 - 20_000 * 20_000));
}

/// A survey every 2.5 m over 30 m square without its point at the middle, in one cell 40 m
/// across: the four neighbours of the missing point make a diamond whose diagonals, 5 m, are longer
/// than the 4 m kept, so the tile is a ring with the diamond as its hole.
#[test]
fn a_gap_wider_than_the_longest_side_is_a_hole() {
    let mut at = Vec::new();
    for i in 0..=12 {
        for j in 0..=12 {
            if (i, j) != (6, 6) {
                at.push([
                    i * 2_500 + 1_000,
                    j * 2_500 + 1_000,
                    (i * 13 + j * 7) % 5 * 100,
                ]);
            }
        }
    }
    let covered = holds_trimmed(&at, 40_000, 4_000);
    assert_eq!(covered, twice_mm2(30_000 * 30_000 - 5_000 * 5_000 / 2));
    let points = points_mm(&at);
    let mut settings = defaults();
    settings.cell = mm(40_000);
    settings.longest = Some(mm(4_000));
    let site = Site::of_points(settings, &points).unwrap();
    let tiles = tiles(&site, &points);
    assert_eq!(tiles.len(), 1);
    let (only, _) = tiles.values().next().unwrap();
    assert_eq!(only.rings.len(), 2);
    assert!(area(&only.rings[0]) > 0 && area(&only.rings[1]) < 0);
}

/// Any small set of points over a few cells, with any longest side kept, keeps every promise.
#[test]
fn any_points_with_a_longest_side_keep_every_promise() {
    check!().with_type::<(u8, Vec<(u8, u8, u8)>)>().for_each(
        |(longest, picks): &(u8, Vec<(u8, u8, u8)>)| {
            let mut places = BTreeMap::new();
            for (x, y, z) in picks.iter().take(40) {
                let at = [
                    (i64::from(*x % 29) - 14) * 1_300 + i64::from(*z % 3) * 7,
                    (i64::from(*y % 29) - 14) * 1_300 + i64::from(*x % 5) * 11,
                ];
                places.entry(at).or_insert(i64::from(*z % 9) * 100);
            }
            let at: Vec<[i64; 3]> = places.iter().map(|(p, z)| [p[0], p[1], *z]).collect();
            if Surface::of(&points_mm(&at)).is_err() {
                return;
            }
            holds_trimmed(&at, 10_000, 1_000 + i64::from(*longest) * 100);
        },
    );
}

/// The edge a survey's ground would have with a longest side kept, worked out before the site is
/// made, is the edge its tiles have: for a survey every 2.5 m with its middle point missing, in one
/// cell 40 m across, the tile's rings' sides at 4 m (the square's 48 and the hole's 4), each with
/// the ground on its left, in order; at 100 m the square's alone; at 10 mm none; and a longest side
/// out of its range is refused.
#[test]
fn the_kept_edge_is_the_tiles_edge() {
    let mut at = Vec::new();
    for i in 0..=12 {
        for j in 0..=12 {
            if (i, j) != (6, 6) {
                at.push([
                    i * 2_500 + 1_000,
                    j * 2_500 + 1_000,
                    (i * 13 + j * 7) % 5 * 100,
                ]);
            }
        }
    }
    let points = points_mm(&at);
    let mut settings = defaults();
    settings.cell = mm(40_000);
    settings.longest = Some(mm(4_000));
    let site = Site::of_points(settings, &points).unwrap();
    let tiles = tiles(&site, &points);
    let (only, _) = tiles.values().next().unwrap();
    let mut sides: Vec<[[i64; 2]; 2]> = only
        .rings
        .iter()
        .flat_map(|r| {
            (0..r.len()).map(move |k| {
                let (p, q) = (r[k], r[(k + 1) % r.len()]);
                [[p[0], p[1]], [q[0], q[1]]]
            })
        })
        .collect();
    sides.sort_unstable();
    assert_eq!(sides.len(), 48 + 4);
    let none = Breaks::default();
    assert_eq!(kept_edge(&points, &none, mm(4_000)).unwrap(), sides);
    assert_eq!(kept_edge(&points, &none, mm(100_000)).unwrap().len(), 48);
    assert_eq!(
        kept_edge(&points, &none, LEAST_LONGEST).unwrap(),
        Vec::<[[i64; 2]; 2]>::new()
    );
    assert!(kept_edge(&points, &none, MOST_LONGEST).is_ok());
    for past in [
        Length::from_steps(LEAST_LONGEST.steps() - 1),
        Length::from_steps(MOST_LONGEST.steps() + 1),
    ] {
        assert_eq!(kept_edge(&points, &none, past), Err(SiteError::Longest));
    }
}

/// The breaklines `lines` (each a list of corners in millimetres, every corner a point of `at`)
/// as segments in grid steps, each passing [`check_breaks`] against those before it; the rest left
/// out.
fn kept_breaks(at: &[[i64; 3]], lines: &[Vec<[i64; 2]>], cell_mm: i64) -> Breaks {
    let points = points_mm(at);
    let corner = |c: [i64; 2]| {
        let p = points
            .at(Point {
                x: c[0] * MM,
                y: c[1] * MM,
            })
            .unwrap();
        p.corner()
    };
    let all: Vec<[i64; 3]> = points
        .points()
        .iter()
        .map(construct_site::SitePoint::corner)
        .collect();
    let mut kept: Vec<Segment> = Vec::new();
    for line in lines {
        for pair in line.windows(2) {
            let (p, q) = (corner(pair[0]), corner(pair[1]));
            if p == q {
                continue;
            }
            let s = segment(p, q);
            if check_breaks(&[s], &kept, &all, cell_mm * MM).is_ok() {
                kept.push(s);
            }
        }
    }
    Breaks::new(kept).unwrap()
}

/// Whether the segments `a` and `b` cross at a point inside both.
fn cross_inside(a: [[i64; 3]; 2], b: [[i64; 3]; 2]) -> bool {
    let (d1, d2) = (orient(a[0], a[1], b[0]), orient(a[0], a[1], b[1]));
    let (d3, d4) = (orient(b[0], b[1], a[0]), orient(b[0], b[1], a[1]));
    d1.signum() * d2.signum() < 0 && d3.signum() * d4.signum() < 0
}

/// Every promise of [`holds`] for a site with the breaklines `breaks` (each segment's ends points
/// of `at`, millimetres), the whole site's ground being the constrained one ([`Surface::of_breaks`]);
/// and each segment an edge of the ground: no face of any tile crosses one as the tile holds it
/// ([`held_piece`]), and a segment wholly in a cell is one of the tile's breaklines and a side of
/// its faces.
fn holds_breaks(at: &[[i64; 3]], breaks: &Breaks, cell_mm: i64, interval_mm: i64) {
    let points = points_mm(at);
    let mut settings = defaults();
    settings.cell = mm(cell_mm);
    settings.contours = ContourRule::new(mm(interval_mm), 5).unwrap();
    let site = Site::of_points(settings, &points).unwrap();
    let ground = Surface::of_breaks(&points, breaks).unwrap();
    let width = site.cell().steps();
    let records = Records::with(&site, &points, breaks);
    let tiles: BTreeMap<Cell, Tile> = site
        .tiles()
        .unwrap()
        .into_iter()
        .map(|cell| {
            let (t, _) = work(&records, cell).unwrap_or_else(|e| panic!("{cell:?}: {e}"));
            (cell, t)
        })
        .collect();
    let mut covered = 0_i128;
    for (cell, t) in &tiles {
        let [x0, y0, x1, y1] = cell.square(width).unwrap();
        let within = |p: &[i64; 3]| x0 <= p[0] && p[0] <= x1 && y0 <= p[1] && p[1] <= y1;
        let mut faces_area = 0_i128;
        for f in &t.faces {
            let [a, b, c] = f.corners;
            assert!(orient(a, b, c) > 0, "{cell:?}: {f:?} is not anticlockwise");
            assert!(
                f.corners.iter().all(within),
                "{cell:?}: {f:?} leaves the cell"
            );
            faces_area += orient(a, b, c);
            for k in 0..3 {
                let side = [f.corners[k], f.corners[(k + 1) % 3]];
                for s in breaks.segments() {
                    let ends = ([s[0][0], s[0][1]], [s[1][0], s[1][1]]);
                    let Some((p, q)) = held_piece(ends.0, ends.1, [x0, y0, x1, y1], site.outline())
                    else {
                        continue;
                    };
                    let held = [[p[0], p[1], 0], [q[0], q[1], 0]];
                    assert!(!cross_inside(side, held), "{cell:?}: {f:?} crosses {s:?}");
                }
            }
        }
        assert_eq!(
            faces_area,
            area(&t.outline),
            "{cell:?}: faces and outline differ"
        );
        covered += faces_area;
        let own: BTreeSet<[[i64; 3]; 3]> = t.faces.iter().map(|f| f.corners).collect();
        for f in ground.faces() {
            if f.corners.iter().all(within) {
                assert!(own.contains(&f.corners), "{cell:?}: {f:?} is missing");
            }
        }
        let sides: BTreeSet<[[i64; 2]; 2]> = t
            .faces
            .iter()
            .flat_map(|f| {
                (0..3).map(move |k| {
                    let (a, b) = (f.corners[k], f.corners[(k + 1) % 3]);
                    let (a, b) = ([a[0], a[1]], [b[0], b[1]]);
                    if a < b { [a, b] } else { [b, a] }
                })
            })
            .collect();
        for part in &t.breaks {
            assert!(
                sides.contains(part),
                "{cell:?}: {part:?} is not a side of its faces"
            );
        }
        for s in breaks.segments() {
            if s.iter().all(within) {
                let part = [[s[0][0], s[0][1]], [s[1][0], s[1][1]]];
                assert!(
                    t.breaks.contains(&part),
                    "{cell:?}: {s:?} is not among its breaklines"
                );
            }
        }
    }
    let hull = area(site.outline());
    assert!(covered >= hull, "the tiles do not cover the outline");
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

/// A survey grid 2.5 m square over four cells 10 m across with a kerb across it: a breakline of
/// two segments passing between the grid's points, so the ground's triangles would cross it; with
/// it kept, every tile follows it, crossing the cells' edges at its seams between grid steps, and
/// still meets the whole site's ground. A second line along a row, through each of its points,
/// lies along edges the ground has anyway.
#[test]
fn a_kerb_across_a_grid_is_followed_by_every_tile() {
    let mut at = Vec::new();
    for i in -4..=4 {
        for j in -4..=4 {
            at.push([i * 2500, j * 2500, (i * 37 + j * 11) % 7 * 100]);
        }
    }
    let lines = [
        vec![[-10_000, -7_500], [-2_500, -2_500], [5_000, 10_000]],
        vec![
            [-10_000, 7_500],
            [-7_500, 7_500],
            [-5_000, 7_500],
            [-2_500, 7_500],
            [0, 7_500],
        ],
    ];
    let breaks = kept_breaks(&at, &lines, 10_000);
    assert_eq!(breaks.len(), 6);
    holds_breaks(&at, &breaks, 10_000, 100);
    let points = points_mm(&at);
    let with = Surface::of_breaks(&points, &breaks).unwrap();
    assert_ne!(with.faces(), Surface::of(&points).unwrap().faces());
}

/// A breakline whose ends lie cells apart, with no point in the cells between: the tiles it
/// crosses read it from those cells' records alone, which hold no point.
#[test]
fn a_long_breakline_over_empty_cells_is_read_from_their_records() {
    let at = [
        [0, 0, 0],
        [60_000, 0, 500],
        [60_000, 60_000, 900],
        [0, 60_000, 300],
        [5_000, 30_000, 100],
        [55_000, 31_000, 700],
        [30_000, 2_000, 200],
        [31_000, 58_000, 800],
    ];
    let breaks = kept_breaks(&at, &[vec![[5_000, 30_000], [55_000, 31_000]]], 10_000);
    assert_eq!(breaks.len(), 1);
    holds_breaks(&at, &breaks, 10_000, 100);
    let points = points_mm(&at);
    let mut settings = defaults();
    settings.cell = mm(10_000);
    let site = Site::of_points(settings, &points).unwrap();
    let records = Records::with(&site, &points, &breaks);
    let empty: Vec<Cell> = records
        .breaks
        .keys()
        .filter(|c| records.chunks.get(c).is_some_and(Points::is_empty))
        .copied()
        .collect();
    assert!(empty.len() >= 3, "{empty:?}");
}

/// Breaklines along both slanted edges of a thin triangle cross a cell's side where the outline
/// does: each part ends at the tile's corner there, its place rounded outward as the outline's is
/// (down at the least end, up at the greatest), not to the nearest step, which here is the other
/// way at both ends.
#[test]
fn a_breakline_along_the_outline_ends_at_the_tiles_corner() {
    let at = [
        [-20_000, -20_000, 0],
        [-19_999, -20_000, 0],
        [-19_744, -9_504, 0],
    ];
    let lines = [
        vec![[-19_744, -9_504], [-20_000, -20_000]],
        vec![[-19_999, -20_000], [-19_744, -9_504]],
    ];
    let breaks = kept_breaks(&at, &lines, 10_000);
    assert_eq!(breaks.len(), 2);
    holds_breaks(&at, &breaks, 10_000, 100);
}

/// Any small set of points over a few cells, with any breaklines between them that pass the
/// commands' checks, keeps every promise.
#[test]
fn any_points_with_breaklines_keep_every_promise() {
    // Pairs of points to join, and places picked for the points.
    type Links = (Vec<(u8, u8)>, Vec<(u16, u16, u8)>);
    check!()
        .with_type::<Links>()
        .for_each(|(links, picks): &Links| {
            let mut places = BTreeMap::new();
            for (x, y, z) in picks.iter().take(40) {
                let at = [
                    i64::from(*x % 40_000) - 20_000,
                    i64::from(*y % 40_000) - 20_000,
                ];
                places.entry(at).or_insert(i64::from(*z) * 37);
            }
            let at: Vec<[i64; 3]> = places.iter().map(|(p, z)| [p[0], p[1], *z]).collect();
            if at.len() < 3 || Surface::of(&points_mm(&at)).is_err() {
                return;
            }
            let lines: Vec<Vec<[i64; 2]>> = links
                .iter()
                .take(12)
                .map(|(a, b)| {
                    let p = at[usize::from(*a) % at.len()];
                    let q = at[usize::from(*b) % at.len()];
                    vec![[p[0], p[1]], [q[0], q[1]]]
                })
                .collect();
            let breaks = kept_breaks(&at, &lines, 10_000);
            holds_breaks(&at, &breaks, 10_000, 100);
        });
}

/// A cell the site's edge passes through asks for the outline before any points, even where no
/// cell round it is on the edge: a site wholly inside one cell, the blocks round it read, asks for
/// its outline and nothing else.
#[test]
fn an_edge_cell_asks_for_the_outline_first() {
    let at = [
        [1000, 1000, 0],
        [6000, 2000, 500],
        [3000, 7000, 900],
        [4000, 4000, 300],
    ];
    let points = points_mm(&at);
    let site = Site::of_points(defaults(), &points).unwrap();
    let records = Records::of(&site, &points);
    let cell = Cell { i: 0, j: 0 };
    let none: BTreeMap<Cell, Points> = BTreeMap::new();
    let ask = |blocks: &BTreeMap<Block, Marks>| {
        let known = Known {
            points: &none,
            breaks: &BTreeMap::new(),
            blocks,
            outline: None,
            held: None,
            subdivided: false,
            index: &BTreeMap::new(),
            listed: None,
            subdivisions: &BTreeMap::new(),
        };
        tile(&known, site.cell().steps(), cell, site.contour_rule(), None).unwrap()
    };
    let mut blocks: BTreeMap<Block, Marks> = BTreeMap::new();
    let Step::Need(first) = ask(&blocks) else {
        panic!("built from nothing");
    };
    for block in first.blocks {
        let marks = records.marks.get(&block).cloned();
        blocks.insert(block, marks.unwrap_or_else(|| Marks::outside(block)));
    }
    let Step::Need(second) = ask(&blocks) else {
        panic!("built with no points");
    };
    assert!(second.outline);
    assert!(second.cells.is_empty());
    assert!(second.blocks.is_empty());
    assert!(!second.summary);
}

#[test]
fn an_inside_cell_beside_the_edge_asks_for_the_outline() {
    let mut at = Vec::new();
    for j in 0..4 {
        for i in 0..4 {
            at.push([i * 10_000, j * 10_000, (i + j) * 100]);
        }
    }
    let points = points_mm(&at);
    let mut settings = defaults();
    settings.cell = mm(10_000);
    let site = Site::of_points(settings, &points).unwrap();
    let records = Records::of(&site, &points);
    let width = site.cell().steps();
    let cell = Cell { i: 1, j: 1 };
    assert_eq!(class_of(site.outline(), width, cell), Class::Inside);
    let beside = cell.beside(-1, -1).unwrap();
    assert_eq!(class_of(site.outline(), width, beside), Class::Edge);
    let none: BTreeMap<Cell, Points> = BTreeMap::new();
    let ask = |blocks: &BTreeMap<Block, Marks>| {
        let known = Known {
            points: &none,
            breaks: &BTreeMap::new(),
            blocks,
            outline: None,
            held: None,
            subdivided: false,
            index: &BTreeMap::new(),
            listed: None,
            subdivisions: &BTreeMap::new(),
        };
        tile(&known, width, cell, site.contour_rule(), None).unwrap()
    };
    let mut blocks: BTreeMap<Block, Marks> = BTreeMap::new();
    let Step::Need(first) = ask(&blocks) else {
        panic!("built from nothing");
    };
    for block in first.blocks {
        let marks = records.marks.get(&block).cloned();
        blocks.insert(block, marks.unwrap_or_else(|| Marks::outside(block)));
    }
    let Step::Need(second) = ask(&blocks) else {
        panic!("built with no points");
    };
    assert!(second.outline);
    assert!(second.cells.is_empty());
}

/// A breakline's end at a point's place but at another elevation: the records disagree, and the
/// tile refuses them rather than keep either.
#[test]
fn a_breakline_end_at_a_point_s_place_and_another_elevation_is_refused() {
    let at = [
        [0, 0, 0],
        [20_000, 0, 500],
        [20_000, 20_000, 900],
        [0, 20_000, 300],
    ];
    let points = points_mm(&at);
    let mut settings = defaults();
    settings.cell = mm(10_000);
    let site = Site::of_points(settings, &points).unwrap();
    let across = segment([0, 0, 100 * MM], [20_000 * MM, 20_000 * MM, 900 * MM]);
    let records = Records::with(&site, &points, &Breaks::new(vec![across]).unwrap());
    assert_eq!(
        work(&records, Cell { i: 0, j: 0 }).map(|_| ()),
        Err(SiteError::Triangulation(
            "a breakline's end and a point stand at one place at two elevations".to_owned()
        ))
    );
}

/// A breakline passing just outside a cell's corner: it leaves the cell through the top half a
/// millimetre short of the corner, and its line meets the right side's line less than half a step
/// past the corner, a place that rounds onto the corner. It ends in the cell only where it truly
/// crosses a side, so the tile holds its part from its end inside to the top, and nothing more.
#[test]
fn a_breakline_just_outside_a_cell_corner_ends_where_it_crosses() {
    let at = [
        [0, 0, 0],
        [20_000, 0, 500],
        [20_000, 20_000, 900],
        [0, 20_000, 300],
        [3_599, 9_999, 200],
        [16_400, 10_001, 700],
    ];
    let breaks = kept_breaks(&at, &[vec![[3_599, 9_999], [16_400, 10_001]]], 10_000);
    assert_eq!(breaks.len(), 1);
    holds_breaks(&at, &breaks, 10_000, 100);
    let points = points_mm(&at);
    let mut settings = defaults();
    settings.cell = mm(10_000);
    let site = Site::of_points(settings, &points).unwrap();
    let records = Records::with(&site, &points, &breaks);
    let (tile, _) = work(&records, Cell { i: 0, j: 0 }).unwrap();
    assert_eq!(
        tile.breaks,
        [[
            [3_599 * MM, 9_999 * MM],
            [10_000 * MM - MM / 2, 10_000 * MM]
        ]]
    );
}
