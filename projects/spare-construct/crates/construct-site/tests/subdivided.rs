//! A sub-divided site's tiles (src/tile.rs, piece A135): the ground cut along each sub-division's
//! outline, each face its sub-division's or the site's own, the tiles of a cell edge still putting
//! the same corners along it, a longest side still held to the ground's own triangles, and what
//! each tile reads: the lists of the blocks under it, a wide triangle the site's listing first, and
//! only the sub-divisions those name.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, defaults, grid, id, material, mm, orient, points_mm};
use construct_site::{
    Block, Breaks, Cell, Known, Marks, Point, Points, Rings, Segment, Site, SiteError, SitePoint,
    Step, Subdivision, Tile, cells_of_segment, check_breaks, tile,
};
use kit_core::Id;
use std::collections::{BTreeMap, BTreeSet};

/// A site's records as its tiles read them, with its sub-divisions and the blocks listing each,
/// and each cell's breaklines.
struct Records<'a> {
    site: &'a Site,
    chunks: BTreeMap<Cell, Points>,
    breaks: BTreeMap<Cell, Breaks>,
    marks: BTreeMap<Block, Marks>,
    held: BTreeSet<Block>,
    index: BTreeMap<Block, BTreeSet<Id>>,
    subdivisions: BTreeMap<Id, Subdivision>,
}

impl<'a> Records<'a> {
    /// The records of `site` of `points`, with the sub-divisions `named`, each `(ID, rings)` in
    /// millimetres.
    fn of(site: &'a Site, points: &Points, named: &[(&str, Rings)]) -> Self {
        Self::with(site, points, named, &Breaks::default())
    }

    /// With the breaklines `breaks` too, each segment in every cell its line meets.
    fn with(site: &'a Site, points: &Points, named: &[(&str, Rings)], breaks: &Breaks) -> Self {
        let width = site.cell().steps();
        let mut by_cell: BTreeMap<Cell, Vec<_>> = BTreeMap::new();
        for p in points.points() {
            by_cell.entry(Cell::of(p.at, width)).or_default().push(*p);
        }
        let mut chunks: BTreeMap<Cell, Points> = by_cell
            .into_iter()
            .map(|(cell, list)| (cell, Points::new(list).unwrap()))
            .collect();
        let mut lines: BTreeMap<Cell, Vec<Segment>> = BTreeMap::new();
        for s in breaks.segments() {
            for cell in cells_of_segment(*s, width) {
                lines.entry(cell).or_default().push(*s);
            }
        }
        let breaks: BTreeMap<Cell, Breaks> = lines
            .into_iter()
            .map(|(cell, list)| (cell, Breaks::new(list).unwrap()))
            .collect();
        for cell in breaks.keys() {
            chunks.entry(*cell).or_default();
        }
        let cells: BTreeSet<Cell> = chunks.keys().copied().collect();
        let mut index: BTreeMap<Block, BTreeSet<Id>> = BTreeMap::new();
        let mut subdivisions = BTreeMap::new();
        for (name, rings) in named {
            let rings: Rings = rings
                .iter()
                .map(|ring| ring.iter().map(|p| p.map(|v| v * MM)).collect())
                .collect();
            let sub = Subdivision::new(id("S-1"), material("concrete-regular"), rings).unwrap();
            for block in sub.blocks(width).unwrap() {
                index.entry(block).or_default().insert(id(name));
            }
            subdivisions.insert(id(name), sub);
        }
        Self {
            site,
            marks: site.marks(&cells),
            held: cells.iter().map(|c| Block::of(*c)).collect(),
            chunks,
            breaks,
            index,
            subdivisions,
        }
    }
}

/// What one tile read: how many blocks' lists, whether the listing, and how many sub-divisions.
#[derive(Clone, Copy, Debug, Default)]
struct Read {
    index: usize,
    listing: bool,
    subdivisions: usize,
}

/// The tile of `cell`, worked as the regenerator works it from nothing read, each round what
/// [`tile`] asks for, never anything twice; with `subdivided`, the site's sub-divisions too.
fn work(records: &Records<'_>, cell: Cell, subdivided: bool) -> Result<(Tile, Read), SiteError> {
    let site = records.site;
    let mut points = BTreeMap::new();
    let mut breaks = BTreeMap::new();
    let mut blocks = BTreeMap::new();
    let mut outline: Option<Vec<[i64; 3]>> = None;
    let mut held: Option<BTreeSet<Block>> = None;
    let mut index: BTreeMap<Block, BTreeSet<Id>> = BTreeMap::new();
    let mut listed: Option<BTreeSet<Block>> = None;
    let mut subdivisions: BTreeMap<Id, Subdivision> = BTreeMap::new();
    for _ in 0..100 {
        let known = Known {
            points: &points,
            breaks: &breaks,
            blocks: &blocks,
            outline: outline.as_deref(),
            held: held.as_ref(),
            subdivided,
            index: &index,
            listed: listed.as_ref(),
            subdivisions: &subdivisions,
        };
        let step = tile(
            &known,
            site.cell().steps(),
            cell,
            site.contour_rule(),
            site.settings().longest,
        )?;
        let need = match step {
            Step::Built(built) => {
                let read = Read {
                    index: index.len(),
                    listing: listed.is_some(),
                    subdivisions: subdivisions.len(),
                };
                return Ok((built, read));
            }
            Step::Need(need) => need,
        };
        assert!(!need.is_empty(), "{cell:?} asked for nothing");
        if !subdivided {
            assert!(need.index.is_empty() && !need.listing && need.subdivisions.is_empty());
        }
        for near in need.cells {
            assert!(!points.contains_key(&near), "{near:?} asked for twice");
            points.insert(near, records.chunks.get(&near).cloned().unwrap());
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
        for block in need.index {
            assert!(
                !index.contains_key(&block),
                "{block:?}'s list asked for twice"
            );
            index.insert(
                block,
                records.index.get(&block).cloned().unwrap_or_default(),
            );
        }
        if need.listing {
            assert!(listed.is_none(), "the listing asked for twice");
            listed = Some(records.index.keys().copied().collect());
        }
        for sub in need.subdivisions {
            assert!(!subdivisions.contains_key(&sub), "{sub} asked for twice");
            let found = records.subdivisions.get(&sub).cloned();
            assert!(
                found.is_some(),
                "{sub} is listed by no block but was asked for"
            );
            subdivisions.insert(sub, found.unwrap());
        }
    }
    panic!("{cell:?} was never built");
}

/// Every tile of the records' site, `subdivided` or not.
fn tiles(records: &Records<'_>, subdivided: bool) -> BTreeMap<Cell, (Tile, Read)> {
    records
        .site
        .tiles()
        .unwrap()
        .into_iter()
        .map(|cell| {
            let worked =
                work(records, cell, subdivided).unwrap_or_else(|e| panic!("{cell:?}: {e}"));
            (cell, worked)
        })
        .collect()
}

/// A site of `at` (millimetres) with cells `cell_mm` across and a longest side `longest_mm` kept.
fn site_of(at: &[[i64; 3]], cell_mm: i64, longest_mm: Option<i64>) -> (Site, Points) {
    let points = points_mm(at);
    let mut settings = defaults();
    settings.cell = mm(cell_mm);
    settings.longest = longest_mm.map(mm);
    (Site::of_points(settings, &points).unwrap(), points)
}

/// A rectangle's ring in millimetres, anticlockwise.
fn rectangle(x0: i64, y0: i64, x1: i64, y1: i64) -> Rings {
    vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]]
}

/// Twice the plan area of `faces`, in grid steps.
fn twice_area<'a>(faces: impl Iterator<Item = &'a [[i64; 3]; 3]>) -> i128 {
    faces.map(|t| orient(t[0], t[1], t[2])).sum()
}

/// Where a face's middle is against the rectangle `[x0, y0, x1, y1]` (millimetres): inside or
/// outside it by more than a grid step, else `None`.
fn against(t: &[[i64; 3]; 3], rect: [i64; 4]) -> Option<bool> {
    let middle = [0, 1].map(|k| (t[0][k] + t[1][k] + t[2][k]) as f64 / 3.0);
    let [x0, y0, x1, y1] = rect.map(|v| (v * MM) as f64);
    let gap = (middle[0] - x0)
        .min(x1 - middle[0])
        .min(middle[1] - y0)
        .min(y1 - middle[1]);
    if gap > 1.0 {
        Some(true)
    } else if gap < -1.0 {
        Some(false)
    } else {
        None
    }
}

/// The corners of each tile's faces on each side of its cell, by the side's line: the tiles of a
/// cell edge put the same corners along it.
fn meet_along_edges(tiles: &BTreeMap<Cell, (Tile, Read)>) {
    let on = |t: &Tile, x: Option<i64>, y: Option<i64>| -> BTreeSet<[i64; 3]> {
        t.faces
            .iter()
            .flat_map(|f| f.corners)
            .filter(|p| x.is_none_or(|x| p[0] == x) && y.is_none_or(|y| p[1] == y))
            .collect()
    };
    for (cell, (t, _)) in tiles {
        let [_, _, x1, y1] = t.square;
        if let Some((right, _)) = tiles.get(&Cell {
            i: cell.i + 1,
            j: cell.j,
        }) {
            assert_eq!(
                on(t, Some(x1), None),
                on(right, Some(x1), None),
                "{cell:?} and the cell east of it"
            );
        }
        if let Some((above, _)) = tiles.get(&Cell {
            i: cell.i,
            j: cell.j + 1,
        }) {
            assert_eq!(
                on(t, None, Some(y1)),
                on(above, None, Some(y1)),
                "{cell:?} and the cell north of it"
            );
        }
    }
}

/// A survey every 12.5 m over 100 m, its elevations rising and falling.
fn survey() -> Vec<[i64; 3]> {
    grid(9, 12_500, |i, j| (i * 37 + j * 11) % 7 * 100)
}

/// With no sub-division near, a sub-divided site's tiles are the tiles it had before: the cut
/// along no outline keeps every triangle as it is.
#[test]
fn with_none_near_the_tiles_are_as_before() {
    let (site, points) = site_of(&survey(), 10_000, None);
    // A sub-division well clear of the site.
    let records = Records::of(
        &site,
        &points,
        &[("Far", rectangle(500_000, 0, 520_000, 20_000))],
    );
    let before = tiles(&records, false);
    let after = tiles(&records, true);
    assert_eq!(before.len(), after.len());
    for (cell, (old, _)) in &before {
        let (new, read) = &after[cell];
        assert_eq!(
            (
                &new.faces,
                &new.outline,
                &new.rings,
                &new.breaks,
                &new.contours
            ),
            (
                &old.faces,
                &old.outline,
                &old.rings,
                &old.breaks,
                &old.contours
            ),
            "{cell:?}"
        );
        assert!(old.regions.is_empty() && old.subdivisions.is_empty());
        assert_eq!(new.regions, vec![None; new.faces.len()], "{cell:?}");
        assert_eq!(new.subdivisions, [] as [kit_core::Id; 0]);
        assert!(
            read.index > 0 && read.subdivisions == 0,
            "{cell:?}: {read:?}"
        );
    }
}

/// A sub-division across many cells takes its ground in every tile: each face its own inside it
/// and the site's outside, its faces together its area to within the half step snap rounding moves
/// its sides, every corner on the ground to within a step, and the tiles still meet.
#[test]
fn a_sub_division_takes_its_ground_in_every_tile() {
    // On the plane z = (x + y) / 12.5 every corner of the ground is a whole millimetre.
    let at = grid(9, 12_500, |i, j| (i + j) * 1_000);
    let (site, points) = site_of(&at, 10_000, None);
    let rect = [21_000, 14_300, 78_700, 66_100];
    let records = Records::of(
        &site,
        &points,
        &[("Path", rectangle(rect[0], rect[1], rect[2], rect[3]))],
    );
    let tiles = tiles(&records, true);
    let mut inside = 0_i128;
    for (cell, (t, read)) in &tiles {
        assert_eq!(t.regions.len(), t.faces.len(), "{cell:?}");
        for (f, region) in t.faces.iter().zip(&t.regions) {
            if let Some(want) = against(&f.corners, rect) {
                assert_eq!(region.is_some(), want, "{cell:?}: {f:?}");
            }
            if region.is_some() {
                inside += twice_area(std::iter::once(&f.corners));
            }
            for p in f.corners {
                // 2 (x + y) / 25, each new corner rounded once from corners rounded once: within
                // a step of it.
                let off = 25 * i128::from(p[2]) - 2 * i128::from(p[0] + p[1]);
                assert!(off.abs() <= 25, "{cell:?}: {p:?} is off the ground");
            }
        }
        let used = t.regions.iter().any(Option::is_some);
        assert_eq!(
            t.subdivisions,
            if used { vec![id("Path")] } else { Vec::new() },
            "{cell:?}"
        );
        assert!(t.regions.iter().flatten().all(|r| *r == 0));
        assert!(read.subdivisions <= 1);
    }
    let [x0, y0, x1, y1] = rect.map(|v| i128::from(v * MM));
    let want = 2 * (x1 - x0) * (y1 - y0);
    let room = 2 * (x1 - x0 + y1 - y0);
    assert!((inside - want).abs() <= room, "{inside} against {want}");
    meet_along_edges(&tiles);
}

/// A sub-division that runs past the site's edge is cut at it: the tiles still fill the site, and
/// its ground is the part inside the site.
#[test]
fn a_sub_division_past_the_site_edge_is_cut_at_it() {
    let (site, points) = site_of(&survey(), 10_000, None);
    let records = Records::of(
        &site,
        &points,
        &[("Lawn", rectangle(60_300, -7_100, 131_900, 41_700))],
    );
    let plain = tiles(&records, false);
    let tiles = tiles(&records, true);
    let all = |set: &BTreeMap<Cell, (Tile, Read)>| {
        twice_area(
            set.values()
                .flat_map(|(t, _)| t.faces.iter().map(|f| &f.corners)),
        )
    };
    assert_eq!(all(&tiles), all(&plain));
    let inside = twice_area(tiles.values().flat_map(|(t, _)| {
        t.faces
            .iter()
            .zip(&t.regions)
            .filter(|(_, r)| r.is_some())
            .map(|(f, _)| &f.corners)
    }));
    let [x0, y0, x1, y1] = [60_300, 0, 100_000, 41_700].map(|v| i128::from(v * MM));
    let want = 2 * (x1 - x0) * (y1 - y0);
    let room = 2 * (x1 - x0 + y1 - y0);
    assert!((inside - want).abs() <= room, "{inside} against {want}");
    meet_along_edges(&tiles);
}

/// Two sub-divisions side by side share their side: the faces either side of it are each one's.
#[test]
fn sub_divisions_side_by_side_share_their_side() {
    let (site, points) = site_of(&survey(), 10_000, None);
    let (a, b) = (
        [10_000, 10_000, 45_300, 60_000],
        [45_300, 10_000, 90_000, 60_000],
    );
    let records = Records::of(
        &site,
        &points,
        &[
            ("A", rectangle(a[0], a[1], a[2], a[3])),
            ("B", rectangle(b[0], b[1], b[2], b[3])),
        ],
    );
    let tiles = tiles(&records, true);
    let mut sums: BTreeMap<Id, i128> = BTreeMap::new();
    for (cell, (t, _)) in &tiles {
        for (f, region) in t.faces.iter().zip(&t.regions) {
            let named = region.map(|r| t.subdivisions[r].clone());
            if let Some(name) = &named {
                *sums.entry(name.clone()).or_default() += twice_area(std::iter::once(&f.corners));
            }
            if against(&f.corners, a) == Some(true) {
                assert_eq!(named, Some(id("A")), "{cell:?}: {f:?}");
            }
            if against(&f.corners, b) == Some(true) {
                assert_eq!(named, Some(id("B")), "{cell:?}: {f:?}");
            }
        }
    }
    for (name, rect) in [("A", a), ("B", b)] {
        let [x0, y0, x1, y1] = rect.map(|v| i128::from(v * MM));
        let want = 2 * (x1 - x0) * (y1 - y0);
        let room = 2 * (x1 - x0 + y1 - y0);
        let got = sums[&id(name)];
        assert!((got - want).abs() <= room, "{name}: {got} against {want}");
    }
    meet_along_edges(&tiles);
}

/// A tile reads the lists of the blocks under the triangles it cuts and only the sub-divisions
/// they name: one far from a sub-division reads none of it.
#[test]
fn a_tile_reads_only_the_sub_divisions_near_it() {
    let (site, points) = site_of(&survey(), 10_000, None);
    let records = Records::of(
        &site,
        &points,
        &[("Near", rectangle(2_100, 2_300, 7_900, 7_700))],
    );
    // Cells of 10 m make blocks of 40 m: the sub-division's block and those round it list it.
    let (near, read) = work(&records, Cell { i: 0, j: 0 }, true).unwrap();
    assert_eq!(read.subdivisions, 1);
    assert!(!read.listing);
    assert_eq!(near.subdivisions, vec![id("Near")]);
    let (far, read) = work(&records, Cell { i: 9, j: 9 }, true).unwrap();
    assert_eq!(read.subdivisions, 0);
    assert!(read.index > 0);
    assert_eq!(far.subdivisions, [] as [kit_core::Id; 0]);
}

/// A triangle over more than 64 blocks reads the site's listing of the blocks that list
/// sub-divisions first, then only the lists of those under it.
#[test]
fn a_wide_triangle_reads_the_listing_first() {
    // Four points a kilometre apart with cells of 10 m: each triangle is over hundreds of blocks.
    let at = [
        [0, 0, 0],
        [1_000_000, 0, 1_000],
        [1_000_000, 1_000_000, 2_000],
        [0, 1_000_000, 500],
    ];
    let (site, points) = site_of(&at, 10_000, None);
    let records = Records::of(
        &site,
        &points,
        &[("Pond", rectangle(500_300, 400_700, 520_100, 430_900))],
    );
    let (t, read) = work(&records, Cell { i: 50, j: 41 }, true).unwrap();
    assert!(read.listing);
    assert!(read.index <= records.index.len(), "{read:?}");
    assert_eq!(read.subdivisions, 1);
    assert_eq!(t.subdivisions, vec![id("Pond")]);
    assert!(t.regions.iter().any(Option::is_some));
    assert!(t.regions.iter().any(Option::is_none));
}

/// With a longest side kept, each part of the cut is kept where the ground's triangle it is cut
/// from is: the notch of an L stays cut, and a sub-division over the whole L takes every face left.
#[test]
fn a_longest_side_is_held_to_the_grounds_own_triangles() {
    let mut at = Vec::new();
    for i in 0..=16 {
        for j in 0..=16 {
            if i > 8 && j > 8 {
                continue;
            }
            at.push([i * 2_500, j * 2_500, (i * 37 + j * 11) % 7 * 100]);
        }
    }
    let (site, points) = site_of(&at, 10_000, Some(4_000));
    let records = Records::of(
        &site,
        &points,
        &[("All", rectangle(-1_000, -1_000, 41_000, 41_000))],
    );
    let plain = tiles(&records, false);
    let cut = tiles(&records, true);
    let all = |set: &BTreeMap<Cell, (Tile, Read)>| {
        twice_area(
            set.values()
                .flat_map(|(t, _)| t.faces.iter().map(|f| &f.corners)),
        )
    };
    assert_eq!(all(&cut), all(&plain));
    for (cell, (t, _)) in &cut {
        assert!(t.regions.iter().all(Option::is_some), "{cell:?}");
    }
}

/// A tile clear of the site's edge, cut along a sub-division, whose triangles reach past the nine
/// cells round it (points every 25 m, cells of 10 m) reads the site's outline, as a part's corner
/// could be outside it, and its faces still cover its cell exactly, the tiles side by side putting
/// the same corners along their edges.
#[test]
fn far_corners_of_the_cut_read_the_outline_and_cover_the_cell() {
    let at = grid(9, 25_000, |i, j| (i * 37 + j * 11) % 7 * 100);
    let (site, points) = site_of(&at, 10_000, None);
    let records = Records::of(
        &site,
        &points,
        &[("Bed", rectangle(91_300, 92_100, 108_700, 107_900))],
    );
    let mut tiles = BTreeMap::new();
    for i in 8..=11 {
        for j in 8..=11 {
            let cell = Cell { i, j };
            let worked = work(&records, cell, true).unwrap();
            let [x0, y0, x1, y1] = worked.0.square.map(i128::from);
            assert_eq!(
                twice_area(worked.0.faces.iter().map(|f| &f.corners)),
                2 * (x1 - x0) * (y1 - y0),
                "{cell:?}"
            );
            tiles.insert(cell, worked);
        }
    }
    assert!(
        tiles
            .values()
            .any(|(t, _)| t.regions.iter().any(Option::is_some))
    );
    meet_along_edges(&tiles);
}

/// With a longest side kept, a sub-divided tile draws the plain tile's contours: over the ground's
/// own triangles that meet its cell and are short enough, never over the long ones across the
/// notch of an L (elevations to 3 m, a contour every metre).
#[test]
fn a_sub_divided_tile_draws_the_plain_tile_s_contours() {
    let mut at = Vec::new();
    for i in 0..=16 {
        for j in 0..=16 {
            if i > 8 && j > 8 {
                continue;
            }
            at.push([i * 2_500, j * 2_500, (i * 37 + j * 11) % 7 * 500]);
        }
    }
    let (site, points) = site_of(&at, 10_000, Some(4_000));
    let records = Records::of(
        &site,
        &points,
        &[("All", rectangle(-1_000, -1_000, 41_000, 41_000))],
    );
    let plain = tiles(&records, false);
    let cut = tiles(&records, true);
    assert!(plain.values().any(|(t, _)| !t.contours.is_empty()));
    for (cell, (t, _)) in &cut {
        assert_eq!(t.contours, plain[cell].0.contours, "{cell:?}");
    }
}

/// A wide triangle reads only the listed blocks inside its box on both axes: on a site of two
/// kilometre squares, one above the other, a tile in the lower square reads the pond near it and
/// not the bed above the lower square, in its columns but not its rows.
#[test]
fn a_wide_triangle_reads_only_the_blocks_in_its_box() {
    let at = [
        [0, 0, 0],
        [1_000_000, 0, 1_000],
        [1_000_000, 1_000_000, 2_000],
        [0, 1_000_000, 500],
        [1_000_000, 2_000_000, 1_500],
        [0, 2_000_000, 700],
    ];
    let (site, points) = site_of(&at, 10_000, None);
    let records = Records::of(
        &site,
        &points,
        &[
            ("Pond", rectangle(500_300, 400_700, 520_100, 430_900)),
            ("Bed", rectangle(500_300, 1_500_700, 520_100, 1_530_900)),
        ],
    );
    let (t, read) = work(&records, Cell { i: 50, j: 41 }, true).unwrap();
    assert!(read.listing);
    assert_eq!(read.subdivisions, 1, "{read:?}");
    assert_eq!(t.subdivisions, vec![id("Pond")]);
}

/// A breakline through a sub-division is kept in the cut tiles wherever the plain tiles keep it,
/// bent where the outline crosses it and never off its own line (a crossing rounded to the grid
/// at most a step away): from the survey's point at 12.5 m, 25 m to the one at 50 m, 37.5 m,
/// through a bed it enters on the west and leaves on the east.
#[test]
fn breaklines_through_a_sub_division_stay_on_their_line() {
    let at = survey();
    let (site, points) = site_of(&at, 10_000, None);
    let corner = |x: i64, y: i64| {
        points
            .at(Point {
                x: x * MM,
                y: y * MM,
            })
            .unwrap()
            .corner()
    };
    let (a, b) = (corner(12_500, 25_000), corner(50_000, 37_500));
    let line: Segment = [a, b];
    let all: Vec<[i64; 3]> = points.points().iter().map(SitePoint::corner).collect();
    assert!(check_breaks(&[line], &[], &all, 10_000 * MM).is_ok());
    let records = Records::with(
        &site,
        &points,
        &[("Bed", rectangle(20_300, 21_100, 33_700, 33_900))],
        &Breaks::new(vec![line]).unwrap(),
    );
    let plain = tiles(&records, false);
    let cut = tiles(&records, true);
    assert!(plain.values().any(|(t, _)| !t.breaks.is_empty()));
    let [dx, dy] = [b[0] - a[0], b[1] - a[1]].map(i128::from);
    let mut through = 0;
    for (cell, (t, _)) in &cut {
        assert_eq!(
            t.breaks.is_empty(),
            plain[cell].0.breaks.is_empty(),
            "{cell:?}"
        );
        for p in t.breaks.iter().flatten() {
            let off = dx * i128::from(p[1] - a[1]) - dy * i128::from(p[0] - a[0]);
            assert!(
                off * off <= dx * dx + dy * dy,
                "{cell:?}: {p:?} is off the line"
            );
            assert!((a[0] - 1..=b[0] + 1).contains(&p[0]), "{cell:?}: {p:?}");
        }
        if !t.breaks.is_empty() && t.regions.iter().any(Option::is_some) {
            through += 1;
        }
    }
    assert!(through > 0);
}
