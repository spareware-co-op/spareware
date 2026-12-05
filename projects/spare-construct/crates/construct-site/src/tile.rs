//! One tile of a site's ground (job 14.16): the ground over one cell of the site's grid
//! ([`crate::cells`]), cut where the cell's edges cross it, so that a site of millions of points
//! is built, changed and drawn a cell at a time, and the tiles beside it meet it with no gap.
//!
//! **What it is** ([`tile`]): the site's ground ([`crate::Surface`]: the Delaunay triangulation of
//! all its points, ties settled by the lower diagonal) inside the cell, worked from the cells near
//! it and never from the whole site. Every triangle of the ground with all three corners in the
//! cell is kept exactly. The triangles the cell's edges cut are made again inside the cell through
//! the places where the ground's edges cross the cell's edges, so the ground there passes through
//! every point it passed through, and through those crossings at the ground's own elevation (each
//! rounded to the nearest grid step along the cell's edge, its elevation to the nearest step).
//!
//! **Tiles meet with no gap.** A crossing is worked from the ground's edge and the grid line alone,
//! so the two tiles of a cell edge put the very same corners along it: their solids share every
//! corner on the edge, and the ground runs on across it. A cell corner inside the outline takes the
//! ground's elevation there, the same in all four tiles that share it.
//!
//! **Where the site ends.** A tile is the cell cut by the site's outline. Where the outline crosses
//! a cell's edge the crossing is rounded outwards, away from the ground, so that no point is ever
//! left outside its tile; its elevation is the outline's there. Where such a rounding lands on a
//! cell corner outside the outline, the corner takes the elevation of the nearest such crossing on
//! the corner's two grid lines (the first of them, in a fixed order, at equal distance), so the
//! tiles sharing it agree.
//!
//! **Worked from the cells near it** ([`Step`]): the ground of the points of the cells loaded so
//! far is the site's ground inside the cell when every triangle meeting the cell has its circle in
//! loaded cells or cells that hold no point (no other point can then be inside it, so it is a
//! triangle of the whole site's ground, and four points on one circle settle the same way whatever
//! else is near), and every edge of their outline that meets the cell is an edge of the site's
//! outline (so the whole site's ground reaches no further into the cell); where it is not, the
//! tile first asks for the cells holding the ends of the site's outline edges that meet the cell,
//! then for those holding the part of the site's outline beyond each loaded edge short of it, so a
//! long edge is reached in one step. The circle of a long thin triangle along the site's edge can
//! be kilometres across while the ground inside it is a sliver along the edge, so a triangle asks
//! only for the cells under the part of its circle a point of the site could stand in
//! (`reach`), never every cell its circle's box spans. Otherwise [`tile`] names what it needs
//! next ([`Need`]), and the caller reads it and asks again: it starts with the blocks of the cell
//! and the eight round it, then the points of those that hold some; where that is not enough it
//! takes the nearest cells holding points, ring by ring round the cell, so a tile over wide empty
//! ground reaches its points in one step rather than a cell at a time; and a site's ground is
//! reached in the end, at worst with every cell holding points loaded.
//!
//! **Breaklines** ([`crate::breaks`]): the ground then is the constrained Delaunay triangulation
//! of the points that keeps every segment as an edge, no point inside a triangle's circle that the
//! triangle can see past the segments. A tile triangulates the points loaded and every segment the
//! loaded cells hold (an end in a cell not loaded taken from the segment), keeping each. The
//! reading above is unchanged and still enough: each segment is kept in every cell its line meets,
//! so reading the cells under a triangle's circle that hold points or segments reads every point in
//! the circle and every segment that could cross the triangle or hide a point from it, and the
//! triangle is then one of the whole site's ground exactly when it is one of the loaded points'.
//! The tie rule never flips a segment. The cut keeps each segment's part in the cell as an edge,
//! so the faces it makes follow it too. With no segment, nothing is done differently.
//!
//! **Sub-divisions** ([`crate::subdivision`]): on a site that has any, the ground's triangles
//! meeting the cell's square grown a step are first cut along the sub-divisions' outlines
//! ([`mod@crate::refine`]), the triangles within two steps of them bending their edges, and those parts
//! are then cut to the cell as above, each piece of outline kept as an edge but not drawn as a
//! breakline. So each of those triangles, and each within two steps of them, must be one of the
//! whole site's ground: the reading above is done for them all, and the loaded points' outline must
//! be the site's wherever it comes within two steps of them. The sub-divisions are those the blocks
//! under the triangles cut list (a triangle over more than 64 blocks reads the site's listing of
//! the blocks that list any first), each read whole. Each face is then the site's own or that of
//! the sub-division a ray from its middle finds it in ([`Tile::regions`]). A part of the cut with a
//! corner outside the site's outline (where snap rounding bends the site's edge out, by at most
//! half a step) is left out, with the pieces at that corner, and the cut fills its place from the
//! other corners, as it fills the cell's edge; a tile that has not read the outline reads it first
//! when such a part could be one. A site with no sub-division reads no list and is cut exactly as
//! before.
//!
//! **Read only where it is needed.** Which cells hold points, and how the outline reaches each,
//! come from the blocks of 4 by 4 cells round the tile ([`crate::blocks`]); a question over more
//! than 64 blocks reads the site's summary of which blocks hold points first. A cell inside the
//! outline whose eight neighbours are clear of its edge needs no outline: the outline is the box of
//! the nine there, so such a tile reads the outline only if a triangle near it reaches the site's
//! edge. So a point changed builds again the tiles round it, an outline changed only the tiles
//! along the edge that read it, and no change to one cell reaches a record every tile reads.
//!
//! **Refused, in words** ([`SiteError`]): a cell that holds none of the site's ground; anything
//! that cannot happen for a site whose records are in step (two kept edges crossing), kept as a
//! value, never a crash.
//!
//! Method: the triangles are spade's (unconstrained, then constrained for the cut), the tie rule
//! and the order are [`crate::surface`]'s; every place and elevation is a fraction of whole numbers
//! (`crate::exact`), rounded once. Cutting a triangulation into tiles along a grid and
//! re-triangulating the cut triangles is how large terrain models are kept in tiles (for instance
//! the TU Delft course on terrain, GEO1015, "Spatial extent and tiling"); the rest is ours.

#![allow(
    clippy::many_single_char_names,
    reason = "points and triangles' corners named as geometry names them: a, b, c, k, p, q"
)]

use crate::blocks::{Class, Mark, Marks};
use crate::breaks::{Breaks, Segment, meets_square};
use crate::cells::{BLOCK, Block, Cell, cells_meeting};
use crate::contours::{Contour, ContourRule, contours_in};
use crate::error::SiteError;
use crate::exact::Ratio;
use crate::hull::{self, Axis, End, orient, plan};
use crate::points::{Points, SitePoint};
use crate::refine::{Refined, Rings, refine_with};
use crate::subdivision::Subdivision;
use crate::surface::{self, Face, Mesh, OUTSIDE, turned};
use construct_params::Length;
use construct_solver::Point;
use kit_core::Id;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// The ground over one cell: its faces, anticlockwise seen from above, and its outline (the cell
/// cut by the site's outline), anticlockwise from its least corner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    /// Its faces, by their corners.
    pub faces: Vec<Face>,
    /// Its outline, holding every corner on its edges, when it is one ring running anticlockwise;
    /// none otherwise (a site with a longest side kept, [`Tile::rings`]).
    pub outline: Vec<[i64; 3]>,
    /// Its rings: its outline alone, or, for a site with a longest side kept, the sides of its
    /// faces with no face across, joined into rings round each piece (anticlockwise) and each hole
    /// (clockwise), each from its least corner, by their least corners; none for a cell with no
    /// triangle kept.
    pub rings: Vec<Vec<[i64; 3]>>,
    /// The cell's square `[x0, y0, x1, y1]`: an outline edge along one of its sides is shared
    /// with the tile beside it, any other is the site's own edge.
    pub square: [i64; 4],
    /// The parts in the cell of the site's breaklines, each `[[x, y], [x, y]]` from its lesser end,
    /// in order: those along a side of its faces.
    pub breaks: Vec<[[i64; 2]; 2]>,
    /// The site's contours in the cell ([`contours_in`]).
    pub contours: Vec<Contour>,
    /// Each face's sub-division, by its place in [`Tile::subdivisions`]; none for the site's own
    /// ground. Empty for a site with no sub-division.
    pub regions: Vec<Option<usize>>,
    /// The sub-divisions the faces lie in, by ID, in order.
    pub subdivisions: Vec<Id>,
}

impl Tile {
    /// Whether the outline edge from `p` to `q` runs along the cell's edge, shared with the tile
    /// beside it, rather than along the site's own edge.
    #[must_use]
    pub fn shared(&self, p: [i64; 2], q: [i64; 2]) -> bool {
        let [x0, y0, x1, y1] = self.square;
        (p[0] == q[0] && (p[0] == x0 || p[0] == x1)) || (p[1] == q[1] && (p[1] == y0 || p[1] == y1))
    }
}

/// What [`tile`] gives: the tile, or what to read before it can be worked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The tile.
    Built(Tile),
    /// What to read next.
    Need(Need),
}

/// What a tile has read so far.
#[derive(Clone, Copy, Debug)]
pub struct Known<'a> {
    /// Each cell read, with its points (none for a cell with no record).
    pub points: &'a BTreeMap<Cell, Points>,
    /// Each cell read that the segments of breaklines meet, with them.
    pub breaks: &'a BTreeMap<Cell, Breaks>,
    /// Each block read, with its marks (a block with no record marked as one).
    pub blocks: &'a BTreeMap<Block, Marks>,
    /// The site's outline, once read.
    pub outline: Option<&'a [[i64; 3]]>,
    /// The blocks holding points, from the site's summary, once read.
    pub held: Option<&'a BTreeSet<Block>>,
    /// Whether the site has sub-divisions: only then are the three below read.
    pub subdivided: bool,
    /// Each block read for its sub-divisions, with those it lists (none for a block with no
    /// record).
    pub index: &'a BTreeMap<Block, BTreeSet<Id>>,
    /// The blocks that list sub-divisions, from the site's listing, once read.
    pub listed: Option<&'a BTreeSet<Block>>,
    /// Each sub-division read, by ID.
    pub subdivisions: &'a BTreeMap<Id, Subdivision>,
}

impl Known<'_> {
    /// `cell`'s mark, `None` while its block is not read.
    fn mark(&self, cell: Cell) -> Option<Mark> {
        self.blocks
            .get(&Block::of(cell))
            .map(|marks| marks.mark(cell))
    }
}

/// What a tile asks for before it can be worked: never anything read already.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Need {
    /// Cells whose points to read.
    pub cells: BTreeSet<Cell>,
    /// Blocks whose marks to read.
    pub blocks: BTreeSet<Block>,
    /// Whether to read the site's outline.
    pub outline: bool,
    /// Whether to read the site's summary.
    pub summary: bool,
    /// Blocks whose lists of sub-divisions to read.
    pub index: BTreeSet<Block>,
    /// Whether to read the site's listing of the blocks that list sub-divisions.
    pub listing: bool,
    /// Sub-divisions to read, by ID.
    pub subdivisions: BTreeSet<Id>,
}

impl Need {
    /// Whether it asks for nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
            && self.blocks.is_empty()
            && !self.outline
            && !self.summary
            && self.index.is_empty()
            && !self.listing
            && self.subdivisions.is_empty()
    }
}

/// The most blocks a question about where points are reads one by one; over more, it reads the
/// site's summary first and then only the blocks it lists.
const WIDE: u64 = 64;

/// Bounds within which every place of a site lies when its outline is not read: past 2^40 grid
/// steps from the origin either way.
const PLANE: [i64; 4] = [-(1 << 41), -(1 << 41), 1 << 41, 1 << 41];

/// A tile's corners by place and its kept edges, by the corners' numbers.
type Corners = (Vec<[i64; 3]>, BTreeSet<[usize; 2]>);

/// A tile's corners and edges, and the cell it is cut to.
struct Cut<'a> {
    outline: &'a [[i64; 3]],
    square: [i64; 4],
    /// Every point loaded, by `x`, then `y`.
    at: &'a [[i64; 3]],
    /// The ground's triangles that meet the cell.
    near: Vec<[[i64; 3]; 3]>,
    /// The breaklines' segments that meet the cell.
    breaks: Vec<Segment>,
    /// The pieces of the sub-divisions' outlines that meet the cell: kept as edges, never drawn.
    seams: Vec<Segment>,
}

/// The tile over `cell` of a site whose cells are `size` grid steps across, from what has been read
/// so far, `known` (a cell loaded with no points holds none), as the module header says, with the
/// site's contours in the cell by `rule`; or what to read first.
///
/// # Errors
/// [`SiteError::NoGround`] for a cell the outline does not reach into; [`SiteError::Malformed`]
/// for a cell beyond the grid; [`SiteError::TooManyContours`] as [`contours_in`] gives it;
/// [`SiteError::Triangulation`] for what cannot happen when the records are in step.
pub fn tile(
    known: &Known<'_>,
    size: i64,
    cell: Cell,
    rule: &ContourRule,
    longest: Option<Length>,
) -> Result<Step, SiteError> {
    let square = cell
        .square(size)
        .ok_or_else(|| SiteError::Malformed("the cell is beyond the grid".to_owned()))?;
    let mut want = Need::default();
    let marks = nine_marks(known, cell, &mut want);
    if !want.is_empty() {
        return Ok(Step::Need(want));
    }
    let own = known.mark(cell).map_or(Class::Outside, |mark| mark.class);
    if own == Class::Outside {
        return Err(SiteError::NoGround);
    }
    let inside = own == Class::Inside && marks.iter().all(|(_, mark)| mark.class != Class::Edge);
    let nine: Vec<[i64; 3]>;
    let outline: &[[i64; 3]] = match known.outline {
        Some(outline) => outline,
        None if inside => {
            nine = around(square, size)?;
            &nine
        }
        None => {
            want.outline = true;
            return Ok(Step::Need(want));
        }
    };
    if !hull::meets(outline, square, true) {
        return Err(SiteError::NoGround);
    }
    if known.points.is_empty() {
        want.cells = marks
            .iter()
            .filter(|(_, mark)| mark.held)
            .map(|(near, _)| *near)
            .collect();
        if !want.is_empty() {
            return Ok(Step::Need(want));
        }
        // None of them holds a point: the tile works out which cells to read from none.
    }
    let (at, segments, mesh) = ground_of(known)?;
    // With sub-divisions, the triangles a step beyond the cell are cut too, and those within two
    // steps of them bend their edges: each must be one of the whole site's ground.
    let grown = if known.subdivided {
        grow(square, 1)?
    } else {
        square
    };
    let (near, around) = near_and_around(&mesh, &at, grown, known.subdivided);
    let whole = known.outline;
    let bounds = whole.map_or(PLANE, outline_box);
    for t in near.iter().chain(&around) {
        match reach(*t, size, whole, bounds) {
            Some(boxes) => {
                for wanted in held_in(known, &boxes, size, &mut want) {
                    if !known.points.contains_key(&wanted) {
                        want.cells.insert(wanted);
                    }
                }
            }
            None => want.outline = true,
        }
    }
    let short = unreached(whole, &mesh, &at, |p, q| {
        segment_meets(p, q, grown)
            || (known.subdivided && near.iter().any(|f| close_side(*f, p, q)))
    });
    if near.is_empty() || !short.is_empty() {
        match whole {
            // Going further needs the site's edge.
            None => want.outline = true,
            Some(outline) => further(known, outline, cell, size, &short, &mut want),
        }
        if want.is_empty() {
            return Err(SiteError::Triangulation(
                "every cell is loaded and the ground still does not reach the cell".to_owned(),
            ));
        }
    }
    if !want.is_empty() {
        return Ok(Step::Need(want));
    }
    if known.subdivided {
        let subdivisions = subdivisions_near(known, &near, size, &mut want);
        if !want.is_empty() {
            return Ok(Step::Need(want));
        }
        let uncut = Uncut {
            outline,
            read: whole.is_some(),
            square,
            at: &at,
            near: &near,
            around: &around,
            segments: &segments,
        };
        return cut_refined(&uncut, &subdivisions, rule, longest);
    }
    let breaks: Vec<Segment> = segments
        .into_iter()
        .filter(|[p, q]| meets_square(plan(*p), plan(*q), square))
        .collect();
    cut(outline, square, &at, near, breaks, rule, longest)
}

/// The constrained triangulation of `at` (in order, each place once) keeping every segment of
/// `segments`, whose ends are among `at`.
fn constrained(at: &[[i64; 3]], segments: &BTreeSet<Segment>) -> Result<Mesh, SiteError> {
    if at.windows(2).any(|pair| match pair {
        [a, b] => plan(*a) == plan(*b),
        _ => false,
    }) {
        return Err(broken(
            "a breakline's end and a point stand at one place at two elevations",
        ));
    }
    let mut edges = Vec::with_capacity(segments.len());
    for [p, q] in segments {
        let (Ok(a), Ok(b)) = (at.binary_search(p), at.binary_search(q)) else {
            return Err(broken("a breakline's end is not among the points"));
        };
        edges.push([a, b]);
    }
    surface::constrained(at, edges)
}

/// The tile over `square` once every triangle of the ground meeting it, `near`, is known: cut as
/// [`Cut::tile`] cuts it, or, with a longest side kept, as [`Cut::trimmed`] does.
fn cut(
    outline: &[[i64; 3]],
    square: [i64; 4],
    at: &[[i64; 3]],
    near: Vec<[[i64; 3]; 3]>,
    breaks: Vec<Segment>,
    rule: &ContourRule,
    longest: Option<Length>,
) -> Result<Step, SiteError> {
    let Some(longest) = longest else {
        let ground: Vec<Face> = near.iter().map(|t| Face { corners: *t }).collect();
        let contours = contours_in(&ground, outline, rule, square)?;
        let cut = Cut {
            outline,
            square,
            at,
            near,
            breaks,
            seams: Vec::new(),
        };
        return cut.tile(contours).map(Step::Built);
    };
    let kept: BTreeSet<[[i64; 3]; 3]> = near
        .iter()
        .copied()
        .filter(|t| short_enough(*t, longest))
        .collect();
    let ground: Vec<Face> = kept.iter().map(|t| Face { corners: *t }).collect();
    let contours = contours_in(&ground, outline, rule, square)?;
    let cut = Cut {
        outline,
        square,
        at,
        near,
        breaks,
        seams: Vec::new(),
    };
    cut.trimmed(&kept, contours).map(Step::Built)
}

/// What the cut of a sub-divided site's tile works from.
struct Uncut<'a> {
    /// The site's outline, or the box of the nine cells round an inside cell while it is not read.
    outline: &'a [[i64; 3]],
    /// Whether `outline` is the site's.
    read: bool,
    square: [i64; 4],
    /// Every point loaded, by `x`, then `y`.
    at: &'a [[i64; 3]],
    /// The ground's triangles that meet the cell's square grown a step.
    near: &'a [[[i64; 3]; 3]],
    /// The ground's triangles within two steps of them ([`close`]).
    around: &'a [[[i64; 3]; 3]],
    /// Every breakline segment loaded.
    segments: &'a BTreeSet<Segment>,
}

/// The segment from `p` to `q` with its lesser end first.
fn in_order(p: [i64; 2], q: [i64; 2]) -> [[i64; 2]; 2] {
    if p <= q { [p, q] } else { [q, p] }
}

/// The places of a site's ground, each once and in order, its breaklines' segments, and its
/// triangulation.
type Ground = (Vec<[i64; 3]>, BTreeSet<Segment>, Mesh);

/// The places loaded, each once and in order, the breaklines' segments read, and the ground's
/// triangulation of the places keeping those segments.
fn ground_of(known: &Known<'_>) -> Result<Ground, SiteError> {
    let mut at: Vec<[i64; 3]> = known
        .points
        .values()
        .flat_map(|points| points.points().iter().map(SitePoint::corner))
        .collect();
    let segments: BTreeSet<Segment> = known
        .breaks
        .values()
        .flat_map(|breaks| breaks.segments().iter().copied())
        .collect();
    let mesh = if segments.is_empty() {
        at.sort_unstable();
        surface::delaunay(&at)?
    } else {
        at.extend(segments.iter().flatten());
        at.sort_unstable();
        at.dedup();
        constrained(&at, &segments)?
    };
    Ok((at, segments, mesh))
}

/// Triangles of the ground, each by its corners.
type Triangles = Vec<[[i64; 3]; 3]>;

/// The triangles of `mesh` (over the places `at`) that meet `grown`, and, for a sub-divided site,
/// the others close to them, whose edges a cut along an outline may bend.
fn near_and_around(
    mesh: &Mesh,
    at: &[[i64; 3]],
    grown: [i64; 4],
    subdivided: bool,
) -> (Triangles, Triangles) {
    let point = |v: usize| at.get(v).copied().unwrap_or([0, 0, 0]);
    let near: Triangles = mesh
        .faces()
        .map(|(_, corners, _)| corners.map(point))
        .filter(|t| triangle_meets(*t, grown))
        .collect();
    let around: Triangles = if subdivided {
        mesh.faces()
            .map(|(_, corners, _)| corners.map(point))
            .filter(|t| !triangle_meets(*t, grown) && near.iter().any(|f| close(*f, *t)))
            .collect()
    } else {
        Vec::new()
    };
    (near, around)
}

/// The tile of a sub-divided site, as the module header says: the triangles of `uncut` cut along
/// the outlines of `subdivisions` ([`refine_with`]), the parts meeting the cell then cut to it as
/// [`cut`] cuts the ground, with every piece of outline and of breakline as the cut along the
/// outlines bends it; each face then in the sub-division holding its middle. A longest side is
/// held to the ground's own triangles, each part kept where the triangle it is cut from is.
fn cut_refined(
    uncut: &Uncut<'_>,
    subdivisions: &[(&Id, &Subdivision)],
    rule: &ContourRule,
    longest: Option<Length>,
) -> Result<Step, SiteError> {
    let Uncut {
        outline,
        read,
        square,
        at,
        near,
        around,
        segments,
    } = *uncut;
    let faces: Vec<Face> = near.iter().map(|t| Face { corners: *t }).collect();
    let others: Vec<Face> = around.iter().map(|t| Face { corners: *t }).collect();
    let rings: Vec<Rings> = subdivisions
        .iter()
        .map(|(_, sub)| sub.rings().clone())
        .collect();
    let refined = refine_with(&faces, &others, &rings)?;
    // The parts meeting the cell with every corner in the site's outline, and every corner by its
    // place: the points loaded and those parts' corners.
    let mut by_place: BTreeMap<[i64; 2], i64> = at.iter().map(|p| (plan(*p), p[2])).collect();
    let mut cut_near = Vec::new();
    let mut kept = BTreeSet::new();
    let mut sides: BTreeSet<[[i64; 2]; 2]> = BTreeSet::new();
    for (part, from) in refined.parts.iter().zip(&refined.from) {
        let t = part.face.corners;
        if !triangle_meets(t, square) {
            continue;
        }
        if t.iter().any(|p| !hull::contains(outline, plan(*p))) {
            if !read {
                return Ok(Step::Need(Need {
                    outline: true,
                    ..Need::default()
                }));
            }
            continue;
        }
        for p in t {
            match by_place.get(&plan(p)) {
                Some(z) if *z != p[2] => {
                    return Err(broken("the cut along an outline moves a point's elevation"));
                }
                Some(_) => {}
                None => {
                    by_place.insert(plan(p), p[2]);
                }
            }
        }
        for k in 0..3 {
            let [p, q, _] = turned(t, k);
            sides.insert(in_order(plan(p), plan(q)));
        }
        cut_near.push(t);
        if longest.is_some_and(|l| near.get(*from).is_some_and(|whole| short_enough(*whole, l))) {
            kept.insert(t);
        }
    }
    let (seams, breaks) = seams_and_breaks(&refined, &sides, segments, square, &by_place)?;
    let ground: Vec<Face> = near
        .iter()
        .filter(|t| triangle_meets(**t, square) && longest.is_none_or(|l| short_enough(**t, l)))
        .map(|t| Face { corners: *t })
        .collect();
    let contours = contours_in(&ground, outline, rule, square)?;
    let corners: Vec<[i64; 3]> = by_place.iter().map(|(p, z)| [p[0], p[1], *z]).collect();
    let cut = Cut {
        outline,
        square,
        at: &corners,
        near: cut_near,
        breaks: breaks.into_iter().collect(),
        seams,
    };
    let mut tile = match longest {
        None => cut.tile(contours)?,
        Some(_) => cut.trimmed(&kept, contours)?,
    };
    regions_of(&mut tile, &refined, subdivisions)?;
    Ok(Step::Built(tile))
}

/// The outlines' pieces along the parts' `sides` that meet the cell `square`, and the breaklines'
/// pieces as the cut along the outlines bent them, each where both its ends are corners kept (by
/// their places, `by_place`).
fn seams_and_breaks(
    refined: &Refined,
    sides: &BTreeSet<[[i64; 2]; 2]>,
    segments: &BTreeSet<Segment>,
    square: [i64; 4],
    by_place: &BTreeMap<[i64; 2], i64>,
) -> Result<(Vec<Segment>, BTreeSet<Segment>), SiteError> {
    let lifted = |[p, q]: [[i64; 2]; 2]| -> Option<Segment> {
        let z = |v: [i64; 2]| by_place.get(&v).map(|z| [v[0], v[1], *z]);
        Some([z(p)?, z(q)?])
    };
    let mut seams = Vec::new();
    for piece in &refined.pieces {
        if sides.contains(piece) && meets_square(piece[0], piece[1], square) {
            seams.extend(lifted(*piece));
        }
    }
    let mut breaks: BTreeSet<Segment> = BTreeSet::new();
    for [u, v] in segments {
        if !meets_square(plan(*u), plan(*v), square) {
            continue;
        }
        let chain = refined
            .bent
            .get(&in_order(plan(*u), plan(*v)))
            .ok_or_else(|| broken("a breakline meeting the cell is not an edge of its ground"))?;
        for pair in chain.windows(2) {
            if let [p, q] = *pair
                && meets_square(p, q, square)
                && let Some(piece) = lifted(in_order(p, q))
            {
                breaks.insert(piece);
            }
        }
    }
    Ok((seams, breaks))
}

/// Each face of `tile` in the sub-division holding its middle, the sub-divisions numbered in
/// order, and their IDs.
fn regions_of(
    tile: &mut Tile,
    refined: &Refined,
    subdivisions: &[(&Id, &Subdivision)],
) -> Result<(), SiteError> {
    let reach = || SiteError::Malformed("a place is beyond the grid's reach".to_owned());
    let mut found = Vec::with_capacity(tile.faces.len());
    for face in &tile.faces {
        let [a, b, c] = face.corners.map(plan);
        let middle = [
            a[0].checked_add(b[0])
                .and_then(|s| s.checked_add(c[0]))
                .ok_or_else(reach)?,
            a[1].checked_add(b[1])
                .and_then(|s| s.checked_add(c[1]))
                .ok_or_else(reach)?,
        ];
        found.push(refined.region(middle, 3)?);
    }
    let used: BTreeSet<usize> = found.iter().flatten().copied().collect();
    let number: BTreeMap<usize, usize> = used.iter().enumerate().map(|(n, r)| (*r, n)).collect();
    tile.regions = found
        .into_iter()
        .map(|r| r.and_then(|r| number.get(&r).copied()))
        .collect();
    tile.subdivisions = used
        .iter()
        .filter_map(|r| subdivisions.get(*r))
        .map(|(id, _)| (*id).clone())
        .collect();
    Ok(())
}

/// The sub-divisions listed by the blocks (4 by 4 cells `size` steps across) that the triangles
/// `near` meet, by ID, each with its sub-division: a triangle over at most [`WIDE`] blocks reads
/// the list of each, a wider one those of the blocks in its box that the site's listing names.
/// What is not read yet goes to `want`.
fn subdivisions_near<'a>(
    known: &Known<'a>,
    near: &[[[i64; 3]; 3]],
    size: i64,
    want: &mut Need,
) -> Vec<(&'a Id, &'a Subdivision)> {
    let across = size.max(1).saturating_mul(BLOCK);
    let index = known.index;
    let mut ids: BTreeSet<&'a Id> = BTreeSet::new();
    let mut take = |block: Block, want: &mut Need| match index.get(&block) {
        Some(listed) => ids.extend(listed),
        None => {
            want.index.insert(block);
        }
    };
    for t in near {
        if let Ok(blocks) = cells_meeting(t, across, false, WIDE) {
            for b in blocks {
                take(Block { i: b.i, j: b.j }, want);
            }
            continue;
        }
        let Some(listed) = known.listed else {
            want.listing = true;
            continue;
        };
        let [x0, y0, x1, y1] = outline_box(t);
        let (i0, i1) = (x0.div_euclid(across), x1.div_euclid(across));
        let (j0, j1) = (y0.div_euclid(across), y1.div_euclid(across));
        for b in listed
            .iter()
            .filter(|b| (i0..=i1).contains(&b.i) && (j0..=j1).contains(&b.j))
        {
            take(*b, want);
        }
    }
    let mut out = Vec::new();
    for id in ids {
        match known.subdivisions.get_key_value(id) {
            Some(found) => out.push(found),
            None => {
                want.subdivisions.insert(id.clone());
            }
        }
    }
    out
}

/// The `square` grown `by` grid steps on every side.
fn grow(square: [i64; 4], by: i64) -> Result<[i64; 4], SiteError> {
    let far = || SiteError::Malformed("the cell is beyond the grid".to_owned());
    let [x0, y0, x1, y1] = square;
    Ok([
        x0.checked_sub(by).ok_or_else(far)?,
        y0.checked_sub(by).ok_or_else(far)?,
        x1.checked_add(by).ok_or_else(far)?,
        y1.checked_add(by).ok_or_else(far)?,
    ])
}

/// How near, in grid steps, the corners and crossings that bend a triangle's edges can be
/// ([`crate::refine`]).
const BENDS: i64 = 2;

/// Whether the triangle `t` comes within [`BENDS`] grid steps of the triangle `f` (both
/// anticlockwise), or a little further: distances are taken by spans, never square roots, so a
/// place up to half as far again can count.
fn close(f: [[i64; 3]; 3], t: [[i64; 3]; 3]) -> bool {
    let c = t.map(plan);
    let holds = (0..3).all(|k| {
        let [a, b, _] = turned(c, k);
        orient(a, b, plan(f[0])) >= 0
    });
    holds
        || (0..3).any(|k| {
            let [p, q, _] = turned(t, k);
            close_side(f, plan(p), plan(q))
        })
}

/// Whether the segment from `p` to `q` comes within [`BENDS`] grid steps of the triangle `f`
/// (anticlockwise), as [`close`] takes it: an end inside it, or a side of it within reach.
fn close_side(f: [[i64; 3]; 3], p: [i64; 2], q: [i64; 2]) -> bool {
    let c = f.map(plan);
    let holds = (0..3).all(|k| {
        let [a, b, _] = turned(c, k);
        orient(a, b, p) >= 0
    });
    holds
        || (0..3).any(|k| {
            let [a, b, _] = turned(c, k);
            sides_close(a, b, p, q)
        })
}

/// Whether the segments `a b` and `p q` meet or come within [`BENDS`] grid steps of each other,
/// as [`close`] takes it: their boxes grown that far meet, and they cross or an end of one is
/// within reach of the other.
fn sides_close(a: [i64; 2], b: [i64; 2], p: [i64; 2], q: [i64; 2]) -> bool {
    let apart = |u: i64, v: i64, s: i64, t: i64| {
        u.min(v).saturating_sub(BENDS) > s.max(t) || s.min(t).saturating_sub(BENDS) > u.max(v)
    };
    if apart(a[0], b[0], p[0], q[0]) || apart(a[1], b[1], p[1], q[1]) {
        return false;
    }
    let either = |s: i128, t: i128| (s >= 0 && t <= 0) || (s <= 0 && t >= 0);
    let crossing =
        either(orient(a, b, p), orient(a, b, q)) && either(orient(p, q, a), orient(p, q, b));
    crossing
        || near_point(p, a, b)
        || near_point(q, a, b)
        || near_point(a, p, q)
        || near_point(b, p, q)
}

/// Whether `c` is within [`BENDS`] grid steps of the segment `a b`, as [`close`] takes it: inside
/// the segment's box grown that far, and that far from its line measured by its spans.
fn near_point(c: [i64; 2], a: [i64; 2], b: [i64; 2]) -> bool {
    let within = |v: i64, s: i64, t: i64| {
        s.min(t).saturating_sub(BENDS) <= v && v <= s.max(t).saturating_add(BENDS)
    };
    if !within(c[0], a[0], b[0]) || !within(c[1], a[1], b[1]) {
        return false;
    }
    let spans = u128::from(a[0].abs_diff(b[0])).saturating_add(u128::from(a[1].abs_diff(b[1])));
    orient(a, b, c).unsigned_abs() <= u128::from(BENDS.unsigned_abs()).saturating_mul(spans)
}

/// Whether every side of `t` is at most `longest` long in plan. Each square is within 2^84.
pub(crate) fn short_enough(t: [[i64; 3]; 3], longest: Length) -> bool {
    let most = i128::from(longest.steps()).saturating_mul(i128::from(longest.steps()));
    (0..3).all(|k| {
        let [p, q, _] = turned(t, k);
        let dx = i128::from(q[0]).saturating_sub(i128::from(p[0]));
        let dy = i128::from(q[1]).saturating_sub(i128::from(p[1]));
        dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)) <= most
    })
}

/// The marks of `cell` and the eight round it whose blocks are read; the blocks not read yet go to
/// `want`.
fn nine_marks(known: &Known<'_>, cell: Cell, want: &mut Need) -> Vec<(Cell, Mark)> {
    let mut out = Vec::new();
    for dj in -1..=1 {
        for di in -1..=1 {
            let Some(near) = cell.beside(di, dj) else {
                continue;
            };
            match known.mark(near) {
                Some(mark) => out.push((near, mark)),
                None => {
                    want.blocks.insert(Block::of(near));
                }
            }
        }
    }
    out
}

/// Where to look next when the loaded points' ground falls short of the cell (`short` its edges
/// short of the site's `outline`), into `want`: the cells holding the ends of the outline's edges
/// meeting the cell, else those under the outline beyond each short edge, else the nearest cells
/// holding points.
fn further(
    known: &Known<'_>,
    outline: &[[i64; 3]],
    cell: Cell,
    size: i64,
    short: &[[[i64; 2]; 3]],
    want: &mut Need,
) {
    let Some(square) = cell.square(size) else {
        return;
    };
    let mut more = edge_ends(outline, size, square, known.points);
    if more.is_empty() {
        let bounds = outline_box(outline);
        let beyond: Vec<[i64; 4]> = short
            .iter()
            .filter_map(|[p, q, r]| beyond_box(outline, *r, *p, *q, bounds))
            .collect();
        more = held_in(known, &beyond, size, want)
            .into_iter()
            .filter(|c| !known.points.contains_key(c))
            .collect();
    }
    if more.is_empty() && want.blocks.is_empty() && !want.summary {
        more = nearest(cell, known, want);
    }
    want.cells.extend(more);
}

/// The box of the nine cells round the cell `square` (cells `size` steps across) as an outline,
/// anticlockwise from its least corner: the site's outline there, for a cell inside it whose eight
/// neighbours are clear of its edge. Its corners' elevations are never read: they lie a cell from
/// the cell, where nothing of the tile is.
fn around(square: [i64; 4], size: i64) -> Result<Vec<[i64; 3]>, SiteError> {
    let far = || SiteError::Malformed("the cell is beyond the grid".to_owned());
    let [x0, y0, x1, y1] = square;
    let (a, b) = (
        x0.checked_sub(size).ok_or_else(far)?,
        y0.checked_sub(size).ok_or_else(far)?,
    );
    let (c, d) = (
        x1.checked_add(size).ok_or_else(far)?,
        y1.checked_add(size).ok_or_else(far)?,
    );
    Ok(vec![[a, b, 0], [c, b, 0], [c, d, 0], [a, d, 0]])
}

/// The outline's box `[x0, y0, x1, y1]`.
fn outline_box(outline: &[[i64; 3]]) -> [i64; 4] {
    let xs = outline.iter().map(|p| p[0]);
    let ys = outline.iter().map(|p| p[1]);
    [
        xs.clone().min().unwrap_or(0),
        ys.clone().min().unwrap_or(0),
        xs.max().unwrap_or(0),
        ys.max().unwrap_or(0),
    ]
}

/// Whether the triangle `t` (anticlockwise) meets the closed `square`: no edge of either has the
/// other wholly beyond it.
fn triangle_meets(t: [[i64; 3]; 3], square: [i64; 4]) -> bool {
    let [x0, y0, x1, y1] = square;
    let xs = t.map(|p| p[0]);
    let ys = t.map(|p| p[1]);
    let (lo_x, hi_x) = (xs.iter().min(), xs.iter().max());
    let (lo_y, hi_y) = (ys.iter().min(), ys.iter().max());
    if lo_x.is_none_or(|v| *v > x1)
        || hi_x.is_none_or(|v| *v < x0)
        || lo_y.is_none_or(|v| *v > y1)
        || hi_y.is_none_or(|v| *v < y0)
    {
        return false;
    }
    let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    (0..3).all(|k| {
        let [p, q, _] = turned(t, k);
        corners.iter().any(|c| orient(plan(p), plan(q), *c) >= 0)
    })
}

/// Whether the segment from `p` to `q` meets the closed `square`.
fn segment_meets(p: [i64; 2], q: [i64; 2], square: [i64; 4]) -> bool {
    let [x0, y0, x1, y1] = square;
    if p[0].min(q[0]) > x1 || p[0].max(q[0]) < x0 || p[1].min(q[1]) > y1 || p[1].max(q[1]) < y0 {
        return false;
    }
    let sides = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|c| orient(p, q, c));
    sides.iter().any(|s| *s >= 0) && sides.iter().any(|s| *s <= 0)
}

/// The cells holding points that meet any of the `boxes` (`[x0, y0, x1, y1]`, cells `size` steps
/// across), from the blocks read: a box over at most [`WIDE`] blocks goes through each of them, a
/// wider one through the blocks the site's summary says hold points. What is not read yet goes to
/// `want`; the cells found are those of the blocks read.
fn held_in(known: &Known<'_>, boxes: &[[i64; 4]], size: i64, want: &mut Need) -> BTreeSet<Cell> {
    let size = size.max(1);
    let mut out = BTreeSet::new();
    for &[x0, y0, x1, y1] in boxes {
        let (i0, i1) = (x0.div_euclid(size), x1.div_euclid(size));
        let (j0, j1) = (y0.div_euclid(size), y1.div_euclid(size));
        let (first, last) = (
            Block::of(Cell { i: i0, j: j0 }),
            Block::of(Cell { i: i1, j: j1 }),
        );
        // Blocks within the grid's reach: well within u64.
        let count = |lo: i64, hi: i64| {
            u64::try_from(hi.saturating_sub(lo)).map_or(0, |n| n.saturating_add(1))
        };
        let blocks = count(first.i, last.i).saturating_mul(count(first.j, last.j));
        let mut take = |block: Block, want: &mut Need| match known.blocks.get(&block) {
            Some(marks) => out.extend(
                marks
                    .held()
                    .into_iter()
                    .filter(|c| (i0..=i1).contains(&c.i) && (j0..=j1).contains(&c.j)),
            ),
            None => {
                want.blocks.insert(block);
            }
        };
        if blocks <= WIDE {
            for i in first.i..=last.i {
                for j in first.j..=last.j {
                    take(Block { i, j }, want);
                }
            }
            continue;
        }
        let Some(held) = known.held else {
            want.summary = true;
            continue;
        };
        for block in held
            .iter()
            .filter(|b| (first.i..=last.i).contains(&b.i) && (first.j..=last.j).contains(&b.j))
        {
            take(*block, want);
        }
    }
    out
}

/// Boxes `[x0, y0, x1, y1]` within the outline's box `bounds` holding every place of the site's
/// outline inside or on the circle through `t` (anticlockwise): where a point would change whether
/// `t` is a triangle of the site's ground, the site's points all being in its outline.
///
/// The circle's box ([`circle_box`]) where that spans at most three cells (`size` steps across)
/// each way. Otherwise the circle may be a long thin triangle's, kilometres across, so tighter:
/// - every angle of `t` acute: the circle's centre is inside `t` and its radius less than `t`'s
///   longest edge, so the circle is inside `t`'s box grown by that edge's length (taken as the
///   sum of its two spans, never less);
/// - the angle at a corner `r` right or wider, `p` and `q` the other two: on `r`'s side of the
///   line through `p` and `q` the circle is the cap over `p q`, in [`cap_box`]; on the other side,
///   or on the line, a point of the site can only stand in the outline beyond the line
///   ([`beyond_box`]) and in the circle's box.
///
/// `None` where it needs the site's outline and `outline` is `None` (not read).
fn reach(
    t: [[i64; 3]; 3],
    size: i64,
    outline: Option<&[[i64; 3]]>,
    bounds: [i64; 4],
) -> Option<Vec<[i64; 4]>> {
    let size = size.max(1);
    let Some(disk) = meet(circle_box(t).unwrap_or(bounds), bounds) else {
        return Some(Vec::new());
    };
    let span = |lo: i64, hi: i64| hi.div_euclid(size).saturating_sub(lo.div_euclid(size));
    if span(disk[0], disk[2]) <= 2 && span(disk[1], disk[3]) <= 2 {
        return Some(vec![disk]);
    }
    let corners = t.map(plan);
    let wide = (0..3).find(|k| {
        let [r, p, q] = turned(corners, *k);
        dot(r, p, q) <= 0
    });
    let Some(k) = wide else {
        let longest = (0..3)
            .map(|k| {
                let [p, q, _] = turned(corners, k);
                p[0].abs_diff(q[0]).saturating_add(p[1].abs_diff(q[1]))
            })
            .max()
            .map_or(i64::MAX, |n| i64::try_from(n).unwrap_or(i64::MAX));
        let xs = corners.map(|c| c[0]);
        let ys = corners.map(|c| c[1]);
        let grown = [
            xs.iter()
                .min()
                .map_or(i64::MIN, |v| v.saturating_sub(longest)),
            ys.iter()
                .min()
                .map_or(i64::MIN, |v| v.saturating_sub(longest)),
            xs.iter()
                .max()
                .map_or(i64::MAX, |v| v.saturating_add(longest)),
            ys.iter()
                .max()
                .map_or(i64::MAX, |v| v.saturating_add(longest)),
        ];
        return Some(meet(disk, grown).into_iter().collect());
    };
    let outline = outline?;
    let [r, p, q] = turned(corners, k);
    let mut out = Vec::new();
    match cap_box(r, p, q) {
        Some(cap) => out.extend(meet(cap, bounds)),
        None => out.push(disk),
    }
    out.extend(beyond_box(outline, r, p, q, bounds).and_then(|beyond| meet(beyond, disk)));
    Some(out)
}

/// Where the boxes `a` and `b` meet, `None` where they do not.
fn meet(a: [i64; 4], b: [i64; 4]) -> Option<[i64; 4]> {
    let out = [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ];
    (out[0] <= out[2] && out[1] <= out[3]).then_some(out)
}

/// `(p - r) · (q - r)`: above zero where the angle at `r` is acute. Within 2^84.
fn dot(r: [i64; 2], p: [i64; 2], q: [i64; 2]) -> i128 {
    let [rx, ry] = r.map(i128::from);
    let [px, py] = p.map(i128::from);
    let [qx, qy] = q.map(i128::from);
    let (ax, ay) = (px.saturating_sub(rx), py.saturating_sub(ry));
    let (bx, by) = (qx.saturating_sub(rx), qy.saturating_sub(ry));
    ax.saturating_mul(bx).saturating_add(ay.saturating_mul(by))
}

/// A box round the part of the circle through `r`, `p` and `q` on `r`'s side of the line through
/// `p` and `q`, the angle at `r` right or wider; `None` past 128 bits.
///
/// That part is the cap over `p q`, at most half the circle, so it lies over `p q` and no further
/// from it than where the circle's tangents at `p` and `q` meet: `|p q| / 2 · tan φ`, `φ` being the
/// angle between a tangent and `p q`, which is the angle at `r` taken from a straight angle, so
/// `tan φ = cross / -dot` of `p - r` and `q - r`; nor further than `|p q| / 2`, the most a cap of
/// half a circle or less is high. So it is in the rectangle on `p q` reaching `k` times `|p q|`
/// towards `r`, `k` the less of `cross / (2 · -dot)` and a half: its far corners are `p` and `q`
/// moved by `k` times `p q` turned a quarter towards `r`, with no square root. Each product is
/// within 2^126 for coordinates within 2^40.
fn cap_box(r: [i64; 2], p: [i64; 2], q: [i64; 2]) -> Option<[i64; 4]> {
    let turn = orient(p, q, r);
    let cross = turn.checked_abs()?;
    let wide = dot(r, p, q).checked_neg()?;
    let (kn, kd) = if cross >= wide {
        (1, 2)
    } else {
        (cross, wide.checked_mul(2)?)
    };
    let (vx, vy) = (
        i128::from(q[0]).checked_sub(i128::from(p[0]))?,
        i128::from(q[1]).checked_sub(i128::from(p[1]))?,
    );
    // `p q` turned a quarter anticlockwise, then towards `r`.
    let side = turn.signum();
    let (nx, ny) = (vy.checked_neg()?.checked_mul(side)?, vx.checked_mul(side)?);
    let moved = |base: i64, n: i128| -> Option<Ratio> {
        Ratio::new(
            i128::from(base)
                .checked_mul(kd)?
                .checked_add(n.checked_mul(kn)?)?,
            kd,
        )
    };
    let far = [
        (moved(p[0], nx)?, moved(p[1], ny)?),
        (moved(q[0], nx)?, moved(q[1], ny)?),
    ];
    let mut out = [
        p[0].min(q[0]),
        p[1].min(q[1]),
        p[0].max(q[0]),
        p[1].max(q[1]),
    ];
    for (x, y) in far {
        out[0] = out[0].min(x.floor()?);
        out[1] = out[1].min(y.floor()?);
        out[2] = out[2].max(x.ceil()?);
        out[3] = out[3].max(y.ceil()?);
    }
    Some(out)
}

/// The box of the part of the site's `outline` on the line through `p` and `q` or beyond it from
/// `r`: its corners there and where its edges cross the line, each rounded outwards. `None` where
/// none of it is; `bounds` (the whole outline's box) past 128 bits. Each product is within 2^125
/// for coordinates within 2^40.
fn beyond_box(
    outline: &[[i64; 3]],
    r: [i64; 2],
    p: [i64; 2],
    q: [i64; 2],
    bounds: [i64; 4],
) -> Option<[i64; 4]> {
    let side = orient(p, q, r).signum();
    let mut out: Option<[i64; 4]> = None;
    let mut add = |x0: i64, y0: i64, x1: i64, y1: i64| {
        out = Some(out.map_or([x0, y0, x1, y1], |b| {
            [b[0].min(x0), b[1].min(y0), b[2].max(x1), b[3].max(y1)]
        }));
    };
    for (_, u, v) in hull::edges(outline) {
        let (u, v) = (plan(u), plan(v));
        let (Some(su), Some(sv)) = (
            orient(p, q, u).checked_mul(side),
            orient(p, q, v).checked_mul(side),
        ) else {
            return Some(bounds);
        };
        if su <= 0 {
            add(u[0], u[1], u[0], u[1]);
        }
        if matches!((su.signum(), sv.signum()), (-1, 1) | (1, -1)) {
            let Some(at) = crossing_line(u, v, su, sv) else {
                return Some(bounds);
            };
            add(at[0], at[1], at[2], at[3]);
        }
    }
    out
}

/// A box of whole steps round where the segment from `u` to `v` crosses a line, `su` and `sv`
/// being how far each end is beyond it (of opposite signs); `None` past 128 bits.
fn crossing_line(u: [i64; 2], v: [i64; 2], su: i128, sv: i128) -> Option<[i64; 4]> {
    let d = su.checked_sub(sv)?;
    let at = |a: i64, b: i64| -> Option<Ratio> {
        let (a, b) = (i128::from(a), i128::from(b));
        Ratio::new(
            a.checked_mul(d)?
                .checked_add(b.checked_sub(a)?.checked_mul(su)?)?,
            d,
        )
    };
    let (x, y) = (at(u[0], v[0])?, at(u[1], v[1])?);
    Some([x.floor()?, y.floor()?, x.ceil()?, y.ceil()?])
}

/// A box `[x0, y0, x1, y1]` of whole steps round the circle through `t`; `None` past 128 bits or
/// for three points on one line. Coordinates within 2^40: each product is within 2^124 and the
/// box's sums within 2^127 for any triangle whose circle is within reach of the grid.
fn circle_box(t: [[i64; 3]; 3]) -> Option<[i64; 4]> {
    let [a, b, c] = t.map(|p| [i128::from(p[0]), i128::from(p[1])]);
    let (bx, by) = (b[0].checked_sub(a[0])?, b[1].checked_sub(a[1])?);
    let (cx, cy) = (c[0].checked_sub(a[0])?, c[1].checked_sub(a[1])?);
    let d = bx
        .checked_mul(cy)?
        .checked_sub(by.checked_mul(cx)?)?
        .checked_mul(2)?;
    let b2 = bx.checked_mul(bx)?.checked_add(by.checked_mul(by)?)?;
    let c2 = cx.checked_mul(cx)?.checked_add(cy.checked_mul(cy)?)?;
    let ux = cy.checked_mul(b2)?.checked_sub(by.checked_mul(c2)?)?;
    let uy = bx.checked_mul(c2)?.checked_sub(cx.checked_mul(b2)?)?;
    let r = ux.checked_abs()?.checked_add(uy.checked_abs()?)?;
    let at = |base: i128, u: i128, sign: i128| -> Option<Ratio> {
        Ratio::new(
            base.checked_mul(d)?
                .checked_add(u)?
                .checked_add(r.checked_mul(sign)?)?,
            d,
        )
    };
    Some([
        at(a[0], ux, -1)?.floor()?,
        at(a[1], uy, -1)?.floor()?,
        at(a[0], ux, 1)?.ceil()?,
        at(a[1], uy, 1)?.ceil()?,
    ])
}

/// The edges of the loaded points' outline that `meets` (those meeting the cell, or on a
/// sub-divided site those near the triangles it cuts) and are not edges of the site's outline
/// (all of them while the outline is not read: then the cell is clear of its edge), each
/// `[p, q, r]`: from `p` to `q`, `r` the third corner of the triangle inside it. With none, the
/// site's ground reaches no further there than theirs.
fn unreached(
    outline: Option<&[[i64; 3]]>,
    mesh: &Mesh,
    at: &[[i64; 3]],
    meets: impl Fn([i64; 2], [i64; 2]) -> bool,
) -> Vec<[[i64; 2]; 3]> {
    let site: BTreeSet<([i64; 2], [i64; 2])> = outline
        .map(|outline| {
            hull::edges(outline)
                .map(|(_, u, v)| (plan(u), plan(v)))
                .collect()
        })
        .unwrap_or_default();
    let point = |v: usize| at.get(v).map_or([0, 0], |p| plan(*p));
    let mut out = Vec::new();
    for (_, corners, beside) in mesh.faces() {
        for k in 0..3 {
            let [across, _, _] = turned(beside, k);
            let [p, q, r] = turned(corners, k).map(point);
            if across == OUTSIDE && meets(p, q) && !site.contains(&(p, q)) {
                out.push([p, q, r]);
            }
        }
    }
    out
}

/// The cells not loaded yet that hold an end of an edge of the site's outline meeting the closed
/// `square`: each end is a point of the site, so its cell holds points. With both ends of such an
/// edge loaded it is an edge of the loaded points' outline too (every point on the site's outline
/// is one of its corners), so a long edge is reached in one step, never ring by ring across the
/// site.
fn edge_ends(
    outline: &[[i64; 3]],
    size: i64,
    square: [i64; 4],
    loaded: &BTreeMap<Cell, Points>,
) -> BTreeSet<Cell> {
    let mut out = BTreeSet::new();
    for (_, u, v) in hull::edges(outline) {
        if !segment_meets(plan(u), plan(v), square) {
            continue;
        }
        for end in [u, v] {
            let cell = Cell::of(
                Point {
                    x: end[0],
                    y: end[1],
                },
                size,
            );
            if !loaded.contains_key(&cell) {
                out.insert(cell);
            }
        }
    }
    out
}

/// The cells holding points not loaded yet that are nearest `cell`: all of those on the least ring
/// round it (the ring of a cell `di` columns and `dj` rows away being the greater of `|di|` and
/// `|dj|`), found from the blocks the site's summary says hold points, nearest first. What is not
/// read yet goes to `want`, and then it gives none: the blocks no further than the first block not
/// read are asked for, so a tile over wide empty ground reaches the nearest points in a step or
/// two.
fn nearest(cell: Cell, known: &Known<'_>, want: &mut Need) -> BTreeSet<Cell> {
    let Some(held) = known.held else {
        want.summary = true;
        return BTreeSet::new();
    };
    let ring = |c: &Cell| c.i.abs_diff(cell.i).max(c.j.abs_diff(cell.j));
    // The least ring any cell of block `b` is on.
    let least = |b: &Block| -> u64 {
        let Some(first) = b.first() else {
            return u64::MAX;
        };
        // How far `at` is outside `lo` to `hi`: none within.
        let gap = |lo: i64, at: i64| {
            let hi = lo.saturating_add(BLOCK.saturating_sub(1));
            lo.saturating_sub(at)
                .max(at.saturating_sub(hi))
                .max(0)
                .unsigned_abs()
        };
        gap(first.i, cell.i).max(gap(first.j, cell.j))
    };
    let mut blocks: Vec<(u64, Block)> = held.iter().map(|b| (least(b), *b)).collect();
    blocks.sort_unstable();
    let mut best: Option<u64> = None;
    let mut stop: Option<u64> = None;
    let mut out = BTreeSet::new();
    for (far, block) in blocks {
        if best.is_some_and(|b| far > b) || stop.is_some_and(|s| far > s) {
            break;
        }
        let Some(marks) = known.blocks.get(&block) else {
            want.blocks.insert(block);
            stop.get_or_insert(far);
            continue;
        };
        for c in marks.held() {
            if known.points.contains_key(&c) {
                continue;
            }
            let r = ring(&c);
            if best.is_none_or(|b| r < b) {
                best = Some(r);
                out.clear();
            }
            if best == Some(r) {
                out.insert(c);
            }
        }
    }
    if stop.is_some() {
        return BTreeSet::new();
    }
    out
}

/// What a corner on a cell's side is, in the order one wins over another at one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    /// A point of the site.
    Point,
    /// A corner of the cell.
    Corner,
    /// Where the site's outline crosses the side, rounded outwards.
    Edge,
    /// Where an edge of the ground crosses the side, rounded to the nearest step.
    Crossing,
}

/// A corner on a cell's side: its place along the side, what it is, where exactly it was before
/// rounding, and its elevation.
#[derive(Clone, Copy, Debug)]
struct Seam {
    along: i64,
    kind: Kind,
    exact: Ratio,
    z: i64,
}

/// One side of the cell: the grid line it is on, its ends along it, and whether the outline walks
/// it towards greater places.
#[derive(Clone, Copy, Debug)]
struct Side {
    axis: Axis,
    across: i64,
    from: i64,
    to: i64,
    rising: bool,
}

/// The run of a side inside the site's outline: its corners in the outline's order, and where the
/// outline enters and leaves the cell there (none where the run starts or ends at a cell corner).
struct Run {
    corners: Vec<[i64; 3]>,
    enter: Option<End>,
    leave: Option<End>,
}

fn broken(why: &str) -> SiteError {
    SiteError::Triangulation(why.to_owned())
}

impl Cut<'_> {
    /// The cell's sides, anticlockwise from the bottom.
    fn sides(&self) -> [Side; 4] {
        let [x0, y0, x1, y1] = self.square;
        [
            Side {
                axis: Axis::Level,
                across: y0,
                from: x0,
                to: x1,
                rising: true,
            },
            Side {
                axis: Axis::Upright,
                across: x1,
                from: y0,
                to: y1,
                rising: true,
            },
            Side {
                axis: Axis::Level,
                across: y1,
                from: x0,
                to: x1,
                rising: false,
            },
            Side {
                axis: Axis::Upright,
                across: x0,
                from: y0,
                to: y1,
                rising: false,
            },
        ]
    }

    /// Where the site's outline meets each of the cell's sides' lines, in [`Cut::sides`]' order.
    fn meets(&self) -> [Option<(End, End)>; 4] {
        self.sides()
            .map(|side| hull::meet_line(self.outline, side.axis, side.across))
    }

    /// The tile, as the module header says.
    fn tile(&self, contours: Vec<Contour>) -> Result<Tile, SiteError> {
        let runs = self
            .sides()
            .map(|side| self.run(side))
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?;
        let ring = self.ring(&runs)?;
        let parts = self.parts(&self.breaks)?;
        let faces = self.faces(&ring, &self.with_seams(&parts)?)?;
        Ok(Tile {
            breaks: drawn(parts, &faces),
            faces,
            rings: vec![ring.clone()],
            outline: ring,
            square: self.square,
            contours,
            regions: Vec::new(),
            subdivisions: Vec::new(),
        })
    }

    /// Each segment of `list` (the breaklines' or the outlines' pieces) cut to the cell, by its
    /// ends' places as [`Cut::cut_to_cell`] gives them, in order; none for one that only touches
    /// the cell.
    fn parts(&self, list: &[Segment]) -> Result<Vec<[[i64; 2]; 2]>, SiteError> {
        let meets = self.meets();
        let mut out = BTreeSet::new();
        for [u, v] in list {
            if let Some(part) = self.cut_to_cell(&meets, *u, *v)? {
                out.insert(part);
            }
        }
        Ok(out.into_iter().collect())
    }

    /// The edges the tile keeps besides the ground's own: the breaklines' `parts` and the
    /// outlines' pieces cut to the cell, in order.
    fn with_seams(&self, parts: &[[[i64; 2]; 2]]) -> Result<Vec<[[i64; 2]; 2]>, SiteError> {
        if self.seams.is_empty() {
            return Ok(parts.to_vec());
        }
        let mut out: BTreeSet<[[i64; 2]; 2]> = parts.iter().copied().collect();
        out.extend(self.parts(&self.seams)?);
        Ok(out.into_iter().collect())
    }

    /// The tile of a site with a longest side kept, `kept` the triangles of `near` short enough,
    /// as the module header says: the cell cut by the site's outline as [`Cut::tile`] cuts it,
    /// with every edge between a kept triangle and one that is not held as a kept edge, cut to
    /// the cell at the seams its crossings make; the faces split into parts across the kept
    /// edges, each part kept where its faces lie in kept triangles.
    fn trimmed(
        &self,
        kept: &BTreeSet<[[i64; 3]; 3]>,
        contours: Vec<Contour>,
    ) -> Result<Tile, SiteError> {
        let runs = self
            .sides()
            .map(|side| self.run(side))
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?;
        let ring = self.ring(&runs)?;
        let parts = self.parts(&self.breaks)?;
        let (corners, mut fixed) = self.corners_and_edges(&ring, &self.with_seams(&parts)?)?;
        let index: BTreeMap<[i64; 2], usize> = corners
            .iter()
            .enumerate()
            .map(|(n, p)| (plan(*p), n))
            .collect();
        // Each edge of the ground: whether a kept triangle, and one that is not, is beside it.
        let mut beside: BTreeMap<([i64; 3], [i64; 3]), (bool, bool)> = BTreeMap::new();
        for t in &self.near {
            let keeps = kept.contains(t);
            for k in 0..3 {
                let [p, q, _] = turned(*t, k);
                let slot = beside.entry((p.min(q), p.max(q))).or_insert((false, false));
                if keeps {
                    slot.0 = true;
                } else {
                    slot.1 = true;
                }
            }
        }
        let meets = self.meets();
        for ((u, v), sides) in beside {
            if sides != (true, true) {
                continue;
            }
            let Some([p, q]) = self.cut_to_cell(&meets, u, v)? else {
                continue;
            };
            let (Some(p), Some(q)) = (index.get(&p), index.get(&q)) else {
                return Err(broken("a kept edge's end is not among the tile's corners"));
            };
            if p != q {
                fixed.insert([*p.min(q), *p.max(q)]);
            }
        }
        let mesh = surface::constrained(&corners, fixed.into_iter().collect())?;
        let outside = outside_of(&mesh);
        let point = |v: usize| corners.get(v).copied().unwrap_or([0, 0, 0]);
        let pieces = parts_of(&mesh, &outside);
        let mut keeps: Vec<Option<bool>> = vec![None; pieces.count];
        for (f, face, _) in mesh.faces() {
            let Some(part) = pieces.of.get(f).copied().flatten() else {
                continue;
            };
            let Some(held) = self.holder(face.map(point)) else {
                continue;
            };
            let k = kept.contains(&held);
            match keeps.get_mut(part) {
                Some(slot @ None) => *slot = Some(k),
                Some(Some(was)) if *was != k => {
                    return Err(broken("a part of a tile is both kept and not"));
                }
                _ => {}
            }
        }
        if keeps.iter().any(Option::is_none) {
            return Err(broken("a part of a tile lies in no triangle of the ground"));
        }
        let keep = |f: usize| {
            pieces
                .of
                .get(f)
                .copied()
                .flatten()
                .and_then(|part| keeps.get(part).copied().flatten())
                == Some(true)
        };
        let faces: Vec<Face> = surface::in_order_of(&mesh, keep)
            .into_iter()
            .map(|t| Face {
                corners: t.map(point),
            })
            .collect();
        let rings = rings_of(&mesh, &keep, &point)?;
        let outline = match rings.as_slice() {
            [one] if hull::area(one) > 0 => one.clone(),
            _ => Vec::new(),
        };
        Ok(Tile {
            breaks: drawn(parts, &faces),
            faces,
            outline,
            rings,
            square: self.square,
            contours,
            regions: Vec::new(),
            subdivisions: Vec::new(),
        })
    }

    /// The tile's corners (every point in the cell and every corner of `ring`, by place) and the
    /// kept edges every tile holds: the sides of the ground's triangles wholly in the cell, and
    /// the ring's edges.
    fn corners_and_edges(
        &self,
        ring: &[[i64; 3]],
        parts: &[[[i64; 2]; 2]],
    ) -> Result<Corners, SiteError> {
        let [x0, y0, x1, y1] = self.square;
        let within = |p: &[i64; 3]| x0 <= p[0] && p[0] <= x1 && y0 <= p[1] && p[1] <= y1;
        let mut by_place: BTreeMap<[i64; 2], i64> = self
            .at
            .iter()
            .filter(|p| within(p))
            .map(|p| (plan(*p), p[2]))
            .collect();
        for p in ring {
            match by_place.get(&plan(*p)) {
                Some(z) if *z != p[2] => {
                    return Err(broken("a tile's outline moves a point's elevation"));
                }
                Some(_) => {}
                None => {
                    by_place.insert(plan(*p), p[2]);
                }
            }
        }
        let corners: Vec<[i64; 3]> = by_place.iter().map(|(p, z)| [p[0], p[1], *z]).collect();
        let index: BTreeMap<[i64; 2], usize> =
            by_place.keys().enumerate().map(|(n, p)| (*p, n)).collect();
        let number = |p: [i64; 3]| index.get(&plan(p)).copied();
        let mut fixed: BTreeSet<[usize; 2]> = BTreeSet::new();
        let sides = self
            .near
            .iter()
            .filter(|t| t.iter().all(within))
            .flat_map(|t| (0..3).map(|k| turned(*t, k)))
            .map(|[p, q, _]| (p, q))
            .chain(hull::edges(ring).map(|(_, p, q)| (p, q)));
        for (p, q) in sides {
            let (Some(p), Some(q)) = (number(p), number(q)) else {
                return Err(broken("a kept edge's corner is not among the tile's"));
            };
            fixed.insert([p.min(q), p.max(q)]);
        }
        keep_parts(&index, parts, &mut fixed)?;
        Ok((corners, fixed))
    }

    /// The part of the ground's edge from `u` to `v` in the cell, by its ends' places: an end in
    /// the cell as it is, a crossing of a side's line that lies within the side exactly at its seam
    /// (its place rounded to the nearest step along the side, as [`Cut::inner_seams`] puts it, or
    /// outward where it is the outline's own crossing, `meets` for that side, as [`Cut::run`] puts
    /// the tile's corner there); `None` where it only touches the cell.
    fn cut_to_cell(
        &self,
        meets: &[Option<(End, End)>; 4],
        u: [i64; 3],
        v: [i64; 3],
    ) -> Result<Option<[[i64; 2]; 2]>, SiteError> {
        let [x0, y0, x1, y1] = self.square;
        let within = |p: [i64; 3]| x0 <= p[0] && p[0] <= x1 && y0 <= p[1] && p[1] <= y1;
        let mut ends: BTreeSet<[i64; 2]> = BTreeSet::new();
        for p in [u, v] {
            if within(p) {
                ends.insert(plan(p));
            }
        }
        for (side, meet) in self.sides().into_iter().zip(meets) {
            let (ua, _) = side.axis.split(u);
            let (va, _) = side.axis.split(v);
            let crosses = matches!(
                (ua.cmp(&side.across), va.cmp(&side.across)),
                (Ordering::Less, Ordering::Greater) | (Ordering::Greater, Ordering::Less)
            );
            if !crosses {
                continue;
            }
            let at = hull::crossing(side.axis, u, v, side.across)
                .ok_or_else(|| broken("a crossing is past 128 bits"))?;
            if at.order(Ratio::whole(side.from)) == Some(Ordering::Less)
                || at.order(Ratio::whole(side.to)) == Some(Ordering::Greater)
            {
                continue;
            }
            let along = match meet {
                Some((lo, _)) if at.order(lo.at) == Some(Ordering::Equal) => lo.at.floor(),
                Some((_, hi)) if at.order(hi.at) == Some(Ordering::Equal) => hi.at.ceil(),
                _ => at.nearest(),
            }
            .ok_or_else(|| broken("a crossing is past 64 bits"))?;
            ends.insert(side.axis.join(side.across, along));
        }
        let mut ends = ends.into_iter();
        match (ends.next(), ends.next(), ends.next()) {
            (Some(p), Some(q), None) => Ok(Some([p, q])),
            (Some(_), Some(_), Some(_)) => {
                Err(broken("a ground edge meets a cell more than twice"))
            }
            _ => Ok(None),
        }
    }

    /// The triangle of `near` whose inside holds the middle of the face `t`, if any. Places are
    /// taken three times over, within 2^43.
    fn holder(&self, t: [[i64; 3]; 3]) -> Option<[[i64; 3]; 3]> {
        let three = |p: [i64; 3]| -> Option<[i64; 2]> {
            Some([p[0].checked_mul(3)?, p[1].checked_mul(3)?])
        };
        let [a, b, c] = t;
        let middle = [
            a[0].checked_add(b[0])?.checked_add(c[0])?,
            a[1].checked_add(b[1])?.checked_add(c[1])?,
        ];
        self.near.iter().copied().find(|g| {
            let [p, q, r] = *g;
            match (three(p), three(q), three(r)) {
                (Some(p), Some(q), Some(r)) => {
                    orient(p, q, middle) > 0 && orient(q, r, middle) > 0 && orient(r, p, middle) > 0
                }
                _ => false,
            }
        })
    }

    /// The elevation of the outline where it meets the line `axis` fixed at `across` at `end`.
    fn end_height(&self, axis: Axis, across: i64, end: End) -> Option<i64> {
        let u = *self.outline.get(end.edge)?;
        if end.corner {
            return Some(u[2]);
        }
        let next = end.edge.checked_add(1)?.checked_rem(self.outline.len())?;
        let v = *self.outline.get(next)?;
        hull::height_across(axis, u, v, across)
    }

    /// The elevation a cell corner `k` takes, as the module header says.
    fn corner_height(&self, k: [i64; 2]) -> Result<i64, SiteError> {
        if hull::contains(self.outline, k) {
            return self
                .near
                .iter()
                .find_map(|t| ground_at(*t, k))
                .ok_or_else(|| broken("no triangle of the ground holds a cell corner inside it"));
        }
        let mut best: Option<(Ratio, i64)> = None;
        for (axis, across, along) in [(Axis::Upright, k[0], k[1]), (Axis::Level, k[1], k[0])] {
            let Some((lo, hi)) = hull::meet_line(self.outline, axis, across) else {
                continue;
            };
            let place = Ratio::whole(along);
            let candidates = [
                (
                    hi,
                    hi.at.ceil() == Some(along) && hi.at.order(place) == Some(Ordering::Less),
                ),
                (
                    lo,
                    lo.at.floor() == Some(along) && lo.at.order(place) == Some(Ordering::Greater),
                ),
            ];
            for (end, lands) in candidates {
                if !lands {
                    continue;
                }
                let gap = Ratio::new(
                    i128::from(along)
                        .checked_mul(end.at.d)
                        .and_then(|n| n.checked_sub(end.at.n))
                        .and_then(i128::checked_abs)
                        .ok_or_else(|| broken("a corner's distance is past 128 bits"))?,
                    end.at.d,
                )
                .ok_or_else(|| broken("a corner's distance is past 128 bits"))?;
                let z = self
                    .end_height(axis, across, end)
                    .ok_or_else(|| broken("an outline elevation is past 64 bits"))?;
                if best.is_none_or(|(least, _)| gap.order(least) == Some(Ordering::Less)) {
                    best = Some((gap, z));
                }
            }
        }
        best.map(|(_, z)| z)
            .ok_or_else(|| broken("a cell corner outside the outline was asked for"))
    }

    /// The run of `side` inside the outline, as [`Run`] says; `None` where the outline does not
    /// reach the side.
    fn run(&self, side: Side) -> Result<Option<Run>, SiteError> {
        let Some((lo_end, hi_end)) = hull::meet_line(self.outline, side.axis, side.across) else {
            return Ok(None);
        };
        let (from, to) = (Ratio::whole(side.from), Ratio::whole(side.to));
        if lo_end.at.order(to) == Some(Ordering::Greater)
            || hi_end.at.order(from) == Some(Ordering::Less)
        {
            return Ok(None);
        }
        let lo_corner = lo_end.at.order(from) != Some(Ordering::Greater);
        let hi_corner = hi_end.at.order(to) != Some(Ordering::Less);
        let lo = if lo_corner { from } else { lo_end.at };
        let hi = if hi_corner { to } else { hi_end.at };
        let corner = |along: i64| -> Result<Seam, SiteError> {
            Ok(Seam {
                along,
                kind: Kind::Corner,
                exact: Ratio::whole(along),
                z: self.corner_height(side.axis.join(side.across, along))?,
            })
        };
        let end = |end: End, rounded: Option<i64>| -> Result<Seam, SiteError> {
            let z = self
                .end_height(side.axis, side.across, end)
                .ok_or_else(|| broken("an outline elevation is past 64 bits"))?;
            if end.corner {
                let (_, along) = side
                    .axis
                    .split(*self.outline.get(end.edge).unwrap_or(&[0, 0, 0]));
                return Ok(Seam {
                    along,
                    kind: Kind::Point,
                    exact: end.at,
                    z,
                });
            }
            let along = rounded.ok_or_else(|| broken("a crossing is past 64 bits"))?;
            if along == side.from || along == side.to {
                return corner(along);
            }
            Ok(Seam {
                along,
                kind: Kind::Edge,
                exact: end.at,
                z,
            })
        };
        let mut seams = vec![
            if lo_corner {
                corner(side.from)?
            } else {
                end(lo_end, lo_end.at.floor())?
            },
            if hi_corner {
                corner(side.to)?
            } else {
                end(hi_end, hi_end.at.ceil())?
            },
        ];
        seams.extend(self.inner_seams(side, lo, hi)?);
        seams.sort_by(|a, b| {
            a.along
                .cmp(&b.along)
                .then(a.kind.cmp(&b.kind))
                .then(a.exact.order(b.exact).unwrap_or(Ordering::Equal))
        });
        seams.dedup_by_key(|s| s.along);
        let mut corners: Vec<[i64; 3]> = seams
            .iter()
            .map(|s| {
                let [x, y] = side.axis.join(side.across, s.along);
                [x, y, s.z]
            })
            .collect();
        let (enter, leave) = (
            (!lo_corner).then_some(lo_end),
            (!hi_corner).then_some(hi_end),
        );
        let (enter, leave) = if side.rising {
            (enter, leave)
        } else {
            corners.reverse();
            (leave, enter)
        };
        Ok(Some(Run {
            corners,
            enter,
            leave,
        }))
    }

    /// The corners on `side` between `lo` and `hi` (exact places along it): where the ground's
    /// edges cross it strictly inside, and the points on it.
    fn inner_seams(&self, side: Side, lo: Ratio, hi: Ratio) -> Result<Vec<Seam>, SiteError> {
        let mut seams = Vec::new();
        let strictly_inside =
            |t: Ratio| lo.order(t) == Some(Ordering::Less) && t.order(hi) == Some(Ordering::Less);
        let mut edges: BTreeSet<([i64; 3], [i64; 3])> = BTreeSet::new();
        for t in &self.near {
            for k in 0..3 {
                let [p, q, _] = turned(*t, k);
                edges.insert((p.min(q), p.max(q)));
            }
        }
        for (u, v) in edges {
            let (ua, _) = side.axis.split(u);
            let (va, _) = side.axis.split(v);
            let crosses = matches!(
                (ua.cmp(&side.across), va.cmp(&side.across)),
                (Ordering::Less, Ordering::Greater) | (Ordering::Greater, Ordering::Less)
            );
            if !crosses {
                continue;
            }
            let Some(t) = hull::crossing(side.axis, u, v, side.across) else {
                return Err(broken("a crossing is past 128 bits"));
            };
            if !strictly_inside(t) {
                continue;
            }
            let (Some(along), Some(z)) = (
                t.nearest(),
                hull::height_across(side.axis, u, v, side.across),
            ) else {
                return Err(broken("a crossing is past 64 bits"));
            };
            seams.push(Seam {
                along,
                kind: Kind::Crossing,
                exact: t,
                z,
            });
        }
        for p in self.at {
            let (across, along) = side.axis.split(*p);
            let place = Ratio::whole(along);
            if across == side.across
                && lo.order(place) != Some(Ordering::Greater)
                && place.order(hi) != Some(Ordering::Greater)
            {
                seams.push(Seam {
                    along,
                    kind: Kind::Point,
                    exact: place,
                    z: p[2],
                });
            }
        }
        Ok(seams)
    }

    /// The outline's corners strictly between `from` and `to` going round it anticlockwise: none
    /// when `to` is further along the same edge; all the way round when they are one place (the
    /// outline touches the cell's sides there alone, and lies inside the cell).
    fn chain(&self, from: End, to: End) -> Vec<[i64; 3]> {
        let total = self.outline.len().saturating_mul(2);
        let start = from.round();
        let gap = match to
            .round()
            .saturating_add(total)
            .saturating_sub(start)
            .checked_rem(total)
        {
            Some(0) if to.part.order(from.part) == Some(Ordering::Greater) => 0,
            Some(0) | None => total,
            Some(gap) => gap,
        };
        (1..gap)
            .filter_map(|step| {
                let place = start.saturating_add(step).checked_rem(total)?;
                (place.checked_rem(2) == Some(0))
                    .then(|| self.outline.get(place.checked_div(2)?).copied())
                    .flatten()
            })
            .collect()
    }

    /// The tile's outline: the runs of the cell's sides inside the site's outline, joined where
    /// the site's outline runs inside the cell, from its least corner.
    fn ring(&self, runs: &[Option<Run>]) -> Result<Vec<[i64; 3]>, SiteError> {
        let present: Vec<(usize, &Run)> = runs
            .iter()
            .enumerate()
            .filter_map(|(k, run)| run.as_ref().map(|run| (k, run)))
            .collect();
        let mut ring: Vec<[i64; 3]> = Vec::new();
        if present.is_empty() {
            // The site lies wholly inside the cell.
            ring.extend_from_slice(self.outline);
        }
        for (n, (k, run)) in present.iter().enumerate() {
            ring.extend_from_slice(&run.corners);
            let after = n.saturating_add(1).checked_rem(present.len()).unwrap_or(0);
            let Some((next_k, next)) = present.get(after) else {
                return Err(broken("a side's run has no next"));
            };
            match (run.leave, next.enter) {
                (Some(leave), Some(enter)) => ring.extend(self.chain(leave, enter)),
                (None, None) if *next_k == k.saturating_add(1).checked_rem(4).unwrap_or(0) => {}
                _ => return Err(broken("the cell's sides and the outline do not join")),
            }
        }
        // A corner shared by two runs is listed by both.
        let mut out: Vec<[i64; 3]> = Vec::with_capacity(ring.len());
        for p in ring {
            match out.last() {
                Some(last) if plan(*last) == plan(p) => {
                    if last[2] != p[2] {
                        return Err(broken("one corner of a tile at two elevations"));
                    }
                }
                _ => out.push(p),
            }
        }
        if let (Some(first), Some(last)) = (out.first(), out.last())
            && plan(*first) == plan(*last)
        {
            if first[2] != last[2] {
                return Err(broken("one corner of a tile at two elevations"));
            }
            out.pop();
        }
        if out.len() < 3 || hull::area(&out) <= 0 {
            return Err(broken("a tile's outline encloses no ground"));
        }
        if let Some((least, _)) = out.iter().enumerate().min_by_key(|(_, p)| plan(**p)) {
            out.rotate_left(least);
        }
        Ok(out)
    }

    /// The tile's faces inside `ring`: the ground's triangles wholly in the cell kept, the rest
    /// made again through the ring's corners.
    fn faces(&self, ring: &[[i64; 3]], parts: &[[[i64; 2]; 2]]) -> Result<Vec<Face>, SiteError> {
        let [x0, y0, x1, y1] = self.square;
        let within = |p: &[i64; 3]| x0 <= p[0] && p[0] <= x1 && y0 <= p[1] && p[1] <= y1;
        // Every corner by its place, so that the faces' order and least corners follow places.
        let mut by_place: BTreeMap<[i64; 2], i64> = self
            .at
            .iter()
            .filter(|p| within(p))
            .map(|p| (plan(*p), p[2]))
            .collect();
        for p in ring {
            match by_place.get(&plan(*p)) {
                Some(z) if *z != p[2] => {
                    return Err(broken("a tile's outline moves a point's elevation"));
                }
                Some(_) => {}
                None => {
                    by_place.insert(plan(*p), p[2]);
                }
            }
        }
        let corners: Vec<[i64; 3]> = by_place.iter().map(|(p, z)| [p[0], p[1], *z]).collect();
        let index: BTreeMap<[i64; 2], usize> =
            by_place.keys().enumerate().map(|(n, p)| (*p, n)).collect();
        let number = |p: [i64; 3]| index.get(&plan(p)).copied();
        let mut kept: BTreeSet<[usize; 2]> = BTreeSet::new();
        for t in self.near.iter().filter(|t| t.iter().all(within)) {
            for k in 0..3 {
                let [p, q, _] = turned(*t, k);
                let (Some(p), Some(q)) = (number(p), number(q)) else {
                    return Err(broken("a kept triangle's corner is not among the tile's"));
                };
                kept.insert([p.min(q), p.max(q)]);
            }
        }
        for (_, p, q) in hull::edges(ring) {
            let (Some(p), Some(q)) = (number(p), number(q)) else {
                return Err(broken("an outline corner is not among the tile's"));
            };
            kept.insert([p.min(q), p.max(q)]);
        }
        keep_parts(&index, parts, &mut kept)?;
        let mesh = surface::constrained(&corners, kept.into_iter().collect())?;
        let outside = outside_of(&mesh);
        let point = |v: usize| corners.get(v).copied().unwrap_or([0, 0, 0]);
        let mut bounds: BTreeSet<([i64; 2], [i64; 2])> = BTreeSet::new();
        for (f, face, beside) in mesh.faces() {
            if outside.get(f).copied().unwrap_or(true) {
                continue;
            }
            for k in 0..3 {
                let [g, _, _] = turned(beside, k);
                if g == OUTSIDE || outside.get(g).copied().unwrap_or(true) {
                    let [p, q, _] = turned(face, k);
                    bounds.insert((plan(point(p)), plan(point(q))));
                }
            }
        }
        let rim: BTreeSet<([i64; 2], [i64; 2])> = hull::edges(ring)
            .map(|(_, p, q)| (plan(p), plan(q)))
            .collect();
        if bounds != rim {
            return Err(broken("a tile's faces do not fill its outline"));
        }
        // The outline is one ring, so the faces inside it are one piece: in the surface's order.
        Ok(
            surface::in_order_of(&mesh, |f| !outside.get(f).copied().unwrap_or(true))
                .into_iter()
                .map(|t| Face {
                    corners: t.map(point),
                })
                .collect(),
        )
    }
}

/// Holds each breakline's part in the cell, `parts`, as a kept edge between the tile's corners
/// numbered by `index`.
fn keep_parts(
    index: &BTreeMap<[i64; 2], usize>,
    parts: &[[[i64; 2]; 2]],
    kept: &mut BTreeSet<[usize; 2]>,
) -> Result<(), SiteError> {
    for [p, q] in parts {
        let (Some(p), Some(q)) = (index.get(p), index.get(q)) else {
            return Err(broken(
                "a breakline's end in the cell is not among the tile's corners",
            ));
        };
        kept.insert([*p.min(q), *p.max(q)]);
    }
    Ok(())
}

/// The parts of `parts` that lie along a side of one of `faces`.
fn drawn(parts: Vec<[[i64; 2]; 2]>, faces: &[Face]) -> Vec<[[i64; 2]; 2]> {
    let sides: BTreeSet<[[i64; 2]; 2]> = faces
        .iter()
        .flat_map(|f| {
            (0..3).map(move |k| {
                let [p, q, _] = turned(f.corners, k);
                let (a, b) = (plan(p), plan(q));
                if a < b { [a, b] } else { [b, a] }
            })
        })
        .collect();
    parts
        .into_iter()
        .filter(|part| sides.contains(part))
        .collect()
}

/// Which faces lie outside the kept edges round them: those reached from the outside across edges
/// that are not kept.
fn outside_of(mesh: &Mesh) -> Vec<bool> {
    let mut outside = vec![false; mesh.count()];
    let mut queue: VecDeque<usize> = VecDeque::new();
    for (f, _, beside) in mesh.faces() {
        let open = beside
            .iter()
            .zip(mesh.fixed(f))
            .any(|(g, fixed)| *g == OUTSIDE && !fixed);
        if open && let Some(slot) = outside.get_mut(f) {
            *slot = true;
            queue.push_back(f);
        }
    }
    while let Some(f) = queue.pop_front() {
        for (g, fixed) in mesh.beside(f).into_iter().zip(mesh.fixed(f)) {
            if fixed || g == OUTSIDE {
                continue;
            }
            if let Some(slot) = outside.get_mut(g)
                && !*slot
            {
                *slot = true;
                queue.push_back(g);
            }
        }
    }
    outside
}

/// The parts of a mesh's faces inside its kept edges: faces beside each other across a side that
/// is not kept are in one part.
struct Parts {
    /// Each face's part, `None` for a face outside.
    of: Vec<Option<usize>>,
    /// How many parts.
    count: usize,
}

fn parts_of(mesh: &Mesh, outside: &[bool]) -> Parts {
    let mut of: Vec<Option<usize>> = vec![None; mesh.count()];
    let mut count = 0_usize;
    for (f, _, _) in mesh.faces() {
        if outside.get(f).copied().unwrap_or(true) || of.get(f).copied().flatten().is_some() {
            continue;
        }
        let part = count;
        count = count.saturating_add(1);
        let mut stack = vec![f];
        if let Some(slot) = of.get_mut(f) {
            *slot = Some(part);
        }
        while let Some(g) = stack.pop() {
            for (h, fixed) in mesh.beside(g).into_iter().zip(mesh.fixed(g)) {
                if fixed || h == OUTSIDE || outside.get(h).copied().unwrap_or(true) {
                    continue;
                }
                if let Some(slot) = of.get_mut(h)
                    && slot.is_none()
                {
                    *slot = Some(part);
                    stack.push(h);
                }
            }
        }
    }
    Parts { of, count }
}

/// The rings round the faces `keep` keeps: each side of a kept face with no kept face across,
/// joined end to end, taking at a corner where more leave the first clockwise from the way back,
/// so a corner two pieces touch at is in a ring of each; each ring from its least corner, by
/// their least corners.
fn rings_of(
    mesh: &Mesh,
    keep: &impl Fn(usize) -> bool,
    point: &impl Fn(usize) -> [i64; 3],
) -> Result<Vec<Vec<[i64; 3]>>, SiteError> {
    let mut leaving: BTreeMap<[i64; 2], Vec<[i64; 2]>> = BTreeMap::new();
    let mut height: BTreeMap<[i64; 2], i64> = BTreeMap::new();
    for (f, face, beside) in mesh.faces() {
        if !keep(f) {
            continue;
        }
        for k in 0..3 {
            let [g, _, _] = turned(beside, k);
            if g != OUTSIDE && keep(g) {
                continue;
            }
            let [p, q, _] = turned(face, k).map(point);
            height.insert(plan(p), p[2]);
            height.insert(plan(q), q[2]);
            leaving.entry(plan(p)).or_default().push(plan(q));
        }
    }
    let open = || broken("a tile's rings do not close");
    let mut rings = Vec::new();
    while let Some((start, first)) = leaving
        .iter()
        .find_map(|(at, out)| out.iter().min().map(|q| (*at, *q)))
    {
        let mut ring: Vec<[i64; 3]> = Vec::new();
        let (mut from, mut to) = (start, first);
        loop {
            let out = leaving.get_mut(&from).ok_or_else(open)?;
            let slot = out.iter().position(|q| *q == to).ok_or_else(open)?;
            out.swap_remove(slot);
            if out.is_empty() {
                leaving.remove(&from);
            }
            let z = height.get(&from).copied().ok_or_else(open)?;
            ring.push([from[0], from[1], z]);
            if to == start {
                break;
            }
            let back = from;
            from = to;
            to = leaving
                .get(&from)
                .and_then(|out| first_clockwise(from, back, out))
                .ok_or_else(open)?;
        }
        if let Some((least, _)) = ring.iter().enumerate().min_by_key(|(_, p)| plan(**p)) {
            ring.rotate_left(least);
        }
        rings.push(ring);
    }
    rings.sort_by_key(|ring| ring.first().map(|p| plan(*p)));
    Ok(rings)
}

/// Of the edges leaving `at` to the places `out`, the first clockwise from the way back to
/// `back`. Each difference is within 2^42 and each product within 2^84.
fn first_clockwise(at: [i64; 2], back: [i64; 2], out: &[[i64; 2]]) -> Option<[i64; 2]> {
    let way = |q: [i64; 2]| -> Option<[i128; 2]> {
        Some([
            i128::from(q[0]).checked_sub(i128::from(at[0]))?,
            i128::from(q[1]).checked_sub(i128::from(at[1]))?,
        ])
    };
    let cross = |a: [i128; 2], b: [i128; 2]| -> Option<i128> {
        a[0].checked_mul(b[1])?.checked_sub(a[1].checked_mul(b[0])?)
    };
    let dot = |a: [i128; 2], b: [i128; 2]| -> Option<i128> {
        a[0].checked_mul(b[0])?.checked_add(a[1].checked_mul(b[1])?)
    };
    let d0 = way(back)?;
    // How far round clockwise from the way back, by halves: 0 short of a half turn, 1 a half
    // turn, 2 past it, 3 a whole turn; within one, the more clockwise of two is the further.
    let half = |d: [i128; 2]| -> Option<u8> {
        Some(match cross(d0, d)?.cmp(&0) {
            Ordering::Less => 0,
            Ordering::Equal if dot(d0, d)? < 0 => 1,
            Ordering::Greater => 2,
            Ordering::Equal => 3,
        })
    };
    let mut best: Option<([i128; 2], u8, [i64; 2])> = None;
    for q in out {
        let d = way(*q)?;
        let h = half(d)?;
        let better = match best {
            None => true,
            Some((b, bh, _)) => h < bh || (h == bh && cross(b, d)? > 0),
        };
        if better {
            best = Some((d, h, *q));
        }
    }
    best.map(|(_, _, q)| q)
}

/// The ground's elevation at `k` on the triangle `t` (anticlockwise), rounded to the nearest step;
/// `None` where `k` is outside it. Each weight is within 2^83 and each elevation within 2^37, so the
/// sum is within 2^122.
fn ground_at(t: [[i64; 3]; 3], k: [i64; 2]) -> Option<i64> {
    let [a, b, c] = t;
    let weights = [
        orient(plan(b), plan(c), k),
        orient(plan(c), plan(a), k),
        orient(plan(a), plan(b), k),
    ];
    if weights.iter().any(|w| *w < 0) {
        return None;
    }
    let whole = orient(plan(a), plan(b), plan(c));
    let mut n: i128 = 0;
    for (w, p) in weights.iter().zip([a, b, c]) {
        n = n.checked_add(w.checked_mul(i128::from(p[2]))?)?;
    }
    Ratio::new(n, whole)?.nearest()
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::*;

    /// The square `[0, 0, 10, 10]` as a tile's.
    fn tile_on_square() -> Tile {
        Tile {
            faces: Vec::new(),
            outline: Vec::new(),
            rings: Vec::new(),
            square: [0, 0, 10, 10],
            contours: Vec::new(),
            breaks: Vec::new(),
            regions: Vec::new(),
            subdivisions: Vec::new(),
        }
    }

    /// An outline edge along each of the cell's four sides is shared; one across the cell, or
    /// with only one end on a side, or from corner to corner, is the site's own.
    #[test]
    fn shared_names_the_cells_own_sides() {
        let t = tile_on_square();
        for (p, q) in [
            ([0, 2], [0, 7]),
            ([10, 2], [10, 7]),
            ([2, 0], [7, 0]),
            ([2, 10], [7, 10]),
        ] {
            assert!(t.shared(p, q), "{p:?} {q:?} runs along a side");
        }
        for (p, q) in [
            ([5, 2], [5, 7]),
            ([2, 5], [7, 5]),
            ([0, 2], [3, 7]),
            ([2, 0], [7, 3]),
            ([0, 0], [10, 10]),
        ] {
            assert!(!t.shared(p, q), "{p:?} {q:?} is the site's own edge");
        }
    }

    /// A triangle touching the cell's right or top side at one corner meets the closed square.
    #[test]
    fn a_triangle_touching_a_side_meets_the_square() {
        let square = [0, 0, 10, 10];
        assert!(triangle_meets(
            [[10, 5, 0], [20, 0, 0], [20, 10, 0]],
            square
        ));
        assert!(triangle_meets(
            [[5, 10, 0], [10, 20, 0], [0, 20, 0]],
            square
        ));
        assert!(!triangle_meets(
            [[11, 5, 0], [20, 0, 0], [20, 10, 0]],
            square
        ));
    }

    /// A segment wholly above or below the square does not meet it, though its line crosses
    /// it; one ending on a corner from outside, the square to its left, does.
    #[test]
    fn segments_beyond_the_square_miss_it() {
        let square = [0, 0, 10, 10];
        assert!(!segment_meets([5, 12], [10, 22], square));
        assert!(!segment_meets([5, -2], [10, -12], square));
        assert!(segment_meets([-5, 5], [0, 0], square));
    }

    /// Boxes apart along one axis do not meet, though they overlap along the other.
    #[test]
    fn boxes_apart_one_way_do_not_meet() {
        assert_eq!(meet([0, 0, 10, 10], [20, 0, 30, 10]), None);
        assert_eq!(meet([0, 0, 10, 10], [0, 20, 10, 30]), None);
        assert_eq!(meet([0, 0, 10, 10], [5, 5, 30, 30]), Some([5, 5, 10, 10]));
    }

    /// The part of a triangle outline beyond a level line from a point below it: its top corner
    /// and the two places its edges cross the line, each from one way of crossing.
    #[test]
    fn beyond_box_takes_both_crossings() {
        let outline = [[0, 0, 0], [10, 0, 0], [5, 10, 0]];
        let bounds = [-100, -100, 100, 100];
        assert_eq!(
            beyond_box(&outline, [5, 0], [0, 4], [10, 4], bounds),
            Some([2, 4, 8, 10])
        );
        // From above, the part below: the two lower corners and the same crossings.
        assert_eq!(
            beyond_box(&outline, [5, 9], [0, 4], [10, 4], bounds),
            Some([0, 0, 10, 4])
        );
    }

    /// A crossing between grid steps is boxed by the steps either side.
    #[test]
    fn a_crossing_between_steps_is_boxed() {
        assert_eq!(crossing_line([0, 0], [3, 1], 1, -2), Some([1, 0, 1, 1]));
        assert_eq!(crossing_line([10, 0], [5, 10], 40, -60), Some([8, 4, 8, 4]));
    }

    /// Below the origin, with the outline not read, a small triangle's circle is all it reaches.
    #[test]
    fn a_circle_below_the_origin_is_reached() {
        let t = [[0, -2000, 0], [1000, -2000, 0], [0, -1000, 0]];
        let disk = circle_box(t).unwrap();
        assert_eq!(reach(t, 100_000, None, PLANE), Some(vec![disk]));
        let t = [[-2000, 0, 0], [-1000, 0, 0], [-2000, 1000, 0]];
        let disk = circle_box(t).unwrap();
        assert_eq!(reach(t, 100_000, None, PLANE), Some(vec![disk]));
    }

    /// The cells holding the ends of the outline edges meeting a square, those loaded left out.
    #[test]
    fn edge_ends_names_the_ends_cells() {
        let outline = [[0, 0, 0], [1000, 0, 0], [1000, 1000, 0], [0, 1000, 0]];
        let square = [900, 500, 1000, 600];
        let mut loaded = BTreeMap::new();
        assert_eq!(
            edge_ends(&outline, 100, square, &loaded),
            [Cell { i: 10, j: 0 }, Cell { i: 10, j: 10 }].into()
        );
        loaded.insert(Cell { i: 10, j: 0 }, Points::default());
        assert_eq!(
            edge_ends(&outline, 100, square, &loaded),
            [Cell { i: 10, j: 10 }].into()
        );
    }

    /// The marks of the blocks holding `cells`, each of them held.
    fn held_marks(cells: &[Cell]) -> BTreeMap<Block, Marks> {
        let mut out: BTreeMap<Block, Marks> = BTreeMap::new();
        for c in cells {
            out.entry(Block::of(*c))
                .or_insert_with(|| Marks::outside(Block::of(*c)))
                .set(
                    *c,
                    Mark {
                        class: Class::Inside,
                        held: true,
                    },
                );
        }
        out
    }

    /// Cells holding points on rings 5, 5, 6 and 9 round the origin's cell, in four blocks whose
    /// least rings are 4, 4, 5 and 8.
    fn scattered() -> [Cell; 4] {
        [
            Cell { i: 5, j: 0 },
            Cell { i: 0, j: 6 },
            Cell { i: -5, j: -5 },
            Cell { i: 9, j: 9 },
        ]
    }

    /// With every block read, the nearest cells are all those on the least ring, whichever block
    /// they are in; nothing more is asked for.
    #[test]
    fn nearest_takes_the_least_ring() {
        let blocks = held_marks(&scattered());
        let held: BTreeSet<Block> = blocks.keys().copied().collect();
        let points = BTreeMap::new();
        let known = Known {
            points: &points,
            breaks: &BTreeMap::new(),
            blocks: &blocks,
            outline: None,
            held: Some(&held),
            subdivided: false,
            index: &BTreeMap::new(),
            listed: None,
            subdivisions: &BTreeMap::new(),
        };
        let mut want = Need::default();
        assert_eq!(
            nearest(Cell { i: 0, j: 0 }, &known, &mut want),
            [Cell { i: -5, j: -5 }, Cell { i: 5, j: 0 }].into()
        );
        assert!(want.is_empty());
    }

    /// With no block read, only the blocks on the least of their rings are asked for, and no
    /// cell is given yet; with no summary, the summary is asked for.
    #[test]
    fn nearest_asks_for_the_nearest_blocks_first() {
        let held: BTreeSet<Block> = held_marks(&scattered()).keys().copied().collect();
        let (points, blocks) = (BTreeMap::new(), BTreeMap::new());
        let known = Known {
            points: &points,
            breaks: &BTreeMap::new(),
            blocks: &blocks,
            outline: None,
            held: Some(&held),
            subdivided: false,
            index: &BTreeMap::new(),
            listed: None,
            subdivisions: &BTreeMap::new(),
        };
        let mut want = Need::default();
        assert!(nearest(Cell { i: 0, j: 0 }, &known, &mut want).is_empty());
        assert_eq!(
            want.blocks,
            [Block { i: 0, j: 1 }, Block { i: 1, j: 0 }].into()
        );
        assert!(!want.summary && want.cells.is_empty());
        let known = Known {
            held: None,
            ..known
        };
        let mut want = Need::default();
        assert!(nearest(Cell { i: 0, j: 0 }, &known, &mut want).is_empty());
        assert!(want.summary && want.blocks.is_empty());
    }

    /// A box over more than [`WIDE`] blocks goes through the summary's blocks within it only.
    #[test]
    fn a_wide_box_reads_only_the_summarys_blocks_within_it() {
        let held: BTreeSet<Block> = [Block { i: 0, j: 0 }, Block { i: 0, j: 20 }].into();
        let blocks = held_marks(&[Cell { i: 0, j: 0 }]);
        let points = BTreeMap::new();
        let known = Known {
            points: &points,
            breaks: &BTreeMap::new(),
            blocks: &blocks,
            outline: None,
            held: Some(&held),
            subdivided: false,
            index: &BTreeMap::new(),
            listed: None,
            subdivisions: &BTreeMap::new(),
        };
        let mut want = Need::default();
        let found = held_in(&known, &[[0, 0, 3_999, 3_999]], 100, &mut want);
        assert_eq!(found, [Cell { i: 0, j: 0 }].into());
        assert!(want.is_empty(), "{want:?}");
    }

    /// A cut over the square `[0, 0, 100, 100]` with no point, by `outline` and `near`.
    fn cut(outline: &[[i64; 3]], near: Vec<[[i64; 3]; 3]>) -> Cut<'_> {
        Cut {
            outline,
            square: [0, 0, 100, 100],
            at: &[],
            near,
            breaks: Vec::new(),
            seams: Vec::new(),
        }
    }

    /// The fan of anticlockwise triangles from a convex ring's first corner.
    fn fan(ring: &[[i64; 3]]) -> Vec<[[i64; 3]; 3]> {
        (1..ring.len() - 1)
            .map(|k| [ring[0], ring[k], ring[k + 1]])
            .collect()
    }

    /// An outline whose edge from (101, 97) to (99, 102) (elevations 0 and 1000) passes the
    /// square's top right corner outside: it crosses the right side at y 99.5 (elevation 500)
    /// and the top at x 99.8 (elevation 600), both rounding outwards onto the corner.
    fn past_top_right() -> Vec<[i64; 3]> {
        vec![
            [-50, -50, 0],
            [101, -50, 0],
            [101, 97, 0],
            [99, 102, 1000],
            [-50, 102, 0],
        ]
    }

    /// A cell corner outside the outline takes the elevation of the nearer crossing rounding onto
    /// it: here the top's, a fifth of a step away, over the right side's, half a step away.
    #[test]
    fn an_outside_corner_takes_the_nearer_crossing() {
        let outline = past_top_right();
        assert_eq!(cut(&outline, Vec::new()).corner_height([100, 100]), Ok(600));
    }

    /// The same below the square's bottom left corner, from the crossings' lower ends: the edge
    /// from (-2, 1) to (3, -1) (elevations 1000 and 0) crosses the left side at y 0.2 (elevation
    /// 600) and the bottom at x 0.5 (elevation 500).
    #[test]
    fn an_outside_corner_takes_the_nearer_crossing_from_above() {
        let outline = [
            [-2, 1, 1000],
            [3, -1, 0],
            [150, -1, 0],
            [150, 150, 0],
            [-2, 150, 0],
        ];
        assert_eq!(cut(&outline, Vec::new()).corner_height([0, 0]), Ok(600));
    }

    /// A corner outside the outline that no crossing rounds onto is refused, however near the
    /// outline comes along its lines.
    #[test]
    fn an_outside_corner_no_crossing_lands_on_is_refused() {
        let refused = Err(broken("a cell corner outside the outline was asked for"));
        let below = [[-1, -1, 0], [30, -1, 0], [-1, 3, 0]];
        assert_eq!(cut(&below, Vec::new()).corner_height([10, 10]), refused);
        let above = [[11, 11, 0], [-20, 11, 0], [11, 7, 0]];
        assert_eq!(cut(&above, Vec::new()).corner_height([0, 0]), refused);
    }

    /// The right side, rising.
    fn right() -> Side {
        Side {
            axis: Axis::Upright,
            across: 100,
            from: 0,
            to: 100,
            rising: true,
        }
    }

    /// Where the outline's crossing of a side rounds onto the cell's corner, the run ends at the
    /// corner with the corner's elevation, not the crossing's.
    #[test]
    fn a_run_rounding_onto_a_corner_takes_the_corners_elevation() {
        let outline = past_top_right();
        let run = cut(&outline, fan(&outline)).run(right()).unwrap().unwrap();
        assert_eq!(run.corners.last(), Some(&[100, 100, 600]));
        // The same at the run's lower end, the outline turned over: the bottom's crossing, a
        // fifth of a step from the corner, gives it.
        let outline = [
            [-50, -2, 0],
            [99, -2, 1000],
            [101, 3, 0],
            [101, 150, 0],
            [-50, 150, 0],
        ];
        let run = cut(&outline, fan(&outline)).run(right()).unwrap().unwrap();
        assert_eq!(run.corners.first(), Some(&[100, 0, 600]));
    }

    /// A run along a whole side, from `p` to `q`, starting and ending at the cell's corners.
    fn whole(p: [i64; 3], q: [i64; 3]) -> Run {
        Run {
            corners: vec![p, q],
            enter: None,
            leave: None,
        }
    }

    /// Runs of opposite sides only, each from corner to corner, do not join into a ring.
    #[test]
    fn runs_of_opposite_sides_alone_do_not_join() {
        let outline = [[0, 0, 0], [100, 0, 0], [100, 100, 0], [0, 100, 0]];
        let runs = [
            Some(whole([0, 0, 0], [100, 0, 0])),
            None,
            Some(whole([100, 100, 0], [0, 100, 0])),
            None,
        ];
        assert_eq!(
            cut(&outline, Vec::new()).ring(&runs),
            Err(broken("the cell's sides and the outline do not join"))
        );
    }

    /// An outline wholly inside the cell that runs clockwise encloses no ground.
    #[test]
    fn a_clockwise_outline_inside_the_cell_encloses_no_ground() {
        let outline = [[10, 10, 0], [10, 20, 0], [20, 10, 0]];
        assert_eq!(
            cut(&outline, Vec::new()).ring(&[None, None, None, None]),
            Err(broken("a tile's outline encloses no ground"))
        );
    }

    /// A ring corner at a point's place but another elevation is refused.
    #[test]
    fn a_ring_moving_a_points_elevation_is_refused() {
        let ring = [[0, 0, 0], [100, 0, 0], [100, 100, 0], [0, 100, 0]];
        let at = [[0, 0, 5]];
        let cut = Cut {
            outline: &ring,
            square: [0, 0, 100, 100],
            at: &at,
            near: Vec::new(),
            breaks: Vec::new(),
            seams: Vec::new(),
        };
        assert_eq!(
            cut.faces(&ring, &[]),
            Err(broken("a tile's outline moves a point's elevation"))
        );
    }

    /// Every face outside the kept edges is found, however far from the open edges round the
    /// mesh: here all but the one triangle the kept edges close.
    #[test]
    fn outside_of_reaches_every_face_outside() {
        let mut corners = vec![[0, 0, 0], [10, 0, 0], [5, 1, 0]];
        for p in [
            [0, 10],
            [10, 10],
            [2, 5],
            [5, 5],
            [8, 5],
            [2, 8],
            [5, 8],
            [8, 8],
        ] {
            corners.push([p[0], p[1], 0]);
        }
        corners.sort_unstable();
        let number = |p: [i64; 3]| corners.iter().position(|c| *c == p).unwrap();
        let (a, b, c) = (number([0, 0, 0]), number([10, 0, 0]), number([5, 1, 0]));
        let mesh = surface::constrained(&corners, vec![[a, b], [b, c], [a, c]]).unwrap();
        let outside = outside_of(&mesh);
        let inside: Vec<[usize; 3]> = mesh
            .faces()
            .filter(|(f, _, _)| !outside[*f])
            .map(|(_, face, _)| face)
            .collect();
        assert_eq!(inside.len(), 1, "{inside:?}");
        let mut only = inside[0];
        only.sort_unstable();
        let mut want = [a, b, c];
        want.sort_unstable();
        assert_eq!(only, want);
        assert!(mesh.count() > 8, "{}", mesh.count());
    }

    /// A face is held by the triangle of the ground strictly round its middle; one whose middle
    /// lies on a side of a triangle is held by none.
    #[test]
    fn a_face_is_held_by_the_triangle_round_its_middle() {
        let (a, b, c, d) = ([0, 0, 0], [90, 0, 0], [0, 90, 0], [90, 90, 0]);
        let outline = [a, b, d, c];
        let ground = cut(&outline, vec![[a, b, c], [b, d, c]]);
        assert_eq!(
            ground.holder([[0, 0, 0], [30, 0, 0], [0, 30, 0]]),
            Some([a, b, c])
        );
        assert_eq!(
            ground.holder([[60, 60, 0], [80, 60, 0], [70, 80, 0]]),
            Some([b, d, c])
        );
        // Middles on the first triangle's three sides in turn: (30, 0), (45, 45) and (0, 30).
        for face in [
            [[20, -10, 0], [50, 0, 0], [20, 10, 0]],
            [[40, 40, 0], [50, 40, 0], [45, 55, 0]],
            [[-10, 20, 0], [0, 40, 0], [10, 30, 0]],
        ] {
            assert_eq!(ground.holder(face), None, "{face:?}");
        }
    }

    /// Faces beside each other across a side that is not kept are one part; a face outside is in
    /// none, even beside one inside across such a side.
    #[test]
    fn parts_join_across_open_sides_and_leave_out_the_outside() {
        let corners = [[0, 0, 0], [0, 10, 0], [10, 0, 0], [10, 10, 0]];
        let mesh = surface::constrained(&corners, vec![[0, 1], [0, 2], [1, 3], [2, 3]]).unwrap();
        let mut outside = outside_of(&mesh);
        let faces: Vec<usize> = mesh.faces().map(|(f, _, _)| f).collect();
        assert_eq!(faces.len(), 2);
        assert!(faces.iter().all(|f| !outside[*f]), "{outside:?}");
        let parts = parts_of(&mesh, &outside);
        assert_eq!(parts.count, 1);
        assert!(
            faces.iter().all(|f| parts.of[*f] == Some(0)),
            "{:?}",
            parts.of
        );
        outside[faces[1]] = true;
        let parts = parts_of(&mesh, &outside);
        assert_eq!(
            (parts.count, parts.of[faces[0]], parts.of[faces[1]]),
            (1, Some(0), None)
        );
    }

    /// The way on from a corner is the first clockwise from the way back: one short of a half
    /// turn before straight on, straight on before one past it, and the way back itself last; of
    /// two short of a half turn, the less far round, whichever is listed first.
    #[test]
    fn the_way_on_is_the_first_clockwise_from_the_way_back() {
        let on = |out: &[[i64; 2]]| first_clockwise([0, 0], [-10, 0], out);
        assert_eq!(on(&[[-10, 0], [10, 0], [0, -10]]), Some([10, 0]));
        assert_eq!(on(&[[0, -10], [0, 10]]), Some([0, 10]));
        assert_eq!(on(&[[10, 10], [0, 10]]), Some([0, 10]));
        assert_eq!(on(&[[0, 10], [10, 10]]), Some([0, 10]));
        assert_eq!(on(&[[-10, 0]]), Some([-10, 0]));
    }

    /// The corners of a tile with a longest side kept refuse a ring corner at a point's place but
    /// another elevation, as its faces do.
    #[test]
    fn kept_corners_refuse_a_ring_moving_a_points_elevation() {
        let ring = [[0, 0, 0], [100, 0, 0], [100, 100, 0], [0, 100, 0]];
        let at = [[0, 0, 5]];
        let cut = Cut {
            outline: &ring,
            square: [0, 0, 100, 100],
            at: &at,
            near: Vec::new(),
            breaks: Vec::new(),
            seams: Vec::new(),
        };
        assert_eq!(
            cut.corners_and_edges(&ring, &[]).map(|_| ()),
            Err(broken("a tile's outline moves a point's elevation"))
        );
    }

    /// A triangle in plan lifted to elevation zero.
    fn at_zero(t: [[i64; 2]; 3]) -> [[i64; 3]; 3] {
        t.map(|[x, y]| [x, y, 0])
    }

    /// A place is near a segment within two steps of its box and of its line measured by its
    /// spans: at the box's edge and its corner it counts; a step further off it does not, nor does
    /// one inside the box but far from a slanting line.
    #[test]
    fn a_place_is_near_a_segment_within_two_steps() {
        let (a, b) = ([0, 0], [10, 0]);
        for (c, a, b, want) in [
            ([5, 2], a, b, true),
            ([5, 3], a, b, false),
            ([13, 0], a, b, false),
            ([-3, 0], a, b, false),
            ([10, 0], a, [10, 10], false),
            ([12, 2], a, b, true),
            ([5, -3], a, b, false),
            ([-2, -2], a, b, true),
        ] {
            assert_eq!(near_point(c, a, b), want, "{c:?} {a:?} {b:?}");
        }
    }

    /// Two segments are close when they cross, touch or run in line within two steps, or an end of
    /// one is within two steps of the other, whichever is given first; three steps off, or in line
    /// further off, they are not.
    #[test]
    fn segments_within_two_steps_are_close() {
        let (a, b) = ([0, 0], [10, 0]);
        for (a, b, p, q, want) in [
            (a, b, [5, -5], [5, 5], true),
            (a, b, [0, 3], [10, 3], false),
            (a, b, [0, 2], [10, 2], true),
            (a, b, [13, 0], [20, 0], false),
            (a, b, [20, 0], [30, 0], false),
            ([20, 0], [30, 0], a, b, false),
            (a, [0, 10], [0, 20], [0, 30], false),
            (a, [0, 10], [0, 12], [0, 30], true),
            (a, b, [12, 0], [20, 0], true),
            (a, [10, 10], [10, 0], [20, -10], false),
            (a, b, [5, 1], [6, 30], true),
            (a, b, [5, 30], [6, 1], true),
            ([5, 1], [6, 30], a, b, true),
            ([5, 30], [6, 1], a, b, true),
            (a, b, [5, 5], [15, -5], true),
            (a, b, [15, -5], [5, 5], true),
            (a, b, [5, -5], [15, 5], true),
            (a, b, [15, 5], [5, -5], true),
            (a, b, [5, 3], [5, 8], false),
        ] {
            assert_eq!(sides_close(a, b, p, q), want, "{a:?} {b:?} {p:?} {q:?}");
        }
    }

    /// A segment is close to a triangle with an end inside it or on it, even far from its sides,
    /// or passing within two steps of a side; three steps off it is not.
    #[test]
    fn a_segment_near_a_triangle_is_close_to_it() {
        let f = at_zero([[0, 0], [10, 0], [0, 10]]);
        let big = at_zero([[0, 0], [100, 0], [0, 100]]);
        for (f, p, q, want) in [
            (f, [2, 2], [50, 50], true),
            (f, [0, 5], [-50, 5], true),
            (f, [12, 0], [40, 0], true),
            (f, [13, 1], [40, 1], false),
            (f, [20, 20], [40, 40], false),
            (f, [-30, 3], [-3, 3], false),
            (f, [-30, 2], [-2, 2], true),
            (big, [20, 20], [30, 20], true),
        ] {
            assert_eq!(close_side(f, p, q), want, "{f:?} {p:?} {q:?}");
        }
    }

    /// A triangle is close to another round its first corner or touching it there, within two
    /// steps of it, inside it or round it whole; three steps off it is not.
    #[test]
    fn a_triangle_near_another_is_close_to_it() {
        let f = at_zero([[0, 0], [10, 0], [0, 10]]);
        for (f, t, want) in [
            (f, [[-1, -1], [5, -1], [-1, 5]], true),
            (f, [[0, 0], [-5, 1], [-5, -1]], true),
            (f, [[12, 0], [30, 0], [30, 5]], true),
            (f, [[13, 0], [30, 0], [30, 5]], false),
            (f, [[1, 1], [3, 1], [1, 3]], true),
            (
                at_zero([[5, 5], [6, 5], [5, 6]]),
                [[0, 0], [100, 0], [0, 100]],
                true,
            ),
        ] {
            assert_eq!(close(f, at_zero(t)), want, "{f:?} {t:?}");
        }
    }

    /// The triangles meeting the grown square are near it; on a sub-divided site those that do not
    /// but come close to one that does are around it, and none further off; with no sub-division
    /// none is around. Three squares 10 steps across, each two triangles: the square's corner is
    /// in the first, the second touches it, the third is 10 steps off.
    #[test]
    fn around_are_the_triangles_close_to_the_near_ones() {
        let at: Vec<[i64; 3]> = [0, 10, 20, 30]
            .into_iter()
            .flat_map(|x| [[x, 0, 0], [x, 10, 0]])
            .collect();
        // Points 0, 2, 4, 6 along the bottom and 1, 3, 5, 7 along the top: each square's diagonal
        // from its lower left.
        let mesh = surface::constrained(&at, vec![[0, 3], [2, 5], [4, 7]]).unwrap();
        let (near, around) = near_and_around(&mesh, &at, [0, 0, 3, 3], true);
        assert_eq!(near.len(), 2, "{near:?}");
        assert!(near.iter().flatten().all(|p| p[0] <= 10), "{near:?}");
        assert_eq!(around.len(), 2, "{around:?}");
        assert!(
            around.iter().flatten().all(|p| (10..=20).contains(&p[0])),
            "{around:?}"
        );
        let (_, none) = near_and_around(&mesh, &at, [0, 0, 3, 3], false);
        assert_eq!(none, Vec::<[[i64; 3]; 3]>::new());
    }

    /// A sub-divided site's tile cut with the outline not read (the box of its nine cells standing
    /// in), a part meeting its cell having a corner past those nine cells, asks for the outline and
    /// nothing else before it cuts.
    #[test]
    fn a_cut_reaching_past_the_nine_cells_asks_for_the_outline() {
        let square = [0, 0, 1_000, 1_000];
        let nine = around(square, 1_000).unwrap();
        let near = [[[100, 100, 0], [900, 200, 0], [3_000, 500, 0]]];
        let segments = BTreeSet::new();
        let uncut = Uncut {
            outline: &nine,
            read: false,
            square,
            at: &near[0],
            near: &near,
            around: &[],
            segments: &segments,
        };
        assert_eq!(
            cut_refined(&uncut, &[], &ContourRule::DEFAULT, None).unwrap(),
            Step::Need(Need {
                outline: true,
                ..Need::default()
            })
        );
    }
}
