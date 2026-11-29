//! The commands that set an element's or a type's Room Bounding (job 6.3b, CON-A4-F7-P1): whether
//! it bounds rooms, yes or no, on every element that can enclose space. They go through the same
//! edit log as `element.*`, with the same access check (`model.edit`) and the same claims: an
//! element or a type another person is working on is refused, and one person's edits land in log
//! order. Each is one entry, so one undo takes it back ([`crate::cloud::undo`]).
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `element.bounding` | `element`, `bounds` (`true`, `false`, or `null` to read its type's or its category's again) | The element: its own `@room_bounding` |
//! | `type.bounding` | `type`, `bounds` (`true`, `false`, or `null` to read its category's default again) | The type: its `@room_bounding` (construct-types) |
//!
//! Which elements can bound rooms is not decided here: each tool declares the categories of the
//! elements it makes, and their defaults, through its own [`Tool::ROOM_BOUNDING`], and these
//! commands read every tool's ([`Tools::bounds`]). An element or a type of a category no tool
//! declares is refused, naming it. What an element's Room Bounding does is construct-rooms'
//! (`bounding`) and construct-regen's (`rooms`): a room is found among what bounds, and the rooms
//! round an element whose Room Bounding changes are found again by regeneration, never here.
//!
//! Refused, in words: no element or type of that ID; a record of a category no tool declares;
//! `bounds` missing or not `true`, `false` or `null`; a value it already has; another person
//! working on it. Nothing here reads a clock: the claim's time is the orderer's.

use crate::cloud::Tools;
use crate::cloud::rooms::Run;
use crate::cloud::tool::Tool;
use construct_categories::CategoryId;
use construct_model::element::Element;
use construct_regen::parameters as records;
use construct_rooms::{own_of, with_own};
use kit_core::Id;
use kit_ops::Edit;
use kit_store::{StoreError, Txn};
use kit_sync::{Context, Outcome};
use serde::Deserialize;

/// Every command here.
pub const COMMANDS: [&str; 2] = ["element.bounding", "type.bounding"];

/// The room bounding tool ([`Tool`]): an element's and a type's Room Bounding.
pub struct BoundingTool;

impl Tool for BoundingTool {
    const NAME: &'static str = "room-bounding";
    const COMMANDS: &'static [&'static str] = &COMMANDS;

    async fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        context: &Context<'_>,
        edit: &Edit,
        claim_ms: u64,
    ) -> Result<Outcome, StoreError> {
        apply(txn, project, context, edit, claim_ms).await
    }
}

/// The arguments of both commands, but `bounds` ([`setting`]).
#[derive(Deserialize)]
struct Args {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    #[serde(default, rename = "type", with = "kit_ops::id::option")]
    type_id: Option<Id>,
}

/// What `bounds` asks: yes, no, or (`null`) the setting taken back; the refusal when it is missing
/// or anything else.
fn setting(args: &serde_json::Value) -> Result<Option<bool>, String> {
    match args.get("bounds") {
        Some(serde_json::Value::Bool(value)) => Ok(Some(*value)),
        Some(serde_json::Value::Null) => Ok(None),
        _ => Err("This command needs `bounds`: true, false, or null to take it back.".to_owned()),
    }
}

/// The words for a yes or no.
fn said(value: bool) -> &'static str {
    if value { "Yes" } else { "No" }
}

/// The category a record says it is in, else its kind's.
fn category(record: &Element) -> Option<CategoryId> {
    records::stored_category(record).or_else(|| records::category_of(&record.recipe).ok())
}

/// Runs one of these commands.
///
/// # Errors
///
/// A store error; a command that cannot be made is the outcome's error instead.
pub async fn apply<T: Txn>(
    txn: &mut T,
    project: &Id,
    context: &Context<'_>,
    edit: &Edit,
    claim_ms: u64,
) -> Result<Outcome, StoreError> {
    let args: Args = match serde_json::from_value(edit.args.clone()) {
        Ok(args) => args,
        Err(e) => return Ok(Err(format!("That edit isn't valid: {e}"))),
    };
    let value = match setting(&edit.args) {
        Ok(value) => value,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut run = Run {
        txn,
        project,
        document: &edit.target,
        edit,
        now_ms: context.now_ms,
        claim_ms,
        plan: None,
    };
    match edit.cmd.as_str() {
        "element.bounding" => element_bounding(&mut run, args.element, value).await,
        "type.bounding" => type_bounding(&mut run, args.type_id, value).await,
        other => Ok(Err(format!("Unknown command {other}."))),
    }
}

/// `element.bounding`: the element's own Room Bounding, set or taken back.
async fn element_bounding<T: Txn>(
    run: &mut Run<'_, T>,
    element: Option<Id>,
    value: Option<bool>,
) -> Result<Outcome, StoreError> {
    let Some(id) = element else {
        return Ok(Err("This command needs an element.".to_owned()));
    };
    let Some((_, record)) = run.current(&id).await? else {
        return Ok(Err(format!("There is no element {id}.")));
    };
    if record.kind == records::TYPE_KIND {
        return Ok(Err(format!(
            "{id} is a type: its Room Bounding is set with type.bounding."
        )));
    }
    if !category(&record).is_some_and(|c| Tools::bounds().declares(c)) {
        return Ok(Err(format!(
            "{id} is a {}, which does not bound rooms.",
            record.kind
        )));
    }
    let own = own_of(&record).ok().flatten();
    if own == value {
        return Ok(Err(match value {
            Some(value) => format!("{id}'s own Room Bounding is already {}.", said(value)),
            None => format!("{id} has no Room Bounding of its own to take back."),
        }));
    }
    run.put_claimed(&with_own(&record, value)).await
}

/// `type.bounding`: the type's Room Bounding, set or taken back to its category's default.
async fn type_bounding<T: Txn>(
    run: &mut Run<'_, T>,
    type_id: Option<Id>,
    value: Option<bool>,
) -> Result<Outcome, StoreError> {
    let Some(id) = type_id else {
        return Ok(Err("This command needs a type.".to_owned()));
    };
    let Some((_, record)) = run.current(&id).await? else {
        return Ok(Err(format!("There is no type {id}.")));
    };
    if record.kind != records::TYPE_KIND {
        return Ok(Err(format!("{id} is not a type.")));
    }
    let context = match records::read_context(run.txn, run.project, run.document).await? {
        Ok(context) => context,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let ty = match records::read_type(run.txn, run.project, run.document, &id, &context).await? {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if !Tools::bounds().declares(ty.category()) {
        return Ok(Err(format!(
            "Type {} is of a category that does not bound rooms.",
            ty.name()
        )));
    }
    if ty.room_bounding() == value {
        return Ok(Err(match value {
            Some(value) => format!(
                "The Room Bounding of type {} is already {}.",
                ty.name(),
                said(value)
            ),
            None => format!(
                "Type {} has no Room Bounding of its own to take back: it reads its category's default.",
                ty.name()
            ),
        }));
    }
    let written = ty.with_room_bounding(value).to_record(run.document);
    run.put_claimed(&written).await
}
