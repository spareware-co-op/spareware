//! The stacked wall type's command and a stacked wall's drawn recipe (job 14.5, piece A127): wall
//! types one above another in one wall (construct-walls' `Stack`), built part by part by
//! construct-regen's `stack`.
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `wall.type.stack` | `type`, `name`, `stack` | A stacked wall type: of the walls category, its parts in its `@system.stack` block, listing every parameter bound to walls, written as `wall.type.create` writes a wall type (the parameter table too when it grows) |
//!
//! `stack` is `{"align":"exterior-finish-face","parts":[{"type":"<wall type ID>","height":"900
//! mm"},{"type":"<wall type ID>","height":"rest","offset":"10 mm"}]}`, the parts from the base up:
//! `align` is the location line every part lays on the wall's line (construct-walls' keys), each
//! part's `height` typed text or `rest` for the one part that takes what the others leave, and its
//! `offset` typed text across the wall, positive toward the exterior (default `0`). Refused: an
//! element of that ID, a stack construct-walls refuses (fewer than two parts, no rest part or two,
//! a height not above zero, an offset too far), and a part whose type the document lacks, is not
//! of the walls category, has no layers or is itself stacked, in the data crates' words, the part
//! named in front.
//!
//! A wall of a stacked type is drawn by `wall.draw` ([`drawn_recipe`]).

use super::{Answer, Args, Run, add_type, length, need, stored_point, why};
use construct_categories::WALLS;
use construct_levels::Length;
use construct_model::geometry::Recipe;
use construct_regen::parameters::{self as records, Context};
use construct_regen::stack::{OP, PARTS, stack_arg};
use construct_types::ElementType;
use construct_walls::{
    LocationLine, PartHeight, Stack, StackPart, assembly_of, is_stacked_type, new_stacked_type,
    stack_of,
};
use kit_core::Id;
use kit_store::Txn;
use serde::Deserialize;
use std::collections::BTreeMap;

/// The command that makes a stacked wall type.
pub(super) const CREATE: &str = "wall.type.stack";

/// A stacked wall type's parts as a person sends them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StackArgs {
    align: String,
    parts: Vec<PartArgs>,
}

/// One part as a person sends it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartArgs {
    #[serde(rename = "type")]
    wall_type: String,
    height: String,
    offset: Option<String>,
}

/// The word a part's height is sent as when it takes the rest.
const REST: &str = "rest";

/// The stack `sent` names, checked by construct-walls; or the refusal, in words.
fn stack(sent: serde_json::Value) -> Result<Stack, String> {
    let sent: StackArgs =
        serde_json::from_value(sent).map_err(|e| format!("That stack isn't valid: {e}"))?;
    let align = LocationLine::from_key(&sent.align)
        .ok_or_else(|| format!("{} is not a location line", sent.align))?;
    let mut parts = Vec::with_capacity(sent.parts.len());
    for (at, part) in sent.parts.into_iter().enumerate() {
        let named = |why: String| format!("Part {at}: {why}");
        let wall_type = Id::parse(&part.wall_type).map_err(|e| named(why(e)))?;
        let height = if part.height == REST {
            PartHeight::Rest
        } else {
            PartHeight::Fixed(length(&part.height).map_err(named)?)
        };
        let offset = match &part.offset {
            Some(text) => length(text).map_err(named)?,
            None => Length::from_steps(0),
        };
        parts.push(StackPart {
            wall_type,
            height,
            offset,
        });
    }
    Stack::new(parts, align).map_err(why)
}

/// Whether `ty`, a wall type `wall.draw` was given, is a stacked one; or why its layers or its
/// stack cannot be read, in construct-walls' words.
pub(super) fn readable(ty: &ElementType) -> Result<bool, String> {
    if is_stacked_type(ty) {
        stack_of(ty).map(|_| true).map_err(why)
    } else {
        assembly_of(ty).map(|_| false).map_err(why)
    }
}

/// `wall.type.stack`, as the module header says.
pub(super) async fn create<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let sent = (|| {
        let id = need(args.type_id, "a wall type")?;
        let name = need(args.name, "a name")?;
        let stack = stack(need(args.stack, "the stack")?)?;
        Ok::<_, String>((id, name, stack))
    })();
    let (id, name, stack) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    for (at, part) in stack.parts().iter().enumerate() {
        let read = records::read_type(run.txn, run.project, run.document, &part.wall_type, context)
            .await?;
        let fits = read.and_then(|ty| {
            if ty.category() != WALLS {
                return Err(format!("{} is not a wall type", part.wall_type));
            }
            if is_stacked_type(&ty) {
                return Err(why(construct_walls::WallError::StackedPart { part: at }));
            }
            assembly_of(&ty).map(|_| ()).map_err(why)
        });
        if let Err(refusal) = fits {
            return Ok(Err(format!("Part {at}: {refusal}")));
        }
    }
    add_type(run, context, &id, |after| {
        new_stacked_type(id.clone(), &name, &stack, &after.params, &after.categories).map_err(why)
    })
    .await
}

/// The recipe of a stacked wall drawn from `start` to `end`, `height` high (`{"tie":"top"}` or a
/// stored length): `construct/wall.stacked` with its parts `{"wall":"stack"}`, read from its type
/// when it is built.
pub(super) fn drawn_recipe(
    (start, end): ([Length; 2], [Length; 2]),
    height: serde_json::Value,
) -> Recipe {
    let mut args = BTreeMap::new();
    args.insert("start".to_owned(), stored_point(start));
    args.insert("end".to_owned(), stored_point(end));
    args.insert("height".to_owned(), height);
    args.insert(PARTS.to_owned(), stack_arg());
    Recipe::construct(OP, args)
}
