//! A layered wall's recipe filled with where the elements its top and base are attached to reach
//! over it (job 28.4; construct-walls' `attach` says what the other program does). The
//! regenerator fills a wall's recipe through [`fill`] before building it, after its joints, and
//! lists every ID its record names in the wall's `reads` row, so a change to any of them (a floor
//! moved, its type made thicker, its outline edited, the floor deleted or put back) builds the
//! wall again.
//!
//! What it promises:
//!
//! - The IDs come from the wall's stored attachments (construct-walls' `Attached`, the recipe
//!   argument [`ATTACHED`]); the filled arguments [`TOPS`] and [`BASES`] are derived, never
//!   stored: one in a stored record is dropped first.
//! - Each ID is looked for among the floors, the ceilings and the roofs, as of the state read
//!   ([`At`]). One that is not there (deleted) is passed over, so the wall goes back to its own top
//!   or base there, with no warning, as the other program's does; it stays listed, so putting the
//!   element back attaches the wall again.
//! - A floor's or a ceiling's reach is its outline and its holes in the wall's plan (its corners
//!   less the wall's placement), and the height it gives the wall: for a top its underside, for a
//!   base its top, each up from the wall's base. A floor's top is its level's elevation plus its
//!   offset and its underside its type's total thickness lower; a ceiling's upper face stands its
//!   type's total thickness above its exposed face, so the same rule reads it (construct-regen's
//!   `levels` places both).
//! - A roof's reaches are each flat piece of each plane of its underside for a top, of its top face
//!   for a base (construct-roofs' `bottom_shape`, and `shape` with its type's layers), in the
//!   wall's plan as a floor's are, and the height each gives: one height where the roof is flat,
//!   else the plane through three of the piece's corners (`through`), up from the wall's base. Its
//!   faces cross its footprint's edges at its base, its level's elevation plus its offset
//!   (construct-regen's `levels`). A wall attached to a pitched roof's underside is one sloped face
//!   in that plane (construct-standard 02-walls, read from the other program, 2027, 12 Dec 2026).
//! - A sloped or shape-edited floor or ceiling, and a shape-edited roof, are refused for now
//!   (`AttachSloped`): their faces are triangles of their own, filled by a later piece.
//!
//! Depends on construct-regen's readers (`parameters`, `levels`, `floor_plan`), construct-roofs
//! (a roof's faces and its type's layers) and construct-walls' stored attachments and heights.
//! Interim: walls and toposolids are not attached to yet, nor sloped floors and ceilings or
//! shape-edited roofs (later pieces of job 28.4).

use crate::floor_plan::FloorPlan;
use crate::levels;
use crate::parameters::{self, At};
use crate::wall_plan::{BASES, TOPS};
use construct_model::element::{Element, Placement};
use construct_model::geometry::{GeometryError, Recipe};
use construct_params::{Length, Value};
use construct_walls::{ATTACHED, Attached, End};
use kit_core::Id;
use kit_store::{Reader, StoreError};
use serde_json::{Map, Value as Json};
use std::collections::BTreeSet;

/// The kinds an attached element is looked for among, in order: construct-slabs' floor and
/// ceiling records (`FLOOR_KIND`, `CEILING_KIND`) and construct-roofs' roof records
/// (`ROOF_KIND`).
const TARGET_KINDS: [&str; 3] = ["floor", "ceiling", construct_roofs::ROOF_KIND];

fn failure(code: &str, message: String) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message,
    }
}

/// A placement's plan point in grid steps.
fn placed_at(placement: &Placement) -> Option<[i64; 2]> {
    Some([
        Length::checked_from_mm(placement.x)?.steps(),
        Length::checked_from_mm(placement.y)?.steps(),
    ])
}

/// A length in steps as a stored length.
fn stored(steps: i64) -> Json {
    Json::String(Value::Length(Length::from_steps(steps)).stored())
}

/// The filled argument [`TOPS`] or [`BASES`] for `end`.
const fn key(end: End) -> &'static str {
    match end {
        End::Top => TOPS,
        End::Base => BASES,
    }
}

/// `recipe` (a layered wall's, `element`'s) with its [`TOPS`] and [`BASES`] filled from the
/// elements its record attaches it to, as of `at`, and the IDs it names. `base` is the wall's
/// base's height above the project's zero, as its built row holds it.
///
/// # Errors
///
/// A [`StoreError`] when the store fails. The wall's own failure (its stored attachments not
/// read, no base height, a target that cannot be placed or read, a sloped one) is the first
/// value, with the IDs read so far.
pub async fn fill<R: Reader>(
    reader: &mut R,
    (project, document): (&Id, &Id),
    element: &Element,
    recipe: Recipe,
    base: Option<Length>,
    at: At,
) -> Result<(Result<Recipe, GeometryError>, BTreeSet<String>), StoreError> {
    let mut out = recipe;
    out.args.remove(TOPS);
    out.args.remove(BASES);
    let mut read = BTreeSet::new();
    let attached = match Attached::of(out.args.get(ATTACHED)) {
        Ok(attached) => attached,
        Err(e) => return Ok((Err(failure("BadAttached", e.to_string())), read)),
    };
    if attached.is_empty() {
        return Ok((Ok(out), read));
    }
    let (Some(base), Some(wall_at)) = (base, placed_at(&element.placement)) else {
        return Ok((
            Err(failure(
                "NoLevel",
                "it is attached, and its base's height or place cannot be read".to_owned(),
            )),
            read,
        ));
    };
    for end in End::ALL {
        let mut listed = Vec::new();
        for id in attached.at(end) {
            read.insert(id.clone());
            let Ok(target_id) = Id::parse(id) else {
                continue;
            };
            let mut target = None;
            for kind in TARGET_KINDS {
                target =
                    parameters::read_at(reader, project, document, kind, &target_id, at).await?;
                if target.is_some() {
                    break;
                }
            }
            // An element that is gone leaves the wall its own top or base there.
            let Some(target) = target else {
                continue;
            };
            let wall = (base, wall_at);
            // The record's own kind says what it is.
            if target.kind == construct_roofs::ROOF_KIND {
                match roof_reaches(reader, (project, document), &target, end, wall, at).await? {
                    Ok(reaches) => listed.extend(reaches),
                    Err(e) => return Ok((Err(e), read)),
                }
                continue;
            }
            match reach_of(reader, (project, document), &target, end, wall, at).await? {
                Ok(reach) => listed.push(reach),
                Err(e) => return Ok((Err(e), read)),
            }
        }
        if !listed.is_empty() {
            out.args.insert(key(end).to_owned(), Json::Array(listed));
        }
    }
    Ok((Ok(out), read))
}

/// Where `target`, a roof, reaches over a wall whose base is `base` high and whose frame is at
/// `wall_at` (this module's header): each flat piece of its underside for a top, of its top face
/// for a base, as the filled argument writes it.
async fn roof_reaches<R: Reader>(
    reader: &mut R,
    (project, document): (&Id, &Id),
    target: &Element,
    end: End,
    (base, wall_at): (Length, [i64; 2]),
    at: At,
) -> Result<Result<Vec<Json>, GeometryError>, StoreError> {
    let named = |why: &str| {
        failure(
            "BadAttached",
            format!(
                "its {} is attached to {}, which {why}",
                end.word(),
                target.id
            ),
        )
    };
    let placed = match levels::placed(reader, project, document, target, at).await? {
        Ok(placed) => placed,
        Err(e) => return Ok(Err(named(&format!("cannot be placed: {}", e.message)))),
    };
    let roof = match construct_roofs::roof_of(&target.recipe) {
        Ok(roof) => roof,
        Err(e) => return Ok(Err(named(&format!("cannot be read: {e}")))),
    };
    if roof.edits().is_some() {
        return Ok(Err(failure(
            "AttachSloped",
            format!(
                "its {} is attached to {}, which is shape-edited: a wall is not attached to a shape-edited roof yet",
                end.word(),
                target.id
            ),
        )));
    }
    let shape = match end {
        End::Top => construct_roofs::bottom_shape(&roof),
        End::Base => match roof_layers(reader, (project, document), target, at).await? {
            Ok(layers) => construct_roofs::shape(&roof, &layers),
            Err(why) => return Ok(Err(named(&format!("cannot be read: {why}")))),
        },
    };
    let shape = match shape {
        Ok(shape) => shape,
        Err(e) => return Ok(Err(named(&format!("cannot be shaped: {e}")))),
    };
    let (Some(elevation), Some(target_at)) = (placed.elevation, placed_at(&target.placement))
    else {
        return Ok(Err(named("has no height or place")));
    };
    let Some(lift) = elevation.steps().checked_sub(base.steps()) else {
        return Ok(Err(named("is beyond the grid")));
    };
    let mut out = Vec::new();
    for plane in &shape.planes {
        for piece in &plane.pieces {
            match piece_reach(piece, (target_at, wall_at), lift) {
                Some(reach) => out.push(reach),
                None => return Ok(Err(named("is beyond the grid"))),
            }
        }
    }
    Ok(Ok(out))
}

/// The layers of `target`'s roof type, or why they cannot be read.
async fn roof_layers<R: Reader>(
    reader: &mut R,
    (project, document): (&Id, &Id),
    target: &Element,
    at: At,
) -> Result<Result<construct_slabs::Layers, String>, StoreError> {
    let Some(type_id) = parameters::type_of(target) else {
        return Ok(Err("it names no roof type".to_owned()));
    };
    let context = match parameters::read_context_at(reader, project, document, at).await? {
        Ok(context) => context,
        Err(why) => return Ok(Err(why)),
    };
    Ok(
        match parameters::read_type_at(reader, project, document, &type_id, &context, at).await? {
            Ok(ty) => construct_roofs::layers_of(&ty).map_err(|e| e.to_string()),
            Err(why) => Err(why),
        },
    )
}

/// One flat piece of a roof's face (its corners in grid steps in the roof's frame, up from its
/// base) as a reach over a wall: moved from the roof's frame at `target_at` into the wall's at
/// `wall_at`, and up by `lift` (the roof's base above the wall's). One height where the piece is
/// level (`at`), else the plane through its first corner and the first two after it whose plan
/// points are not in line with it (`through`). `None` beyond the grid, or for a piece with no
/// area in plan.
fn piece_reach(
    piece: &[[i64; 3]],
    ([tx, ty], [wx, wy]): ([i64; 2], [i64; 2]),
    lift: i64,
) -> Option<Json> {
    let moved = piece
        .iter()
        .map(|&[x, y, z]| {
            Some([
                x.checked_add(tx)?.checked_sub(wx)?,
                y.checked_add(ty)?.checked_sub(wy)?,
                z.checked_add(lift)?,
            ])
        })
        .collect::<Option<Vec<[i64; 3]>>>()?;
    let &[_, _, first] = moved.first()?;
    let mut reach = Map::new();
    if moved.iter().all(|&[_, _, z]| z == first) {
        reach.insert("at".to_owned(), stored(first));
    } else {
        let a = *moved.first()?;
        let three = (1..moved.len().saturating_sub(1)).find_map(|i| {
            let (b, c) = (*moved.get(i)?, *moved.get(i.checked_add(1)?)?);
            construct_walls::Height::plane([a, b, c]).map(|_| [a, b, c])
        })?;
        let point = |p: [i64; 3]| Json::Array(p.iter().map(|&v| stored(v)).collect());
        reach.insert(
            "through".to_owned(),
            Json::Array(three.iter().map(|&p| point(p)).collect()),
        );
    }
    reach.insert(
        "outline".to_owned(),
        Json::Array(
            moved
                .iter()
                .map(|&[x, y, _]| Json::Array(vec![stored(x), stored(y)]))
                .collect(),
        ),
    );
    Some(Json::Object(reach))
}

/// Where `target` (a floor or a ceiling) reaches over a wall whose base is `base` high and whose
/// frame is at `wall_at`, as the filled argument writes it.
async fn reach_of<R: Reader>(
    reader: &mut R,
    (project, document): (&Id, &Id),
    target: &Element,
    end: End,
    (base, wall_at): (Length, [i64; 2]),
    at: At,
) -> Result<Result<Json, GeometryError>, StoreError> {
    let named = |why: &str| {
        failure(
            "BadAttached",
            format!(
                "its {} is attached to {}, which {why}",
                end.word(),
                target.id
            ),
        )
    };
    let placed = match levels::placed(reader, project, document, target, at).await? {
        Ok(placed) => placed,
        Err(e) => return Ok(Err(named(&format!("cannot be placed: {}", e.message)))),
    };
    let recipe = match parameters::recipe_at(reader, project, document, target, at).await? {
        Ok(recipe) => recipe,
        Err(e) => return Ok(Err(named(&format!("cannot be read: {}", e.message)))),
    };
    let plan = match levels::filled(&recipe, &placed).and_then(|r| FloorPlan::of(&r)) {
        Ok(plan) => plan,
        Err(e) => return Ok(Err(named(&format!("cannot be read: {}", e.message)))),
    };
    if !plan.tops.is_empty() || !plan.faces.is_empty() {
        return Ok(Err(failure(
            "AttachSloped",
            format!(
                "its {} is attached to {}, which slopes or is shape-edited: a wall is not attached to a sloped floor or ceiling yet",
                end.word(),
                target.id
            ),
        )));
    }
    let (Some(top), Some(total), Some(target_at)) =
        (placed.elevation, plan.total(), placed_at(&target.placement))
    else {
        return Ok(Err(named("has no height or place")));
    };
    let height = match end {
        End::Top => top.steps().checked_sub(total),
        End::Base => Some(top.steps()),
    }
    .and_then(|h| h.checked_sub(base.steps()));
    let Some(height) = height else {
        return Ok(Err(named("is beyond the grid")));
    };
    let shift = |[x, y]: [i64; 2]| -> Option<Json> {
        let [tx, ty] = target_at;
        let [wx, wy] = wall_at;
        let x = x.checked_add(tx)?.checked_sub(wx)?;
        let y = y.checked_add(ty)?.checked_sub(wy)?;
        Some(Json::Array(vec![stored(x), stored(y)]))
    };
    let ring = |corners: &[crate::floor_plan::PlanCorner]| -> Option<Json> {
        Some(Json::Array(
            corners
                .iter()
                .map(|c| shift(c.at))
                .collect::<Option<Vec<_>>>()?,
        ))
    };
    let (Some(outline), Some(holes)) = (
        ring(plan.outer()),
        plan.holes()
            .iter()
            .map(|hole| ring(hole))
            .collect::<Option<Vec<_>>>(),
    ) else {
        return Ok(Err(named("is beyond the grid")));
    };
    let mut reach = Map::new();
    reach.insert("at".to_owned(), stored(height));
    if !holes.is_empty() {
        reach.insert("holes".to_owned(), Json::Array(holes));
    }
    reach.insert("outline".to_owned(), outline);
    Ok(Ok(Json::Object(reach)))
}
