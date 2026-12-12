//! A layered wall on the engine (job 4.1, CON-A4-F2-P1): one solid per layer of a filled
//! `wall.layered` recipe, each the extrusion of its strip in plan ([`crate::wall_plan`]) from the
//! wall's base straight up to its top, less the opening of every door hosted in it.
//!
//! What it builds:
//!
//! - A solid for each layer with a thickness: the parallelogram between the layer's two faces,
//!   corners on the grid by the plan's one rounding rule, extruded by the wall's height through
//!   [`Engine::extrude`]. A layer of no thickness (a membrane) is a face between its neighbours and
//!   has no solid. Each solid knows its layer's material and function: the body's bytes list them,
//!   and each display lists the triangles of each layer as a part ([`Part`]), so a page colours
//!   them by material.
//! - Openings: a door's opening is cut through every layer, by the same rules as the old box's
//!   ([`super::opening`]): the same refusals, in the same words, asked in the wall's own frame
//!   (along its line from its start, across it from its exterior face, up from its base). Each
//!   cutter is extruded once and subtracted from each layer, one door after another in the order
//!   of their keys.
//! - A wall at an angle (piece A83): every door, plain opening and family in it comes seated
//!   (construct-regen's `hosting`, [`crate::seating::SEAT_ARG`]), its place read from its seat in
//!   the wall's frame exactly, never from its placement, which is only the nearest millimetre to
//!   it; the rules are asked in that frame (`opening::Long` for its length). Each piece of each
//!   layer (its strip, or each of its joined pieces when the wall is joined to others, piece
//!   A110) is then made without a subtraction ([`cells`]): cut across at every opening's jambs
//!   into stretches, each stretch's heights outside the openings in runs (a stretch beside the
//!   openings its whole height, one across an opening the pieces under and over it), each run a
//!   cell, extruded and united, each sharing part of a side with one before it and none touching
//!   the rest only along an edge (the engine's union keeps its pieces and refuses that). A cell's
//!   corners are the piece's own, and where a jamb crosses a side of the piece: on one of the
//!   wall's faces the wall's frame point there, put through the wall's frame and so rounded once,
//!   as the element's own corners are (a door flush with a face has its jambs' corners there,
//!   exactly the layer's); on a joint's side (a mitre, a butt, a square-off, a wrapped end) the
//!   true crossing rounded once. So every vertex of the cut layer is a grid point, as the engine
//!   meshes only those (a subtraction of a cutter at an angle would leave vertices where a
//!   rounded jamb meets a rounded face, which no grid point holds), and a joined wall at an angle
//!   meets the walls it joins with its openings in it, as one along an axis does. The body lists
//!   each piece's cells and each opening's place in the frame. An element in such a wall that is
//!   not seated (an older door hosted by its position), or seated for another wall, is refused
//!   (`NotSeated`, `SeatMismatch`).
//! - A placed family's opening (job 6.4, [`crate::families`]): the outline its recipe declares,
//!   solved at its type's values, placed where the family stands (its origin and its turn, as the
//!   regenerator seats it: construct-regen's `hosting::seat`) and cut through every layer on the
//!   same path as a door's, by the same rules ([`super::opening::plan_in`]). Where the family's
//!   recipe comes from is the caller's [`FamilySource`].
//! - Wrapping at inserts (job 6.1, CON-A4-F2-P4): where the filled recipe's `wrap` wraps a side
//!   at inserts ([`crate::wall_plan::Wrap`]), each door's and placed family's opening is cut from
//!   each layer set back by construct-walls' wrapping rule ([`construct_walls::turned`]): grown
//!   along the wall at both jambs by the thicknesses of the wrapping layers that turn in front of
//!   it; and each wrapping layer's turned part is built as a box at each jamb, from the opening's
//!   sill to its head, across the layers it covers, each listed in the body and the displays as a
//!   piece of that layer. Nothing turns at the head or the sill: the other program wraps only at
//!   the jambs (read 12 Dec 2026, its 2027: a section across a door's head and a window's head and
//!   sill shows every layer stopping square there). A plain opening is a hole and is cut flush.
//!   A wall that wraps nothing at inserts is built exactly as before.
//! - Extending layers (job 28.35): a layer unlocked at its top or its bottom
//!   ([`crate::wall_plan::Extension`]) has each of its pieces' parts (the whole piece where
//!   nothing is attached) moved at that edge by the wall's Top or Base Extension Distance, and is
//!   built, cut and recorded from its new base to its new top as an attached wall's parts are. A
//!   piece whose top comes to or below its base is not built: the layer is gone there, as the
//!   other program leaves it (read from its 2027, 12 Dec 2026). A sloped part whose top crosses
//!   its base is refused, as not built yet. An opening cuts such a layer from its own foot to its
//!   own head, as the other program's does (a door to the floor in a wall whose interior finish
//!   runs 300 mm below its base leaves those 300 mm under the door, 12 Dec 2026): in a wall along
//!   an axis each cutter of the layer is made again between them ([`reclipped`]), reaching past
//!   the layer's own base or top only where the opening does; in a wall at an angle the cells
//!   under and over an opening run from the layer's base and to its top (an opening placed below
//!   the wall's base or over its top is cut there from the wall's base and top: not built yet).
//! - Joins (job 5.1): a wall whose filled recipe has `joins` ([`crate::wall_plan::Joints`]) is
//!   built of each layer's joined pieces in place of its strips, each piece extruded the same way
//!   and listed in the body as a layer of its own, in order; each opening is cut from every piece
//!   its cutter's plan box reaches, and the display's outline is the joined outline. The pieces
//!   are worked out before building (construct-walls' join rule, filled by construct-regen's
//!   `joins`, with crosses, joins at any angle and wrapped free ends from job 6.1), so this
//!   builder never reads another wall.
//! - Names (chapter 20.2): the wall's six roles, `base`, `top`, `exterior`, `interior`, `end0` and
//!   `end1`, are named as the old box's are, under this recipe's operation, so a door hosted on
//!   the exterior keeps its face through every rebuild. `exterior` is the first layer's outer
//!   face, `interior` the last layer's; each layer's piece of the base, the top and the ends
//!   carries the wall's name for it, as the pieces of a face an opening splits do. The face
//!   between layer `k - 1` and layer `k` is `face.<k>`, for `k` from 1. An opening's faces are
//!   named as in the old box, once for all the layers' pieces.
//! - Displays: level 0 the solids with their openings, level 1 before the openings, both in whole
//!   millimetres, each coordinate the nearest millimetre to the engine's grid point (a layer face
//!   at 12.5 mm, or the corner of a wall at an angle, is not on one); a level that rounded anything
//!   strays by 1 mm more than it would. The bounds are rounded outward.
//!
//! Depends on the parent module's units, naming and errors, [`super::opening`] and
//! [`crate::wall_plan`]. Interim: as the parent module's (the engine behind the seam, the body's
//! bytes being the engine's request, names written from the recipe); and the layers' pieces of a
//! face share its one name where chapter 20.2 names each piece `Split` (CON-A3-F1-P2, with the
//! body record).

mod cells;
mod slanted;
mod sloped;

use super::opening::{self, Cut, Frame, Hosted, Long, OPENING_OP, PLAIN_OP, Placed, Span};
use super::{
    AskedCut, Extrusion, KernelSolid, LayerSolid, NamedFace, Opened, Units, WALL_ROLES, as_steps,
    carrier, fault, from_engine, name, op_id,
};
use crate::families::{self, FamilySource};
use crate::seating;
use crate::wall_plan::{Axis, Extension, Layered, Strip};
use crate::wall_regions::{self, Column};
use cells::{Cell, Cutting};
use construct_families::Seat;
use construct_model::geometry::{
    Bounds, Built, Display, FaceName, GeometryError, Mesh, Part, PlanPart, Recipe,
};
use construct_walls::Height;
use construct_walls::{WrapAt, WrapLayer};
use engine_geometry::value::engine::{DisplayMesh, Engine, EngineError, Facet, GridPlane, Profile};
use engine_geometry::value::grid::P3;
use engine_geometry::value::op::OpId;
use serde::Serialize;

/// A layered wall's body bytes: what the engine was asked for each layer, and the cutter of each
/// opening, once for all the layers. A wall with no openings writes no `subtract`.
#[derive(Serialize)]
struct Asked {
    layers: Vec<AskedLayer>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    subtract: Vec<AskedCut>,
    /// In a wall at an angle, each opening's place in the wall's frame, in the order of their keys.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    openings: Vec<AskedOpening>,
    /// Where a wall wraps at inserts: each layer's own cutters at each insert, set back.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    grown: Vec<AskedGrown>,
}

/// One layer's own cutter at an insert where the wall wraps.
#[derive(Serialize)]
struct AskedGrown {
    layer: usize,
    key: String,
    extrude: Vec<[i64; 3]>,
    by: [i64; 3],
}

/// One layer as the engine was asked for it: its strip, and in a wall at an angle with openings
/// the cells it is made of, each extruded and united in order.
#[derive(Serialize)]
struct AskedLayer {
    function: String,
    material: String,
    extrude: Vec<[i64; 3]>,
    by: [i64; 3],
    /// Its corners at its top where it does not rise straight up `by` from them (job 28.32): a
    /// slanted wall joined, or a wall joined with a slanted one (piece A254).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    top: Vec<[i64; 3]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cells: Vec<AskedCell>,
    /// An attached wall's parts of the piece, each its own profile risen from its own base or,
    /// where its top or base slopes, its faces, united in their order (job 28.4, piece A238).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    parts: Vec<AskedCell>,
}

/// One cell of a layer in a wall at an angle, or one part of an attached wall, as the engine was
/// asked for it: a profile risen, or a sloped part's faces, each anticlockwise from outside
/// ([`sloped`]).
#[derive(Serialize)]
struct AskedCell {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    extrude: Vec<[i64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    by: Option<[i64; 3]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    faces: Vec<Vec<[i64; 3]>>,
}

impl AskedCell {
    /// A cell or a flat part: its profile at its foot and the vector up to its head.
    fn risen(corners: &[P3], by: [i64; 3]) -> Self {
        Self {
            extrude: as_steps(corners),
            by: Some(by),
            faces: Vec::new(),
        }
    }

    /// What the engine is asked for `stock`.
    fn of(stock: &Stock) -> Self {
        match stock {
            Stock::Prism(corners, by) => Self::risen(corners, *by),
            Stock::Faces(faces) => Self {
                extrude: Vec::new(),
                by: None,
                faces: faces.iter().map(|face| as_steps(&face.corners)).collect(),
            },
        }
    }
}

/// An opening's place in a wall at an angle's frame, in steps: along and up.
#[derive(Serialize)]
struct AskedOpening {
    key: String,
    along: [i64; 2],
    up: [i64; 2],
}

/// The low and high grid points a mesh reaches, in steps.
pub(super) type Extent = Option<([i64; 3], [i64; 3])>;

/// The persistent names of a layered wall's faces without building it, sorted by name: its six
/// roles and the faces between its layers. An opening's faces are not among them.
///
/// # Errors
///
/// `Naming` when a name cannot be made.
pub(super) fn names(recipe: &Recipe, wall: &Layered) -> Result<Vec<FaceName>, GeometryError> {
    let mut names = own_names(op_id(recipe)?, wall)?;
    names.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(names)
}

/// The names of the wall's own faces, in role order.
fn own_names(op: OpId, wall: &Layered) -> Result<Vec<FaceName>, GeometryError> {
    let mut roles: Vec<String> = WALL_ROLES.iter().map(|r| (*r).to_owned()).collect();
    for k in 1..wall.layers.len() {
        roles.push(format!("face.{k}"));
    }
    roles.iter().map(|role| name(op, role)).collect()
}

/// `a + b`, or `TooBig`.
fn add(a: i64, b: i64) -> Result<i64, GeometryError> {
    a.checked_add(b).ok_or_else(super::too_big)
}

/// `a * b`, or `TooBig`.
fn times(a: i64, b: i64) -> Result<i64, GeometryError> {
    a.checked_mul(b).ok_or_else(super::too_big)
}

/// The grid point of a plan point `[x, y]` in the engine's steps at height `z`.
fn point([x, y]: [i64; 2], z: i64) -> Result<P3, GeometryError> {
    P3::new(x, y, z).map_err(|_| super::too_big())
}

/// A wall, as its openings are asked in it: its frame (along its line from its start, across it
/// from its exterior face toward its interior, up from its base) and how a plan point, in the
/// engine's steps relative to the wall's placement, goes into that frame and back.
struct WallFrame {
    /// Its line's direction, a unit vector along x or y; none for a wall at an angle.
    unit: [i64; 2],
    /// For a wall at an angle, its line as a seat: `line.plan([along, left])` is the plan point
    /// `along` its line from its start and `left` to its left, each coordinate rounded once.
    line: Option<Seat>,
    /// Its line's start, in the engine's steps.
    start: [i64; 2],
    /// Its exterior face's offset to the right of its line, in the engine's steps.
    exterior: i64,
    /// 1 when the interior is to the left of the exterior (the exterior on the line's right, as
    /// drawn), -1 when the wall is flipped.
    inward: i64,
    /// The frame the openings are asked in.
    frame: Frame,
}

impl WallFrame {
    /// The frame of `wall`, which runs along `axis`.
    fn of(wall: &Layered, axis: Axis, units: Units) -> Result<WallFrame, GeometryError> {
        let length = units.from_q0(wall.plan.axis_length().unwrap_or(0))?;
        let (exterior, interior) = wall.outer();
        let thickness = i64::try_from(wall.thickness()).map_err(|_| super::too_big())?;
        let [sx, sy] = wall.plan.start();
        Ok(WallFrame {
            unit: axis.unit(),
            line: None,
            start: [units.from_q0(sx)?, units.from_q0(sy)?],
            exterior: units.from_q0(exterior)?,
            inward: if exterior > interior { 1 } else { -1 },
            frame: Frame {
                along: axis.index(),
                length: Long::Steps(length),
                thickness: units.from_q0(thickness)?,
                height: units.from_q0(wall.height)?,
                seated: false,
            },
        })
    }

    /// The frame of `wall`, which runs at an angle: along its line in the frame's first place and
    /// across it in the second, its length the root of its line's square length, its elements
    /// seated.
    fn at_angle(wall: &Layered, units: Units) -> Result<WallFrame, GeometryError> {
        let (exterior, interior) = wall.outer();
        let thickness = i64::try_from(wall.thickness()).map_err(|_| super::too_big())?;
        let [sx, sy] = wall.plan.start();
        let [dx, dy] = wall.plan.direction();
        let start = [units.from_q0(sx)?, units.from_q0(sy)?];
        let way = [units.from_q0(dx)?, units.from_q0(dy)?];
        let square =
            |v: i64| u128::from(v.unsigned_abs()).saturating_mul(u128::from(v.unsigned_abs()));
        Ok(WallFrame {
            unit: [0, 0],
            line: Some(Seat::new(way, start, [0, 0]).ok_or_else(super::too_big)?),
            start,
            exterior: units.from_q0(exterior)?,
            inward: if exterior > interior { 1 } else { -1 },
            frame: Frame {
                along: 0,
                length: Long::Root(square(way[0]).saturating_add(square(way[1]))),
                thickness: units.from_q0(thickness)?,
                height: units.from_q0(wall.height)?,
                seated: true,
            },
        })
    }

    /// The unit vector to the right of the line.
    fn right(&self) -> [i64; 2] {
        let [ux, uy] = self.unit;
        [uy, ux.checked_neg().unwrap_or(0)]
    }

    /// A plan point, relative to the wall's placement, in the frame: along and across.
    fn to_frame(&self, [x, y]: [i64; 2]) -> Result<[i64; 2], GeometryError> {
        let [sx, sy] = self.start;
        let (px, py) = (
            x.checked_sub(sx).ok_or_else(super::too_big)?,
            y.checked_sub(sy).ok_or_else(super::too_big)?,
        );
        let [ux, uy] = self.unit;
        let [rx, ry] = self.right();
        let along = add(times(px, ux)?, times(py, uy)?)?;
        let right = add(times(px, rx)?, times(py, ry)?)?;
        let across = times(
            self.exterior
                .checked_sub(right)
                .ok_or_else(super::too_big)?,
            self.inward,
        )?;
        Ok([along, across])
    }

    /// A frame point, along and across, in plan relative to the wall's placement; at an angle,
    /// each coordinate the nearest grid step to the true point.
    fn to_plan(&self, [along, across]: [i64; 2]) -> Result<[i64; 2], GeometryError> {
        let right = self
            .exterior
            .checked_sub(times(across, self.inward)?)
            .ok_or_else(super::too_big)?;
        if let Some(line) = &self.line {
            let left = right.checked_neg().ok_or_else(super::too_big)?;
            return line.plan([along, left]).ok_or_else(super::too_big);
        }
        let [sx, sy] = self.start;
        let [ux, uy] = self.unit;
        let [rx, ry] = self.right();
        Ok([
            add(sx, add(times(along, ux)?, times(right, rx)?)?)?,
            add(sy, add(times(along, uy)?, times(right, ry)?)?)?,
        ])
    }

    /// The plan axis across the wall: the one its line does not run along.
    fn across_axis(&self) -> usize {
        usize::from(self.frame.along == 0)
    }

    /// A door hosted in the wall, moved into the frame: its box's two plan corners, read from its
    /// placement and its size, taken along and across, and its lowest corner put where the
    /// openings read it (along in the frame's along axis's place, across in the other's). What is
    /// not a door, or a door that does not read, is left as it is, for the openings to refuse in
    /// their own words.
    fn door<'a>(&self, hosted: &Hosted<'a>, units: Units) -> Result<Hosted<'a>, GeometryError> {
        let named =
            |e: GeometryError| fault(&e.code, format!("door {}: {}", hosted.key, e.message));
        // Its plan's size along x and along y, in steps; a plain opening reaches through the
        // wall's whole thickness, so only its place along the wall is read.
        let ([wide, deep], plain) = if hosted.recipe.op == PLAIN_OP {
            let Ok(open) = construct_openings::WallOpening::of(hosted.key, hosted.recipe) else {
                return Ok(*hosted);
            };
            let width = units.from_q0(open.width.steps())?;
            let thickness = self.frame.thickness;
            let size = if open.along_y {
                [thickness, width]
            } else {
                [width, thickness]
            };
            (size, true)
        } else if hosted.recipe.op == OPENING_OP {
            let Ok(door) = Extrusion::door(&hosted.recipe.args) else {
                return Ok(*hosted);
            };
            let [wide, deep] = door.size;
            (
                [
                    units.steps(wide).map_err(named)?,
                    units.steps(deep).map_err(named)?,
                ],
                false,
            )
        } else {
            return Ok(*hosted);
        };
        let (x, y) = (hosted.at.x.get(), hosted.at.y.get());
        let (low, high) = ([x, y], [add(x, wide)?, add(y, deep)?]);
        let ([low_along, low_across], [high_along, high_across]) =
            (self.to_frame(low)?, self.to_frame(high)?);
        let mut frame = [0_i64; 2];
        if let Some(slot) = frame.get_mut(self.frame.along) {
            *slot = low_along.min(high_along);
        }
        if let Some(slot) = frame.get_mut(self.across_axis()) {
            *slot = if plain {
                0
            } else {
                low_across.min(high_across)
            };
        }
        let [first, second] = frame;
        Ok(Hosted {
            key: hosted.key,
            recipe: hosted.recipe,
            at: P3::new(first, second, hosted.at.z.get()).map_err(|_| super::too_big())?,
        })
    }

    /// A placed family hosted in the wall, its opening placed in the frame: the outline its
    /// recipe declares at its type's values ([`families::opening_of`]), along the wall from where
    /// its origin is, the way its turn takes its x, and up from its origin's height. Its origin
    /// must lie within the wall's thickness, and its x along the wall.
    fn family<'a>(
        &self,
        hosted: &Hosted<'a>,
        families: &dyn FamilySource,
        units: Units,
    ) -> Result<Placed<'a>, GeometryError> {
        let key = hosted.key;
        let named = |e: GeometryError| fault(&e.code, format!("family {key}: {}", e.message));
        let refused = |code: &str, why: &str| fault(code, format!("family {key}: {why}"));
        let (instance, span) = families::opening_of(families, hosted.recipe).map_err(named)?;
        let [wx, wy] = instance.turn.plan([1, 0]).unwrap_or_default();
        let [ux, uy] = self.unit;
        // +1 when its x runs the way the wall does, -1 when against it, 0 when across it.
        let way = add(times(wx, ux)?, times(wy, uy)?)?;
        if way == 0 {
            return Err(refused(
                "OpeningAcrossWall",
                "it is turned across its wall's axis",
            ));
        }
        let [along, across] = self.to_frame([hosted.at.x.get(), hosted.at.y.get()])?;
        let thickness = self.frame.thickness;
        if across <= 0 || across >= thickness {
            return Err(refused(
                "OpeningNotInWall",
                "its origin is not within the wall's thickness",
            ));
        }
        off_its_wall(&self.frame, along).map_err(|why| refused("OpeningNotInWall", why))?;
        let steps = |length: construct_params::Length| units.from_q0(length.steps()).map_err(named);
        let (x0, x1) = (
            add(along, times(way, steps(span.x[0])?)?)?,
            add(along, times(way, steps(span.x[1])?)?)?,
        );
        let z = hosted.at.z.get();
        Ok(Placed {
            key,
            noun: "family",
            op: op_id(hosted.recipe)?,
            span: Span {
                start: x0.min(x1),
                end: x0.max(x1),
                foot: add(z, steps(span.z[0])?)?,
                head: add(z, steps(span.z[1])?)?,
            },
        })
    }

    /// A placed family that hangs against the wall's face, checked to lie along the wall: the
    /// boxes of its solids, turned as it stands, from where its origin is, must not cross the
    /// wall's ends. It cuts nothing, so nothing else is asked of it.
    fn along_the_wall(
        &self,
        hosted: &Hosted<'_>,
        families: &dyn FamilySource,
        units: Units,
    ) -> Result<(), GeometryError> {
        let a = self.frame.along;
        let sign = self.unit.get(a).copied().unwrap_or(1);
        let origin = self.to_frame([hosted.at.x.get(), hosted.at.y.get()])?;
        let along = origin.first().copied().unwrap_or_default();
        self.lie_along(hosted, families, units, (a, sign), along)
    }

    /// Whether the family `hosted`, its origin `along` the wall from its start, lies along it:
    /// each box of its solids reaches along `axis` of its own frame, which runs `sign` times the
    /// way the wall does, and no box may cross either end of the wall. Used by a wall along an
    /// axis ([`Self::along_the_wall`]) and a wall at an angle (its seat gives the way).
    fn lie_along(
        &self,
        hosted: &Hosted<'_>,
        families: &dyn FamilySource,
        units: Units,
        (axis, sign): (usize, i64),
        along: i64,
    ) -> Result<(), GeometryError> {
        let key = hosted.key;
        let named = |e: GeometryError| fault(&e.code, format!("family {key}: {}", e.message));
        let instance = families::Instance::of(hosted.recipe).map_err(named)?;
        let resolved = families::resolve(families, &instance).map_err(named)?;
        let boxes = construct_families::extents(
            &resolved.recipe,
            &resolved.values,
            construct_families::Limits::DEFAULT,
            instance.turn,
        )
        .map_err(|e| named(families::evaluation_refused(&resolved.recipe, &e)))?;
        let (mut low, mut high) = (i64::MAX, i64::MIN);
        for b in &boxes {
            for edge in [b.low.get(axis), b.high.get(axis)].into_iter().flatten() {
                let at = units.from_q0(edge.steps()).map_err(named)?;
                let reach = times(at, sign)?;
                low = low.min(reach);
                high = high.max(reach);
            }
        }
        let (start, end) = (add(along, low)?, add(along, high)?);
        if start < 0 || self.frame.length.against(end) == std::cmp::Ordering::Greater {
            return Err(fault(
                "OpeningPastEnd",
                format!("family {key}: it crosses the wall's end"),
            ));
        }
        Ok(())
    }

    /// How far along the wall the plan points `outer` reach, least and most, in the frame; none
    /// for no points.
    fn along_extent(&self, outer: &[P3]) -> Result<Option<[i64; 2]>, GeometryError> {
        let mut extent: Option<[i64; 2]> = None;
        for p in outer {
            let [a, _] = self.to_frame([p.x.get(), p.y.get()])?;
            extent = Some(match extent {
                None => [a, a],
                Some([lo, hi]) => [lo.min(a), hi.max(a)],
            });
        }
        Ok(extent)
    }

    /// A cut's cutter in plan, as the engine is asked for it: its corners at its foot, and the
    /// vector up to its head.
    fn cutter(&self, cut: &Cut) -> Result<(Profile, [i64; 3]), GeometryError> {
        let (lo, hi) = cut.frame_box();
        self.frame_solid(lo, hi)
    }

    /// A box of the wall's frame, its lowest and highest corners as a cut's frame box holds them,
    /// as the engine is asked for it: its corners at its foot, and the vector up to its head.
    fn frame_solid(
        &self,
        lo: [i64; 3],
        hi: [i64; 3],
    ) -> Result<(Profile, [i64; 3]), GeometryError> {
        let pick = |v: [i64; 3], i: usize| v.get(i).copied().unwrap_or_default();
        let (along, across) = (self.frame.along, self.across_axis());
        let (a0, a1) = (pick(lo, along), pick(hi, along));
        let (c0, c1) = (pick(lo, across), pick(hi, across));
        let (z0, z1) = (pick(lo, 2), pick(hi, 2));
        let mut outer = Vec::with_capacity(4);
        for corner in [[a0, c0], [a1, c0], [a1, c1], [a0, c1]] {
            outer.push(point(self.to_plan(corner)?, z0)?);
        }
        let up = z1.checked_sub(z0).ok_or_else(super::too_big)?;
        Ok((
            Profile {
                outer,
                holes: Vec::new(),
            },
            [0, 0, up],
        ))
    }
}

/// Whether a placed family's origin, `along` its wall from the wall's start in the wall's `frame`,
/// is on the wall: from its start to its end, either included. Its opening may reach past an end
/// (the part outside is simply outside the wall), but the point it is placed by stands on its
/// wall, or it is not hosted there.
///
/// # Errors
///
/// The words of the refusal, for a point before the wall's start or past its end.
fn off_its_wall(frame: &Frame, along: i64) -> Result<(), &'static str> {
    if along < 0 || frame.length.against(along) == std::cmp::Ordering::Greater {
        return Err("its point is past the wall's end, off the wall that hosts it");
    }
    Ok(())
}

/// The cuts the doors and placed families `hosted` make in `wall`, with the frame they were asked
/// in; none when nothing is hosted. A family's recipe comes from `families`.
fn cuts(
    wall: &Layered,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<Option<(WallFrame, Vec<Cut>)>, GeometryError> {
    if hosted.is_empty() {
        return Ok(None);
    }
    let Some(axis) = wall.plan.axis() else {
        return seated_cuts(wall, hosted, units, band, families).map(Some);
    };
    let frame = WallFrame::of(wall, axis, units)?;
    // A family that hangs against the wall's face cuts nothing: it only has to lie along the wall.
    let (faced, cutting): (Vec<&Hosted<'_>>, Vec<&Hosted<'_>>) = hosted.iter().partition(|h| {
        families::is_instance(h.recipe) && families::sits_on_face(families, h.recipe)
    });
    for h in faced {
        frame.along_the_wall(h, families, units)?;
    }
    let (placed, doors): (Vec<&Hosted<'_>>, Vec<&Hosted<'_>>) = cutting
        .into_iter()
        .partition(|h| families::is_instance(h.recipe));
    if placed.is_empty() && doors.is_empty() {
        return Ok(None);
    }
    let framed = doors
        .into_iter()
        .map(|h| frame.door(h, units))
        .collect::<Result<Vec<_>, _>>()?;
    let placed = placed
        .into_iter()
        .map(|h| frame.family(h, families, units))
        .collect::<Result<Vec<_>, _>>()?;
    let cuts = opening::plan_in(frame.frame, &framed, &placed, units, band)?;
    Ok(Some((frame, cuts)))
}

/// An element hosted in a wall at an angle, read from its seat: its recipe as stored, the frame
/// point its seat puts its origin at (along the wall's line from its start and to its left, in
/// the engine's steps) and which way its own x runs along the line (1 with it, -1 against it).
struct InFrame {
    recipe: construct_model::geometry::Recipe,
    origin: [i64; 2],
    sign: i64,
}

/// What `hosted`, in the wall at an angle `wall`, is seated as ([`InFrame`]).
///
/// # Errors
///
/// `NotSeated` for an element with no seat; `SeatMismatch` for one seated for another wall (its
/// way is not this wall's line or its opposite, or its base and placement are not this wall's
/// start); `BadSeat` for a seat that does not read.
fn in_frame(wall: &Layered, hosted: &Hosted<'_>, units: Units) -> Result<InFrame, GeometryError> {
    let who = if families::is_instance(hosted.recipe) {
        format!("family {}", hosted.key)
    } else {
        opening::who(hosted.recipe, hosted.key)
    };
    let named = |e: GeometryError| fault(&e.code, format!("{who}: {}", e.message));
    let (recipe, seat) = seating::unseated(hosted.recipe).map_err(named)?;
    let seat = seat.ok_or_else(|| {
        fault(
            "NotSeated",
            format!(
                "{who}: it is not seated in its wall, which runs at an angle; an element is placed \
                 in such a wall by its offsets along it and up it (hosted.move gives them)"
            ),
        )
    })?;
    let mismatch = || {
        fault(
            "SeatMismatch",
            format!("{who}: it is seated for another wall than the one it is built in"),
        )
    };
    let d = wall.plan.direction();
    let back = [d[0].checked_neg(), d[1].checked_neg()];
    let sign = if seat.way() == d {
        1
    } else if [Some(seat.way()[0]), Some(seat.way()[1])] == back {
        -1
    } else {
        return Err(mismatch());
    };
    // Its base and its placement make the wall's start: it was seated in this wall where it is.
    let per = construct_params::Length::STEPS_PER_MM;
    let placed = [hosted.at.x.get(), hosted.at.y.get()].map(|steps| {
        units
            .millimetres(steps)
            .ok()
            .and_then(|mm| mm.checked_mul(per))
    });
    let start = wall.plan.start();
    for ((base, placed), start) in seat.base().into_iter().zip(placed).zip(start) {
        if placed.and_then(|p| base.checked_add(p)) != Some(start) {
            return Err(mismatch());
        }
    }
    let [a, s] = seat.at();
    let origin = [
        units.from_q0(a.checked_mul(sign).ok_or_else(super::too_big)?)?,
        units.from_q0(s.checked_mul(sign).ok_or_else(super::too_big)?)?,
    ];
    Ok(InFrame {
        recipe,
        origin,
        sign,
    })
}

/// The cuts the elements `hosted` make in `wall`, a wall at an angle, with its frame: each read
/// from its seat ([`in_frame`]) into the frame (along in the first place, across in the second,
/// up), its recipe as stored, and the openings' rules asked there.
fn seated_cuts(
    wall: &Layered,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<(WallFrame, Vec<Cut>), GeometryError> {
    let frame = WallFrame::at_angle(wall, units)?;
    let seated = hosted
        .iter()
        .map(|h| in_frame(wall, h, units))
        .collect::<Result<Vec<_>, _>>()?;
    // Across the wall from its exterior face toward its interior, of a point `left` of its line.
    let across = |left: i64| {
        frame
            .exterior
            .checked_add(left)
            .and_then(|c| c.checked_mul(frame.inward))
            .ok_or_else(super::too_big)
    };
    let mut framed = Vec::new();
    let mut placed = Vec::new();
    for (h, seat) in hosted.iter().zip(&seated) {
        let [along, left] = seat.origin;
        let z = h.at.z.get();
        if families::is_instance(h.recipe) && families::sits_on_face(families, &seat.recipe) {
            // Hung against the wall's face: it cuts nothing, it only lies along the wall.
            let on = Hosted {
                key: h.key,
                recipe: &seat.recipe,
                at: h.at,
            };
            frame.lie_along(&on, families, units, (0, seat.sign), along)?;
            continue;
        }
        if families::is_instance(h.recipe) {
            let key = h.key;
            let named = |e: GeometryError| fault(&e.code, format!("family {key}: {}", e.message));
            let (_, span) = families::opening_of(families, h.recipe).map_err(named)?;
            if across(left)? <= 0 || across(left)? >= frame.frame.thickness {
                return Err(fault(
                    "OpeningNotInWall",
                    format!("family {key}: its origin is not within the wall's thickness"),
                ));
            }
            off_its_wall(&frame.frame, along)
                .map_err(|why| fault("OpeningNotInWall", format!("family {key}: {why}")))?;
            let steps =
                |length: construct_params::Length| units.from_q0(length.steps()).map_err(named);
            let at = |x: construct_params::Length| -> Result<i64, GeometryError> {
                along
                    .checked_add(
                        steps(x)?
                            .checked_mul(seat.sign)
                            .ok_or_else(super::too_big)?,
                    )
                    .ok_or_else(super::too_big)
            };
            let (x0, x1) = (at(span.x[0])?, at(span.x[1])?);
            placed.push(Placed {
                key,
                noun: "family",
                op: op_id(&seat.recipe)?,
                span: Span {
                    start: x0.min(x1),
                    end: x0.max(x1),
                    foot: z
                        .checked_add(steps(span.z[0])?)
                        .ok_or_else(super::too_big)?,
                    head: z
                        .checked_add(steps(span.z[1])?)
                        .ok_or_else(super::too_big)?,
                },
            });
            continue;
        }
        if seat.sign != 1 {
            return Err(fault(
                "SeatMismatch",
                format!(
                    "{}: a box is seated the way its wall runs",
                    opening::who(h.recipe, h.key)
                ),
            ));
        }
        // A door's box reaches across from its seat's origin by its thickness; a plain opening
        // goes through the whole wall, so only its place along it is read.
        let side = if seat.recipe.op == PLAIN_OP {
            0
        } else {
            let deep = Extrusion::door(&seat.recipe.args)
                .ok()
                .map(|door| door.long_and_across().1)
                .map_or(Ok(0), |mm| units.steps(mm))?;
            let far = left.checked_add(deep).ok_or_else(super::too_big)?;
            across(left)?.min(across(far)?)
        };
        framed.push(Hosted {
            key: h.key,
            recipe: &seat.recipe,
            at: P3::new(along, side, z).map_err(|_| super::too_big())?,
        });
    }
    let cuts = opening::plan_in(frame.frame, &framed, &placed, units, band)?;
    Ok((frame, cuts))
}

/// A cut's jambs on a wall's two finish faces: `[[start on the exterior, start on the interior],
/// [end on the exterior, end on the interior]]`.
pub(super) type Jambs = [[[i64; 2]; 2]; 2];

/// For a curved wall's builder ([`super::arc_wall`]): the cuts `hosted` make in `wall`, the
/// straight wall at an angle a hosted element's frame is, asked by the same rules as
/// [`seated_cuts`]; and each cut's jambs as plan points on the wall's two finish faces, in the
/// engine's steps: `[[start on the exterior, start on the interior], [end on the exterior, end on
/// the interior]]`, each rounded once.
///
/// # Errors
///
/// As [`seated_cuts`].
pub(super) fn cuts_in_frame(
    wall: &Layered,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<Vec<(Cut, Jambs)>, GeometryError> {
    let (frame, cuts) = seated_cuts(wall, hosted, units, band, families)?;
    let line = frame.line.as_ref().ok_or_else(|| {
        fault(
            "NotAtAnAngle",
            "a hosted element's frame runs along an axis",
        )
    })?;
    let (exterior, interior) = wall.outer();
    let left = |offset: i64| -> Result<i64, GeometryError> {
        units
            .from_q0(offset)?
            .checked_neg()
            .ok_or_else(super::too_big)
    };
    let (ext, int) = (left(exterior)?, left(interior)?);
    let at = |a: i64, s: i64| line.plan([a, s]).ok_or_else(super::too_big);
    cuts.into_iter()
        .map(|cut| {
            let span = cut.span();
            let jambs = [
                [at(span.start, ext)?, at(span.start, int)?],
                [at(span.end, ext)?, at(span.end, int)?],
            ];
            Ok((cut, jambs))
        })
        .collect()
}

/// Whether the doors `hosted` fit in `wall` by the openings' rules, asked without the engine.
///
/// # Errors
///
/// The openings' refusals, each naming the door and why; for a wall at an angle, [`in_frame`]'s.
pub(super) fn fits(
    wall: &Layered,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<(), GeometryError> {
    cuts(wall, hosted, units, band, families).map(|_| ())
}

/// Where each opening the doors and placed families `hosted` make lies in `wall`, in plan and up
/// the wall, in the building's grid steps ([`Opened`]), asked without the engine and by the same
/// rules ([`cuts`]); none when nothing is hosted. Plan numbers are relative to the wall's
/// placement, as its line is.
///
/// # Errors
///
/// The openings' refusals, each naming the door and why; `NotAHost` for a wall at an angle.
pub(super) fn opened(
    wall: &Layered,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<Vec<Opened>, GeometryError> {
    let Some((frame, cuts)) = cuts(wall, hosted, units, band, families)? else {
        return Ok(Vec::new());
    };
    let axis = frame.frame.along;
    let sign = frame.unit.get(axis).copied().unwrap_or(1);
    let origin = frame.start.get(axis).copied().unwrap_or_default();
    cuts.iter()
        .map(|cut| {
            let ([from, to], [foot, head]) = cut.stretch();
            // The line's unit vector along the axis is +1 or -1: along grows toward the wall's end,
            // which is the lower plan number when the wall runs the negative way.
            let at = |along: i64| add(origin, times(sign, along)?);
            let (a, b) = (at(from)?, at(to)?);
            let [own_from, own_to] = cut.run();
            let (c, d) = (at(own_from)?, at(own_to)?);
            Ok(Opened {
                key: cut.key().to_owned(),
                noun: cut.noun(),
                axis,
                low: units.to_q0(a.min(b), false)?,
                high: units.to_q0(a.max(b), true)?,
                foot: units.to_q0(foot, false)?,
                head: units.to_q0(head, true)?,
                reach: [units.to_q0(c.min(d), false)?, units.to_q0(c.max(d), true)?],
            })
        })
        .collect()
}

/// The engine's mesh in whole millimetres, each coordinate the nearest millimetre, and whether
/// any was rounded; the lowest and highest grid steps it reaches widen `extent`.
pub(super) fn millimetres(
    mesh: &DisplayMesh,
    units: Units,
    extent: &mut Extent,
) -> Result<(Mesh, bool), GeometryError> {
    let mut positions = Vec::with_capacity(mesh.positions.len().saturating_mul(3));
    let mut rounded = false;
    for point in &mesh.positions {
        let mut steps = [0_i64; 3];
        for (slot, &c) in steps.iter_mut().zip(point) {
            *slot = Units::whole_steps(c)?;
        }
        for &s in &steps {
            let (mm, exact) = units.nearest_mm(s);
            rounded |= !exact;
            positions.push(mm);
        }
        *extent = Some(match *extent {
            None => (steps, steps),
            Some((mut lo, mut hi)) => {
                for ((l, h), &s) in lo.iter_mut().zip(hi.iter_mut()).zip(&steps) {
                    *l = (*l).min(s);
                    *h = (*h).max(s);
                }
                (lo, hi)
            }
        });
    }
    let count = mesh.positions.len();
    let mut indices = Vec::with_capacity(mesh.triangles.len().saturating_mul(3));
    for &index in mesh.triangles.iter().flatten() {
        if !usize::try_from(index).is_ok_and(|i| i < count) {
            return Err(fault("EngineRefused", "mesh: a triangle past its points"));
        }
        indices.push(index);
    }
    Ok((Mesh { positions, indices }, rounded))
}

/// A count of a mesh's items, of three numbers each, as a display's triangle numbers are.
fn thirds(len: usize) -> Result<u32, GeometryError> {
    u32::try_from(len.checked_div(3).unwrap_or(0))
        .map_err(|_| fault("TooBig", "a mesh with too many points or triangles"))
}

/// Puts `part` after what `into` holds, its points after `into`'s and its triangles numbered so,
/// and gives its first triangle and how many it has.
pub(super) fn append(into: &mut Mesh, part: &Mesh) -> Result<[u32; 2], GeometryError> {
    let base = thirds(into.positions.len())?;
    let first = thirds(into.indices.len())?;
    into.positions.extend_from_slice(&part.positions);
    for &i in &part.indices {
        into.indices.push(
            i.checked_add(base)
                .ok_or_else(|| fault("TooBig", "a mesh with too many points"))?,
        );
    }
    Ok([first, thirds(part.indices.len())?])
}

/// The plan outline of a polygon whose corners are in the building grid's steps, in whole
/// millimetres, each corner the nearest millimetre.
fn outline(corners: &[[i64; 2]], units: Units) -> Result<Vec<[i64; 2]>, GeometryError> {
    let mut out = Vec::with_capacity(corners.len());
    for &[x, y] in corners {
        let (x, _) = units.nearest_mm(units.from_q0(x)?);
        let (y, _) = units.nearest_mm(units.from_q0(y)?);
        out.push([x, y]);
    }
    Ok(out)
}

/// The wall's own names and those of each opening's faces within its layers, by name.
fn names_of(
    op: OpId,
    wall: &Layered,
    cut_list: &[Cut],
    units: Units,
    band: i64,
) -> Result<Vec<FaceName>, GeometryError> {
    let mut names = own_names(op, wall)?;
    let spans = layer_spans(
        wall.extension,
        &wall.layers,
        units.from_q0(wall.height)?,
        units,
    )?;
    for cut in cut_list {
        names.extend(cut.names_within(op, &spans, band)?);
    }
    names.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(names)
}

/// The lines the plan strokes of the wall's outline where its joints leave some out (piece A259);
/// none where it strokes the outline whole.
fn outline_lines(wall: &Layered, units: Units) -> Result<Vec<[[i64; 2]; 2]>, GeometryError> {
    match wall.joined.as_ref().and_then(|j| j.lines.as_ref()) {
        Some(lines) => strokes(&lines.outline, units),
        None => Ok(Vec::new()),
    }
}

/// `listed` strokes (grid steps of the wall's frame) as the plan draws them, each point the
/// nearest whole millimetre, as [`outline`]'s corners.
fn strokes(
    listed: &[crate::wall_plan::Stroke],
    units: Units,
) -> Result<Vec<[[i64; 2]; 2]>, GeometryError> {
    listed
        .iter()
        .map(|s| {
            Ok(match outline(s, units)?.as_slice() {
                &[a, b] => [a, b],
                _ => return Err(fault("BadJoins", "a stroke is two points".to_owned())),
            })
        })
        .collect()
}

/// An empty mesh.
pub(super) fn empty() -> Mesh {
    Mesh {
        positions: Vec::new(),
        indices: Vec::new(),
    }
}

/// The plan pieces of layer `at`'s solids of `wall`, in the building grid's steps: its solids'
/// joined pieces when the wall's joints are made (plain butts, piece A259), else its strip.
fn pieces_of(
    wall: &Layered,
    at: usize,
    layer: &Strip,
) -> Result<Vec<Vec<[i64; 2]>>, GeometryError> {
    if let Some(joints) = &wall.joined {
        return joints
            .solids()
            .layers
            .get(at)
            .cloned()
            .ok_or_else(|| fault("BadJoins", format!("layer {at} has no joined pieces")));
    }
    if wall.slant != 0 {
        // A slanted wall's layer at its base, joined with none: its faces widened across by
        // 1/cos(angle) from the location line, which stays put (read from the other program's
        // 2027, 12 Dec 2026). Joined, its joints are made where its faces stand (piece A254).
        let (exterior, interior) = (wall.widened(layer.exterior)?, wall.widened(layer.interior)?);
        let (corners, _) = wall.plan.strip(exterior, interior)?;
        return Ok(vec![corners.to_vec()]);
    }
    let (corners, _) = wall.plan.strip(layer.exterior, layer.interior)?;
    Ok(vec![corners.to_vec()])
}

/// How a wall's layers rise, in the building grid's steps: straight up its height, or for a
/// slanted wall (job 28.32) along its lean as well, toward its interior for a positive angle:
/// height x tan(angle) across, read from the other program's 2027 (12 Dec 2026: 3000 high at 10
/// degrees leans 529.0).
fn rise(wall: &Layered, units: Units) -> Result<[i64; 3], GeometryError> {
    let [x, y] = wall.lean()?;
    Ok([
        units.from_q0(x)?,
        units.from_q0(y)?,
        units.from_q0(wall.height)?,
    ])
}

/// The low and high corners in plan of a polygon of grid points.
fn plan_box(points: &[P3]) -> Option<([i64; 2], [i64; 2])> {
    let mut points = points.iter().map(|p| [p.x.get(), p.y.get()]);
    let first = points.next()?;
    Some(points.fold((first, first), |(lo, hi), [x, y]| {
        ([lo[0].min(x), lo[1].min(y)], [hi[0].max(x), hi[1].max(y)])
    }))
}

/// Whether two plan boxes share an area.
fn overlap(a: Option<([i64; 2], [i64; 2])>, b: Option<([i64; 2], [i64; 2])>) -> bool {
    let (Some((alo, ahi)), Some((blo, bhi))) = (a, b) else {
        return false;
    };
    alo[0] < bhi[0] && blo[0] < ahi[0] && alo[1] < bhi[1] && blo[1] < ahi[1]
}

/// An opening's cutter as the engine made it, with its plan box and its box in the wall's frame.
struct Cutter<'c, S> {
    cut: &'c Cut,
    solid: S,
    reach: Option<([i64; 2], [i64; 2])>,
    /// The planes and names of the faces the opening makes in a layer, for a drawing to find a cut
    /// edge's face by; empty for a build, which names them in [`Cut::names`] alone.
    faces: Vec<super::NamedFace>,
    /// Its lowest and highest corners in the wall's frame, as a cut's frame box holds them.
    frame_box: ([i64; 3], [i64; 3]),
}

/// What a piece of a layer is cut in: its wall's frame and the band, and whether the wall is
/// joined to others, so its pieces may end short of or past the wall's ends.
#[derive(Clone, Copy)]
struct Fit<'a> {
    frame: &'a WallFrame,
    band: i64,
    joined: bool,
    /// How far a cutter reaches past a face it must not lie on, in steps ([`opening::PAST_MM`]).
    past: i64,
}

impl<'a> Fit<'a> {
    /// What the pieces of `wall`, its openings asked in `frame`, are cut in; none without a frame.
    fn of(
        frame: Option<&'a WallFrame>,
        wall: &Layered,
        band: i64,
        units: Units,
    ) -> Result<Option<Fit<'a>>, GeometryError> {
        let Some(frame) = frame else {
            return Ok(None);
        };
        Ok(Some(Fit {
            frame,
            band,
            joined: wall.joined.is_some(),
            past: units.steps(opening::PAST_MM)?,
        }))
    }
}

/// One piece of a layer on the engine: its extrusion's mesh, and its mesh less every opening
/// whose cutter reaches it, when one does (empty when they take all of it). A cutter that runs the
/// piece's whole height, or its whole length, may part it: each piece it leaves is kept and cut
/// by the cutters after it (`super::subtract_all`). In a joined wall a cutter whose jamb lies on
/// or within the band of the piece's own end, where the joint ended it, is made again for this
/// piece with that jamb put past the end, so no face of a cutter lies on or near a face of the
/// piece.
fn piece<E: Engine>(
    engine: &mut E,
    whole: Whole<'_>,
    cutters: &[&Cutter<'_, E::Solid>],
    fit: Option<Fit<'_>>,
) -> Result<(DisplayMesh, Option<DisplayMesh>), GeometryError> {
    let (profile, _, _, _) = whole;
    let solids = uncut(engine, whole)?;
    let plain = match solids.as_slice() {
        [one] => engine.mesh(one).map_err(from_engine)?,
        many => super::mesh_all(engine, many)?,
    };
    let reach = plan_box(&profile.outer);
    let mine: Vec<&Cutter<'_, E::Solid>> = cutters
        .iter()
        .copied()
        .filter(|c| overlap(c.reach, reach))
        .collect();
    if mine.is_empty() {
        return Ok((plain, None));
    }
    let (low, height) = rise_of(whole);
    let extent = match fit {
        Some(fit) => fit.frame.along_extent(&profile.outer)?,
        None => None,
    };
    let along = fit.map_or(0, |f| f.frame.frame.along);
    let pick = |v: [i64; 3], i: usize| v.get(i).copied().unwrap_or_default();
    // Each cutter's box for this piece, and whether it may part the piece.
    let mut boxes = Vec::with_capacity(mine.len());
    for cutter in &mine {
        let (mut lo, mut hi) = cutter.frame_box;
        let mut own = false;
        if let (Some(fit), Some([p0, p1])) = (fit.filter(|f| f.joined), extent) {
            let past = fit.past;
            let on = |a: i64, p: i64| {
                i128::from(a).abs_diff(i128::from(p)) <= u128::from(fit.band.unsigned_abs())
            };
            if cutter.cut.reach().start() && on(pick(lo, along), p0) {
                lo = with(lo, along, p0.checked_sub(past).ok_or_else(super::too_big)?);
                own = true;
            }
            if cutter.cut.reach().end() && on(pick(hi, along), p1) {
                hi = with(hi, along, p1.checked_add(past).ok_or_else(super::too_big)?);
                own = true;
            }
        }
        let through = pick(lo, 2) <= low && pick(hi, 2) >= height;
        let spans = extent.is_some_and(|[p0, p1]| pick(lo, along) <= p0 && pick(hi, along) >= p1);
        boxes.push((own.then_some((lo, hi)), through || spans));
    }
    let mut made = Vec::with_capacity(boxes.len());
    for (cutter, (own, _)) in mine.iter().zip(&boxes) {
        made.push(match (own, fit) {
            (Some((lo, hi)), Some(fit)) => {
                let named = |e: EngineError| cutter.cut.engine_error(from_engine(e));
                let (tool, up) = fit.frame.frame_solid(*lo, *hi)?;
                Some(engine.extrude(&tool, up).map_err(named)?)
            }
            _ => None,
        });
    }
    let tools: Vec<(&Cut, &E::Solid, bool)> = mine
        .iter()
        .zip(&made)
        .zip(&boxes)
        .map(|((cutter, own), (_, parts))| {
            (cutter.cut, own.as_ref().unwrap_or(&cutter.solid), *parts)
        })
        .collect();
    let mut left = Vec::new();
    for solid in solids {
        left.extend(super::subtract_all(engine, solid, &tools)?);
    }
    Ok((plain, Some(super::mesh_all(engine, &left)?)))
}

/// A piece of a layer before its openings: its whole profile (where it stands in plan, at the
/// wall's base), how far it rises from there, and, where the wall is attached, its parts in the
/// engine's steps (construct-walls' `parts`; none when it is built whole).
type Whole<'p> = (&'p Profile, [i64; 3], &'p [construct_walls::Part], Top<'p>);

/// A piece's corners at its top where it does not rise straight up (a slanted wall's, or one
/// joined with a slanted wall, job 28.32), in the engine's steps, and how far rounding may move a
/// side off one plane ([`slanted::between`]); `None` for a piece that rises straight up.
type Top<'p> = Option<(&'p [P3], i64)>;

/// A part of an attached wall as the engine is asked for it: a prism (its corners at its base and
/// the vector up to its top) where its base and its top are each one height, else its faces
/// ([`sloped`]).
enum Stock {
    Prism(Vec<P3>, [i64; 3]),
    Faces(Vec<Facet>),
}

/// What the engine is asked for `part` (in the engine's steps).
fn stock(part: &construct_walls::Part) -> Result<Stock, GeometryError> {
    if let (Height::Flat(base), Height::Flat(top)) = (part.base, part.top) {
        let outer = part
            .corners
            .iter()
            .map(|&xy| point(xy, base))
            .collect::<Result<Vec<P3>, _>>()?;
        let rise = top.checked_sub(base).ok_or_else(super::too_big)?;
        return Ok(Stock::Prism(outer, [0, 0, rise]));
    }
    Ok(Stock::Faces(sloped::facets(part)?))
}

/// The solid of one part of an attached wall's piece.
fn part_solid<E: Engine>(
    engine: &mut E,
    part: &construct_walls::Part,
) -> Result<E::Solid, GeometryError> {
    match stock(part)? {
        Stock::Prism(outer, by) => engine.extrude(
            &Profile {
                outer,
                holes: Vec::new(),
            },
            by,
        ),
        Stock::Faces(faces) => engine.polyhedron(&faces),
    }
    .map_err(from_engine)
}

/// The piece's solids before its openings: its profile risen, or its parts united in their groups
/// (construct-walls' `groups`: one solid unless parts that share no side part it).
fn uncut<E: Engine>(
    engine: &mut E,
    (profile, by, parts, top): Whole<'_>,
) -> Result<Vec<E::Solid>, GeometryError> {
    if let Some((high, tol)) = top {
        return Ok(vec![
            engine
                .polyhedron(&slanted::between(&profile.outer, high, tol)?)
                .map_err(from_engine)?,
        ]);
    }
    if parts.is_empty() {
        return Ok(vec![engine.extrude(profile, by).map_err(from_engine)?]);
    }
    let mut solids = Vec::new();
    for group in construct_walls::groups(parts) {
        let mut made: Option<E::Solid> = None;
        for k in group {
            let part = parts
                .get(k)
                .ok_or_else(|| fault("BadAttached", "a group names a part the piece lacks"))?;
            let solid = part_solid(engine, part)?;
            made = Some(match made {
                None => solid,
                Some(so_far) => engine.unite(&so_far, &solid).map_err(from_engine)?,
            });
        }
        solids.extend(made);
    }
    Ok(solids)
}

/// The lowest base and the highest top of a piece, in steps from the wall's base: a sloped part's
/// at its corners, where a plane is lowest and highest over it.
fn rise_of((_, by, parts, _): Whole<'_>) -> (i64, i64) {
    let [_, _, height] = by;
    if parts.is_empty() {
        return (0, height);
    }
    let low = parts
        .iter()
        .filter_map(construct_walls::Part::bases)
        .flatten()
        .min()
        .unwrap_or(0);
    let high = parts
        .iter()
        .filter_map(construct_walls::Part::tops)
        .flatten()
        .max()
        .unwrap_or(height);
    (low, high)
}

/// An attached wall's reaches in the engine's steps: its tops' and its bases'.
fn attached_in_steps(
    attached: &crate::wall_plan::Attachments,
    units: Units,
) -> Result<(Vec<construct_walls::Reach>, Vec<construct_walls::Reach>), GeometryError> {
    let ring = |corners: &[[i64; 2]]| -> Result<Vec<[i64; 2]>, GeometryError> {
        corners
            .iter()
            .map(|&[x, y]| Ok([units.from_q0(x)?, units.from_q0(y)?]))
            .collect()
    };
    let each =
        |reaches: &[construct_walls::Reach]| -> Result<Vec<construct_walls::Reach>, GeometryError> {
            reaches
                .iter()
                .map(|reach| {
                    Ok(construct_walls::Reach {
                        outer: ring(&reach.outer)?,
                        holes: reach
                            .holes
                            .iter()
                            .map(|hole| ring(hole))
                            .collect::<Result<_, GeometryError>>()?,
                        at: reach
                            .at
                            .map(|v| units.from_q0(v).ok())
                            .ok_or_else(super::too_big)?,
                    })
                })
                .collect()
        };
    Ok((each(&attached.tops)?, each(&attached.bases)?))
}

/// Whether an attached wall stands: every piece of every layer parted by what its top and base
/// are attached to (construct-walls' `parts`) with its top above its base, or the builder's own
/// refusal (`AttachedThrough`, the other program's words). A command asks it before it attaches,
/// so a wall the command takes is one the builder builds.
///
/// # Errors
///
/// `AttachedThrough` where a part's top would be at or below its base; `BadAttached` where a
/// piece cannot be parted; a piece that cannot be read, as the builder fails on it.
pub(crate) fn attach_holds(wall: &Layered) -> Result<(), GeometryError> {
    let Some(attached) = &wall.attached else {
        return Ok(());
    };
    for (at, layer) in wall.layers.iter().enumerate() {
        if layer.thickness() == 0 {
            continue;
        }
        for corners in pieces_of(wall, at, layer)? {
            construct_walls::parts(&corners, wall.height, &attached.tops, &attached.bases)
                .map_err(attach_fault)?;
        }
    }
    Ok(())
}

/// `cutter` made again for a layer that stands from `low` to `high` up its wall (an extending
/// layer, job 28.35): from the opening's own foot, or past the layer's base where the opening
/// reaches it (within the band), to its own head, or past the layer's top where it reaches that;
/// along and across the wall as it was. `None` where that is the cutter as it is.
///
/// # Errors
///
/// The engine's, with the opening's key in front, and `TooBig` beyond the grid.
fn reclipped<'c, E: Engine>(
    engine: &mut E,
    fit: Fit<'_>,
    cutter: &Cutter<'c, E::Solid>,
    (low, high): (i64, i64),
    wall: Option<OpId>,
) -> Result<Option<Cutter<'c, E::Solid>>, GeometryError> {
    let (lo, hi) = cutter.frame_box;
    let [foot, head] = cutter.cut.rise();
    let reaches_low = foot <= low.checked_add(fit.band).ok_or_else(super::too_big)?;
    let reaches_high = head >= high.checked_sub(fit.band).ok_or_else(super::too_big)?;
    let z0 = if reaches_low {
        low.checked_sub(fit.past).ok_or_else(super::too_big)?
    } else {
        foot
    };
    let z1 = if reaches_high {
        high.checked_add(fit.past).ok_or_else(super::too_big)?
    } else {
        head
    };
    if [lo.get(2), hi.get(2)] == [Some(&z0), Some(&z1)] {
        return Ok(None);
    }
    let (lo, hi) = (with(lo, 2, z0), with(hi, 2, z1));
    let (tool, up) = fit.frame.frame_solid(lo, hi)?;
    let solid = engine
        .extrude(&tool, up)
        .map_err(|e| cutter.cut.engine_error(from_engine(e)))?;
    // For a drawing, the sill and head it now makes in the layer, named as the opening's.
    let mut faces = cutter.faces.clone();
    if let Some(wall) = wall {
        let reach = cutter.cut.reach();
        if reach.base() && !reaches_low {
            faces.push(super::NamedFace {
                plane: carrier([0, 0, 1], i128::from(foot))?,
                name: cutter.cut.named(wall, "sill")?,
            });
        }
        if reach.top() && !reaches_high {
            faces.push(super::NamedFace {
                plane: carrier(
                    [0, 0, -1],
                    i128::from(head).checked_neg().ok_or_else(super::too_big)?,
                )?,
                name: cutter.cut.named(wall, "head")?,
            });
        }
    }
    Ok(Some(Cutter {
        cut: cutter.cut,
        solid,
        reach: cutter.reach,
        faces,
        frame_box: (lo, hi),
    }))
}

/// Where each layer with a thickness of a wall `height` steps tall, extended by `extension`,
/// stands up it ([`span_of`]), but those that are gone.
///
/// # Errors
///
/// `TooBig` beyond the grid.
pub(super) fn layer_spans(
    extension: Extension,
    layers: &[Strip],
    height: i64,
    units: Units,
) -> Result<Vec<(i64, i64)>, GeometryError> {
    let mut out = Vec::new();
    for layer in layers.iter().filter(|layer| layer.thickness() > 0) {
        out.extend(span_of(extension, layer, height, units)?);
    }
    Ok(out)
}

/// Where `layer` stands up a wall `height` steps tall whose extension is `extension`, in the
/// engine's steps from the wall's base: from 0 to `height`, or an extending layer's own base and
/// top (job 28.35, [`Extension::of`]); `None` for a layer whose top comes to or below its base,
/// which is gone.
///
/// # Errors
///
/// `TooBig` beyond the grid.
pub(super) fn span_of(
    extension: Extension,
    layer: &Strip,
    height: i64,
    units: Units,
) -> Result<Option<(i64, i64)>, GeometryError> {
    let (base, top) = extension.of(layer);
    let low = units.from_q0(base)?;
    let high = height
        .checked_add(units.from_q0(top)?)
        .ok_or_else(super::too_big)?;
    Ok((high > low).then_some((low, high)))
}

/// The parts of an extending layer's piece (job 28.35): `parts` (the whole piece `steps`, from the
/// wall's base to its `height`, where nothing is attached) with each base raised `base` and each
/// top raised `top` (lowered where negative), the lifts [`Extension::of`] gives
/// the layer, in the engine's steps. A part whose top comes to or below its base at every corner
/// is gone; `Some` of none when every part is. `parts` as they were when it is lifted nowhere.
///
/// # Errors
///
/// `ExtensionThrough` for a part whose top comes to or below its base at some corners only (a
/// sloped part: not built yet), and `TooBig` beyond the grid.
fn extended(
    parts: Option<Vec<construct_walls::Part>>,
    steps: &[[i64; 2]],
    height: i64,
    (base, top): (i64, i64),
) -> Result<Option<Vec<construct_walls::Part>>, GeometryError> {
    if base == 0 && top == 0 {
        return Ok(parts);
    }
    let parts = parts.unwrap_or_else(|| {
        vec![construct_walls::Part {
            corners: steps.to_vec(),
            base: Height::Flat(0),
            top: Height::Flat(height),
        }]
    });
    let mut kept = Vec::with_capacity(parts.len());
    for part in parts {
        let moved = construct_walls::Part {
            base: part.base.raised(base).ok_or_else(super::too_big)?,
            top: part.top.raised(top).ok_or_else(super::too_big)?,
            corners: part.corners,
        };
        let (Some(bases), Some(tops)) = (moved.bases(), moved.tops()) else {
            return Err(super::too_big());
        };
        let above = tops.iter().zip(&bases).filter(|(t, b)| t > b).count();
        if above == bases.len() {
            kept.push(moved);
        } else if above > 0 {
            return Err(fault(
                "ExtensionThrough",
                "an extension distance takes this layer's top through its base over part of it \
                 only, which is not built yet",
            ));
        }
    }
    Ok(Some(kept))
}

/// One solid of a piece of a wall at an angle with openings, as it is united: its steps in order,
/// each touching what is united before it.
type Group = Vec<Step>;

/// A step of a [`Group`]: cells, united on their own first ([`cells::united`]), or the sloped
/// part above or below the cells of a sloped part ([`part_cells`]).
enum Step {
    Cells(Vec<Cell>),
    Band(construct_walls::Part),
}

/// The groups of cells as [`Cutting::cells`] gives them, each one step.
fn plain_groups(groups: Vec<Vec<Cell>>) -> Vec<Group> {
    groups
        .into_iter()
        .map(|cells| vec![Step::Cells(cells)])
        .collect()
}

/// The cells of one part of a piece of a wall at an angle with openings (in the engine's steps).
/// A part whose base and top are each one height is cut between them, as every part was
/// ([`Cutting::cells_between`]). A sloped part that no opening reaches is built whole. A sloped
/// part an opening reaches is cut between its highest base corner and its lowest top corner, and
/// the sloped parts above and below those (bands) are united with the cells they touch, the top's
/// with every group whose cells reach its foot and the base's with every one whose cells stand on
/// its head; an opening that reaches above the one or below the other is refused, in words, as not
/// built yet.
fn part_cells(
    cutting: &Cutting<'_>,
    part: &construct_walls::Part,
    cuts: &[Cut],
) -> Result<Vec<Group>, GeometryError> {
    if let (Height::Flat(base), Height::Flat(top)) = (part.base, part.top) {
        return Ok(plain_groups(cutting.cells_between(
            &part.corners,
            cuts,
            base,
            top,
        )?));
    }
    let beyond = || fault("BadAttached", "a part's corner is beyond the grid");
    let (bases, tops) = (
        part.bases().ok_or_else(beyond)?,
        part.tops().ok_or_else(beyond)?,
    );
    let extreme = |of: &[i64], low: bool| {
        if low {
            of.iter().min()
        } else {
            of.iter().max()
        }
        .copied()
        .ok_or_else(beyond)
    };
    let (lowest, base_high) = (extreme(&bases, true)?, extreme(&bases, false)?);
    let (top_low, highest) = (extreme(&tops, true)?, extreme(&tops, false)?);
    let Some((foot, head)) = cutting.openings_over(&part.corners, cuts, (lowest, highest))? else {
        return Ok(vec![vec![Step::Band(part.clone())]]);
    };
    if base_high >= top_low || foot < base_high || head > top_low {
        return Err(fault(
            "BadAttached",
            "an opening in a wall at an angle reaches up into its sloped top or down into its \
             sloped base, which is not built yet",
        ));
    }
    let above = (top_low < highest).then(|| construct_walls::Part {
        corners: part.corners.clone(),
        base: Height::Flat(top_low),
        top: part.top,
    });
    let below = (lowest < base_high).then(|| construct_walls::Part {
        corners: part.corners.clone(),
        base: part.base,
        top: Height::Flat(base_high),
    });
    let reaches = |cells: &[Cell], z: i64, head: bool| {
        cells.iter().any(|(outer, [_, _, up])| {
            outer.first().is_some_and(|p| {
                let foot = p.z.get();
                if head {
                    foot.checked_add(*up) == Some(z)
                } else {
                    foot == z
                }
            })
        })
    };
    let groups = cutting.cells_between(&part.corners, cuts, base_high, top_low)?;
    let (mut with, mut alone): (Vec<Vec<Cell>>, Vec<Vec<Cell>>) = (Vec::new(), Vec::new());
    let mut out = Vec::new();
    // The top's band, then every group whose cells reach it.
    let mut joined: Group = Vec::new();
    for group in groups {
        if above.is_some() && reaches(&group, top_low, true) {
            with.push(group);
        } else {
            alone.push(group);
        }
    }
    if let Some(above) = above {
        joined.push(Step::Band(above));
        joined.extend(with.into_iter().map(Step::Cells));
    }
    // The base's band: with the top's when a group already joined stands on it, else on its own,
    // then every other group standing on it.
    if let Some(below) = below {
        let shared = joined.iter().any(|step| match step {
            Step::Cells(cells) => reaches(cells, base_high, false),
            Step::Band(_) => false,
        });
        let (on, off): (Vec<Vec<Cell>>, Vec<Vec<Cell>>) = alone
            .into_iter()
            .partition(|group| reaches(group, base_high, false));
        alone = off;
        if shared || joined.is_empty() {
            joined.push(Step::Band(below));
            joined.extend(on.into_iter().map(Step::Cells));
        } else {
            let mut own = vec![Step::Band(below)];
            own.extend(on.into_iter().map(Step::Cells));
            out.push(own);
        }
    }
    if !joined.is_empty() {
        out.insert(0, joined);
    }
    out.extend(plain_groups(alone));
    Ok(out)
}

/// One [`Group`] united, each step's solid into what is united before it.
fn united_group<E: Engine>(engine: &mut E, group: Group) -> Result<E::Solid, GeometryError> {
    let mut made: Option<E::Solid> = None;
    for step in group {
        let solid = match step {
            Step::Cells(cells) => cells::united(engine, cells)?,
            Step::Band(part) => part_solid(engine, &part)?,
        };
        made = Some(match made {
            None => solid,
            Some(so_far) => engine.unite(&so_far, &solid).map_err(from_engine)?,
        });
    }
    made.ok_or_else(|| fault("EmptyShape", "a layer with no cell outside its openings"))
}

/// An attachment's refusal as a build failure, in construct-walls' words.
fn attach_fault(error: construct_walls::WallError) -> GeometryError {
    match error {
        construct_walls::WallError::AttachedThrough => fault("AttachedThrough", error.to_string()),
        other => fault("BadAttached", other.to_string()),
    }
}

/// What a layered wall's pieces make at both levels of detail, as they are added.
struct Levels {
    fine: Mesh,
    coarse: Mesh,
    fine_parts: Vec<Part>,
    coarse_parts: Vec<Part>,
    rounded_fine: bool,
    rounded_coarse: bool,
    /// Only the finest level's reach makes the bounds; the coarse level's is not kept.
    extent: Extent,
    coarse_extent: Extent,
}

impl Levels {
    fn new() -> Levels {
        Levels {
            fine: empty(),
            coarse: empty(),
            fine_parts: Vec::new(),
            coarse_parts: Vec::new(),
            rounded_fine: false,
            rounded_coarse: false,
            extent: None,
            coarse_extent: None,
        }
    }

    /// Adds a piece of `layer`, its plan outline `shape` in whole millimetres and, for a slanted
    /// wall's layer, its outline at its top `top` (empty for one that rises straight up).
    fn add(
        &mut self,
        layer: &Strip,
        (shape, top): (&[[i64; 2]], &[[i64; 2]]),
        (plain, cut): (DisplayMesh, Option<DisplayMesh>),
        units: Units,
    ) -> Result<(), GeometryError> {
        // A piece with no openings has the same mesh at both levels.
        let (cut_mesh, r0) = millimetres(cut.as_ref().unwrap_or(&plain), units, &mut self.extent)?;
        let (plain, r1) = millimetres(&plain, units, &mut self.coarse_extent)?;
        self.rounded_coarse |= r1;
        self.rounded_fine |= r0;
        let part = |triangles: [u32; 2]| Part {
            material: layer.material.clone(),
            function: layer.function.clone(),
            triangles,
            top: top.to_vec(),
            outline: shape.to_vec(),
        };
        self.fine_parts
            .push(part(append(&mut self.fine, &cut_mesh)?));
        self.coarse_parts
            .push(part(append(&mut self.coarse, &plain)?));
        Ok(())
    }
}

/// What the body records of one piece of `layer`: its outline, its height and its cells, every
/// group's in their order.
fn asked_layer(
    layer: &Strip,
    (outer, by, top): (&[P3], [i64; 3], &[P3]),
    cells: &[Group],
    parts: &[construct_walls::Part],
) -> Result<AskedLayer, GeometryError> {
    let mut asked_cells = Vec::new();
    for step in cells.iter().flatten() {
        match step {
            Step::Cells(cells) => asked_cells.extend(
                cells
                    .iter()
                    .map(|(corners, up)| AskedCell::risen(corners, *up)),
            ),
            Step::Band(part) => asked_cells.push(AskedCell::of(&stock(part)?)),
        }
    }
    Ok(AskedLayer {
        parts: parts
            .iter()
            .map(|part| stock(part).map(|s| AskedCell::of(&s)))
            .collect::<Result<_, _>>()?,
        function: layer.function.clone(),
        material: layer.material.clone(),
        extrude: as_steps(outer),
        by,
        top: as_steps(top),
        cells: asked_cells,
    })
}

/// One piece of a layer on the engine: with openings in a wall at an angle it is its `cells`, each
/// group united into one solid, no subtraction (none left when its openings take all of it);
/// else [`piece`].
fn cut_piece<E: Engine>(
    engine: &mut E,
    whole: Whole<'_>,
    cutters: &[&Cutter<'_, E::Solid>],
    (cells, fit): (Option<Vec<Group>>, Option<Fit<'_>>),
) -> Result<(DisplayMesh, Option<DisplayMesh>), GeometryError> {
    let Some(groups) = cells else {
        return piece(engine, whole, cutters, fit);
    };
    let plain = match uncut(engine, whole)?.as_slice() {
        [one] => engine.mesh(one).map_err(from_engine)?,
        many => super::mesh_all(engine, many)?,
    };
    let mut solids = Vec::with_capacity(groups.len());
    for group in groups {
        solids.push(united_group(engine, group)?);
    }
    let cut = super::mesh_all(engine, &solids)?;
    Ok((plain, Some(cut)))
}

/// What the body records before its layers: each cutter, and for a wall at an angle each
/// opening's place in the wall's frame.
fn asked_of(cut_list: &[Cut], tools: &[(Profile, [i64; 3])], at_an_angle: bool) -> Asked {
    Asked {
        layers: Vec::new(),
        subtract: cut_list
            .iter()
            .zip(tools)
            .map(|(cut, (tool, by))| AskedCut {
                key: cut.key().to_owned(),
                extrude: as_steps(&tool.outer),
                by: *by,
            })
            .collect(),
        openings: if at_an_angle {
            cut_list
                .iter()
                .map(|cut| {
                    let span = cut.span();
                    AskedOpening {
                        key: cut.key().to_owned(),
                        along: [span.start, span.end],
                        up: [span.foot, span.head],
                    }
                })
                .collect()
        } else {
            Vec::new()
        },
        grown: Vec::new(),
    }
}

/// How a wall's layers turn into its inserts (job 6.1): each layer's boxes to cut at each insert,
/// by the cut's index, and each turned part with the layer it belongs to, all as boxes of the
/// wall's frame (lowest and highest corners, as a cut's frame box holds them).
struct Reveal {
    /// For each layer, its boxes: the index of the cut each stands for, and its corners.
    cutters: Vec<Vec<FrameBox>>,
    /// Each turned part: its layer, and its corners.
    turns: Vec<FrameBox>,
}

/// A box of a wall's frame with the index it belongs to (a cut's, or a layer's): its lowest and
/// highest corners, as a cut's frame box holds them.
type FrameBox = (usize, [i64; 3], [i64; 3]);

/// `v` with its entry `at` set to `to`.
fn with(mut v: [i64; 3], at: usize, to: i64) -> [i64; 3] {
    if let Some(slot) = v.get_mut(at) {
        *slot = to;
    }
    v
}

/// How `wall`, framed as `frame`, turns its layers into the inserts among `cuts`; `None` when it
/// wraps nothing at inserts, or no insert is cut.
fn reveal(
    wall: &Layered,
    frame: &WallFrame,
    cuts: &[Cut],
    units: Units,
) -> Result<Option<Reveal>, GeometryError> {
    let Some(wrap) = &wall.wrap else {
        return Ok(None);
    };
    let (exterior, interior) = wrap.inserts.sides();
    if !(exterior || interior) || !cuts.iter().any(Cut::is_insert) {
        return Ok(None);
    }
    let mut layers = Vec::with_capacity(wall.layers.len());
    for (layer, &wraps) in wall.layers.iter().zip(&wrap.layers) {
        layers.push(WrapLayer {
            thickness: i64::try_from(layer.thickness()).map_err(|_| super::too_big())?,
            wraps,
            priority: layer.join_priority(),
        });
    }
    // To the wall's centre: no family here has a wall closure plane of its own.
    let at = WrapAt::Insert { closure: None };
    let Some(turned) = construct_walls::turned(&layers, wrap.core, exterior, interior, at) else {
        return Ok(None);
    };
    if !turned.turns_any() {
        return Ok(None);
    }
    let e = |steps: i64| units.from_q0(steps);
    let (along, across) = (frame.frame.along, frame.across_axis());
    let (thickness, height) = (frame.frame.thickness, frame.frame.height);
    let mut out = Reveal {
        cutters: vec![Vec::new(); wall.layers.len()],
        turns: Vec::new(),
    };
    for (at, cut) in cuts.iter().enumerate().filter(|(_, c)| c.is_insert()) {
        let (lo, hi) = cut.frame_box();
        let pick = |v: [i64; 3], i: usize| v.get(i).copied().unwrap_or_default();
        let (a0, a1, z0, z1) = (pick(lo, along), pick(hi, along), pick(lo, 2), pick(hi, 2));
        // The opening grown by `g` along the wall at both jambs; its head and sill stay where they
        // are.
        let grown = |g: i64| -> Result<(i64, i64, i64, i64), GeometryError> {
            let less = |a: i64, b: i64| a.checked_sub(b).ok_or_else(super::too_big);
            let more = |a: i64, b: i64| a.checked_add(b).ok_or_else(super::too_big);
            Ok((less(a0, g)?, more(a1, g)?, z0, z1))
        };
        let frame_box = |(b0, b1): (i64, i64), (c0, c1): (i64, i64), (h0, h1): (i64, i64)| {
            let lo = with(with(with(lo, along, b0), across, c0), 2, h0);
            let hi = with(with(with(hi, along, b1), across, c1), 2, h1);
            (lo, hi)
        };
        for (k, parts) in turned.setbacks.iter().enumerate() {
            let split = parts.len() > 1;
            for (n, part) in parts.iter().enumerate() {
                let (g0, g1, h0, h1) = grown(e(part.setback)?)?;
                // One part spans the whole wall, so its faces are never the layer's own; of two,
                // each runs from its own side's face to where the two meet.
                let (c0, c1) = match (split, n) {
                    (false, _) => (0, thickness),
                    (true, 0) => (0, e(part.to)?),
                    (true, _) => (e(part.from)?, thickness),
                };
                let (blo, bhi) = frame_box((g0, g1), (c0, c1), (h0, h1));
                if let Some(slot) = out.cutters.get_mut(k) {
                    slot.push((at, blo, bhi));
                }
            }
        }
        for turn in &turned.turns {
            let (near, far) = (e(turn.near)?, e(turn.far)?);
            let span = (e(turn.from)?, e(turn.to)?);
            let (n0, n1, _, _) = grown(near)?;
            let (f0, f1, _, _) = grown(far)?;
            // A cutter may reach past the wall's base or top to cut it cleanly; a turned part is
            // the wall's own, so it stops at them. An opening that reaches an end of the wall
            // has no jamb there, so nothing turns into it on that side.
            let (z0, z1) = (z0.max(0), z1.min(height));
            let reach = cut.reach();
            let mut parts = Vec::with_capacity(2);
            if !reach.start() {
                parts.push(frame_box((f0, n0), span, (z0, z1)));
            }
            if !reach.end() {
                parts.push(frame_box((n1, f1), span, (z0, z1)));
            }
            for (plo, phi) in parts {
                out.turns.push((turn.layer, plo, phi));
            }
        }
    }
    Ok(Some(out))
}

/// Each layer's own cutters at the inserts `reveal` sets back, made on `engine` and listed in
/// `asked`.
fn own_cutters<'c, E: Engine>(
    engine: &mut E,
    frame: &WallFrame,
    reveal: &Reveal,
    cut_list: &'c [Cut],
    asked: &mut Asked,
) -> Result<Vec<Vec<Cutter<'c, E::Solid>>>, GeometryError> {
    let mut own = Vec::with_capacity(reveal.cutters.len());
    for (layer, boxes) in reveal.cutters.iter().enumerate() {
        let mut mine = Vec::with_capacity(boxes.len());
        for &(at, lo, hi) in boxes {
            let cut = cut_list.get(at).ok_or_else(super::too_big)?;
            let (tool, up) = frame.frame_solid(lo, hi)?;
            asked.grown.push(AskedGrown {
                layer,
                key: cut.key().to_owned(),
                extrude: as_steps(&tool.outer),
                by: up,
            });
            let named = |e: EngineError| cut.engine_error(from_engine(e));
            mine.push(Cutter {
                cut,
                solid: engine.extrude(&tool, up).map_err(named)?,
                reach: plan_box(&tool.outer),
                // A build's: its faces are named in the cut's own names.
                faces: Vec::new(),
                frame_box: (lo, hi),
            });
        }
        own.push(mine);
    }
    Ok(own)
}

/// Each wrapping layer's turned parts round each insert, built on `engine`, listed in `asked` and
/// added to `levels` as pieces of their layers.
fn add_turns<E: Engine>(
    engine: &mut E,
    frame: &WallFrame,
    reveal: &Reveal,
    wall: &Layered,
    asked: &mut Asked,
    levels: &mut Levels,
    units: Units,
) -> Result<(), GeometryError> {
    for &(at, lo, hi) in &reveal.turns {
        let layer = wall.layers.get(at).ok_or_else(super::too_big)?;
        let (tool, up) = frame.frame_solid(lo, hi)?;
        asked
            .layers
            .push(asked_layer(layer, (&tool.outer, up, &[]), &[], &[])?);
        let shape: Vec<[i64; 2]> = tool
            .outer
            .iter()
            .map(|p| [units.nearest_mm(p.x.get()).0, units.nearest_mm(p.y.get()).0])
            .collect();
        let made = piece(engine, (&tool, up, &[], None), &[], None)?;
        levels.add(layer, (&shape, &[]), made, units)?;
    }
    Ok(())
}

/// How `wall`, which runs at an angle along `line` (its seat, in the engine's steps), has each
/// piece of its layers cut in cells ([`Cutting`]): every layer face with its point at the line's
/// start, the band, and the wall's height.
fn cutting<'a>(
    wall: &Layered,
    line: &'a Seat,
    band: i64,
    units: Units,
) -> Result<Cutting<'a>, GeometryError> {
    let mut faces = Vec::with_capacity(wall.layers.len().saturating_mul(2));
    for layer in &wall.layers {
        for offset in [layer.exterior, layer.interior] {
            let [[x, y], _] = wall.plan.face(offset)?;
            faces.push((
                units.from_q0(offset)?,
                [units.from_q0(x)?, units.from_q0(y)?],
            ));
        }
    }
    faces.dedup();
    Ok(Cutting {
        line,
        faces,
        band,
        height: units.from_q0(wall.height)?,
    })
}

/// The cutters a wall's layers are cut by: all of them, and each layer's own where the wall wraps
/// at inserts.
type LayerCutters<'a, S> = (&'a [Cutter<'a, S>], &'a [Vec<Cutter<'a, S>>]);

/// Each piece of each layer of `wall` with a thickness, extruded on `engine` and cut by its
/// cutters (`own`, a layer's own at its inserts where the wall wraps there, else `cutters`),
/// listed in `asked` and added to `levels`.
/// A wall joined with a slanted one, at an angle with openings in it or with its top or base
/// attached, is refused in words naming the piece that builds it (job 28.32): its openings'
/// cells (A255) and its attached parts (A258) rise straight up.
fn not_yet_leaning(cells: bool, parts: bool) -> Result<(), GeometryError> {
    let refuse = |what: &str, piece: &str| {
        Err(fault(
            "BadSlant",
            format!(
                "a wall joined with a slanted wall cannot have {what} yet (job 28.32, piece {piece})"
            ),
        ))
    };
    if cells {
        return refuse(
            "doors, windows or openings while it stands at an angle",
            "A255",
        );
    }
    if parts {
        return refuse("its top or base attached", "A258");
    }
    Ok(())
}

/// A piece's corners in the engine's steps, and its rings at the wall's base and top ([`rings`]).
type Rings = (Vec<[i64; 2]>, Vec<P3>, Vec<P3>);

/// A wall's outlines in plan at its base and at its top ([`outlines`]).
type Outlines = (Vec<[i64; 2]>, Vec<[i64; 2]>);

/// A piece's corners in the engine's steps, its ring at the wall's base, and its ring at the
/// wall's top where it is given one (a slanted wall, or one joined with a slanted wall: piece
/// A254), empty where it is not.
fn rings(
    corners: &[[i64; 2]],
    top: Option<&[[i64; 2]]>,
    height: i64,
    units: Units,
) -> Result<Rings, GeometryError> {
    let steps = corners
        .iter()
        .map(|&[x, y]| Ok([units.from_q0(x)?, units.from_q0(y)?]))
        .collect::<Result<Vec<[i64; 2]>, GeometryError>>()?;
    let outer = steps
        .iter()
        .map(|&xy| point(xy, 0))
        .collect::<Result<Vec<P3>, _>>()?;
    let high = top
        .unwrap_or_default()
        .iter()
        .map(|&[x, y]| point([units.from_q0(x)?, units.from_q0(y)?], height))
        .collect::<Result<Vec<P3>, _>>()?;
    Ok((steps, outer, high))
}

fn add_layers<E: Engine>(
    engine: &mut E,
    wall: &Layered,
    (cutters, own): LayerCutters<'_, E::Solid>,
    (cutting, cut_list, fit): (Option<&Cutting<'_>>, &[Cut], Option<Fit<'_>>),
    asked: &mut Asked,
    levels: &mut Levels,
    units: Units,
) -> Result<(), GeometryError> {
    let height = units.from_q0(wall.height)?;
    let by = rise(wall, units)?;
    let attached = match &wall.attached {
        Some(attached) => Some(attached_in_steps(attached, units)?),
        None => None,
    };
    // Each layer, or each region of a type whose layers change up the height (job 28.35).
    for Column {
        at,
        strip: layer,
        up,
        band,
    } in wall_regions::columns(wall)?
    {
        if layer.thickness() == 0 {
            continue;
        }
        let lifts = wall.extension.of(layer);
        let lifts = (units.from_q0(lifts.0)?, units.from_q0(lifts.1)?);
        let mine: Vec<&Cutter<'_, E::Solid>> = match own.get(at) {
            Some(own) => {
                let plain = cutters.iter().filter(|c| !c.cut.is_insert());
                own.iter().chain(plain).collect()
            }
            None => cutters.iter().collect(),
        };
        // An extending layer is cut by each opening from the opening's own foot to its own head.
        let edges = (
            lifts.0,
            height.checked_add(lifts.1).ok_or_else(super::too_big)?,
        );
        let mut again = Vec::new();
        if lifts != (0, 0)
            && let Some(fit) = fit
        {
            for cutter in &mine {
                again.push(reclipped(engine, fit, cutter, edges, None)?);
            }
        }
        let mine: Vec<&Cutter<'_, E::Solid>> = if again.is_empty() {
            mine
        } else {
            mine.iter()
                .zip(&again)
                .map(|(&first, made)| made.as_ref().unwrap_or(first))
                .collect()
        };
        // A band's layer (piece A261) is built of the band's solids' pieces.
        let pieces = match band {
            Some((joints, k)) => joints.solids().layers.get(k).cloned().ok_or_else(|| {
                fault(
                    "BadJoins",
                    format!("a band's layer {k} has no joined pieces"),
                )
            })?,
            None => pieces_of(wall, at, layer)?,
        };
        let tops = slanted::tops(wall, at, &pieces)?;
        let tol = units.from_q0(construct_walls::TOLERANCE.steps())?;
        for (k, corners) in pieces.iter().enumerate() {
            let top = tops.as_ref().and_then(|t| t.get(k));
            let (steps, outer, high) = rings(corners, top.map(Vec::as_slice), height, units)?;
            let parts = parts_at(attached.as_ref(), up, &steps, height, units)?;
            let parts = extended(parts, &steps, height, lifts)?;
            if parts.as_ref().is_some_and(Vec::is_empty) {
                continue;
            }
            if top.is_some() {
                not_yet_leaning(cutting.is_some(), parts.is_some())?;
            }
            // A wall at an angle with what it hosts is made of each piece's cells, joined or not
            // (each part's, between its base and its top); one along an axis is cut.
            let cells = match (cutting, &parts) {
                (Some(cutting), None) => Some(plain_groups(cutting.cells(&steps, cut_list)?)),
                (Some(cutting), Some(parts)) => {
                    let mut all = Vec::new();
                    for part in parts {
                        all.extend(part_cells(cutting, part, cut_list)?);
                    }
                    Some(all)
                }
                (None, _) => None,
            };
            let parts = parts.unwrap_or_default();
            asked.layers.push(asked_layer(
                layer,
                (&outer, by, &high),
                cells.as_deref().unwrap_or_default(),
                &parts,
            )?);
            let profile = Profile {
                outer,
                holes: Vec::new(),
            };
            let lean = top.map(|_| (high.as_slice(), tol));
            let made = cut_piece(engine, (&profile, by, &parts, lean), &mine, (cells, fit))?;
            let top = match top {
                Some(top) => outline(top, units)?,
                None => Vec::new(),
            };
            levels.add(layer, (&outline(corners, units)?, &top), made, units)?;
        }
    }
    Ok(())
}

/// The parts a piece whose plan corners are `steps` stands in, in the engine's steps: where the
/// wall is attached (`attached`, its tops and bases), its parts, each with its own base and top; a
/// region's (job 28.35, its bottom and top `up` above the wall's base, in steps of the grid) from
/// its own bottom to its own top, as nothing is attached to it; `None` for a piece built whole, as
/// it always was.
///
/// # Errors
///
/// `AttachedThrough` and the rest of [`attach_fault`]'s, and `TooBig` beyond the grid.
fn parts_at(
    attached: Option<&(Vec<construct_walls::Reach>, Vec<construct_walls::Reach>)>,
    up: Option<[i64; 2]>,
    steps: &[[i64; 2]],
    height: i64,
    units: Units,
) -> Result<Option<Vec<construct_walls::Part>>, GeometryError> {
    if let Some([low, high]) = up {
        return Ok(Some(vec![construct_walls::Part {
            corners: steps.to_vec(),
            base: Height::Flat(units.from_q0(low)?),
            top: Height::Flat(units.from_q0(high)?),
        }]));
    }
    let Some((tops, bases)) = attached else {
        return Ok(None);
    };
    let parts = construct_walls::parts(steps, height, tops, bases).map_err(attach_fault)?;
    let whole = matches!(
        parts.as_slice(),
        [one] if one.base == Height::Flat(0) && one.top == Height::Flat(height)
    );
    Ok((!whole).then_some(parts))
}

/// Where each opening of the elements `hosted` stands up `wall`, by key: its foot and its head in
/// the building grid's steps from the wall's base, asked by the rules [`build`] cuts it by. How a
/// stacked wall ([`super::stacked`]) finds the parts each opening cuts.
///
/// # Errors
///
/// The openings' refusals, each naming the hosted element and why.
pub(super) fn spans(
    wall: &Layered,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<Vec<(String, i64, i64)>, GeometryError> {
    Ok(cuts(wall, hosted, units, band, families)?
        .map(|(_, cut_list)| {
            cut_list
                .iter()
                .map(|cut| {
                    let span = cut.span();
                    (cut.key().to_owned(), span.foot, span.head)
                })
                .collect()
        })
        .unwrap_or_default())
}

/// The wall's plan pieces where they are not its parts (piece A259): each layer's pieces as its
/// joints clean them by layer priority, with each piece's outline at its top among slanted walls,
/// when its solids are joined apart from them; none where the plan draws its parts.
fn plan_parts(wall: &Layered, units: Units) -> Result<Vec<PlanPart>, GeometryError> {
    if wall.joined.as_ref().is_some_and(|j| !j.bands.is_empty()) {
        return band_plan(wall, units);
    }
    if !wall.regions.is_empty() {
        return region_plan(wall, units);
    }
    let Some(joints) = wall.joined.as_ref().filter(|j| j.solid.is_some()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (at, layer) in wall.layers.iter().enumerate() {
        let pieces = joints
            .layers
            .get(at)
            .ok_or_else(|| fault("BadJoins", format!("layer {at} has no joined pieces")))?;
        let tops = joints.top.as_ref().and_then(|t| t.layers.get(at));
        let drawn = joints.lines.as_ref().and_then(|l| l.layers.get(at));
        for (k, piece) in pieces.iter().enumerate() {
            let top = match tops.and_then(|t| t.get(k)) {
                Some(top) => outline(top, units)?,
                None => Vec::new(),
            };
            let lines = match drawn.and_then(|d| d.get(k)) {
                Some(listed) => Some(strokes(listed, units)?),
                None => None,
            };
            out.push(PlanPart {
                material: layer.material.clone(),
                function: layer.function.clone(),
                outline: outline(piece, units)?,
                top,
                lines,
                up: None,
            });
        }
    }
    Ok(out)
}

/// The plan pieces of a wall joined band by band (piece A261): each band's layers' pieces as the
/// band's joints clean them, with the plan's lines, the band's bottom and top where they are not
/// the wall's (to the nearest millimetre, as its mesh), so a plan draws the band its cut plane
/// crosses.
fn band_plan(wall: &Layered, units: Units) -> Result<Vec<PlanPart>, GeometryError> {
    let mut out = Vec::new();
    for column in wall_regions::columns(wall)? {
        let Some((joints, k)) = column.band else {
            continue;
        };
        let pieces = joints.layers.get(k).ok_or_else(|| {
            fault(
                "BadJoins",
                format!("a band's layer {k} has no joined pieces"),
            )
        })?;
        let drawn = joints.lines.as_ref().and_then(|l| l.layers.get(k));
        let up = match column.up {
            Some([low, high]) => Some([
                units.nearest_mm(units.from_q0(low)?).0,
                units.nearest_mm(units.from_q0(high)?).0,
            ]),
            None => None,
        };
        for (n, piece) in pieces.iter().enumerate() {
            let lines = match drawn.and_then(|d| d.get(n)) {
                Some(listed) => Some(strokes(listed, units)?),
                None => None,
            };
            out.push(PlanPart {
                material: column.strip.material.clone(),
                function: column.strip.function.clone(),
                outline: outline(piece, units)?,
                top: Vec::new(),
                lines,
                up,
            });
        }
    }
    Ok(out)
}

/// The plan pieces of a wall whose type's layers change up its height (job 28.35): each region's
/// strip, with its bottom and top where they are not the wall's (to the nearest millimetre, as its
/// mesh), so a plan draws the regions its cut plane crosses. Its extension is left out: a plan cuts
/// within the wall's own height.
fn region_plan(wall: &Layered, units: Units) -> Result<Vec<PlanPart>, GeometryError> {
    let mut out = Vec::new();
    for column in wall_regions::columns(wall)? {
        let (corners, _) = wall
            .plan
            .strip(column.strip.exterior, column.strip.interior)?;
        let up = match column.up {
            Some([low, high]) => Some([
                units.nearest_mm(units.from_q0(low)?).0,
                units.nearest_mm(units.from_q0(high)?).0,
            ]),
            None => None,
        };
        out.push(PlanPart {
            material: column.strip.material.clone(),
            function: column.strip.function.clone(),
            outline: outline(&corners, units)?,
            top: Vec::new(),
            lines: None,
            up,
        });
    }
    Ok(out)
}

/// The wall's outline in plan at its base, and at its top where that is not straight above it
/// (job 28.32): its joints' where it is joined, else its strip, a slanted wall's faces widened
/// at its base as its layers are (`pieces_of`) and moved across by its lean at its top.
fn outlines(wall: &Layered, units: Units) -> Result<Outlines, GeometryError> {
    let (exterior, interior) = wall.outer();
    let base = match &wall.joined {
        Some(joints) => joints.outline.clone(),
        None => wall
            .plan
            .strip(wall.widened(exterior)?, wall.widened(interior)?)?
            .0
            .to_vec(),
    };
    let top = match wall.joined.as_ref().and_then(|j| j.top.as_deref()) {
        Some(top) => outline(&top.outline, units)?,
        None if wall.slant != 0 => outline(&wall.leaned(&base)?, units)?,
        None => Vec::new(),
    };
    Ok((outline(&base, units)?, top))
}

/// Builds a layered wall with the doors `hosted` in it, on `engine`: each piece of each layer
/// extruded, every opening cut from each piece its cutter reaches.
///
/// # Errors
///
/// The plan's and the openings' refusals, and the engine's own (a door's with its key in front).
pub(super) fn build<E: Engine>(
    engine: &mut E,
    recipe: &Recipe,
    wall: &Layered,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<Built, GeometryError> {
    let op = op_id(recipe)?;
    wall.slant_holds(!hosted.is_empty())?;
    let (frame, cut_list) = match cuts(wall, hosted, units, band, families)? {
        None => (None, Vec::new()),
        Some((frame, cuts)) => (Some(frame), cuts),
    };
    // A wall at an angle is asked in its seats; only a wall along an axis has cutters made in its
    // frame, and wraps at inserts (wraps in a wall at an angle are not built yet).
    let line = frame.as_ref().and_then(|f| f.line.as_ref());
    let tools = match &frame {
        Some(frame) if line.is_none() => cut_list
            .iter()
            .map(|cut| frame.cutter(cut))
            .collect::<Result<Vec<_>, _>>()?,
        _ => Vec::new(),
    };
    let reveal = match &frame {
        Some(frame) if line.is_none() => reveal(wall, frame, &cut_list, units)?,
        _ => None,
    };
    let mut asked = asked_of(&cut_list, &tools, line.is_some());
    let mut cutters = Vec::with_capacity(tools.len());
    for (cut, (tool, up)) in cut_list.iter().zip(&tools) {
        let named = |e: EngineError| cut.engine_error(from_engine(e));
        cutters.push(Cutter {
            cut,
            solid: engine.extrude(tool, *up).map_err(named)?,
            reach: plan_box(&tool.outer),
            faces: Vec::new(),
            frame_box: cut.frame_box(),
        });
    }
    // Where the wall wraps at inserts, each layer's own cutters at its inserts, set back.
    let own = match (&frame, &reveal) {
        (Some(frame), Some(reveal)) => own_cutters(engine, frame, reveal, &cut_list, &mut asked)?,
        _ => Vec::new(),
    };
    let mut levels = Levels::new();
    let fit = Fit::of(frame.as_ref(), wall, band, units)?;
    let cutting = match line {
        Some(line) => Some(cutting(wall, line, band, units)?),
        None => None,
    };
    add_layers(
        engine,
        wall,
        (&cutters, &own),
        (cutting.as_ref(), &cut_list, fit),
        &mut asked,
        &mut levels,
        units,
    )?;
    if let (Some(frame), Some(reveal)) = (&frame, &reveal) {
        add_turns(engine, frame, reveal, wall, &mut asked, &mut levels, units)?;
    }
    // A wall its openings take whole has no body left; its bounds stay its drawn box.
    let (lo, hi) = levels
        .extent
        .or(levels.coarse_extent)
        .ok_or_else(|| fault("EmptyShape", "a wall with no layer of any thickness"))?;
    let bounds = Bounds {
        min: lo.map(|s| units.floor_mm(s)),
        max: hi.map(|s| units.ceil_mm(s)),
    };
    let names = names_of(op, wall, &cut_list, units, band)?;
    let (whole, top) = outlines(wall, units)?;
    let (plan, lines) = (plan_parts(wall, units)?, outline_lines(wall, units)?);
    let displays = vec![
        Display {
            lod: 0,
            deviation: i64::from(levels.rounded_fine),
            mesh: levels.fine,
            outline: whole.clone(),
            top: top.clone(),
            parts: levels.fine_parts,
            plan: plan.clone(),
            lines: lines.clone(),
        },
        Display {
            lod: 1,
            deviation: opening::deviation(&cut_list, units)
                .saturating_add(i64::from(levels.rounded_coarse)),
            mesh: levels.coarse,
            outline: whole,
            top,
            parts: levels.coarse_parts,
            plan,
            lines,
        },
    ];
    Ok(Built {
        body: serde_json::to_vec(&asked).unwrap_or_default(),
        bounds,
        names,
        displays,
    })
}

/// The plane the side of a strip stands on, from the plan edge `from` to `to` (engine steps) that
/// sweeps it: the outside is on the right of an edge of a counter-clockwise outline, so the
/// normal is the edge turned a quarter right (`Kernel::solid` does the same for the old box).
pub(super) fn side(from: [i64; 2], to: [i64; 2]) -> Result<GridPlane, GeometryError> {
    let less = |a: i64, b: i64| {
        i128::from(a)
            .checked_sub(i128::from(b))
            .ok_or_else(super::too_big)
    };
    let normal = [less(to[1], from[1])?, less(from[0], to[0])?, 0];
    let offset = normal[0]
        .checked_mul(i128::from(from[0]))
        .and_then(|a| {
            normal[1]
                .checked_mul(i128::from(from[1]))
                .and_then(|b| a.checked_add(b))
        })
        .ok_or_else(super::too_big)?;
    carrier(normal, offset)
}

/// One solid for each layer with a thickness, with the plane of each named face, for a drawing to
/// cut: the strip of the layer extruded from the wall's base to its top (an extending layer's
/// from its own base to its own top, [`span_of`]; one that is gone has none), with no opening
/// cut in it. A face is named as [`build`] names it: the wall's `base` and `top`, its `end0` and `end1`,
/// and the layer's two sides, `exterior` or `face.<k>` and `interior` or `face.<k + 1>`, so two
/// layers that meet name their shared face alike.
///
/// # Errors
///
/// The plan's refusals (`Degenerate`, `TooBig`), `Naming`, and the engine's own.
pub(super) fn solids<E: Engine>(
    engine: &mut E,
    recipe: &Recipe,
    wall: &Layered,
    units: Units,
) -> Result<Vec<LayerSolid<E::Solid>>, GeometryError> {
    solids_cut(engine, recipe, wall, units, &[], None)
}

/// The faces an opening makes in a layer of an axis-aligned wall, each with its plane (its
/// normal pointing out of the wall's material, into the opening) and its persistent name
/// ([`Cut::names`]): the two jambs, the head and, for a raised opening, the sill. A drawing finds
/// the face of a cut edge by its plane.
fn opening_faces(
    frame: &WallFrame,
    cut: &Cut,
    wall: OpId,
) -> Result<Vec<super::NamedFace>, GeometryError> {
    let span = cut.span();
    let [ux, uy] = frame.unit;
    let at = |along: i64| frame.to_plan([along, 0]);
    let along_plane = |along: i64, way: i128| -> Result<GridPlane, GeometryError> {
        let [x, y] = at(along)?;
        let held = i128::from(ux)
            .checked_mul(i128::from(x))
            .zip(i128::from(uy).checked_mul(i128::from(y)))
            .and_then(|(a, b)| a.checked_add(b))
            .ok_or_else(super::too_big)?;
        let toward = |c: i64| i128::from(c).checked_mul(way).ok_or_else(super::too_big);
        carrier(
            [toward(ux)?, toward(uy)?, 0],
            held.checked_mul(way).ok_or_else(super::too_big)?,
        )
    };
    let mut faces = Vec::new();
    for name in cut.names(wall)? {
        let role = name.role.split_once(").").map_or("", |(_, role)| role);
        let plane = match role {
            "jamb.start" => along_plane(span.start, 1)?,
            "jamb.end" => along_plane(span.end, -1)?,
            "head" => carrier(
                [0, 0, -1],
                i128::from(span.head)
                    .checked_neg()
                    .ok_or_else(super::too_big)?,
            )?,
            "sill" => carrier([0, 0, 1], i128::from(span.foot))?,
            _ => continue,
        };
        faces.push(super::NamedFace { plane, name });
    }
    Ok(faces)
}

/// [`solids`] with the openings of the doors and placed families `hosted` in the wall cut through
/// every layer they reach, as [`build`] cuts them (job 8.1: a section through a wall with a door
/// shows the opening). A wall at an angle is given whole: its openings are united cells in
/// [`build`], which a layer's solid does not take yet (a known gap of the drawing, as a plan's).
///
/// # Errors
///
/// As [`solids`], and the openings' refusals, each naming the hosted element and why.
pub(super) fn solids_hosting<E: Engine>(
    engine: &mut E,
    recipe: &Recipe,
    wall: &Layered,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<Vec<LayerSolid<E::Solid>>, GeometryError> {
    let (frame, cut_list, tools) = match cuts(wall, hosted, units, band, families)? {
        None => return solids(engine, recipe, wall, units),
        Some((frame, _)) if frame.line.is_some() => return solids(engine, recipe, wall, units),
        Some((frame, cuts)) => {
            let tools = cuts
                .iter()
                .map(|cut| frame.cutter(cut))
                .collect::<Result<Vec<_>, _>>()?;
            (frame, cuts, tools)
        }
    };
    let mut cutters = Vec::with_capacity(tools.len());
    for (cut, (tool, up)) in cut_list.iter().zip(&tools) {
        let named = |e: EngineError| cut.engine_error(from_engine(e));
        cutters.push(Cutter {
            cut,
            solid: engine.extrude(tool, *up).map_err(named)?,
            reach: plan_box(&tool.outer),
            faces: opening_faces(&frame, cut, op_id(recipe)?)?,
            frame_box: cut.frame_box(),
        });
    }
    let fit = Fit::of(Some(&frame), wall, band, units)?;
    solids_cut(engine, recipe, wall, units, &cutters, fit)
}

/// The named faces of solid `k` (layer `k`, or region `k` of a type whose layers change up the
/// height), whose plan `corners` are `steps` in the engine's units, standing from `low` to `high`:
/// its base and top, its exterior and interior and its two ends ([`face_names`]).
fn strip_faces(
    op: OpId,
    wall: &Layered,
    (k, column): (usize, &Column<'_>),
    corners: [[i64; 2]; 4],
    steps: &[[i64; 2]],
    (low, high): (i64, i64),
) -> Result<Vec<NamedFace>, GeometryError> {
    let layer = column.strip;
    let [outside, inside, bottom, top] = face_names(wall, k, column);
    // The strip's corners run counter-clockwise; whether its first edge is the layer's exterior
    // face or its start end depends on which way the layer's faces turn.
    let exterior_face = wall.plan.face(layer.exterior)?;
    let first_is_exterior =
        corners.first() == exterior_face.first() && corners.get(1) == exterior_face.get(1);
    let roles = if first_is_exterior {
        [outside, "end1".to_owned(), inside, "end0".to_owned()]
    } else {
        ["end0".to_owned(), inside, "end1".to_owned(), outside]
    };
    let mut faces = vec![
        NamedFace {
            plane: carrier(
                [0, 0, -1],
                i128::from(low).checked_neg().ok_or_else(super::too_big)?,
            )?,
            name: name(op, &bottom)?,
        },
        NamedFace {
            plane: carrier([0, 0, 1], i128::from(high))?,
            name: name(op, &top)?,
        },
    ];
    for (i, role) in roles.iter().enumerate() {
        let from = steps.get(i).copied().ok_or_else(super::too_big)?;
        let next = i.checked_add(1).and_then(|n| n.checked_rem(4)).unwrap_or(0);
        let to = steps.get(next).copied().ok_or_else(super::too_big)?;
        faces.push(NamedFace {
            plane: side(from, to)?,
            name: name(op, role)?,
        });
    }
    Ok(faces)
}

/// The names of solid `k`'s exterior, interior, base and top faces. A layer's: `exterior` (or
/// `face.<k>`), `interior` (or `face.<k+1>`), `base` and `top`. A region's (job 28.35): where a face
/// lies on a layer face or on the wall's base or top, that face's name; elsewhere (a split within a
/// layer) `region.<k>.<exterior|interior|bottom|top>`.
fn face_names(wall: &Layered, k: usize, column: &Column<'_>) -> [String; 4] {
    let last = wall.layers.len();
    let named = |at: usize| match at {
        0 => "exterior".to_owned(),
        _ if at == last => "interior".to_owned(),
        _ => format!("face.{at}"),
    };
    if wall.regions.is_empty() {
        return [
            named(k),
            named(k.saturating_add(1)),
            "base".to_owned(),
            "top".to_owned(),
        ];
    }
    let own = |side: &str| format!("region.{k}.{side}");
    let [low, high] = column.up.unwrap_or([0, wall.height]);
    [
        layer_face(wall, column.strip.exterior).map_or_else(|| own("exterior"), named),
        layer_face(wall, column.strip.interior).map_or_else(|| own("interior"), named),
        if low == 0 {
            "base".to_owned()
        } else {
            own("bottom")
        },
        if high == wall.height {
            "top".to_owned()
        } else {
            own("top")
        },
    ]
}

/// Which layer face of `wall` lies `offset` from its line: the first, from the exterior face.
fn layer_face(wall: &Layered, offset: i64) -> Option<usize> {
    let mut faces = wall
        .layers
        .iter()
        .map(|layer| layer.exterior)
        .chain(wall.layers.last().map(|layer| layer.interior));
    faces.position(|face| face == offset)
}

/// Where solid `column` stands, in the engine's steps from the wall's base: a layer's [`span_of`];
/// a region's from its own bottom to its own top, moved at the edges it extends at as a layer's
/// is; `None` for one whose top comes to or below its base.
///
/// # Errors
///
/// `TooBig` beyond the grid.
fn column_span(
    extension: Extension,
    column: &Column<'_>,
    height: i64,
    units: Units,
) -> Result<Option<(i64, i64)>, GeometryError> {
    let Some([low, high]) = column.up else {
        return span_of(extension, column.strip, height, units);
    };
    let (base, top) = extension.of(column.strip);
    let low = units
        .from_q0(low)?
        .checked_add(units.from_q0(base)?)
        .ok_or_else(super::too_big)?;
    let high = units
        .from_q0(high)?
        .checked_add(units.from_q0(top)?)
        .ok_or_else(super::too_big)?;
    Ok((high > low).then_some((low, high)))
}

/// [`solids`], with `cutters` subtracted from each layer whose strip they reach (an extending
/// layer's made again from each opening's own foot to its own head, [`reclipped`], in the wall's
/// frame `fit`). A layer an opening parts (through its whole height or length, piece A106) is one
/// solid for each piece it leaves, each with the layer's faces; a layer its openings take whole
/// has none.
fn solids_cut<E: Engine>(
    engine: &mut E,
    recipe: &Recipe,
    wall: &Layered,
    units: Units,
    cutters: &[Cutter<'_, E::Solid>],
    fit: Option<Fit<'_>>,
) -> Result<Vec<LayerSolid<E::Solid>>, GeometryError> {
    let op = op_id(recipe)?;
    let height = units.from_q0(wall.height)?;
    let mut found = Vec::new();
    let columns = wall_regions::columns(wall)?;
    for (k, column) in columns.iter().enumerate() {
        let layer = column.strip;
        if layer.thickness() == 0 {
            continue;
        }
        let Some((low, high)) = column_span(wall.extension, column, height, units)? else {
            continue;
        };
        let (corners, _) = wall.plan.strip(layer.exterior, layer.interior)?;
        let mut steps = Vec::with_capacity(4);
        for [x, y] in corners {
            steps.push([units.from_q0(x)?, units.from_q0(y)?]);
        }
        let outer = steps
            .iter()
            .map(|&xy| point(xy, low))
            .collect::<Result<Vec<P3>, _>>()?;
        let reach = plan_box(&outer);
        let solid = engine
            .extrude(
                &Profile {
                    outer,
                    holes: Vec::new(),
                },
                [0, 0, high.checked_sub(low).ok_or_else(super::too_big)?],
            )
            .map_err(from_engine)?;
        let mut opened = Vec::new();
        let mut tools: Vec<(&Cut, &E::Solid, bool)> = Vec::new();
        let reaching: Vec<&Cutter<'_, E::Solid>> =
            cutters.iter().filter(|c| overlap(c.reach, reach)).collect();
        let mut again = Vec::new();
        if (low, high) != (0, height)
            && let Some(fit) = fit
        {
            for cutter in &reaching {
                again.push(reclipped(engine, fit, cutter, (low, high), Some(op))?);
            }
        }
        for (k, &first) in reaching.iter().enumerate() {
            let cutter = again.get(k).and_then(Option::as_ref).unwrap_or(first);
            tools.push((cutter.cut, &cutter.solid, cutter.cut.reach().parts()));
            opened.extend(cutter.faces.iter().cloned());
        }
        let left = super::subtract_all(engine, solid, &tools)?;
        let mut faces = strip_faces(op, wall, (k, column), corners, &steps, (low, high))?;
        faces.extend(opened);
        for solid in left {
            found.push(LayerSolid {
                function: layer.function.clone(),
                material: Some(layer.material.clone()),
                solid: KernelSolid {
                    solid,
                    faces: faces.clone(),
                },
            });
        }
    }
    if wall.layers.iter().all(|layer| layer.thickness() == 0) {
        return Err(fault("EmptyShape", "a wall with no layer of any thickness"));
    }
    Ok(found)
}
