//! A stacked wall on the engine (job 14.5, the stacked part of CON-A4-F2-P3, piece A127): each
//! part built as the layered wall it is ([`crate::stack::StackedPart`]) by [`super::layered`],
//! standing in its band, so every rule of a layered wall (its layers, joints, wrapping, openings
//! and their refusals) is a part's too and none is written twice.
//!
//! - Standing in its band: a part is built from its own base, as a layered wall is from the
//!   wall's, on the engine through [`Lifted`], which raises every point the builder hands the
//!   engine by the part's base and changes nothing else. So every solid stands where it is, its
//!   displays are the engine's meshes of it, and nothing is rounded by the lift: the base is a
//!   grid step count, as every point is.
//! - Openings that span parts: each opening is asked alone where it stands up the whole wall
//!   ([`super::layered::spans`], by the layered wall's rules, on the wall's line at its whole
//!   height and across every part's plan, [`whole`]), which yields its foot and head. It is
//!   seated in the part its height falls in, as hosting seats it, and that part must hold it
//!   across the wall, asked of the part's own plan at the wall's whole height; its refusal is the
//!   element's (`OpeningNotInWall`, the part named in front). Its opening is cut through that
//!   part's whole thickness, so it is cut from every part its foot and head overlap whose plan
//!   shares more than a face with the seated part's, as an element hosted in that part, lowered by
//!   the part's base (in a part other than its own, moved across onto that part's centre plane,
//!   which changes nothing the part cuts); a part clear of the seated part's plan (one set back
//!   from the part below, or a projecting base under a door seated above it) is left whole. So a
//!   door seated in a thick base cuts the thinner part over it wherever the door stands across
//!   the base. Where it runs past a part's top or below its base the part is cut clean through
//!   there, as a layered wall is at its top and base (A106); a head or a sill within the engine's
//!   tolerance of a part's top or base without being on it is refused (`OpeningNearFace`), as at a
//!   layered wall's, with the part named in front. Two openings are judged against each other
//!   (`OpeningsOverlap`, `OpeningNearFace`) only in a part that cuts both, by its rules; an
//!   element hosted twice is refused for the whole wall (`DuplicateOpening`).
//! - A part no taller than the engine's tolerance is refused (`PartTooThin`): its base and its
//!   top would be one face. The reader takes any part above zero; the engine's tolerance is this
//!   builder's to know.
//! - Names: each part's faces are named as a layered wall's are, under the stacked wall's
//!   operation: the first part's by their own roles, so its `exterior` and `interior` are the
//!   wall's sides an element is hosted on, and each part above's as `part.<k>.<role>`, so no two
//!   parts' faces share a name and each keeps its name through every rebuild.
//! - The body: each part's base and the layered wall's body bytes it was built from.
//!
//! Interim: as [`super::layered`]'s.

use super::layered;
use super::opening::{self, Hosted, PLAIN_OP};
use super::{Extrusion, LayerSolid, NamedFace, Opened, Units, carrier, fault, name, op_id};
use crate::families::{self, FamilySource};
use crate::seating;
use crate::stack::Stacked;
use crate::wall_plan::{self, Layered, Strip};
use construct_families::Seat;
use construct_model::geometry::{Bounds, Built, Display, FaceName, GeometryError, Recipe};
use engine_geometry::value::engine::{
    Cut as EngineCut, DisplayMesh, Edition as EngineEdition, Engine, EngineError, Facet, GridPlane,
    Profile, Section, Volume,
};
use engine_geometry::value::grid::P3;
use engine_geometry::value::op::OpId;
use serde::Serialize;
use std::borrow::Cow;

/// An engine whose every point handed in is raised by `up` grid steps: a part built from its own
/// base by the layered wall's builder, standing on its band's base.
struct Lifted<'e, E> {
    engine: &'e mut E,
    up: i64,
}

impl<E> Lifted<'_, E> {
    fn point(&self, p: P3, operation: &'static str) -> Result<P3, EngineError> {
        let refused = || EngineError::Invalid {
            operation,
            what: "a part raised to its band past the grid".to_owned(),
        };
        let z = p.z.get().checked_add(self.up).ok_or_else(refused)?;
        P3::new(p.x.get(), p.y.get(), z).map_err(|_| refused())
    }

    fn points(&self, points: &[P3], operation: &'static str) -> Result<Vec<P3>, EngineError> {
        points.iter().map(|&p| self.point(p, operation)).collect()
    }
}

impl<E: Engine> Engine for Lifted<'_, E> {
    type Solid = E::Solid;

    fn edition(&self) -> EngineEdition {
        self.engine.edition()
    }

    fn extrude(&mut self, profile: &Profile, by: [i64; 3]) -> Result<Self::Solid, EngineError> {
        let raised = Profile {
            outer: self.points(&profile.outer, "extrude")?,
            holes: profile
                .holes
                .iter()
                .map(|hole| self.points(hole, "extrude"))
                .collect::<Result<_, _>>()?,
        };
        self.engine.extrude(&raised, by)
    }

    fn subtract(
        &mut self,
        target: &Self::Solid,
        tool: &Self::Solid,
    ) -> Result<Self::Solid, EngineError> {
        self.engine.subtract(target, tool)
    }

    fn subtract_pieces(
        &mut self,
        target: &Self::Solid,
        tool: &Self::Solid,
    ) -> Result<Vec<Self::Solid>, EngineError> {
        self.engine.subtract_pieces(target, tool)
    }

    fn loft(&mut self, sections: &[Section]) -> Result<Self::Solid, EngineError> {
        let raised = sections
            .iter()
            .map(|section| {
                Ok(Section {
                    corners: self.points(&section.corners, "loft")?,
                })
            })
            .collect::<Result<Vec<_>, EngineError>>()?;
        self.engine.loft(&raised)
    }

    fn polyhedron(&mut self, facets: &[Facet]) -> Result<Self::Solid, EngineError> {
        let raised = facets
            .iter()
            .map(|facet| {
                Ok(Facet {
                    corners: self.points(&facet.corners, "polyhedron")?,
                })
            })
            .collect::<Result<Vec<_>, EngineError>>()?;
        self.engine.polyhedron(&raised)
    }

    fn unite(&mut self, a: &Self::Solid, b: &Self::Solid) -> Result<Self::Solid, EngineError> {
        self.engine.unite(a, b)
    }

    fn volume(&mut self, solid: &Self::Solid) -> Result<Volume, EngineError> {
        self.engine.volume(solid)
    }

    fn mesh(&mut self, solid: &Self::Solid) -> Result<DisplayMesh, EngineError> {
        self.engine.mesh(solid)
    }

    fn section(
        &mut self,
        solid: &Self::Solid,
        plane: &GridPlane,
    ) -> Result<EngineCut, EngineError> {
        self.engine.section(solid, plane)
    }
}

/// The stacked wall as one layered wall, to ask where its openings stand up it: its line, its whole
/// height, and one layer from the farthest exterior face of any part to the farthest interior face
/// ([`Stacked::outer`]). Every part's plan lies within that layer, so nothing is judged across the
/// wall by it: each part judges that for itself ([`per_part`]).
fn whole(wall: &Stacked) -> Layered {
    let (exterior, interior) = wall.outer();
    Layered {
        plan: wall.plan,
        height: wall.height,
        layers: vec![Strip {
            function: String::new(),
            material: String::new(),
            exterior,
            interior,
            priority: None,
            extends: construct_walls::Extends::None,
        }],
        joined: None,
        wrap: None,
        attached: None,
        extension: crate::wall_plan::Extension::default(),
        slant: 0,
        lift: 0,
        regions: Vec::new(),
    }
}

/// One element as a part cuts it: its key, its recipe (a seat moved across the wall is a new one,
/// [`moved_into`]) and where it stands in the part's frame.
struct Share<'a> {
    key: &'a str,
    recipe: Cow<'a, Recipe>,
    at: P3,
}

impl<'a> Share<'a> {
    /// `hosted` as it is.
    fn of(hosted: &Hosted<'a>) -> Share<'a> {
        Share {
            key: hosted.key,
            recipe: Cow::Borrowed(hosted.recipe),
            at: hosted.at,
        }
    }

    /// The element as the part's builder is handed it.
    fn hosted(&self) -> Hosted<'_> {
        Hosted {
            key: self.key,
            recipe: &self.recipe,
            at: self.at,
        }
    }

    /// Lowered by `base` grid steps: hosted in a part standing there.
    fn lowered(self, base: i64) -> Result<Share<'a>, GeometryError> {
        let below = || fault("TooBig", "a hosted element below the grid");
        let z = self.at.z.get().checked_sub(base).ok_or_else(below)?;
        let at = P3::new(self.at.x.get(), self.at.y.get(), z).map_err(|_| below())?;
        Ok(Share { at, ..self })
    }
}

/// The elements each part of `shares` is handed, as its builder takes them.
fn handed<'s>(shares: &'s [Share<'_>]) -> Vec<Hosted<'s>> {
    shares.iter().map(Share::hosted).collect()
}

/// A part's plan across the wall: the offsets of its two finish faces to the right of the line,
/// the lower first.
fn across(part: &Layered) -> (i64, i64) {
    let (exterior, interior) = part.outer();
    (exterior.min(interior), exterior.max(interior))
}

/// Whether two plans across the wall ([`across`]) share more than a face.
fn overlap(a: (i64, i64), b: (i64, i64)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

/// `hosted`, seated in another part, as `part` cuts it: moved across the wall onto `part`'s centre
/// plane, its place along the wall and up it unchanged. A part cuts an opening through its whole
/// thickness wherever the element stands across it, so the move changes nothing the part cuts;
/// it puts the element where the part's own rules look for it (a family's origin inside the
/// part, a door's box meeting it). A plain opening, which those rules read along the wall alone,
/// is handed as it is. Along an axis the element's plan point moves across (a door's box centred
/// on the plane); at an angle its seat's offset to the left of the line does, and the seat is
/// handed in a new recipe.
///
/// # Errors
/// A seat or a door that does not read; `TooBig` past the grid.
fn moved_into<'a>(
    hosted: &Hosted<'a>,
    part: &Layered,
    units: Units,
) -> Result<Share<'a>, GeometryError> {
    let unchanged = Share::of(hosted);
    if hosted.recipe.op == PLAIN_OP {
        return Ok(unchanged);
    }
    let family = families::is_instance(hosted.recipe);
    // How far a door's box reaches across the wall, in millimetres; a family's origin is a point.
    let deep = if family {
        0
    } else {
        Extrusion::door(&hosted.recipe.args)?.long_and_across().1
    };
    let (exterior, interior) = part.outer();
    let half = |twice: i64| twice.div_euclid(2);
    if let Some(seat) = seating::seat_of(hosted.recipe)? {
        // The seat's offsets are the building grid's steps: the centre plane's to the left of the
        // line is the negative of its offset to the right.
        let centre = exterior
            .checked_add(interior)
            .map(half)
            .and_then(i64::checked_neg)
            .ok_or_else(super::too_big)?;
        let reach = construct_params::Length::checked_from_mm(deep)
            .map(construct_params::Length::steps)
            .ok_or_else(super::too_big)?;
        let left = centre.checked_sub(half(reach)).ok_or_else(super::too_big)?;
        // The seat holds its origin times the way the element runs along the line (1 with it,
        // -1 against it), as the builder reads it back.
        let sign = if seat.way() == part.plan.direction() {
            1
        } else {
            -1
        };
        let [along, _] = seat.at();
        let moved = left
            .checked_mul(sign)
            .and_then(|stored| Seat::new(seat.way(), seat.base(), [along, stored]))
            .ok_or_else(super::too_big)?;
        return Ok(Share {
            recipe: Cow::Owned(seating::with_seat(hosted.recipe, &moved)),
            ..unchanged
        });
    }
    // An element with no seat in a wall at an angle is refused by the part it is seated in.
    let Some(axis) = part.plan.axis() else {
        return Ok(unchanged);
    };
    let [ux, uy] = axis.unit();
    // The plan axis across the line, and the right of the line's step along it.
    let (c, right) = if axis.index() == 0 {
        (1, ux.checked_neg().ok_or_else(super::too_big)?)
    } else {
        (0, uy)
    };
    let start = units.from_q0(part.plan.start().get(c).copied().unwrap_or_default())?;
    let faces = units
        .from_q0(exterior)?
        .checked_add(units.from_q0(interior)?)
        .ok_or_else(super::too_big)?;
    let reach = units.steps(deep)?;
    // The centre plane across, in the engine's steps; a door's box from half its depth before it.
    let low = half(faces)
        .checked_mul(right)
        .and_then(|centre| start.checked_add(centre))
        .and_then(|centre| centre.checked_sub(half(reach)))
        .ok_or_else(super::too_big)?;
    let mut at = [hosted.at.x.get(), hosted.at.y.get(), hosted.at.z.get()];
    if let Some(slot) = at.get_mut(c) {
        *slot = low;
    }
    let [x, y, z] = at;
    Ok(Share {
        at: P3::new(x, y, z).map_err(|_| super::too_big())?,
        ..unchanged
    })
}

/// The elements `hosted` each part cuts, lowered to its base, from the wall's first part up; and
/// each part's base in the building grid's steps.
///
/// - Each element once in the wall, and where it stands up the wall asked of the whole wall
///   ([`whole`], by the layered wall's rules), each element alone: two openings are judged against
///   each other only in a part that cuts both, by that part's rules, so two set apart in plan by a
///   part set back from the one below may stand at one height.
/// - Each element is seated in the part its height falls in ([`Stacked::part_at`], as hosting
///   seats it), and that part must hold it across the wall, asked of the part's plan standing the
///   wall's whole height; its refusal is the element's, the part named in front.
/// - Its opening is cut through the seated part's whole thickness, so it is cut from each part its
///   foot and head overlap whose plan shares more than a face with the seated part's ([`overlap`]),
///   handed to each other such part moved onto that part's centre plane ([`moved_into`]); a part
///   clear of the seated part's plan (one set back from it) is left whole.
///
/// # Errors
/// `PartTooThin` for a part no taller than the engine's tolerance (`band`); `DuplicateOpening`;
/// the openings' refusals by the layered wall's rules, a part's with the part named in front;
/// `TooBig` past the grid.
fn per_part<'a>(
    wall: &Stacked,
    hosted: &[Hosted<'a>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<Vec<(i64, Vec<Share<'a>>)>, GeometryError> {
    let mut out = Vec::with_capacity(wall.parts.len());
    for (at, part) in wall.parts.iter().enumerate() {
        let tall = units.from_q0(part.wall.height)?;
        if tall <= band {
            return Err(fault(
                "PartTooThin",
                format!(
                    "part {at}: it is {tall} steps tall, within the engine's tolerance ({band} \
                     steps), so its base and its top would be one face: make the wall taller or \
                     its fixed parts lower"
                ),
            ));
        }
        out.push((units.from_q0(part.base)?, Vec::new()));
    }
    opening::once(hosted.iter().map(|h| (h.key, seating::noun(h.recipe))))?;
    let mut order: Vec<&Hosted<'a>> = hosted.iter().collect();
    order.sort_by(|a, b| a.key.cmp(b.key));
    let whole = whole(wall);
    let mut spans = Vec::with_capacity(order.len());
    for h in order {
        // An element that cuts nothing (a family hung on a face) has no span and no part.
        let found = layered::spans(&whole, std::slice::from_ref(h), units, band, families)?;
        if let Some(&(_, foot, head)) = found.first() {
            spans.push((h, foot, head));
        }
    }
    for (h, foot, head) in spans {
        let seated = wall.part_at(units.to_q0(h.at.z.get(), false)?);
        let Some(seat) = wall.parts.get(seated) else {
            continue;
        };
        let mut full = seat.wall.clone();
        full.height = wall.height;
        layered::fits(&full, std::slice::from_ref(h), units, band, families)
            .map_err(|e| in_part(seated, e))?;
        let through = across(&seat.wall);
        for (at, (part, (base, own))) in wall.parts.iter().zip(&mut out).enumerate() {
            let top = units.from_q0(part.top())?;
            if head <= *base || foot >= top || !overlap(across(&part.wall), through) {
                continue;
            }
            let share = if at == seated {
                Share::of(h)
            } else {
                moved_into(h, &part.wall, units)?
            };
            own.push(share.lowered(*base)?);
        }
    }
    Ok(out)
}

/// `error` with part `at` named in front.
fn in_part(at: usize, error: GeometryError) -> GeometryError {
    GeometryError {
        code: error.code,
        message: format!("part {at}: {}", error.message),
    }
}

/// A part's face `face` under the stacked wall's operation `op`: the first part's by its own role,
/// as the wall's, and each part above's as `part.<at>.<role>`.
fn renamed(op: OpId, at: usize, face: &FaceName) -> Result<FaceName, GeometryError> {
    if at == 0 {
        return name(op, &face.role);
    }
    name(op, &format!("part.{at}.{}", face.role))
}

/// The plane `plane` raised by `up` grid steps.
fn raised(plane: &GridPlane, up: i64) -> Result<GridPlane, GeometryError> {
    let too_big = || fault("TooBig", "a part's face raised past the grid");
    let offset = plane.normal[2]
        .checked_mul(i128::from(up))
        .and_then(|rise| plane.offset.checked_add(rise))
        .ok_or_else(too_big)?;
    carrier(plane.normal, offset)
}

/// The names of a stacked wall's faces: each part's, as a layered wall's ([`layered::names`]),
/// under the stacked wall's operation ([`renamed`]), sorted by name.
///
/// # Errors
/// `Naming` when a name cannot be made.
pub(super) fn names(recipe: &Recipe, wall: &Stacked) -> Result<Vec<FaceName>, GeometryError> {
    let op = op_id(recipe)?;
    let mut names = Vec::new();
    for (at, part) in wall.parts.iter().enumerate() {
        for face in layered::names(&part.recipe, &part.wall)? {
            names.push(renamed(op, at, &face)?);
        }
    }
    names.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(names)
}

/// One part as the body lists it: its base in the building grid's steps and the body its layered
/// wall was built from.
#[derive(Serialize)]
struct PartBody {
    base: i64,
    body: serde_json::Value,
}

/// A stacked wall's body bytes.
#[derive(Serialize)]
struct StackBody {
    parts: Vec<PartBody>,
}

/// Builds a stacked wall with the doors `hosted` in it, on `engine`, as the module header says.
///
/// # Errors
/// A part's refusals as a layered wall's ([`layered::build`]), with the part named in front; the
/// openings' refusals; `TooBig` past the grid.
pub(super) fn build<E: Engine>(
    engine: &mut E,
    recipe: &Recipe,
    wall: &Stacked,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<Built, GeometryError> {
    let op = op_id(recipe)?;
    let shares = per_part(wall, hosted, units, band, families)?;
    let mut bodies = Vec::with_capacity(wall.parts.len());
    let mut names = Vec::new();
    let mut displays: Vec<Display> = Vec::new();
    let mut bounds: Option<Bounds> = None;
    for (at, (part, (base, own))) in wall.parts.iter().zip(shares).enumerate() {
        let mut lifted = Lifted {
            engine: &mut *engine,
            up: base,
        };
        let built = layered::build(
            &mut lifted,
            &part.recipe,
            &part.wall,
            &handed(&own),
            units,
            band,
            families,
        )
        .map_err(|e| in_part(at, e))?;
        for face in &built.names {
            names.push(renamed(op, at, face)?);
        }
        let body = serde_json::from_slice(&built.body)
            .map_err(|e| fault("BadBody", format!("part {at}'s body: {e}")))?;
        bodies.push(PartBody { base, body });
        bounds = Some(match bounds {
            None => built.bounds,
            Some(so_far) => widened(so_far, &built.bounds),
        });
        // Each part's displays, the fine and the coarse, go into the wall's of the same detail;
        // the first part's are the wall's to start from.
        for display in built.displays {
            let Some(into) = displays.iter_mut().find(|into| into.lod == display.lod) else {
                displays.push(display);
                continue;
            };
            // A part whose plan is drawn apart from its solids (piece A259) makes the wall's
            // so: every part's plan pieces then, in the parts' order.
            let theirs =
                (!display.plan.is_empty() || !into.plan.is_empty()).then(|| display.plan_pieces());
            if theirs.is_some() && into.plan.is_empty() {
                into.plan = into.plan_pieces();
            }
            into.plan.extend(theirs.unwrap_or_default());
            let [first, _] = layered::append(&mut into.mesh, &display.mesh)?;
            for mut drawn in display.parts {
                drawn.triangles[0] = drawn.triangles[0]
                    .checked_add(first)
                    .ok_or_else(|| fault("TooBig", "a mesh with too many triangles"))?;
                into.parts.push(drawn);
            }
            into.deviation = into.deviation.max(display.deviation);
        }
    }
    names.sort_by(|a, b| a.name.cmp(&b.name));
    let outline = outline(wall)?;
    for display in &mut displays {
        display.outline.clone_from(&outline);
        // The wall's outline is its own, not a part's: the plan strokes it whole.
        display.lines.clear();
    }
    let bounds = bounds.ok_or_else(|| fault("EmptyShape", "a stacked wall with no part"))?;
    let body = serde_json::to_vec(&StackBody { parts: bodies })
        .map_err(|e| fault("BadBody", e.to_string()))?;
    Ok(Built {
        body,
        bounds,
        names,
        displays,
    })
}

/// `a` widened to hold `b` too.
fn widened(a: Bounds, b: &Bounds) -> Bounds {
    let mut out = a;
    for (lo, other) in out.min.iter_mut().zip(b.min) {
        *lo = (*lo).min(other);
    }
    for (hi, other) in out.max.iter_mut().zip(b.max) {
        *hi = (*hi).max(other);
    }
    out
}

/// A stacked wall's outline seen from above: the strip from the farthest exterior face of any part
/// to the farthest interior face, each corner the nearest whole millimetre.
fn outline(wall: &Stacked) -> Result<Vec<[i64; 2]>, GeometryError> {
    let (exterior, interior) = wall.outer();
    let (corners, _) = wall.plan.strip(exterior, interior)?;
    Ok(corners
        .iter()
        .map(|&[x, y]| [wall_plan::nearest_mm(x).0, wall_plan::nearest_mm(y).0])
        .collect())
}

/// Each layer of each part, from the first part up, with the openings of `hosted` cut through
/// the parts they reach ([`layered::solids_hosting`]), standing in its band, its faces named as
/// [`names`] names them.
///
/// # Errors
/// As [`build`].
pub(super) fn solids_hosting<E: Engine>(
    engine: &mut E,
    recipe: &Recipe,
    wall: &Stacked,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<Vec<LayerSolid<E::Solid>>, GeometryError> {
    let op = op_id(recipe)?;
    let shares = per_part(wall, hosted, units, band, families)?;
    let mut out = Vec::new();
    for (at, (part, (base, own))) in wall.parts.iter().zip(shares).enumerate() {
        let mut lifted = Lifted {
            engine: &mut *engine,
            up: base,
        };
        let solids = layered::solids_hosting(
            &mut lifted,
            &part.recipe,
            &part.wall,
            &handed(&own),
            units,
            band,
            families,
        )
        .map_err(|e| in_part(at, e))?;
        for mut layer in solids {
            layer.solid.faces = layer
                .solid
                .faces
                .iter()
                .map(|face| {
                    Ok(NamedFace {
                        plane: raised(&face.plane, base)?,
                        name: renamed(op, at, &face.name)?,
                    })
                })
                .collect::<Result<_, GeometryError>>()?;
            out.push(layer);
        }
    }
    Ok(out)
}

/// Whether the elements `hosted` fit in `wall`: each part asked as a layered wall
/// ([`layered::fits`]) with the openings that reach it.
///
/// # Errors
/// As [`build`]'s openings.
pub(super) fn fits(
    wall: &Stacked,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<(), GeometryError> {
    for (at, (part, (_, own))) in wall
        .parts
        .iter()
        .zip(per_part(wall, hosted, units, band, families)?)
        .enumerate()
    {
        layered::fits(&part.wall, &handed(&own), units, band, families)
            .map_err(|e| in_part(at, e))?;
    }
    Ok(())
}

/// Where the elements `hosted` cut openings in `wall`, one [`Opened`] each, in the order of their
/// keys: each part's, raised to the wall's base, an opening that spans parts from the lowest
/// foot to the highest head it has in any of them.
///
/// # Errors
/// As [`fits`].
pub(super) fn opened(
    wall: &Stacked,
    hosted: &[Hosted<'_>],
    units: Units,
    band: i64,
    families: &dyn FamilySource,
) -> Result<Vec<Opened>, GeometryError> {
    let past = || fault("TooBig", "an opening past the grid");
    let shares = per_part(wall, hosted, units, band, families)?;
    let mut out: Vec<Opened> = Vec::new();
    for (at, (part, (_, own))) in wall.parts.iter().zip(shares).enumerate() {
        // An opening's foot and head are read in construct-params' steps, as a part's base is.
        let base = part.base;
        for mut found in layered::opened(&part.wall, &handed(&own), units, band, families)
            .map_err(|e| in_part(at, e))?
        {
            found.foot = found.foot.checked_add(base).ok_or_else(past)?;
            found.head = found.head.checked_add(base).ok_or_else(past)?;
            match out.iter_mut().find(|o| o.key == found.key) {
                Some(so_far) => {
                    so_far.low = so_far.low.min(found.low);
                    so_far.high = so_far.high.max(found.high);
                    so_far.foot = so_far.foot.min(found.foot);
                    so_far.head = so_far.head.max(found.head);
                }
                None => out.push(found),
            }
        }
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(out)
}
