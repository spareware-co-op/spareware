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
//! - Each ID is looked for among the floors and the ceilings, as of the state read ([`At`]). One
//!   that is not there (deleted) is passed over, so the wall goes back to its own top or base
//!   there, with no warning, as the other program's does; it stays listed, so putting the element
//!   back attaches the wall again.
//! - A floor's or a ceiling's reach is its outline and its holes in the wall's plan (its corners
//!   less the wall's placement), and the height it gives the wall: for a top its underside, for a
//!   base its top, each up from the wall's base. A floor's top is its level's elevation plus its
//!   offset and its underside its type's total thickness lower; a ceiling's upper face stands its
//!   type's total thickness above its exposed face, so the same rule reads it (construct-regen's
//!   `levels` places both).
//! - A sloped or shape-edited floor or ceiling is refused for now (`AttachSloped`): its underside
//!   is not one height, and its reach is filled by the next piece.
//!
//! Depends on construct-regen's readers (`parameters`, `levels`, `floor_plan`) and construct-walls'
//! stored attachments. Interim: only floors and ceilings are attached to (roofs and walls next).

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
/// ceiling records (`FLOOR_KIND`, `CEILING_KIND`).
const TARGET_KINDS: [&str; 2] = ["floor", "ceiling"];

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
                target = parameters::read_at(reader, project, document, kind, &target_id, at).await?;
                if target.is_some() {
                    break;
                }
            }
            // An element that is gone leaves the wall its own top or base there.
            let Some(target) = target else {
                continue;
            };
            match reach_of(reader, (project, document), &target, end, (base, wall_at), at).await? {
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
            format!("its {} is attached to {}, which {why}", end.word(), target.id),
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
            corners.iter().map(|c| shift(c.at)).collect::<Option<Vec<_>>>()?,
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
