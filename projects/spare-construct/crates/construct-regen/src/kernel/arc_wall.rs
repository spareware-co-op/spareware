//! A curved wall on the engine (piece A102, CON-A4-F2-P3): each piece of each layer of a filled
//! `wall.arc` recipe ([`crate::arc::ArcWall::pieces`]: its facets, interim, and its joints)
//! extruded from the wall's base straight up to its top, as a solid of its own, with the openings
//! of every door, window and plain opening hosted in it taken out without a subtraction. An
//! extending layer (job 28.35) stands from its own base to its own top
//! ([`layered::span_of`]); one whose top comes to or below its base is gone.
//!
//! - **Openings.** Each hosted element comes seated in its frame, the tangent to the arc at its
//!   middle (construct-regen's `arc::seat`): a straight wall at an angle, rebuilt here from the
//!   seat itself. The element's cut is asked in that frame by the rules of a wall at an angle
//!   (piece A83: the same refusals in the same words), and its jambs are put on the wall's two
//!   finish faces there, each rounded once. Then every piece of every layer is cut at each
//!   opening's two jamb lines, and each part inside an opening into the cells under its foot and
//!   over its head ([`crate::arc::cells`]): every vertex a grid point, as the engine meshes only
//!   those. An opening reaching past either end of the wall, or two whose jambs cross inside it,
//!   are refused.
//! - **Names** (chapter 20.2): a layered wall's six roles and the faces between its layers, under
//!   this recipe's operation, so a door hosted on the exterior keeps its face through every
//!   rebuild; an opening's faces as on a straight wall.
//! - **Displays:** level 0 the cells, level 1 the pieces whole, both in whole millimetres, each
//!   coordinate the nearest millimetre to the engine's grid point; each piece or cell a part with
//!   its layer's material.
//!
//! Interim: the facets ([`crate::arc`]'s header; the interim register's row), and each piece and
//! cell is a solid of its own rather than one solid a layer (the engine's union is not asked, so a
//! layer of many facets costs one extrusion a piece).

use super::layered::{self, Extent, append, empty, millimetres};
use super::opening::{Cut, Hosted};
use super::{
    KernelSolid, LayerSolid, NamedFace, Units, WALL_ROLES, as_steps, carrier, fault, from_engine,
    name, op_id,
};
use crate::arc::cells::{self, Cell, Jamb, Opening};
use crate::arc::{ArcWall, exact};
use crate::families::FamilySource;
use crate::seating;
use crate::wall_plan::{Layered, Plan};
use construct_model::geometry::{
    Bounds, Built, Display, FaceName, GeometryError, Mesh, Part, Recipe,
};
use engine_geometry::value::engine::{Engine, Profile};
use engine_geometry::value::grid::P3;
use engine_geometry::value::op::OpId;
use serde::Serialize;

/// A curved wall's body bytes: each cell the engine was asked for, by layer, and the openings
/// taken out, by key in the order the wall is walked.
#[derive(Serialize)]
struct Asked {
    layers: Vec<AskedLayer>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    openings: Vec<String>,
}

#[derive(Serialize)]
struct AskedLayer {
    function: String,
    material: String,
    cells: Vec<AskedCell>,
}

#[derive(Serialize)]
struct AskedCell {
    extrude: Vec<[i64; 3]>,
    by: [i64; 3],
}

/// The persistent names of a curved wall's faces without building it, sorted by name.
///
/// # Errors
///
/// `Naming` when a name cannot be made.
pub(super) fn names(recipe: &Recipe, wall: &ArcWall) -> Result<Vec<FaceName>, GeometryError> {
    let mut names = own_names(op_id(recipe)?, wall)?;
    names.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(names)
}

fn own_names(op: OpId, wall: &ArcWall) -> Result<Vec<FaceName>, GeometryError> {
    let mut roles: Vec<String> = WALL_ROLES.iter().map(|r| (*r).to_owned()).collect();
    for k in 1..wall.layers.len() {
        roles.push(format!("face.{k}"));
    }
    roles.iter().map(|role| name(op, role)).collect()
}

/// The frame a hosted element is seated in: the straight wall at an angle its seat names (its
/// base and its placement make the frame's start, its way the frame's line), checked to be a
/// tangent of this wall's reference arc.
fn frame_of(wall: &ArcWall, hosted: &Hosted<'_>, units: Units) -> Result<Layered, GeometryError> {
    let who = seating::noun(hosted.recipe);
    let named = |e: GeometryError| fault(&e.code, format!("{who} {}: {}", hosted.key, e.message));
    let (_, seat) = seating::unseated(hosted.recipe).map_err(named)?;
    let seat = seat.ok_or_else(|| {
        fault(
            "NotSeated",
            format!(
                "{who} {}: it is not seated in its curved wall; an element is placed in such a \
                 wall by its offsets along it and up it (hosted.move gives them)",
                hosted.key
            ),
        )
    })?;
    let per = construct_params::Length::STEPS_PER_MM;
    let mut start = [0_i64; 2];
    for ((slot, base), steps) in start
        .iter_mut()
        .zip(seat.base())
        .zip([hosted.at.x.get(), hosted.at.y.get()])
    {
        let placed = units
            .millimetres(steps)?
            .checked_mul(per)
            .ok_or_else(super::too_big)?;
        *slot = base.checked_add(placed).ok_or_else(super::too_big)?;
    }
    let way = seat.way();
    let mismatch = || {
        fault(
            "SeatMismatch",
            format!(
                "{who} {}: it is seated for another wall than the one it is built in",
                hosted.key
            ),
        )
    };
    let (theta, _) = wall.arc.angle_of(start).ok_or_else(mismatch)?;
    let along = wall.arc.way_at(&theta)?;
    let forward = i128::from(way[0])
        .saturating_mul(i128::from(along[0]))
        .saturating_add(i128::from(way[1]).saturating_mul(i128::from(along[1])))
        > 0;
    let d = if forward {
        way
    } else {
        [
            way[0].checked_neg().ok_or_else(super::too_big)?,
            way[1].checked_neg().ok_or_else(super::too_big)?,
        ]
    };
    if !exact::tangent(start, d, wall.arc.centre(), wall.arc.radius(), 4) {
        return Err(mismatch());
    }
    let end = [
        start[0].checked_add(d[0]).ok_or_else(super::too_big)?,
        start[1].checked_add(d[1]).ok_or_else(super::too_big)?,
    ];
    Ok(Layered {
        plan: Plan::new(start, end)?,
        height: wall.height,
        layers: wall.layers.clone(),
        joined: None,
        wrap: None,
        attached: None,
        extension: wall.extension,
        slant: 0,
        lift: 0,
        regions: Vec::new(),
    })
}

/// The openings `hosted` cut in `wall`, in the order the wall is walked, each with its cut (its
/// names and its key), asked in its frame by the rules of a wall at an angle, its jambs in the
/// engine's steps; checked to lie inside the wall's ends and not to overlap.
fn openings_of(
    wall: &ArcWall,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<Vec<(Cut, Opening)>, GeometryError> {
    let centre = [
        units.from_q0(wall.arc.centre()[0])?,
        units.from_q0(wall.arc.centre()[1])?,
    ];
    let mut found = Vec::new();
    for h in hosted {
        let frame = frame_of(wall, h, units)?;
        let ahead = frame.plan.direction();
        for (cut, [[s0, s1], [e0, e1]]) in
            layered::cuts_in_frame(&frame, std::slice::from_ref(h), units, band, families)?
        {
            let mut round = None;
            for p in [s0, s1, e0, e1] {
                let into = exact::round_from(centre, p, wall.arc.from(), wall.arc.left());
                let inside = into
                    .as_ref()
                    .is_some_and(|r| r > &num_bigint::BigInt::ZERO && r < wall.arc.sweep());
                if !inside {
                    return Err(cut.engine_error(fault(
                        "OpeningPastEnd",
                        "it reaches past an end of its curved wall",
                    )));
                }
                if round.is_none() {
                    round = into;
                }
            }
            let opening = Opening {
                before: Jamb {
                    a: s0,
                    b: s1,
                    ahead,
                },
                after: Jamb {
                    a: e0,
                    b: e1,
                    ahead,
                },
                foot: cut.span().foot,
                head: cut.span().head,
            };
            found.push((round.unwrap_or_default(), cut, opening));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.key().cmp(b.1.key())));
    let keyed: Vec<(String, Opening)> = found
        .iter()
        .map(|(_, cut, o)| (format!("{} {}", cut.noun(), cut.key()), o.clone()))
        .collect();
    cells::apart(&keyed)?;
    Ok(found.into_iter().map(|(_, cut, o)| (cut, o)).collect())
}

/// Whether the elements `hosted` fit in the curved wall `wall`, asked without the engine.
///
/// # Errors
///
/// The openings' refusals, each naming the element and why.
pub(super) fn fits(
    wall: &ArcWall,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<(), GeometryError> {
    openings_of(wall, hosted, units, band, families).map(|_| ())
}

/// Each layer's pieces in the engine's steps.
fn pieces_in(wall: &ArcWall, units: Units) -> Result<Vec<Vec<Vec<[i64; 2]>>>, GeometryError> {
    let joints = wall.pieces()?;
    joints
        .layers
        .iter()
        .map(|pieces| {
            pieces
                .iter()
                .map(|piece| {
                    piece
                        .iter()
                        .map(|&[x, y]| Ok([units.from_q0(x)?, units.from_q0(y)?]))
                        .collect::<Result<Vec<_>, GeometryError>>()
                })
                .collect()
        })
        .collect()
}

/// Each layer's cells, with the openings `hosted` cut taken out, and each opening's width in its
/// frame, foot and head, in `units`' steps: what the wall's quantities count.
///
/// # Errors
///
/// As [`build`], without the engine.
pub(super) fn cells_of(
    wall: &ArcWall,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<super::ArcCells, GeometryError> {
    let found = openings_of(wall, hosted, units, band, families)?;
    let mut sizes = Vec::with_capacity(found.len());
    for (cut, _) in &found {
        let span = cut.span();
        let width = span
            .end
            .checked_sub(span.start)
            .ok_or_else(super::too_big)?;
        sizes.push([width, span.foot, span.head]);
    }
    let openings: Vec<Opening> = found.into_iter().map(|(_, o)| o).collect();
    let height = units.from_q0(wall.height)?;
    let cells = pieces_in(wall, units)?
        .iter()
        .map(|pieces| cells::cells(pieces, &openings, height))
        .collect();
    Ok(super::ArcCells {
        layers: cells,
        openings: sizes,
    })
}

fn point([x, y]: [i64; 2], z: i64) -> Result<P3, GeometryError> {
    P3::new(x, y, z).map_err(|_| super::too_big())
}

/// The plan outline of a polygon in the building grid's steps, in whole millimetres.
fn outline(corners: &[[i64; 2]], units: Units) -> Result<Vec<[i64; 2]>, GeometryError> {
    corners
        .iter()
        .map(|&[x, y]| {
            Ok([
                units.nearest_mm(units.from_q0(x)?).0,
                units.nearest_mm(units.from_q0(y)?).0,
            ])
        })
        .collect()
}

/// The plan outline of a polygon already in the engine's steps, in whole millimetres.
fn outline_of_steps(corners: &[[i64; 2]], units: Units) -> Vec<[i64; 2]> {
    corners
        .iter()
        .map(|&[x, y]| [units.nearest_mm(x).0, units.nearest_mm(y).0])
        .collect()
}

/// One level of detail as it is added to.
struct Level {
    mesh: Mesh,
    parts: Vec<Part>,
    rounded: bool,
    extent: Extent,
}

impl Level {
    fn new() -> Level {
        Level {
            mesh: empty(),
            parts: Vec::new(),
            rounded: false,
            extent: None,
        }
    }
}

/// Extrudes `cell` on `engine` and adds its mesh to `level` as a part of `layer`.
fn add_cell<E: Engine>(
    engine: &mut E,
    cell: &Cell,
    layer: &crate::wall_plan::Strip,
    level: &mut Level,
    units: Units,
) -> Result<AskedCell, GeometryError> {
    let outer = cell
        .corners
        .iter()
        .map(|&xy| point(xy, cell.foot))
        .collect::<Result<Vec<P3>, _>>()?;
    let up = cell
        .head
        .checked_sub(cell.foot)
        .ok_or_else(super::too_big)?;
    let by = [0, 0, up];
    let asked = AskedCell {
        extrude: as_steps(&outer),
        by,
    };
    let solid = engine
        .extrude(
            &Profile {
                outer,
                holes: Vec::new(),
            },
            by,
        )
        .map_err(from_engine)?;
    let shown = engine.mesh(&solid).map_err(from_engine)?;
    let (mesh, rounded) = millimetres(&shown, units, &mut level.extent)?;
    level.rounded |= rounded;
    let triangles = append(&mut level.mesh, &mesh)?;
    level.parts.push(Part {
        material: layer.material.clone(),
        function: layer.function.clone(),
        triangles,
        top: Vec::new(),
        outline: outline_of_steps(&cell.corners, units),
    });
    Ok(asked)
}

/// Builds a curved wall with the elements `hosted` in it, on `engine` (this module's header).
///
/// # Errors
///
/// The arc's, the frames' and the openings' refusals, and the engine's own.
pub(super) fn build<E: Engine>(
    engine: &mut E,
    recipe: &Recipe,
    wall: &ArcWall,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<Built, GeometryError> {
    let op = op_id(recipe)?;
    let found = openings_of(wall, hosted, units, band, families)?;
    let openings: Vec<Opening> = found.iter().map(|(_, o)| o.clone()).collect();
    let height = units.from_q0(wall.height)?;
    let pieces = pieces_in(wall, units)?;
    let (mut fine, mut coarse) = (Level::new(), Level::new());
    let mut asked = Asked {
        layers: Vec::new(),
        openings: found.iter().map(|(cut, _)| cut.key().to_owned()).collect(),
    };
    for (layer, pieces) in wall.layers.iter().zip(&pieces) {
        if layer.thickness() == 0 {
            continue;
        }
        let Some((low, high)) = layered::span_of(wall.extension, layer, height, units)? else {
            continue;
        };
        let mut cells_asked = Vec::new();
        for cell in cells::cells_between(pieces, &openings, low, high) {
            cells_asked.push(add_cell(engine, &cell, layer, &mut fine, units)?);
        }
        for piece in pieces {
            let whole = Cell {
                corners: piece.clone(),
                foot: low,
                head: high,
            };
            add_cell(engine, &whole, layer, &mut coarse, units)?;
        }
        asked.layers.push(AskedLayer {
            function: layer.function.clone(),
            material: layer.material.clone(),
            cells: cells_asked,
        });
    }
    let (lo, hi) = fine
        .extent
        .ok_or_else(|| fault("EmptyShape", "a wall with no layer of any thickness"))?;
    let bounds = Bounds {
        min: lo.map(|s| units.floor_mm(s)),
        max: hi.map(|s| units.ceil_mm(s)),
    };
    let mut names = own_names(op, wall)?;
    let spans = layered::layer_spans(wall.extension, &wall.layers, height, units)?;
    for (cut, _) in &found {
        names.extend(cut.names_within(op, &spans, band)?);
    }
    names.sort_by(|a, b| a.name.cmp(&b.name));
    let whole = outline(&wall.pieces()?.outline, units)?;
    let cuts: Vec<Cut> = found.into_iter().map(|(cut, _)| cut).collect();
    let displays = vec![
        Display {
            lod: 0,
            deviation: i64::from(fine.rounded),
            mesh: fine.mesh,
            outline: whole.clone(),
            top: Vec::new(),
            parts: fine.parts,
            plan: Vec::new(),
            lines: Vec::new(),
        },
        Display {
            lod: 1,
            deviation: super::opening::deviation(&cuts, units)
                .saturating_add(i64::from(coarse.rounded)),
            mesh: coarse.mesh,
            outline: whole,
            top: Vec::new(),
            parts: coarse.parts,
            plan: Vec::new(),
            lines: Vec::new(),
        },
    ];
    Ok(Built {
        body: serde_json::to_vec(&asked).unwrap_or_default(),
        bounds,
        names,
        displays,
    })
}

/// One solid for each piece of each layer with a thickness, with the plane of each named face,
/// for a drawing to cut, no opening cut: the wall's `base` and `top`, the piece's sides on the
/// layer's faces (`exterior` or `face.<k>`, `interior` or `face.<k + 1>`), and `end0` and `end1`
/// on the first and last piece's ends; a side between two facets is named for neither.
///
/// # Errors
///
/// As [`build`], and `Naming`.
pub(super) fn solids<E: Engine>(
    engine: &mut E,
    recipe: &Recipe,
    wall: &ArcWall,
    units: Units,
) -> Result<Vec<LayerSolid<E::Solid>>, GeometryError> {
    let op = op_id(recipe)?;
    let height = units.from_q0(wall.height)?;
    let last = wall.layers.len().saturating_sub(1);
    let pieces = pieces_in(wall, units)?;
    let mut found = Vec::new();
    for (k, (layer, pieces)) in wall.layers.iter().zip(&pieces).enumerate() {
        if layer.thickness() == 0 {
            continue;
        }
        let outside = if k == 0 {
            "exterior".to_owned()
        } else {
            format!("face.{k}")
        };
        let inside = if k == last {
            "interior".to_owned()
        } else {
            format!("face.{}", k.saturating_add(1))
        };
        let Some((low, high)) = layered::span_of(wall.extension, layer, height, units)? else {
            continue;
        };
        let rho = |offset: i64| wall.arc.rho(offset);
        let (rho_out, rho_in) = (rho(layer.exterior)?, rho(layer.interior)?);
        let count = pieces.len();
        for (at, piece) in pieces.iter().enumerate() {
            let outer = piece
                .iter()
                .map(|&xy| point(xy, low))
                .collect::<Result<Vec<P3>, _>>()?;
            let solid = engine
                .extrude(
                    &Profile {
                        outer,
                        holes: Vec::new(),
                    },
                    [0, 0, high.checked_sub(low).ok_or_else(super::too_big)?],
                )
                .map_err(from_engine)?;
            let mut faces = vec![
                NamedFace {
                    plane: carrier(
                        [0, 0, -1],
                        i128::from(low).checked_neg().ok_or_else(super::too_big)?,
                    )?,
                    name: name(op, "base")?,
                },
                NamedFace {
                    plane: carrier([0, 0, 1], i128::from(high))?,
                    name: name(op, "top")?,
                },
            ];
            let n = piece.len();
            let mut across = Vec::new();
            for i in 0..n {
                let j = i.checked_add(1).and_then(|j| j.checked_rem(n)).unwrap_or(0);
                let (Some(&from), Some(&to)) = (piece.get(i), piece.get(j)) else {
                    continue;
                };
                match side_role(wall, units, [from, to], (rho_out, rho_in)) {
                    Some(on_out) => faces.push(NamedFace {
                        plane: layered::side(from, to)?,
                        name: name(op, if on_out { &outside } else { &inside })?,
                    }),
                    None => across.push((round_of(wall, units, [from, to]), [from, to])),
                }
            }
            // The first piece's side nearest the start is the wall's start end, the last piece's
            // farthest the end's; a side between two facets is named for neither.
            across.sort_by(|a, b| a.0.cmp(&b.0));
            let ends = [
                (at == 0, across.first(), "end0"),
                (at.saturating_add(1) == count, across.last(), "end1"),
            ];
            for (is, edge, role) in ends {
                if let (true, Some((_, [from, to]))) = (is, edge) {
                    faces.push(NamedFace {
                        plane: layered::side(*from, *to)?,
                        name: name(op, role)?,
                    });
                }
            }
            found.push(LayerSolid {
                function: layer.function.clone(),
                material: Some(layer.material.clone()),
                solid: KernelSolid { solid, faces },
            });
        }
    }
    if found.is_empty() {
        return Err(fault("EmptyShape", "a wall with no layer of any thickness"));
    }
    Ok(found)
}

/// Whether the plan edge `edge` (engine steps) runs along a face of the given radii: `Some(true)`
/// on the outer one (the layer's exterior face), `Some(false)` on the inner, `None` across.
fn side_role(
    wall: &ArcWall,
    units: Units,
    edge: [[i64; 2]; 2],
    (rho_out, rho_in): (i64, i64),
) -> Option<bool> {
    let centre = [
        units.from_q0(wall.arc.centre()[0]).ok()?,
        units.from_q0(wall.arc.centre()[1]).ok()?,
    ];
    let (rho_out, rho_in) = (units.from_q0(rho_out).ok()?, units.from_q0(rho_in).ok()?);
    let near = |p: [i64; 2], rho: i64| exact::near_circle(centre, rho, p, 2);
    let [a, b] = edge;
    if near(a, rho_out) && near(b, rho_out) {
        Some(true)
    } else if near(a, rho_in) && near(b, rho_in) {
        Some(false)
    } else {
        None
    }
}

/// How far round from the wall's start the middle of the plan edge `edge` (engine steps) is, the
/// way the wall turns, a little before the start counted below zero.
fn round_of(wall: &ArcWall, units: Units, edge: [[i64; 2]; 2]) -> num_bigint::BigInt {
    let centre = [
        units.from_q0(wall.arc.centre()[0]).unwrap_or(0),
        units.from_q0(wall.arc.centre()[1]).unwrap_or(0),
    ];
    let [a, b] = edge;
    let mid = [
        a[0].saturating_add(b[0]).div_euclid(2),
        a[1].saturating_add(b[1]).div_euclid(2),
    ];
    exact::round_from(centre, mid, wall.arc.from(), wall.arc.left())
        .map(|r| exact::signed_round(&r, wall.arc.sweep()))
        .unwrap_or_default()
}
