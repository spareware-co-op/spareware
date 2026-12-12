//! The command that sets a placed wall's base and top (plan job 25.5, piece A243): the
//! Constraints of its properties (Base Constraint, Base Offset, Top Constraint, Unconnected
//! Height, Top Offset) and its shape arrows in a section or an elevation. One entry, so one undo
//! takes it back ([`crate::cloud::undo`]).
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `wall.levels` | `element` (a wall); any of `level` (its base's level), `offset` (its base's offset), `top` (its top's level), `top_offset` (its top's offset), `height` (an unconnected top's height), `base_extension`, `top_extension` (its Base and Top Extension Distance) | The wall: its base tie, its top tie or its height, its extension; the curtain systems on it tied as its base is, in the same entry |
//!
//! As the other program's, read in its 2027 on 12 Dec 2026 (construct-standard 02-walls "Once it
//! is placed"):
//! - `level` alone keeps the base's offset; `offset` alone keeps its level. A wall on no level
//!   needs a `level` for its base.
//! - An unconnected top keeps its height when the base changes, so it moves with the base; the
//!   base's shape arrow keeps the top where it was by sending `offset` and `height` together (the
//!   other program's S1: dragged down 368.3, Base Offset -368.3 and Unconnected Height 3268.3).
//! - `top` ties the top to that level, at `top_offset` or the offset it had (0 for a top that was
//!   unconnected); `height` makes the top unconnected at that height. `top_offset` alone needs a
//!   top on a level, as the other program greys Top Offset out while the top is unconnected.
//!
//! - `base_extension` and `top_extension` (job 28.35) are the wall's Base and Top Extension
//!   Distance: how far its type's layers unlocked at their bottom and at their top run past its
//!   base and its top (construct-walls' `Extends`; the builders read them as construct-regen's
//!   `wall_plan::Extension`). Any length is taken, as there (a layer taken to nothing is gone).
//!   Each is editable only while the type has a layer unlocked at that edge: the other program
//!   greys it out otherwise, so it is refused here. Kept in the wall's recipe (`extension`), each
//!   left out at 0: a type locked again keeps them, and they do nothing until it is unlocked.
//!
//! Refused: an element that is not a wall with a top, both `top` and `height`, none of the
//! arguments, a level not in the model, typed text that is not a length, a top at or below its
//! base, an extension distance its type has no layer unlocked for, and what the builders would
//! refuse, in their words. Another person's claim on the wall refuses it, as every wall
//! command.
use super::{Answer, Args, Run, builds, length, need, why};
use crate::cloud::{curtains, levels};
use construct_categories::WALLS;
use construct_levels::{Length, Tie, base_of, top_of, write_base, write_top};
use construct_model::element::Element;
use construct_model::geometry::Recipe;
use construct_params::Value;
use construct_regen::joins::recipe_at;
use construct_regen::levels as placing;
use construct_regen::parameters::{self as records, At, Context};
use construct_regen::wall_plan::{EXTENSION, Extension};
use construct_walls::{assembly_of, is_stacked_type};
use kit_store::{StoreError, Txn};
use serde_json::json;

/// The command the Constraints rows and the shape arrows send.
pub(super) const LEVELS: &str = "wall.levels";

/// The recipe argument a wall's height is: a stored length, or its top tie read.
const HEIGHT: &str = "height";

/// Sets a wall's base and top (this module's header).
pub(super) async fn set_levels<T: Txn>(
    run: &mut Run<'_, T>,
    context: &Context,
    args: Args,
) -> Answer {
    let mut record = match the_wall(run, &args).await? {
        Ok(record) => record,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Err(refusal) = set_extension(run, context, &args, &mut record).await? {
        return Ok(Err(refusal));
    }
    let new_base = match set_base(run, &args, &mut record).await? {
        Ok(tie) => tie,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Err(refusal) = set_top(run, &args, &mut record).await? {
        return Ok(Err(refusal));
    }
    if let Err(refusal) =
        levels::top_is_above_base(run.txn, run.project, run.document, &record).await?
    {
        return Ok(Err(refusal));
    }
    let built = match recipe_at(run.txn, run.project, run.document, &record, At::Now).await? {
        Ok(filled) => wall_builds(&filled),
        Err(failed) => Err(failed.message),
    };
    if let Err(refusal) = built {
        return Ok(Err(refusal));
    }
    let mut applied = match run.put_claimed(&record).await? {
        Ok(applied) => applied,
        Err(refusal) => return Ok(Err(refusal)),
    };
    // Each curtain system on the wall stands on the wall's level, so it is tied as the wall is.
    let on = std::slice::from_ref(&record.id);
    if let Some(tie) = &new_base {
        for (mut system, _) in
            curtains::systems_on(run.txn, run.project, run.document, Some(on)).await?
        {
            write_base(&mut system.props, Some(tie));
            system.level = 0;
            match run.put_claimed(&system).await? {
                Ok(more) => {
                    applied.changes.extend(more.changes);
                    applied.claims.extend(more.claims);
                }
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
    }
    if let Err(refusal) =
        curtains::systems_still_build(run.txn, run.project, run.document, Some(on)).await?
    {
        return Ok(Err(refusal));
    }
    Ok(Ok(applied))
}

/// The wall the command names, with a top, and something to set; or why not.
async fn the_wall<T: Txn>(
    run: &mut Run<'_, T>,
    args: &Args,
) -> Result<Result<Element, String>, StoreError> {
    let id = match need(args.element.clone(), "a wall") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some((_, record)) = run.current(&id).await? else {
        return Ok(Err(format!("{id} is not in this model.")));
    };
    if records::category_of(&record.recipe).ok() != Some(WALLS)
        || !record.recipe.args.contains_key(HEIGHT)
    {
        return Ok(Err(format!(
            "{} is not a wall with a top, so it has no base and top to set.",
            record.name
        )));
    }
    let base_given = args.level.is_some() || args.offset.is_some();
    let top_given = args.top.is_some() || args.top_offset.is_some() || args.height.is_some();
    let extension_given = args.base_extension.is_some() || args.top_extension.is_some();
    if !base_given && !top_given && !extension_given {
        return Ok(Err(
            "This command needs a base (`level`, `offset`), a top (`top`, `top_offset`, `height`) or an extension distance (`base_extension`, `top_extension`)."
                .to_owned(),
        ));
    }
    Ok(Ok(record))
}

/// Writes the base the command gives into `record`: the level given or kept, at the offset given
/// or kept. The new tie, or none when the command gives no base.
async fn set_base<T: Txn>(
    run: &mut Run<'_, T>,
    args: &Args,
    record: &mut Element,
) -> Result<Result<Option<Tie>, String>, StoreError> {
    if args.level.is_none() && args.offset.is_none() {
        return Ok(Ok(None));
    }
    let base_now = match base_of(record) {
        Ok(base) => base,
        Err(e) => return Ok(Err(format!("{}: {e}", record.name))),
    };
    let level = match &args.level {
        Some(level) => {
            match levels::tie_of_new(run.txn, run.project, run.document, Some(level)).await? {
                Ok(Some(tie)) => Some(tie.level),
                Ok(None) => {
                    return Ok(Err(format!(
                        "{}'s base stands on a level: name one.",
                        record.name
                    )));
                }
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
        None => base_now.as_ref().map(|base| base.level.clone()),
    };
    let Some(level) = level else {
        return Ok(Err(format!(
            "{} stands on no level: give its base one with `level`.",
            record.name
        )));
    };
    let offset = match args.offset.as_deref().map(length) {
        Some(Ok(offset)) => offset,
        Some(Err(refusal)) => return Ok(Err(refusal)),
        None => base_now
            .as_ref()
            .map_or_else(|| Length::from_steps(0), |base| base.offset),
    };
    let tie = Tie { level, offset };
    write_base(&mut record.props, Some(&tie));
    // The tie is the level from now on; an old integer is not written again.
    record.level = 0;
    Ok(Ok(Some(tie)))
}

/// Writes the top the command gives into `record`: tied to a level, or unconnected at a height,
/// or the offset of a top on a level.
async fn set_top<T: Txn>(
    run: &mut Run<'_, T>,
    args: &Args,
    record: &mut Element,
) -> Result<Result<(), String>, StoreError> {
    let top_now = match top_of(record) {
        Ok(top) => top,
        Err(e) => return Ok(Err(format!("{}: {e}", record.name))),
    };
    let tied = placing::reads_top(&record.recipe);
    let top_offset = match args.top_offset.as_deref().map(length).transpose() {
        Ok(offset) => offset,
        Err(refusal) => return Ok(Err(refusal)),
    };
    match (&args.top, &args.height) {
        (Some(_), Some(_)) => Ok(Err(
            "A wall's top is tied to a level or given as a height, not both.".to_owned(),
        )),
        (Some(level), None) => {
            if let Err(refusal) =
                levels::level_now(run.txn, run.project, run.document, level).await?
            {
                return Ok(Err(refusal));
            }
            let kept = top_now.filter(|_| tied).map(|top| top.offset);
            let offset = top_offset.or(kept).unwrap_or_else(|| Length::from_steps(0));
            write_top(
                &mut record.props,
                Some(&Tie {
                    level: level.clone(),
                    offset,
                }),
            );
            record
                .recipe
                .args
                .insert(HEIGHT.to_owned(), placing::top_arg());
            Ok(Ok(()))
        }
        (None, Some(text)) => Ok(unconnected(record, text, top_offset.is_some())),
        (None, None) => {
            let Some(offset) = top_offset else {
                return Ok(Ok(()));
            };
            let Some(top) = top_now.filter(|_| tied) else {
                return Ok(Err(format!(
                    "{}'s top is unconnected, so it has no top offset: tie it to a level first.",
                    record.name
                )));
            };
            write_top(&mut record.props, Some(&Tie { offset, ..top }));
            Ok(Ok(()))
        }
    }
}

/// Writes the Base and Top Extension Distance the command gives into `record`'s recipe
/// ([`EXTENSION`], each left out at 0), or why not: each needs a layer of the wall's type unlocked
/// at that edge.
async fn set_extension<T: Txn>(
    run: &mut Run<'_, T>,
    context: &Context,
    args: &Args,
    record: &mut Element,
) -> Result<Result<(), String>, StoreError> {
    let (base, top) = (
        args.base_extension.as_deref(),
        args.top_extension.as_deref(),
    );
    if base.is_none() && top.is_none() {
        return Ok(Ok(()));
    }
    let Some(type_id) = records::type_of(record) else {
        return Ok(Err(format!("{} names no wall type.", record.name)));
    };
    let ty = match records::read_type(run.txn, run.project, run.document, &type_id, context).await?
    {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let unlocked = if is_stacked_type(&ty) {
        (false, false)
    } else {
        match assembly_of(&ty) {
            Ok(assembly) => (
                assembly.layers().iter().any(|layer| layer.extends.bottom()),
                assembly.layers().iter().any(|layer| layer.extends.top()),
            ),
            Err(e) => return Ok(Err(why(e))),
        }
    };
    let mut now = match Extension::read(record.recipe.args.get(EXTENSION)) {
        Ok(now) => now,
        Err(failed) => return Ok(Err(format!("{}: {}", record.name, failed.message))),
    };
    for (text, open, name, slot) in [
        (base, unlocked.0, "Base", &mut now.base),
        (top, unlocked.1, "Top", &mut now.top),
    ] {
        let Some(text) = text else {
            continue;
        };
        if !open {
            let edge = if name == "Base" { "bottom" } else { "top" };
            return Ok(Err(format!(
                "{}'s type has no layer unlocked at its {edge}, so its {name} Extension Distance cannot be set.",
                record.name
            )));
        }
        *slot = match length(text) {
            Ok(given) => given.steps(),
            Err(refusal) => return Ok(Err(refusal)),
        };
    }
    let mut kept = serde_json::Map::new();
    for (key, steps) in [("base", now.base), ("top", now.top)] {
        if steps != 0 {
            kept.insert(
                key.to_owned(),
                json!(Value::Length(Length::from_steps(steps)).stored()),
            );
        }
    }
    if kept.is_empty() {
        record.recipe.args.remove(EXTENSION);
    } else {
        record
            .recipe
            .args
            .insert(EXTENSION.to_owned(), serde_json::Value::Object(kept));
    }
    Ok(Ok(()))
}

/// Makes `record`'s top unconnected at the typed `height`, or why not.
fn unconnected(record: &mut Element, text: &str, with_offset: bool) -> Result<(), String> {
    if with_offset {
        return Err(
            "A top offset is measured from a top level; an unconnected top has none.".to_owned(),
        );
    }
    let height = length(text)?;
    if height <= Length::from_steps(0) {
        return Err(format!(
            "{} would be {height} high: a top is above its base.",
            record.name
        ));
    }
    write_top(&mut record.props, None);
    record
        .recipe
        .args
        .insert(HEIGHT.to_owned(), json!(Value::Length(height).stored()));
    Ok(())
}

/// Whether the builders take the wall's filled recipe, in their words if not.
pub(super) fn wall_builds(filled: &Recipe) -> Result<(), String> {
    builds(filled).map_err(|failed| failed.message)
}
