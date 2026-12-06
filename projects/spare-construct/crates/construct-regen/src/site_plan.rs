//! A site's tile (`site.tile`, job 14.16, CON-A17-F1-P1), the part of a site's ground in one cell
//! of its grid, as both builders read it: its filled recipe's ground, outline, bottom and
//! material, in the steps of construct-params' length grid, checked for what a builder needs and
//! nothing more.
//!
//! What it reads: the recipe construct-site's `fill` writes, which the regenerator builds from
//! ([`crate::sites`]): `faces`, each triangle of the tile's ground as `[[x,y,z] x3]`,
//! anticlockwise seen from above, each after the first sharing an edge with one before it;
//! `outline`, the tile's ground edge, each corner `[x,y,z]`, anticlockwise; `bottom`, the flat
//! bottom's elevation; and `material`, its material's ID. Every length is in grid steps, and every
//! elevation is from the project's zero, the height its built row holds being 0. The contour
//! lines it also holds (under `contours`), and a tile of pieces' rings (under `rings`), are for
//! the plan, and what it was worked from (under `reads`) is the regenerator's; no builder reads
//! them. The tile's solid is bounded by its
//! triangles, its bottom (the outline flat at the bottom's elevation) and an upright side under
//! each edge of the outline; tiles side by side meet along the cells' edges.
//!
//! A tile of a sub-divided site whose faces lie in sub-divisions ([`SitePlan::grounds`]) holds
//! `regions`, each face's place in `grounds` or `null` for the site's own ground, and `grounds`,
//! each sub-division `{"id":<ID>,"material":<ID>}`, a pad's with its `"elevation":<steps>` (and
//! its cut and fill, which the builders do not read). It is its solids: the site's own faces, then
//! each sub-division's, in `grounds`' order, each made into solids as a tile of pieces' faces are
//! below, each solid of its sub-division's material or the site's ([`Piece::ground`]). A pad's
//! faces are flat at its elevation, each corner where it stands in plan at that height, so its
//! solids have upright sides wherever its ground meets another's; the bottom is below them too.
//!
//! A tile of a site with a longest side kept (note CON-A17-F1-P4) whose ground is not one ring is
//! a tile of pieces: it holds `square`, the cell's `[x0,y0,x1,y1]`, in place of the outline, and
//! its faces may be several pieces, with holes, each piece's after its first sharing an edge with
//! one before it, or none. It is its solids ([`SitePlan::pieces`]): the faces joined by their
//! sides; and while such a piece meets itself at a corner, where its sides under that corner would
//! meet twice each way, every face at that corner taken out, each a solid of its own. Each solid
//! is bounded by its triangles, its bottom and an upright side under each edge of its rings (the
//! sides of its faces with no face of it across).
//!
//! What it promises: a recipe it reads has at least one face and an outline of at least three
//! corners, or a square of some area and faces whose solids' edges close; every corner on the
//! kernel's grid (within 2^40 - 1 steps of the origin), every face anticlockwise seen from above,
//! and the bottom below every corner. A site whose ground was not worked out yet is `Unfilled`.
//! That the faces are the Delaunay triangles of the points and cover the outline exactly is
//! construct-site's, made when the regenerator fills the recipe, and the engine's checker judges
//! every solid it returns.
//!
//! Depends on construct-model (the recipe). Nothing here is interim: every length is exact in
//! construct-params' unit.

use construct_model::geometry::{GeometryError, Recipe};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// A site's tile's recipe operation (construct-site's `TILE_OP`).
pub const OP: &str = "site.tile";
/// The version of a site's recipe this module reads (construct-site's `OP_VERSION`).
pub const OP_VERSION: u32 = 1;
/// The owner of Spare Construct's own operations.
const OWN: &str = "construct";
/// The farthest a corner may be from the origin along an axis: the kernel's grid, 2^40 - 1 steps.
const GRID_LIMIT: i64 = 1_099_511_627_775;

fn fault(code: &str, message: impl Into<String>) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message: message.into(),
    }
}

/// Whether `recipe` is a site's tile.
#[must_use]
pub fn is_site(recipe: &Recipe) -> bool {
    recipe.owner == OWN && recipe.op == OP
}

/// One solid of a tile of pieces ([`SitePlan::pieces`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// The sub-division whose ground it is, by its place in [`SitePlan::grounds`]; none for the
    /// site's own.
    pub ground: Option<usize>,
    /// Its triangles, in the recipe's order.
    pub faces: Vec<[[i64; 3]; 3]>,
    /// Its rings: the sides of its faces with no face of it across, joined end to start, round it
    /// (anticlockwise) and round each hole (clockwise), each from its least corner, by their least
    /// corners.
    pub rings: Vec<Vec<[i64; 3]>>,
}

/// A site read from its filled recipe ([`SitePlan::of`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SitePlan {
    /// The ground's triangles, in order, each anticlockwise seen from above.
    pub faces: Vec<[[i64; 3]; 3]>,
    /// The ground's edge, anticlockwise; empty for a tile of pieces.
    pub outline: Vec<[i64; 3]>,
    /// A tile of pieces: its solids, the faces joined in the order of their first faces, then
    /// those taken out one by one in their order, as the module header says, none for a tile with
    /// no ground; and the cell's square `[x0, y0, x1, y1]`. `None` for a tile of one outline.
    pub pieces: Option<(Vec<Piece>, [i64; 4])>,
    /// The flat bottom's elevation, below every corner.
    pub bottom: i64,
    /// Its material's ID.
    pub material: String,
    /// The sub-divisions its faces lie in, in the recipe's order; none for a tile all of the
    /// site's own ground.
    pub grounds: Vec<Ground>,
}

/// One sub-division a tile's faces lie in ([`SitePlan::grounds`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ground {
    /// Its ID.
    pub id: String,
    /// Its material's ID.
    pub material: String,
    /// A pad's elevation in grid steps, its faces flat at it; none for a sub-division that is not
    /// a pad.
    pub elevation: Option<i64>,
}

/// The faces a recipe's `args` give, each three grid points: `Unfilled` for none, as its ground
/// is worked out before building, and `MissingArgument` for any other than a triangle.
fn faces_of(args: &BTreeMap<String, Value>) -> Result<Vec<[[i64; 3]; 3]>, GeometryError> {
    let faces = args.get("faces").ok_or_else(|| {
        fault(
            "Unfilled",
            "its ground is worked out from its points, and was not before building",
        )
    })?;
    let bad_faces = || {
        fault(
            "MissingArgument",
            "faces must be triangles of three grid points [x,y,z]",
        )
    };
    faces
        .as_array()
        .ok_or_else(bad_faces)?
        .iter()
        .map(|face| {
            let list = face.as_array().filter(|l| l.len() == 3)?;
            let corners: Vec<[i64; 3]> = list.iter().map(point).collect::<Option<_>>()?;
            <[[i64; 3]; 3]>::try_from(corners).ok()
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(bad_faces)
}

/// The sub-divisions a filled recipe names, each its ID, material and a pad's elevation, and each
/// face's place among them.
type Grounds = (Vec<Ground>, Vec<Option<usize>>);

/// The sub-divisions a recipe's `args` name for its faces and each face's place among them, as
/// the module header says: both or neither, every place within the list, one for each of `count`
/// faces. Empty for neither.
fn grounds_of(args: &BTreeMap<String, Value>, count: usize) -> Result<Grounds, GeometryError> {
    let bad = || {
        fault(
            "MissingArgument",
            "regions must give each face a place in grounds or null, and grounds each sub-division's id and material, and a pad's elevation in grid steps",
        )
    };
    let (grounds, regions) = match (args.get("grounds"), args.get("regions")) {
        (None, None) => return Ok((Vec::new(), Vec::new())),
        (Some(grounds), Some(regions)) => (grounds, regions),
        _ => return Err(bad()),
    };
    let text = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    let grounds: Vec<Ground> = grounds
        .as_array()
        .filter(|l| !l.is_empty())
        .ok_or_else(bad)?
        .iter()
        .map(|g| {
            let elevation = match g.get("elevation") {
                None => None,
                Some(z) => Some(
                    z.as_i64()
                        .filter(|z| z.unsigned_abs() <= GRID_LIMIT.unsigned_abs())?,
                ),
            };
            Some(Ground {
                id: text(g, "id")?,
                material: text(g, "material")?,
                elevation,
            })
        })
        .collect::<Option<_>>()
        .ok_or_else(bad)?;
    let regions: Vec<Option<usize>> = regions
        .as_array()
        .filter(|l| l.len() == count)
        .ok_or_else(bad)?
        .iter()
        .map(|r| match r {
            Value::Null => Some(None),
            other => other
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| *n < grounds.len())
                .map(Some),
        })
        .collect::<Option<_>>()
        .ok_or_else(bad)?;
    Ok((grounds, regions))
}

/// `faces` with each face of a pad, by its region of `regions` among `grounds`, flat at the
/// pad's elevation; the rest as they are.
fn flattened(
    faces: Vec<[[i64; 3]; 3]>,
    regions: &[Option<usize>],
    grounds: &[Ground],
) -> Vec<[[i64; 3]; 3]> {
    faces
        .into_iter()
        .enumerate()
        .map(|(k, face)| {
            let level = regions
                .get(k)
                .copied()
                .flatten()
                .and_then(|g| grounds.get(g))
                .and_then(|g| g.elevation);
            level.map_or(face, |level| face.map(|[x, y, _]| [x, y, level]))
        })
        .collect()
}

/// The box `[x0, y0, x1, y1]` of `outline` in plan.
fn box_of(outline: &[[i64; 3]]) -> [i64; 4] {
    let xs = outline.iter().map(|p| p[0]);
    let ys = outline.iter().map(|p| p[1]);
    [
        xs.clone().min().unwrap_or(0),
        ys.clone().min().unwrap_or(0),
        xs.max().unwrap_or(0),
        ys.max().unwrap_or(0),
    ]
}

/// A grid point `[x, y, z]` on the kernel's grid; `None` for anything else.
fn point(value: &Value) -> Option<[i64; 3]> {
    let list = value.as_array().filter(|l| l.len() == 3)?;
    let mut out = [0_i64; 3];
    for (slot, v) in out.iter_mut().zip(list) {
        *slot = v
            .as_i64()
            .filter(|c| c.unsigned_abs() <= GRID_LIMIT.unsigned_abs())?;
    }
    Some(out)
}

/// Twice the signed area of `a`, `b`, `c` in plan: above zero anticlockwise. Corners within
/// 2^40, so each product is within 2^82.
fn orient(a: [i64; 3], b: [i64; 3], c: [i64; 3]) -> i128 {
    let [ax, ay, _] = a.map(i128::from);
    let [bx, by, _] = b.map(i128::from);
    let [cx, cy, _] = c.map(i128::from);
    let (ux, uy) = (bx.saturating_sub(ax), by.saturating_sub(ay));
    let (vx, vy) = (cx.saturating_sub(ax), cy.saturating_sub(ay));
    ux.saturating_mul(vy).saturating_sub(uy.saturating_mul(vx))
}

/// A square `[x0, y0, x1, y1]` on the kernel's grid with `x0 < x1` and `y0 < y1`; `None` for
/// anything else.
fn square_of(value: &Value) -> Option<[i64; 4]> {
    let list = value.as_array().filter(|l| l.len() == 4)?;
    let mut out = [0_i64; 4];
    for (slot, v) in out.iter_mut().zip(list) {
        *slot = v
            .as_i64()
            .filter(|c| c.unsigned_abs() <= GRID_LIMIT.unsigned_abs())?;
    }
    let [x0, y0, x1, y1] = out;
    (x0 < x1 && y0 < y1).then_some(out)
}

/// What a filled tile holds for its ground's edge.
enum Edge {
    /// One ring, anticlockwise.
    Outline(Vec<[i64; 3]>),
    /// A tile of pieces: the cell's square.
    Pieces([i64; 4]),
}

/// The tile's edge as the recipe's `args` hold it: its outline, or its square.
fn edge_of(args: &BTreeMap<String, Value>) -> Result<Edge, GeometryError> {
    if let Some(outline) = args.get("outline") {
        return outline
            .as_array()
            .and_then(|list| list.iter().map(point).collect::<Option<Vec<_>>>())
            .map(Edge::Outline)
            .ok_or_else(|| fault("MissingArgument", "outline must be grid points [x,y,z]"));
    }
    args.get("square")
        .and_then(square_of)
        .map(Edge::Pieces)
        .ok_or_else(|| {
            fault(
                "MissingArgument",
                "a site's tile holds an outline of grid points [x,y,z], or a square [x0,y0,x1,y1] in grid steps, x0 below x1 and y0 below y1",
            )
        })
}

/// A side of a face, from one corner to the next.
type Side = ([i64; 3], [i64; 3]);

/// Each side of the faces `among` (numbers into `faces`), and the face it is a side of.
fn sides_of(faces: &[[[i64; 3]; 3]], among: &[usize]) -> BTreeMap<Side, usize> {
    let mut out = BTreeMap::new();
    for &f in among {
        if let Some(face) = faces.get(f) {
            for (&p, &q) in face.iter().zip(face.iter().cycle().skip(1)) {
                out.insert((p, q), f);
            }
        }
    }
    out
}

/// The faces `among` (numbers into `faces`, in order) joined into pieces by their sides, each
/// piece's faces in order, the pieces in the order of their first faces.
fn joined(faces: &[[[i64; 3]; 3]], among: &[usize]) -> Vec<Vec<usize>> {
    let sides = sides_of(faces, among);
    let mut of: BTreeMap<usize, usize> = BTreeMap::new();
    let mut count = 0_usize;
    for &start in among {
        if of.contains_key(&start) {
            continue;
        }
        of.insert(start, count);
        let mut waiting = vec![start];
        while let Some(f) = waiting.pop() {
            let Some(face) = faces.get(f) else {
                continue;
            };
            for (&p, &q) in face.iter().zip(face.iter().cycle().skip(1)) {
                if let Some(&g) = sides.get(&(q, p))
                    && !of.contains_key(&g)
                {
                    of.insert(g, count);
                    waiting.push(g);
                }
            }
        }
        count = count.saturating_add(1);
    }
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); count];
    for &f in among {
        if let Some(piece) = of.get(&f).and_then(|n| out.get_mut(*n)) {
            piece.push(f);
        }
    }
    out
}

/// The edge of the faces `piece` (numbers into `faces`): each of their sides with none of their
/// sides across it.
fn edge_of_piece(faces: &[[[i64; 3]; 3]], piece: &[usize]) -> Vec<Side> {
    let sides = sides_of(faces, piece);
    sides
        .keys()
        .filter(|(p, q)| !sides.contains_key(&(*q, *p)))
        .copied()
        .collect()
}

/// The corners where `edge` meets itself: where more than one of its sides start.
fn pinches(edge: &[Side]) -> BTreeSet<[i64; 3]> {
    let mut starts: BTreeMap<[i64; 3], usize> = BTreeMap::new();
    for (p, _) in edge {
        let count = starts.entry(*p).or_insert(0);
        *count = count.saturating_add(1);
    }
    starts
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(p, _)| p)
        .collect()
}

/// The rings of `edge`, which meets itself nowhere: from the least corner not yet in a ring,
/// each side followed by the one starting where it ends, back to that corner; so each ring is from
/// its least corner, and the rings are by their least corners. `None` when one does not close.
fn rings_of(edge: &[Side]) -> Option<Vec<Vec<[i64; 3]>>> {
    let mut left: BTreeMap<[i64; 3], [i64; 3]> = edge.iter().copied().collect();
    let mut out = Vec::new();
    while let Some((start, mut at)) = left.pop_first() {
        let mut ring = vec![start];
        while at != start {
            ring.push(at);
            at = left.remove(&at)?;
        }
        out.push(ring);
    }
    Some(out)
}

/// The solids of a tile of pieces' `faces`, as the module header says: the faces joined by their
/// sides, and while one such piece meets itself at a corner, every face at such a corner taken
/// out, each a solid of its own; the joined ones in the order of their first faces, then those
/// taken out in their order. Each pass takes out at least one face, so it ends. `None` when an
/// edge does not close.
fn solids_of(faces: &[[[i64; 3]; 3]]) -> Option<Vec<Piece>> {
    let mut among: Vec<usize> = (0..faces.len()).collect();
    let mut alone: Vec<usize> = Vec::new();
    let pieces = loop {
        let pieces = joined(faces, &among);
        let pinched: BTreeSet<[i64; 3]> = pieces
            .iter()
            .flat_map(|piece| pinches(&edge_of_piece(faces, piece)))
            .collect();
        if pinched.is_empty() {
            break pieces;
        }
        let (out, kept): (Vec<usize>, Vec<usize>) = among.iter().partition(|&&f| {
            faces
                .get(f)
                .is_some_and(|face| face.iter().any(|p| pinched.contains(p)))
        });
        alone.extend(out);
        among = kept;
    };
    alone.sort_unstable();
    pieces
        .into_iter()
        .chain(alone.into_iter().map(|f| vec![f]))
        .map(|piece| {
            Some(Piece {
                ground: None,
                faces: piece
                    .iter()
                    .filter_map(|f| faces.get(*f))
                    .copied()
                    .collect(),
                rings: rings_of(&edge_of_piece(faces, &piece))?,
            })
        })
        .collect()
}

/// The solids of a sub-divided tile's `faces`, each in its region of `regions` (a place among
/// `count` sub-divisions or none): the site's own faces' solids, then each sub-division's in
/// order, each made as [`solids_of`] makes them.
fn grounds_pieces(
    faces: &[[[i64; 3]; 3]],
    regions: &[Option<usize>],
    count: usize,
) -> Result<Vec<Piece>, GeometryError> {
    let mut out = Vec::new();
    for ground in std::iter::once(None).chain((0..count).map(Some)) {
        let own: Vec<[[i64; 3]; 3]> = faces
            .iter()
            .zip(regions)
            .filter(|(_, r)| **r == ground)
            .map(|(f, _)| *f)
            .collect();
        if own.is_empty() {
            continue;
        }
        let solids = solids_of(&own).ok_or_else(|| {
            fault(
                "OpenEdge",
                "the edge of a site's faces closes round each solid",
            )
        })?;
        out.extend(solids.into_iter().map(|piece| Piece { ground, ..piece }));
    }
    Ok(out)
}

impl SitePlan {
    /// Reads a site's filled recipe.
    ///
    /// # Errors
    ///
    /// `NotASite` for a recipe of another operation or version; `Unfilled` for one whose ground is
    /// not worked out yet; `MissingArgument` for faces, an outline or a square, a bottom, a
    /// material, regions or grounds not as the module header says; `EmptyShape` for no face or an
    /// outline of fewer than three corners, a tile of pieces aside; `NotAnticlockwise` for a face
    /// that does not run anticlockwise seen from above; `OpenEdge` for a tile of pieces whose
    /// solids' edges do not close; `NoDepth` for a bottom not below every corner.
    pub fn of(recipe: &Recipe) -> Result<SitePlan, GeometryError> {
        if !is_site(recipe) || recipe.op_version != OP_VERSION {
            return Err(fault(
                "NotASite",
                format!(
                    "a recipe of {}/{} version {} is not a site's",
                    recipe.owner, recipe.op, recipe.op_version
                ),
            ));
        }
        let args = &recipe.args;
        let faces = faces_of(args)?;
        let edge = edge_of(args)?;
        let bottom = args
            .get("bottom")
            .and_then(Value::as_i64)
            .filter(|z| z.unsigned_abs() <= GRID_LIMIT.unsigned_abs())
            .ok_or_else(|| fault("MissingArgument", "bottom must be a height in grid steps"))?;
        let material = args
            .get("material")
            .and_then(Value::as_str)
            .filter(|m| !m.is_empty())
            .ok_or_else(|| fault("MissingArgument", "material must be a material's ID"))?
            .to_owned();
        if let Edge::Outline(outline) = &edge {
            if faces.is_empty() {
                return Err(fault("EmptyShape", "a site has at least one face"));
            }
            if outline.len() < 3 {
                return Err(fault(
                    "EmptyShape",
                    "a site's outline has at least three corners",
                ));
            }
        }
        if faces.iter().any(|[a, b, c]| orient(*a, *b, *c) <= 0) {
            return Err(fault(
                "NotAnticlockwise",
                "each face of a site runs anticlockwise seen from above",
            ));
        }
        let (grounds, regions) = grounds_of(args, faces.len())?;
        let faces = flattened(faces, &regions, &grounds);
        let (outline, pieces) = match edge {
            Edge::Outline(outline) if !grounds.is_empty() => {
                let square = box_of(&outline);
                (
                    outline,
                    Some((grounds_pieces(&faces, &regions, grounds.len())?, square)),
                )
            }
            Edge::Pieces(square) if !grounds.is_empty() => (
                Vec::new(),
                Some((grounds_pieces(&faces, &regions, grounds.len())?, square)),
            ),
            Edge::Outline(outline) => (outline, None),
            Edge::Pieces(square) => {
                let pieces = solids_of(&faces).ok_or_else(|| {
                    fault(
                        "OpenEdge",
                        "the edge of a site's faces closes round each solid",
                    )
                })?;
                (Vec::new(), Some((pieces, square)))
            }
        };
        let lowest = faces.iter().flatten().chain(&outline).map(|p| p[2]).min();
        if lowest.is_some_and(|lowest| bottom >= lowest) {
            return Err(fault(
                "NoDepth",
                "a site's bottom is below every point of its ground",
            ));
        }
        Ok(SitePlan {
            faces,
            outline,
            pieces,
            bottom,
            material,
            grounds,
        })
    }

    /// The names of the faces a site's solid is built with: `top`, `bottom`, and `side.<k>` for
    /// each edge of the outline in its order, from corner `k` to the next; for a tile of pieces,
    /// `side.<r>.<k>` for each edge of ring `r` of its solids' rings in their order instead, and
    /// nothing for a tile with no ground.
    #[must_use]
    pub fn roles(&self) -> Vec<String> {
        let Some((pieces, _)) = &self.pieces else {
            let mut roles = vec!["bottom".to_owned(), "top".to_owned()];
            roles.extend((0..self.outline.len()).map(|k| format!("side.{k}")));
            return roles;
        };
        if pieces.is_empty() {
            return Vec::new();
        }
        let mut roles = vec!["bottom".to_owned(), "top".to_owned()];
        let rings = pieces.iter().flat_map(|piece| &piece.rings);
        for (r, ring) in rings.enumerate() {
            roles.extend((0..ring.len()).map(|k| format!("side.{r}.{k}")));
        }
        roles
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        reason = "tests"
    )]

    use super::*;

    /// A tile's square has its least corner first on both axes: one flat either way is refused.
    #[test]
    fn a_square_runs_from_its_least_corner() {
        assert_eq!(
            square_of(&serde_json::json!([0, 0, 10, 10])),
            Some([0, 0, 10, 10])
        );
        assert_eq!(square_of(&serde_json::json!([0, 0, 0, 10])), None);
        assert_eq!(square_of(&serde_json::json!([0, 0, 10, 0])), None);
        assert_eq!(square_of(&serde_json::json!([10, 0, 0, 10])), None);
        assert_eq!(square_of(&serde_json::json!([0, 10, 10, 0])), None);
    }

    /// A point at `x`, `y` (metres) on flat ground.
    fn at(x: i64, y: i64) -> [i64; 3] {
        [x * 6_400_000, y * 6_400_000, 0]
    }

    /// Two pieces apart, one with a hole and one without, are two solids, each with its rings.
    #[test]
    fn pieces_apart_are_solids_of_their_own() {
        let frame = [
            [at(0, 0), at(6, 0), at(4, 2)],
            [at(0, 0), at(4, 2), at(2, 2)],
            [at(6, 0), at(6, 6), at(4, 4)],
            [at(6, 0), at(4, 4), at(4, 2)],
            [at(6, 6), at(0, 6), at(2, 4)],
            [at(6, 6), at(2, 4), at(4, 4)],
            [at(0, 6), at(0, 0), at(2, 2)],
            [at(0, 6), at(2, 2), at(2, 4)],
        ];
        let mut faces = vec![[at(8, 0), at(10, 0), at(8, 2)]];
        faces.extend(frame);
        let solids = solids_of(&faces).unwrap();
        assert_eq!(solids.len(), 2);
        assert_eq!(solids[0].faces, faces[..1]);
        assert_eq!(solids[0].rings, [vec![at(8, 0), at(10, 0), at(8, 2)]]);
        assert_eq!(solids[1].faces, faces[1..]);
        assert_eq!(
            solids[1].rings,
            [
                vec![at(0, 0), at(6, 0), at(6, 6), at(0, 6)],
                vec![at(2, 2), at(2, 4), at(4, 4), at(4, 2)],
            ]
        );
    }

    /// A piece that meets itself at a corner gives up the faces at that corner, each a solid of
    /// its own, and the rest is one solid that meets itself nowhere.
    #[test]
    fn a_piece_meeting_itself_at_a_corner_gives_up_the_faces_there() {
        // A frame round (2,2)-(4,4) whose hole reaches its outer edge at (6,4), where its edge
        // meets itself: the two faces at (6,4) are taken out, and the rest meets itself nowhere.
        let faces = [
            [at(0, 0), at(6, 0), at(4, 2)],
            [at(0, 0), at(4, 2), at(2, 2)],
            [at(6, 0), at(6, 4), at(4, 2)],
            [at(6, 4), at(6, 6), at(4, 4)],
            [at(6, 6), at(0, 6), at(2, 4)],
            [at(6, 6), at(2, 4), at(4, 4)],
            [at(0, 6), at(0, 0), at(2, 2)],
            [at(0, 6), at(2, 2), at(2, 4)],
        ];
        let solids = solids_of(&faces).unwrap();
        let alone: Vec<&Piece> = solids.iter().filter(|s| s.faces.len() == 1).collect();
        assert_eq!(
            alone.iter().map(|s| s.faces[0]).collect::<Vec<_>>(),
            [
                [at(6, 0), at(6, 4), at(4, 2)],
                [at(6, 4), at(6, 6), at(4, 4)],
            ]
        );
        for solid in &solids {
            let edge = edge_of_piece(&solid.faces, &(0..solid.faces.len()).collect::<Vec<_>>());
            assert!(pinches(&edge).is_empty(), "{solid:?} meets itself");
        }
        let count: usize = solids.iter().map(|s| s.faces.len()).sum();
        assert_eq!(count, faces.len());
    }

    /// A sub-divided tile's recipe: a 6 m square of four faces round its middle, the two on the
    /// right a sub-division's.
    fn sub_divided(regions: Value, grounds: Value) -> Recipe {
        let faces = [
            [at(0, 0), at(6, 0), at(3, 3)],
            [at(6, 0), at(6, 6), at(3, 3)],
            [at(6, 6), at(0, 6), at(3, 3)],
            [at(0, 6), at(0, 0), at(3, 3)],
        ];
        let mut args = BTreeMap::new();
        args.insert("faces".to_owned(), serde_json::json!(faces));
        args.insert(
            "outline".to_owned(),
            serde_json::json!([at(0, 0), at(6, 0), at(6, 6), at(0, 6)]),
        );
        args.insert("bottom".to_owned(), serde_json::json!(-6_400_000));
        args.insert("material".to_owned(), serde_json::json!("earth-average"));
        args.insert("regions".to_owned(), regions);
        args.insert("grounds".to_owned(), grounds);
        let mut recipe = Recipe::construct(OP, args);
        recipe.op_version = OP_VERSION;
        recipe
    }

    /// A sub-divided tile is its solids: the site's own faces, then each sub-division's, each of
    /// its ground; regions and grounds not as the module header says are refused.
    #[test]
    fn a_sub_divided_tile_is_a_solid_for_each_ground() {
        let grounds = serde_json::json!([{ "id": "D-1", "material": "concrete-regular" }]);
        let recipe = sub_divided(serde_json::json!([null, 0, null, null]), grounds.clone());
        let plan = SitePlan::of(&recipe).unwrap();
        assert_eq!(
            plan.grounds,
            [Ground {
                id: "D-1".to_owned(),
                material: "concrete-regular".to_owned(),
                elevation: None,
            }]
        );
        let (pieces, square) = plan.pieces.clone().unwrap();
        assert_eq!(square, [0, 0, 6 * 6_400_000, 6 * 6_400_000]);
        let grounds_of_pieces: Vec<Option<usize>> = pieces.iter().map(|p| p.ground).collect();
        assert_eq!(grounds_of_pieces, [None, Some(0)]);
        assert_eq!(pieces[0].faces.len(), 3);
        assert_eq!(pieces[1].faces, [[at(6, 0), at(6, 6), at(3, 3)]]);
        assert!(plan.roles().iter().any(|r| r == "side.1.2"));
        for (regions, grounds) in [
            (serde_json::json!([null, 0, null]), grounds.clone()),
            (serde_json::json!([null, 1, null, null]), grounds.clone()),
            (serde_json::json!([null, -1, null, null]), grounds.clone()),
            (
                serde_json::json!([null, 0, null, null]),
                serde_json::json!([]),
            ),
            (
                serde_json::json!([null, 0, null, null]),
                serde_json::json!([{ "id": "D-1" }]),
            ),
        ] {
            let refused = SitePlan::of(&sub_divided(regions.clone(), grounds));
            assert_eq!(
                refused.map(|_| ()).map_err(|e| e.code),
                Err("MissingArgument".to_owned()),
                "{regions}"
            );
        }
        let mut alone = sub_divided(serde_json::json!([null, 0, null, null]), grounds);
        alone.args.remove("regions");
        assert_eq!(
            SitePlan::of(&alone).map(|_| ()).map_err(|e| e.code),
            Err("MissingArgument".to_owned())
        );
        alone.args.remove("grounds");
        let neither = SitePlan::of(&alone).unwrap();
        assert!(neither.pieces.is_none() && neither.grounds.is_empty());
    }

    /// A pad's faces are flat at its elevation, the site's own as they were, and its solid's
    /// rings at that height; a bottom not below the pad is refused, and an elevation not in grid
    /// steps within the grid's reach.
    #[test]
    fn a_pads_faces_are_flat_at_its_elevation() {
        let level = 2 * 6_400_000;
        let pad = |elevation: Value| {
            serde_json::json!([{
                "id": "D-1",
                "material": "concrete-regular",
                "elevation": elevation,
                "cut": "0",
                "fill": "1",
            }])
        };
        let recipe = sub_divided(serde_json::json!([null, 0, null, null]), pad(level.into()));
        let plan = SitePlan::of(&recipe).unwrap();
        assert_eq!(plan.grounds[0].elevation, Some(level));
        let up = |p: [i64; 3]| [p[0], p[1], level];
        assert_eq!(plan.faces[0], [at(0, 0), at(6, 0), at(3, 3)]);
        assert_eq!(plan.faces[1], [up(at(6, 0)), up(at(6, 6)), up(at(3, 3))]);
        assert_eq!(plan.faces[2], [at(6, 6), at(0, 6), at(3, 3)]);
        let (pieces, _) = plan.pieces.clone().unwrap();
        assert_eq!(pieces[1].ground, Some(0));
        assert_eq!(pieces[1].faces, [plan.faces[1]]);
        assert!(pieces[1].rings.iter().flatten().all(|p| p[2] == level));
        // The bottom (1 m down) must be below the pad too.
        let low = -6_400_000;
        for (elevation, fine) in [(low + 1, true), (low, false), (low - 1, false)] {
            let got = SitePlan::of(&sub_divided(
                serde_json::json!([null, 0, null, null]),
                pad(elevation.into()),
            ));
            if fine {
                assert!(got.is_ok(), "{elevation}");
            } else {
                assert_eq!(
                    got.map(|_| ()).map_err(|e| e.code),
                    Err("NoDepth".to_owned()),
                    "{elevation}"
                );
            }
        }
        for wrong in [
            serde_json::json!("12800000"),
            serde_json::json!(GRID_LIMIT + 1),
            serde_json::json!(1.5),
        ] {
            let got = SitePlan::of(&sub_divided(
                serde_json::json!([null, 0, null, null]),
                pad(wrong.clone()),
            ));
            assert_eq!(
                got.map(|_| ()).map_err(|e| e.code),
                Err("MissingArgument".to_owned()),
                "{wrong}"
            );
        }
        assert!(
            SitePlan::of(&sub_divided(
                serde_json::json!([null, 0, null, null]),
                pad(serde_json::json!(-GRID_LIMIT)),
            ))
            .is_err_and(|e| e.code == "NoDepth")
        );
    }

    /// An edge that does not close is refused.
    #[test]
    fn an_edge_that_does_not_close_has_no_rings() {
        assert_eq!(
            rings_of(&[(at(0, 0), at(1, 0)), (at(1, 0), at(0, 1))]),
            None
        );
    }

    /// A sub-divided tile of pieces (a square and no outline) is a solid for each ground too: the
    /// site's own faces, then the sub-division's.
    #[test]
    fn a_sub_divided_tile_of_pieces_is_a_solid_for_each_ground() {
        let grounds = serde_json::json!([{ "id": "D-1", "material": "concrete-regular" }]);
        let mut recipe = sub_divided(serde_json::json!([null, 0, null, null]), grounds);
        recipe.args.remove("outline");
        let square = [0, 0, 6 * 6_400_000, 6 * 6_400_000];
        recipe
            .args
            .insert("square".to_owned(), serde_json::json!(square));
        let plan = SitePlan::of(&recipe).unwrap();
        assert_eq!(plan.outline, Vec::<[i64; 3]>::new());
        let (pieces, at_square) = plan.pieces.clone().unwrap();
        assert_eq!(at_square, square);
        let grounds_of_pieces: Vec<Option<usize>> = pieces.iter().map(|p| p.ground).collect();
        assert_eq!(grounds_of_pieces, [None, Some(0)]);
        assert_eq!(pieces[1].faces, [[at(6, 0), at(6, 6), at(3, 3)]]);
    }
}
