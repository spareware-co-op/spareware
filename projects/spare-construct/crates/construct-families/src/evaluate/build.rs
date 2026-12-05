//! The solid steps, run in recipe order through the engine.
//!
//! - `extrude`: the profile less its holes, from the lower of its two heights to the higher, along
//!   the sketch plane's normal (the order the two are written in does not matter; equal heights
//!   are refused). The corners sit at the plane's offset plus the lower height.
//! - `subtract`: its target less its tool, both earlier steps. An extrusion used as a tool is the
//!   recipe's void: it cuts exactly the target its subtract step names, and nothing else.
//! - `unite`: its two earlier steps as one solid.
//!
//! A step a later step uses is that step's input and is not drawn; every other step is one of
//! the family's solids, in recipe order, with its subcategory, material and visibility.
//!
//! Each step is counted against the solid-step limit before it runs, and each extrusion's
//! corners against the result-size limit before the engine is asked (`limits.rs`).
//!
//! A family built turned ([`Turn`], piece A64) has every extrusion's corners and its vector
//! turned before the engine is asked; nothing else changes.
//!
//! A family seated in a host at any angle ([`Seat`], piece A83) has every extrusion's corners put
//! through its seat, each rounded once to the grid. A profile on a level (`xy`) plane stays on one
//! level plane however its corners round, so it is extruded straight up as it is. A profile on an
//! upright plane (`xz` or `yz`) does not: turned off the quarter turns, an upright plane holds grid
//! points only `L / gcd` apart along it (`L` the way in steps, `gcd` its two coordinates'), so
//! three rounded corners of one upright face are in general not on one plane, and the engine takes
//! no such profile. It is made of upright boxes instead, each a level rectangle extruded straight
//! up, which stays a flat-faced prism whatever its corners round to ([`upright`]): the profile is
//! cut by an upright line through every corner into stretches, each stretch's heights inside it
//! in runs, and each run is extruded and united, each sharing part of a side with one before it
//! and none touching the rest only along an edge (the engine's union keeps its pieces and refuses
//! that). Every corner of every cell is a seated grid point and neighbouring cells share theirs
//! exactly, so the union's every vertex is a grid point (a subtraction would leave vertices where a rounded face meets another,
//! which no grid point holds, and the engine meshes none). That holds for a profile whose every
//! edge runs along its sketch's two axes, as the library's frames, leaves, sashes and glass do; one
//! with a sloped edge is refused off the quarter turns (`UprightNotSquare`). Interim: the kernel's
//! `Engine` interface cannot turn a solid once it is made; an engine that can (a later kernel
//! piece, with the exact kernel) builds every profile turned as it is, and this rule goes.

use super::error::{EvalError, Place, Reason};
use super::limits::{Limits, Meter};
use super::seat::Seat;
use super::sketch::{Drawn, resolve};
use super::turn::Turn;
use super::values::{TypeValues, Worked, work_out};
use super::{Built, Evaluated};
use crate::check::Sort;
use crate::model::{Base, Key, MaterialRef, Operation, Recipe, Step};
use construct_params::Length;
use engine_geometry::value::engine::{Engine, Profile};
use engine_geometry::value::grid::{GridStep, P3};
use kit_core::Id;
use std::collections::{BTreeMap, BTreeSet};

/// How a family stands while it is built: turned by quarter turns, or seated at any angle.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Stand<'s> {
    /// Turned about its z axis by whole quarter turns: exact.
    Turned(Turn),
    /// Seated in a host at any angle: every corner rounded once.
    Seated(&'s Seat),
}

/// Evaluates `recipe` for the type whose values are `values`, asking `engine` for every solid,
/// within `limits`, the family standing as `stand` says.
pub(crate) fn run<E: Engine>(
    engine: &mut E,
    recipe: &Recipe,
    values: &TypeValues,
    limits: Limits,
    stand: Stand<'_>,
) -> Result<Evaluated<E::Solid>, EvalError> {
    let step = engine.edition().step;
    if step != GridStep::Q0 {
        return Err(EvalError::new(Place::Engine, Reason::WrongGrid { step }));
    }
    let mut meter = Meter::new(limits);
    let worked = work_out(recipe, values, &mut meter)?;
    let mut sketches: BTreeMap<Key, Drawn> = BTreeMap::new();
    let mut built: Vec<(Key, E::Solid)> = Vec::with_capacity(recipe.steps.len());
    let mut used: BTreeSet<Key> = BTreeSet::new();
    let mut materials: Vec<Id> = Vec::with_capacity(recipe.steps.len());
    for step in &recipe.steps {
        let at = |reason| EvalError::new(Place::Step(step.key.clone()), reason).in_step(&step.key);
        if built.iter().any(|(key, _)| *key == step.key) {
            return Err(at(Reason::Duplicate {
                key: step.key.as_str().to_owned(),
            }));
        }
        meter.solid_step().map_err(at)?;
        let solid = match &step.operation {
            Operation::Extrude {
                sketch,
                profile,
                holes,
                start,
                end,
            } => {
                if !sketches.contains_key(sketch) {
                    let drawn = resolve(recipe, sketch, &worked, &mut meter)
                        .map_err(|e| e.in_step(&step.key))?;
                    sketches.insert(sketch.clone(), drawn);
                }
                let drawn = sketches.get(sketch).ok_or_else(|| {
                    at(Reason::Missing {
                        sort: Sort::Sketch,
                        key: sketch.as_str().to_owned(),
                    })
                })?;
                let heights = (start.as_str(), end.as_str());
                extrude(
                    engine,
                    drawn,
                    &worked,
                    &mut meter,
                    (profile, holes),
                    heights,
                    stand,
                )
                .map_err(at)?
            }
            Operation::Subtract { target, tool } => {
                let target_solid = input(recipe, &built, step, target).map_err(at)?;
                let tool_solid = input(recipe, &built, step, tool).map_err(at)?;
                let solid = engine
                    .subtract(target_solid, tool_solid)
                    .map_err(|e| at(Reason::Engine(e)))?;
                used.extend([target.clone(), tool.clone()]);
                solid
            }
            Operation::Unite { a, b } => {
                let a_solid = input(recipe, &built, step, a).map_err(at)?;
                let b_solid = input(recipe, &built, step, b).map_err(at)?;
                let solid = engine
                    .unite(a_solid, b_solid)
                    .map_err(|e| at(Reason::Engine(e)))?;
                used.extend([a.clone(), b.clone()]);
                solid
            }
        };
        materials.push(material(&worked, step).map_err(at)?);
        built.push((step.key.clone(), solid));
    }
    let solids = recipe
        .steps
        .iter()
        .zip(built)
        .zip(materials)
        .filter(|((step, _), _)| !used.contains(&step.key))
        .map(|((step, (_, solid)), material)| Built {
            step: step.key.clone(),
            solid,
            subcategory: step.subcategory,
            material,
            visibility: step.visibility,
        })
        .collect();
    Ok(Evaluated {
        solids,
        values: worked.all,
        used: meter.used(),
    })
}

/// One extrusion step's solid.
fn extrude<E: Engine>(
    engine: &mut E,
    drawn: &Drawn,
    worked: &Worked,
    meter: &mut Meter,
    (profile, holes): (&[Key], &[Vec<Key>]),
    (start, end): (&str, &str),
    stand: Stand<'_>,
) -> Result<E::Solid, Reason> {
    let start = worked.length(start, meter)?;
    let end = worked.length(end, meter)?;
    let (low, high) = if start <= end {
        (start, end)
    } else {
        (end, start)
    };
    if low == high {
        return Err(Reason::NoThickness);
    }
    let depth = high.checked_sub(low).ok_or(Reason::OutOfRange)?;
    let turn = match stand {
        Stand::Turned(turn) => turn,
        Stand::Seated(seat) => {
            return seated(engine, drawn, meter, (profile, holes), (low, depth), seat);
        }
    };
    let turned = |corners: Vec<P3>| {
        corners
            .into_iter()
            .map(|p| turn.point(p))
            .collect::<Result<Vec<P3>, Reason>>()
    };
    let outer = turned(drawn.corners(profile, low)?)?;
    let holes = holes
        .iter()
        .map(|hole| turned(drawn.corners(hole, low)?))
        .collect::<Result<Vec<_>, _>>()?;
    meter.corners(
        holes
            .iter()
            .fold(outer.len(), |n, h| n.saturating_add(h.len())),
    )?;
    engine
        .extrude(&Profile { outer, holes }, turn.vector(drawn.along(depth))?)
        .map_err(Reason::Engine)
}

/// One extrusion step's solid, the family seated at `seat` (this module's header): the profile at
/// `low` along its plane's normal, `depth` deep.
fn seated<E: Engine>(
    engine: &mut E,
    drawn: &Drawn,
    meter: &mut Meter,
    (profile, holes): (&[Key], &[Vec<Key>]),
    (low, depth): (Length, Length),
    seat: &Seat,
) -> Result<E::Solid, Reason> {
    let outer = drawn.corners(profile, low)?;
    let holes = holes
        .iter()
        .map(|hole| drawn.corners(hole, low))
        .collect::<Result<Vec<_>, _>>()?;
    let base = drawn.base();
    if seat.is_square() || base == Base::Xy {
        let put = |corners: Vec<P3>| {
            corners
                .into_iter()
                .map(|p| seat.point(p))
                .collect::<Result<Vec<P3>, Reason>>()
        };
        let outer = put(outer)?;
        let holes = holes.into_iter().map(put).collect::<Result<Vec<_>, _>>()?;
        meter.corners(
            holes
                .iter()
                .fold(outer.len(), |n, h| n.saturating_add(h.len())),
        )?;
        let [x, y, z] = drawn.along(depth);
        let [x, y] = seat.vector([x, y]).ok_or(Reason::OutOfRange)?;
        return engine
            .extrude(&Profile { outer, holes }, [x, y, z])
            .map_err(Reason::Engine);
    }
    upright(
        engine,
        base == Base::Yz,
        (&outer, &holes),
        depth,
        meter,
        seat,
    )
}

/// A rectangle of an upright profile: from `u0` to `u1` along the sketch's first coordinate and
/// from `v0` to `v1` up, in steps, as `[u0, u1, v0, v1]`.
pub(super) type Rectangle = [i64; 4];

/// The corner after corner `i` of a loop of `len` corners.
fn after(i: usize, len: usize) -> Option<usize> {
    i.checked_add(1).and_then(|n| n.checked_rem(len))
}

/// Whether every edge of `ring` (its corners in loop order) runs along one of its two axes.
pub(super) fn square(ring: &[[i64; 2]]) -> bool {
    ring.iter().enumerate().all(|(i, a)| {
        after(i, ring.len())
            .and_then(|n| ring.get(n))
            .is_some_and(|b| a[0] == b[0] || a[1] == b[1])
    })
}

/// The cells of the region inside `rings` (each a loop of corners, every edge along an axis; a
/// point inside when an odd number of the rings hold it): the region cut by an upright line
/// through every corner into stretches, each stretch's heights inside the region in runs (a line
/// across through every corner marks where a run may start or end), each run a cell
/// `[u0, u1, v0, v1]`. In the order they are united: from the first, each next the least cell that
/// shares part of a side with one already taken (a neighbouring stretch, overlapping heights), so
/// the union stays one solid and no cell touches the rest only along an edge; a cell none reaches
/// comes after, least first. The same region always gives the same cells in the same order.
///
/// A stretch's runs are read from the level edges across it: going up, each height where an odd
/// number of them lie flips in or out of the region (the even-odd rule, as a line straight down
/// from the stretch's middle counts them). The work, one test of each level edge for each
/// stretch, is counted before any is done ([`Limit::CellTests`]); the cells, four corners each,
/// count against the result size before they are ordered ([`Limit::ResultSize`]), as the boxes
/// they are made into. A cell's neighbours are looked for only in the two stretches beside its
/// own, among the runs that overlap its heights. The order is made one cell a turn, as many turns
/// as there are runs, so it can never hold more cells than were counted: a fault that reached a
/// run twice gives a wrong order at once, never cells without end (a mutant that did so under the
/// loop this replaced ran its test out of memory).
///
/// [`Limit::CellTests`]: super::limits::Limit::CellTests
/// [`Limit::ResultSize`]: super::limits::Limit::ResultSize
pub(super) fn cells(rings: &[&[[i64; 2]]], meter: &mut Meter) -> Result<Vec<Rectangle>, Reason> {
    let mut us: Vec<i64> = rings.iter().flat_map(|r| r.iter().map(|p| p[0])).collect();
    us.sort_unstable();
    us.dedup();
    // Each level edge as where it starts and ends along, and its height.
    let level: Vec<[i64; 3]> = rings
        .iter()
        .flat_map(|ring| {
            ring.iter().enumerate().filter_map(|(i, a)| {
                let b = after(i, ring.len()).and_then(|n| ring.get(n))?;
                // An upright edge, or one of no length, is across no stretch.
                (a[1] == b[1]).then(|| [a[0].min(b[0]), a[0].max(b[0]), a[1]])
            })
        })
        .collect();
    let stretches = us.len().saturating_sub(1);
    meter.cell_tests(stretches.saturating_mul(level.len()))?;
    // The runs, stretch by stretch and up each, and where each stretch's runs start.
    let mut runs: Vec<(usize, Rectangle)> = Vec::new();
    let mut starts: Vec<usize> = Vec::with_capacity(us.len());
    for (i, u) in us.windows(2).enumerate() {
        starts.push(runs.len());
        let (Some(&u0), Some(&u1)) = (u.first(), u.get(1)) else {
            continue;
        };
        // Every corner is a break, so a level edge is across the whole stretch or none of it.
        let mut across: Vec<i64> = level
            .iter()
            .filter(|[from, to, _]| *from <= u0 && u1 <= *to)
            .map(|[_, _, v]| *v)
            .collect();
        across.sort_unstable();
        let mut low: Option<i64> = None;
        for same in across.chunk_by(|a, b| a == b) {
            let Some(&v) = same.first() else {
                continue;
            };
            if same.len().is_multiple_of(2) {
                continue;
            }
            match low.take() {
                None => low = Some(v),
                Some(from) => runs.push((i, [u0, u1, from, v])),
            }
        }
    }
    starts.push(runs.len());
    meter.corners(runs.len().saturating_mul(4))?;
    let mut order = Vec::with_capacity(runs.len());
    // Each run is taken as it is first reached, so none is reached twice.
    let mut taken = vec![false; runs.len()];
    let mut reach = BTreeSet::new();
    // The least run that may not be taken yet, for when none is reached.
    let mut least = 0_usize;
    for _ in 0..runs.len() {
        let next = if let Some(next) = reach.pop_first() {
            next
        } else {
            while taken.get(least).copied().unwrap_or(false) {
                least = least.saturating_add(1);
            }
            if let Some(seen) = taken.get_mut(least) {
                *seen = true;
            }
            least
        };
        let Some(&(i, cell)) = runs.get(next) else {
            continue;
        };
        order.push(cell);
        for beside in [i.checked_sub(1), i.checked_add(1)].into_iter().flatten() {
            let (Some(&from), Some(&to)) = (
                starts.get(beside),
                beside.checked_add(1).and_then(|n| starts.get(n)),
            ) else {
                continue;
            };
            let Some(there) = runs.get(from..to) else {
                continue;
            };
            // Its runs go up without overlapping: skip those ending at or below the cell, then
            // take each that starts below its top.
            let skip = there.partition_point(|(_, other)| other[3] <= cell[2]);
            for (j, (_, other)) in there.iter().enumerate().skip(skip) {
                if other[2] >= cell[3] {
                    break;
                }
                let Some(at) = from.checked_add(j) else {
                    continue;
                };
                if let Some(seen) = taken.get_mut(at)
                    && !*seen
                {
                    *seen = true;
                    reach.insert(at);
                }
            }
        }
    }
    Ok(order)
}

/// An upright profile (on an `xz` plane, or a `yz` one when `side`), its corners `outer` and its
/// holes `holes` at the plane's level, `depth` deep, seated at `seat` off the quarter turns, made
/// of upright boxes (this module's header): its cells ([`cells`]), each extruded through the
/// profile's depth and united in their order.
fn upright<E: Engine>(
    engine: &mut E,
    side: bool,
    (outer, holes): (&[P3], &[Vec<P3>]),
    depth: Length,
    meter: &mut Meter,
    seat: &Seat,
) -> Result<E::Solid, Reason> {
    // The sketch's two coordinates (along, up), and its level along the plane's normal.
    let flat = |p: &P3| {
        if side {
            [p.y.get(), p.z.get()]
        } else {
            [p.x.get(), p.z.get()]
        }
    };
    let level = outer
        .first()
        .map(|p| if side { p.x.get() } else { p.y.get() })
        .ok_or(Reason::NotALoop)?;
    let ring: Vec<[i64; 2]> = outer.iter().map(flat).collect();
    let hole_rings: Vec<Vec<[i64; 2]>> =
        holes.iter().map(|h| h.iter().map(flat).collect()).collect();
    if !square(&ring) || !hole_rings.iter().all(|h| square(h)) {
        return Err(Reason::UprightNotSquare);
    }
    let rings: Vec<&[[i64; 2]]> = std::iter::once(ring.as_slice())
        .chain(hole_rings.iter().map(Vec::as_slice))
        .collect();
    let pieces = cells(&rings, meter)?;
    let far = level.checked_add(depth.steps()).ok_or(Reason::OutOfRange)?;
    let mut made: Option<E::Solid> = None;
    for cell in pieces {
        let piece = upright_box(engine, side, cell, (level, far), seat)?;
        made = Some(match made {
            None => piece,
            Some(so_far) => engine.unite(&so_far, &piece).map_err(Reason::Engine)?,
        });
    }
    made.ok_or(Reason::NotALoop)
}

/// The upright box of the rectangle `[u0, u1, v0, v1]` of an upright profile (on a `yz` plane when
/// `side`) from `w0` to `w1` along the plane's normal, seated: its level rectangle at `v0`, each
/// corner put through the seat, extruded straight up to `v1`.
fn upright_box<E: Engine>(
    engine: &mut E,
    side: bool,
    [u0, u1, v0, v1]: Rectangle,
    (w0, w1): (i64, i64),
    seat: &Seat,
) -> Result<E::Solid, Reason> {
    // Anticlockwise from above.
    let plan = if side {
        [[w0, u0], [w1, u0], [w1, u1], [w0, u1]]
    } else {
        [[u0, w0], [u1, w0], [u1, w1], [u0, w1]]
    };
    let outer = plan
        .iter()
        .map(|&[x, y]| {
            P3::new(x, y, v0)
                .map_err(|_| Reason::OutOfRange)
                .and_then(|p| seat.point(p))
        })
        .collect::<Result<Vec<P3>, Reason>>()?;
    let up = v1.checked_sub(v0).ok_or(Reason::OutOfRange)?;
    engine
        .extrude(
            &Profile {
                outer,
                holes: Vec::new(),
            },
            [0, 0, up],
        )
        .map_err(Reason::Engine)
}

/// An earlier step's solid, which `step` uses.
fn input<'b, S>(
    recipe: &Recipe,
    built: &'b [(Key, S)],
    step: &Step,
    key: &Key,
) -> Result<&'b S, Reason> {
    if let Some((_, solid)) = built.iter().find(|(k, _)| k == key) {
        return Ok(solid);
    }
    let named = key.as_str().to_owned();
    if *key == step.key || recipe.steps.iter().any(|s| s.key == *key) {
        Err(Reason::NotEarlier { key: named })
    } else {
        Err(Reason::Missing {
            sort: Sort::Step,
            key: named,
        })
    }
}

/// A step's material: fixed, or its material parameter's value for this type.
fn material(worked: &Worked, step: &Step) -> Result<Id, Reason> {
    match &step.material {
        MaterialRef::Fixed(id) => Ok(id.clone()),
        MaterialRef::Parameter(key) => worked.material(key),
    }
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "tests; small whole numbers"
)]
mod tests {
    use super::super::limits::{Limit, Used};
    use super::*;

    /// A case: its name, its rings, and how many cells it is.
    type Case<'a> = (&'a str, Vec<&'a [[i64; 2]]>, usize);

    /// [`cells`] within the default limits.
    fn cells_of(rings: &[&[[i64; 2]]]) -> Vec<Rectangle> {
        cells(rings, &mut Meter::new(Limits::DEFAULT)).unwrap()
    }

    /// Whether the point at half `[u2, v2]` (each coordinate doubled, so a cell's middle is whole)
    /// is inside `rings`, by the even-odd rule counted the other way from [`cells`]: the upright
    /// edges to its right that span its height.
    fn inside(rings: &[&[[i64; 2]]], [u2, v2]: [i128; 2]) -> bool {
        let mut odd = false;
        for ring in rings {
            for (i, a) in ring.iter().enumerate() {
                let b = ring[(i + 1) % ring.len()];
                let twice = |c: i64| i128::from(c) * 2;
                if a[0] == b[0] && twice(a[0]) > u2 && (twice(a[1]) < v2) != (twice(b[1]) < v2) {
                    odd = !odd;
                }
            }
        }
        odd
    }

    /// The cells as the rule was first built: every stretch's every height tested against every
    /// edge, and each next cell looked for among all of them. The same cells in the same order as
    /// [`cells`], far slower.
    fn slowly(rings: &[&[[i64; 2]]]) -> Vec<Rectangle> {
        let breaks = |pick: usize| {
            let mut at: Vec<i64> = rings
                .iter()
                .flat_map(|r| r.iter().map(move |p| p[pick]))
                .collect();
            at.sort_unstable();
            at.dedup();
            at
        };
        let (us, vs) = (breaks(0), breaks(1));
        let mut runs: Vec<(usize, Rectangle)> = Vec::new();
        for (i, u) in us.windows(2).enumerate() {
            let mut run: Option<(i64, i64)> = None;
            for v in vs.windows(2) {
                let middle = [i128::from(u[0] + u[1]), i128::from(v[0] + v[1])];
                if inside(rings, middle) {
                    run = Some(run.map_or((v[0], v[1]), |(low, _)| (low, v[1])));
                } else if let Some((low, high)) = run.take() {
                    runs.push((i, [u[0], u[1], low, high]));
                }
            }
            if let Some((low, high)) = run {
                runs.push((i, [u[0], u[1], low, high]));
            }
        }
        let shares = |a: &(usize, Rectangle), b: &(usize, Rectangle)| {
            a.0.abs_diff(b.0) == 1 && a.1[2].max(b.1[2]) < a.1[3].min(b.1[3])
        };
        let mut order = Vec::new();
        let mut taken = BTreeSet::new();
        while let Some(first) = (0..runs.len()).find(|i| !taken.contains(i)) {
            let mut reach = BTreeSet::from([first]);
            while let Some(next) = reach.pop_first() {
                if !taken.insert(next) {
                    continue;
                }
                let cell = runs[next];
                order.push(cell.1);
                for (i, other) in runs.iter().enumerate() {
                    if !taken.contains(&i) && shares(&cell, other) {
                        reach.insert(i);
                    }
                }
            }
        }
        order
    }

    /// A comb on its back: a bar `teeth` stretches long, a tooth up from every other stretch,
    /// each tooth `1 + n % 4` high so the stretches differ.
    fn comb(teeth: i64) -> Vec<[i64; 2]> {
        let mut ring = vec![[0, 0], [2 * teeth + 1, 0]];
        for n in (0..teeth).rev() {
            let (left, right) = (2 * n + 1, 2 * n + 2);
            ring.push([right, 1]);
            ring.push([right, 2 + n % 4]);
            ring.push([left, 2 + n % 4]);
            ring.push([left, 1]);
        }
        // The bar's right end up to its top, the teeth along it right to left, then back down.
        ring.insert(2, [2 * teeth + 1, 1]);
        ring.push([0, 1]);
        ring
    }

    /// The cells of a region cover exactly the region, unit square by unit square, each once; each
    /// after the first shares part of a side with one before it, and none touches another only at
    /// a corner: a door's frame (its jambs and its head), a window's frame round its light, an L,
    /// a stair and an E.
    #[test]
    fn the_cells_of_a_region_are_exactly_the_region_each_joined_to_one_before() {
        let door = [
            [0, 0],
            [2, 0],
            [2, 7],
            [8, 7],
            [8, 0],
            [10, 0],
            [10, 9],
            [0, 9],
        ];
        let outer = [[0, 0], [10, 0], [10, 9], [0, 9]];
        let light = [[2, 2], [8, 2], [8, 7], [2, 7]];
        let l = [[0, 0], [10, 0], [10, 3], [4, 3], [4, 9], [0, 9]];
        let stair = [
            [0, 0],
            [10, 0],
            [10, 3],
            [7, 3],
            [7, 6],
            [4, 6],
            [4, 9],
            [0, 9],
        ];
        let e = [
            [0, 0],
            [10, 0],
            [10, 2],
            [3, 2],
            [3, 4],
            [10, 4],
            [10, 5],
            [3, 5],
            [3, 7],
            [10, 7],
            [10, 9],
            [0, 9],
        ];
        let cases: [Case<'_>; 5] = [
            ("door frame", vec![&door], 3),
            ("window frame", vec![&outer, &light], 4),
            ("l", vec![&l], 2),
            ("stair", vec![&stair], 3),
            ("e", vec![&e], 4),
        ];
        for (name, rings, count) in cases {
            let found = cells_of(&rings);
            assert_eq!(found.len(), count, "{name}: {found:?}");
            assert_eq!(found, slowly(&rings), "{name}");
            for u in -1..11 {
                for v in -1..10 {
                    let covering = found
                        .iter()
                        .filter(|c| c[0] <= u && u < c[1] && c[2] <= v && v < c[3])
                        .count();
                    let wanted = usize::from(inside(
                        &rings,
                        [2 * i128::from(u) + 1, 2 * i128::from(v) + 1],
                    ));
                    assert_eq!(covering, wanted, "{name} at ({u}, {v})");
                }
            }
            for (k, c) in found.iter().enumerate() {
                let shares = |d: &Rectangle| {
                    (c[0] == d[1] || c[1] == d[0]) && c[2].max(d[2]) < c[3].min(d[3])
                };
                let corner_only = |d: &Rectangle| {
                    (c[0] == d[1] || c[1] == d[0]) && (c[2] == d[3] || c[3] == d[2])
                };
                if k > 0 {
                    assert!(found[..k].iter().any(shares), "{name}: {c:?}");
                }
                assert!(
                    !found.iter().any(corner_only),
                    "{name}: {c:?} meets one at a corner"
                );
            }
        }
        // The door's frame: its left jamb, its head across, its right jamb.
        assert_eq!(
            cells_of(&[&door]),
            vec![[0, 2, 0, 9], [2, 8, 7, 9], [8, 10, 0, 9]]
        );
    }

    /// The cells are those of the rule as first built, in the same order, however the region is
    /// drawn: rings meeting along an edge or at a corner, a hole touching its outline, rings that
    /// overlap (even-odd), a ring drawn the other way round, two apart, and a comb.
    #[test]
    fn the_cells_are_the_same_as_testing_every_height_of_every_stretch() {
        let square = |u: i64, v: i64, w: i64| [[u, v], [u + w, v], [u + w, v + w], [u, v + w]];
        let a = square(0, 0, 4);
        let beside = square(4, 1, 4);
        let corner = square(4, 4, 2);
        let over = square(2, 2, 4);
        let hole = [[0, 1], [2, 1], [2, 3], [0, 3]];
        let mut backwards = a;
        backwards.reverse();
        let far = square(10, 10, 2);
        let comb = comb(9);
        let cases: [Vec<&[[i64; 2]]>; 8] = [
            vec![&a, &beside],
            vec![&far, &a],
            vec![&a, &corner],
            vec![&a, &over],
            vec![&a, &hole],
            vec![&backwards, &over, &corner],
            vec![&comb],
            vec![&comb, &over],
        ];
        for rings in cases {
            assert_eq!(cells_of(&rings), slowly(&rings), "{rings:?}");
        }
        // The comb: each stretch one cell, the bar and any tooth above it, left to right.
        let found = cells_of(&[&comb]);
        assert_eq!(found.len(), 19);
        assert_eq!(found[0], [0, 1, 0, 1]);
        assert_eq!(found[1], [1, 2, 0, 2]);
        assert_eq!(found[3], [3, 4, 0, 3]);
    }

    /// The work is counted before any is done: one test of each level edge for each stretch, and
    /// four corners for each cell. A comb of 4,004 corners would take over four million tests and
    /// is refused at once, at the limit, having made nothing; at a tight limit, the count it
    /// takes is allowed and one fewer is not, and so for the cells' corners.
    #[test]
    fn cutting_an_outline_into_cells_is_counted_before_it_is_done() {
        let big = comb(1_000);
        assert_eq!(big.len(), 4_004);
        let mut meter = Meter::new(Limits::DEFAULT);
        assert_eq!(
            cells(&[&big], &mut meter),
            Err(Reason::LimitReached {
                limit: Limit::CellTests,
                allowed: 1_000_000
            })
        );
        assert_eq!(meter.used(), Used::default());

        // An L: two stretches (its corners at 0, 4 and 10 along) and three level edges, so six
        // tests; two cells, eight corners.
        let l: [[i64; 2]; 6] = [[0, 0], [10, 0], [10, 3], [4, 3], [4, 9], [0, 9]];
        let mut limits = Limits::DEFAULT;
        limits.cell_tests = 5;
        let mut meter = Meter::new(limits);
        assert_eq!(
            cells(&[&l], &mut meter),
            Err(Reason::LimitReached {
                limit: Limit::CellTests,
                allowed: 5
            })
        );
        limits.cell_tests = 6;
        let mut meter = Meter::new(limits);
        assert_eq!(cells(&[&l], &mut meter).unwrap().len(), 2);
        assert_eq!(meter.used().cell_tests, 6);
        assert_eq!(meter.used().corners, 8);
        limits.corners = 7;
        assert_eq!(
            cells(&[&l], &mut Meter::new(limits)),
            Err(Reason::LimitReached {
                limit: Limit::ResultSize,
                allowed: 7
            })
        );
    }

    /// A ring is square when every edge runs along one of its axes.
    #[test]
    fn a_ring_is_square_when_every_edge_runs_along_an_axis() {
        assert!(square(&[[0, 0], [5, 0], [5, 5], [0, 5]]));
        assert!(!square(&[[0, 0], [5, 0], [5, 5], [2, 7], [0, 5]]));
    }
}
