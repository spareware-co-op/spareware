//! A wall's Cross-Section and Angle From Vertical (job 28.32, piece A253), as the other program's
//! palette sets them (read from its 2027, 12 Dec 2026): Cross-Section is Vertical or Slanted; Angle
//! From Vertical is there only while it is Slanted, starts at 0 each time a wall is made Slanted
//! (made Vertical and Slanted again it is 0 again), and takes any angle strictly between -90 and 90
//! degrees, refusing others in the other program's words. Kept in the wall's recipe as
//! [`SLANT`]: there while the wall is Slanted, left out while it is Vertical.
//!
//! Not built yet, and refused here in words naming the piece that builds it: a slanted curved wall
//! (A254), a slanted wall attached, with layers run past its top or base (A254), or hosting doors,
//! windows or openings (A255).

use super::{Answer, Args, Run, builds, layered_wall, need, with_arg};
use crate::cloud::hosting;
use construct_params::{Angle, Definition, Holder, Kind, Units, Value};
use construct_regen::joins::recipe_at;
use construct_regen::parameters::At;
use construct_regen::wall_plan::{EXTENSION, JOINS, SLANT, TOPS};
use construct_walls::ATTACHED;
use kit_core::Id as ParamId;
use kit_store::Txn;
use serde_json::json;

/// The command.
pub(super) const SLANT_COMMAND: &str = "wall.slant";

/// The other program's words for an angle out of range.
const RANGE: &str = "Please enter a value between -90.0° and 90.0°.";

/// Sets the wall's Cross-Section (`cross_section`: `vertical` or `slanted`) and Angle From
/// Vertical (`angle`, typed), either or both.
pub(super) async fn set_slant<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let id = match need(args.element.clone(), "a wall") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let record = match layered_wall(run, &id).await? {
        Ok(record) => record,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let slanted_now = record.recipe.args.contains_key(SLANT);
    let slanted = match args.cross_section.as_deref() {
        None => slanted_now,
        Some("vertical") => false,
        Some("slanted") => true,
        Some(other) => {
            return Ok(Err(format!(
                "Cross-Section is vertical or slanted, not {other}."
            )));
        }
    };
    if args.cross_section.is_none() && args.angle.is_none() {
        return Ok(Err(
            "This command needs a Cross-Section (`cross_section`) or an Angle From Vertical (`angle`)."
                .to_owned(),
        ));
    }
    if !slanted {
        if args.angle.is_some() {
            return Ok(Err(format!(
                "{} is vertical, so it has no Angle From Vertical: make its Cross-Section Slanted first.",
                record.name
            )));
        }
        let record = with_arg(&record, SLANT, None);
        return run.put_claimed(&record).await;
    }
    // Made Slanted, it starts at 0; kept Slanted, it keeps its angle unless one is given.
    let units = match args.angle.as_deref() {
        Some(typed) => match angle(typed) {
            Ok(units) => units,
            Err(refusal) => return Ok(Err(refusal)),
        },
        None if slanted_now => return Ok(Ok(kit_sync::Applied::default())),
        None => 0,
    };
    if let Some(refusal) = held(run, &record).await? {
        return Ok(Err(refusal));
    }
    let record = with_arg(
        &record,
        SLANT,
        Some(json!(Value::Angle(Angle::from_units(units)).stored())),
    );
    let filled = match recipe_at(run.txn, run.project, run.document, &record, At::Now).await? {
        Ok(filled) => filled,
        Err(failed) => return Ok(Err(failed.message)),
    };
    // The other program keeps a slanted wall joined, its solids following the slant at the
    // corner (construct-standard 02-walls): not built here yet.
    if filled.args.contains_key(JOINS) {
        return Ok(Err(format!(
            "{} cannot be slanted yet while it has another wall joined at an end (job 28.32, piece A254).",
            record.name
        )));
    }
    if let Err(failed) = builds(&filled) {
        return Ok(Err(failed.message));
    }
    run.put_claimed(&record).await
}

/// A typed Angle From Vertical in angle units, strictly between -90 and 90 degrees.
fn angle(typed: &str) -> Result<i64, String> {
    let id = ParamId::parse("wall-slant").map_err(|e| e.to_string())?;
    let definition = Definition::new(id, "Angle From Vertical", Kind::Angle, Holder::Instance)
        .map_err(|e| e.to_string())?;
    match definition.parse(typed, &Units::default()) {
        Ok(Value::Angle(angle))
            if angle.units().unsigned_abs()
                < (construct_dimensions::trig::HALF_TURN / 2).unsigned_abs() =>
        {
            Ok(angle.units())
        }
        Ok(_) => Err(RANGE.to_owned()),
        Err(e) => Err(e.to_string()),
    }
}

/// Why the wall cannot be slanted yet, if it cannot: what is not built for a slanted wall.
async fn held<T: Txn>(
    run: &mut Run<'_, T>,
    record: &construct_model::element::Element,
) -> Result<Option<String>, kit_store::StoreError> {
    let not_yet = |what: &str, piece: &str| {
        Some(format!(
            "{} cannot be slanted yet while it has {what} (job 28.32, piece {piece}).",
            record.name
        ))
    };
    if !record.recipe.args.contains_key("start") {
        return Ok(not_yet("a curved line", "A254"));
    }
    if record.recipe.args.contains_key(ATTACHED) || record.recipe.args.contains_key(TOPS) {
        return Ok(not_yet("its top or base attached", "A254"));
    }
    if record.recipe.args.contains_key(EXTENSION) {
        return Ok(not_yet("layers run past its top or base", "A254"));
    }
    if hosting::hosted_on(run.txn, run.project, run.document, &record.id).await? > 0 {
        return Ok(not_yet("doors, windows or openings in it", "A255"));
    }
    Ok(None)
}
