//! Trim, extend and split (plan job 25.7; construct-standard 08-modify.md, "Trim/Extend", "Split
//! Element" and "Split with Gap"), through the same edit log as every edit: each is one entry, so
//! one undo takes back all it wrote ([`crate::cloud::undo`]).
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `modify.trim` | `walls`, each `{ "element", "keep" }`; with `line`, one or more walls run to it (Trim/Extend Single and Multiple), without, two walls run to their corner (Trim/Extend to Corner) | Each wall's end on the far side of the crossing from `keep` moved to the crossing, as its end handle would move it: a wall that ends on a moved end goes with it, and what a wall hosts keeps its place (construct-modify's `trim`) |
//! | `modify.split` | `element`, `at`, `piece`; `gap` (Split with Gap) or `to` (Delete Inner Segment) | The wall cut at `at` (with a gap centred there, or with the part from `at` to `to` cut away): the wall keeps its start's side, a new wall `piece` takes the rest and what stands on it, and joins are disallowed at a gap (construct-modify's `split`) |
//!
//! `keep`, `at` and `to` are points of the model's plan, `[x, y]` as typed lengths (`["6 m",
//! "0"]`): `keep` a point on the part of a wall to keep, `at` and `to` points that fall square onto
//! the wall's line where it is cut. `line` is two points: the line of the wall, the grid or the
//! plane picked as the boundary. `gap` is a typed length above zero. `piece` is the new wall's ID,
//! fresh, as a new element's ID is.
//!
//! Both commands write as the modify commands write ([`crate::cloud::modify`]'s `apply_planned`):
//! another person's claim on any record rewritten refuses it; every record written is claimed and
//! read by the builders' own readers; every curtain system on a wall must still build; and every
//! wall rewritten or made is asked whether what it hosts still fits it, by the kernel builder's
//! rules, so a door left wholly off a wall cut back, or wholly in a gap, is refused in its words.
//! A door left only partly past an end, by a trim or by a cut through it, is cut through that end,
//! as in the other program (read 7 Dec 2026); the other program also cuts its opening through the
//! piece on the far side of a cut, which waits on openings cutting a wall joined in line with
//! their host. Refused besides, in construct-modify's words: a record that is not a straight wall
//! (curved walls and lines are a later part of job 25.7), walls that run parallel, a wall left
//! with no length, a trim that changes nothing, a cut at or past an end, a gap of no length or
//! past an end, and a piece's ID already in the model.

use crate::cloud::hosting;
use crate::cloud::modify::{apply_planned, line_of, point, why};
use crate::cloud::tool::Tool;
use construct_modify::split::{self, Cut};
use construct_modify::trim::{self, Pick};
use kit_core::Id;
use kit_ops::Edit;
use kit_store::{StoreError, Txn};
use kit_sync::{Context as Ordered, Outcome};
use serde::Deserialize;

/// Trims or extends walls to a corner or a line.
pub const TRIM: &str = "modify.trim";
/// Splits a wall at a point, with a gap, or with a piece cut out.
pub const SPLIT: &str = "modify.split";
/// Every command here.
pub const COMMANDS: [&str; 2] = [TRIM, SPLIT];

/// The trim tool ([`Tool`]): trim and extend, and split.
pub struct TrimTool;

impl Tool for TrimTool {
    const NAME: &'static str = "trim";
    const COMMANDS: &'static [&'static str] = &COMMANDS;

    async fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        context: &kit_sync::Context<'_>,
        edit: &Edit,
        claim_ms: u64,
    ) -> Result<Outcome, StoreError> {
        apply(txn, project, context, edit, claim_ms).await
    }
}

/// The arguments of both commands; each uses some of them.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Args {
    #[serde(default)]
    walls: Vec<PickArgs>,
    line: Option<[[String; 2]; 2]>,
    element: Option<String>,
    at: Option<[String; 2]>,
    to: Option<[String; 2]>,
    gap: Option<String>,
    piece: Option<String>,
}

/// A wall to trim, and a point on the part of it to keep.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PickArgs {
    element: String,
    keep: [String; 2],
}

/// An element's ID as sent.
fn id(text: &str) -> Result<Id, String> {
    Id::parse(text).map_err(|_| format!("{text:?} is not an element's ID."))
}

/// What a trim asks for: the walls, and the boundary line when there is one.
fn picks(args: &Args) -> Result<Vec<Pick>, String> {
    args.walls
        .iter()
        .map(|pick| {
            Ok(Pick {
                wall: id(&pick.element)?,
                keep: point(Some(&pick.keep), "a point on the part to keep")?,
            })
        })
        .collect()
}

/// Where a split cuts.
fn cut(args: &Args) -> Result<Cut, String> {
    let at = point(args.at.as_ref(), "a point to cut at (at)")?;
    match (&args.gap, &args.to) {
        (None, None) => Ok(Cut::At(at)),
        (Some(gap), None) => Ok(Cut::Gap(at, hosting::length("The gap", gap)?.steps())),
        (None, Some(to)) => Ok(Cut::Between(
            at,
            point(Some(to), "a second point to cut at")?,
        )),
        (Some(_), Some(_)) => Err(
            "A split is at a point, with a gap, or with the part between two points cut away: \
             one of the three."
                .to_owned(),
        ),
    }
}

/// Runs one of these commands.
///
/// # Errors
///
/// A store error; a command that cannot be made is the outcome's error instead.
pub async fn apply<T: Txn>(
    txn: &mut T,
    project: &Id,
    context: &Ordered<'_>,
    edit: &Edit,
    claim_ms: u64,
) -> Result<Outcome, StoreError> {
    let args: Args = match serde_json::from_value(edit.args.clone()) {
        Ok(args) => args,
        Err(e) => return Ok(Err(format!("That edit isn't valid: {e}"))),
    };
    let request = match edit.cmd.as_str() {
        TRIM => trim_request(&args),
        SPLIT => split_request(&args),
        other => Err(format!("Unknown command {other}.")),
    };
    let request = match request {
        Ok(request) => request,
        Err(refusal) => return Ok(Err(refusal)),
    };
    apply_planned(
        txn,
        project,
        edit,
        context.now_ms,
        claim_ms,
        move |model, _| {
            match request {
                Request::Corner(first, second) => trim::to_corner(model, &first, &second),
                Request::Line(line, picks) => trim::to_line(model, line, &picks),
                Request::Split(wall, cut, piece) => split::split(model, &wall, &cut, &piece),
            }
            .map_err(why)
        },
    )
    .await
}

/// What a command asks construct-modify for.
enum Request {
    Corner(Pick, Pick),
    Line([construct_modify::Steps; 2], Vec<Pick>),
    Split(Id, Cut, Id),
}

fn trim_request(args: &Args) -> Result<Request, String> {
    if args.element.is_some() || args.at.is_some() || args.to.is_some() || args.gap.is_some() {
        return Err(format!(
            "{TRIM} takes walls and a line: {SPLIT} cuts a wall."
        ));
    }
    let mut picks = picks(args)?;
    if args.line.is_some() {
        return Ok(Request::Line(
            line_of(args.line.as_ref(), "a boundary line")?,
            picks,
        ));
    }
    match (picks.pop(), picks.pop(), picks.is_empty()) {
        (Some(second), Some(first), true) => Ok(Request::Corner(first, second)),
        _ => Err(
            "Trim to a corner takes two walls; to a boundary, a line and one or more walls."
                .to_owned(),
        ),
    }
}

fn split_request(args: &Args) -> Result<Request, String> {
    if !args.walls.is_empty() || args.line.is_some() {
        return Err(format!(
            "{SPLIT} cuts one wall: {TRIM} takes walls and a line."
        ));
    }
    let wall = id(args
        .element
        .as_deref()
        .ok_or("This command needs a wall (element).")?)?;
    let piece = id(args
        .piece
        .as_deref()
        .ok_or("This command needs the new piece's ID (piece).")?)?;
    Ok(Request::Split(wall, cut(args)?, piece))
}
