//! The commands that make and change a document's spot elevations and spot coordinates
//! (CON-A9-F1-P2, job 14.12), its survey point, and the read-only listing of a view's spots with
//! what each reads worked out. They go through the same edit log as `element.*`, with the same
//! access check (`model.edit`) and the same claims: a piece another person is working on is
//! refused, and one person's edits land in log order. Each command is one entry, so one undo takes
//! back all it wrote.
//!
//! A spot is an element record of the spot dimensions' category with no shape
//! ([`construct_dimensions::Spot`]): its view, its host (a floor, a roof or a stair), its point in
//! plan and, for an elevation, the level it is read from. What it reads is never stored:
//! [`listing`] works it out from the host's top face, the level and the survey point at the log's
//! head, every time it is asked. The host's top stands where the drawing puts its body: its base's
//! height and its placement's own lift. A floor's openings and the shafts through it are holes in
//! its top; sloped glazing is read on the face it is laid on. A host or a level that was deleted,
//! or a point no longer over the host, is reported by name as a warning: an elevation then shows no
//! value; a coordinate keeps its north and east, which its point in plan still gives truly, and
//! carries the warning. In a section or an elevation a spot with no height there is still listed
//! at its place across the drawing. A view that hides the spot dimensions category lists none, as
//! it draws no spot slope.
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `spot.create` | `spot` (the new ID), `kind` (`elevation` or `coordinate`), `view`, `host`, and `at` in a plan or `across` in a section or an elevation; an elevation's optional `level` (left out: the project datum) | A spot record |
//! | `spot.move` | `spot`, and `at` in a plan or `across` in a section or an elevation | The spot, its point moved |
//! | `spot.level` | `spot` (an elevation), `level` (an ID, or null for the project datum) | The spot, read from that level |
//! | `spot.delete` | `spot` | Its pointer goes |
//! | `spot.survey` | `at`, `north`, `east`, `angle` | The document's survey point ([`construct_dimensions::SurveyPoint`]): every spot coordinate reads from it |
//!
//! The values: `at` is a point in plan, `{"x": <typed length>, "y": ...}`; `across` is a typed
//! length, the place along a section's or an elevation's drawing (its x, the model's coordinate
//! along the view's right-hand way): the spot stands on the first point of the host behind it, along
//! the way the view looks, as far as the view sees; `north` and `east` are typed lengths, the
//! coordinates of the land at `at`; `angle` is a typed angle, true north anticlockwise from the
//! plan's `+y`. Typed lengths and angles are read with construct-params' metric display settings
//! (`5000`, `1.2 m`, `30°`).
//!
//! Refused by name: an argument the command does not read; a view that is not there, or is not a
//! plan, a section or an elevation; a section or elevation whose line is not along a grid axis (as
//! its drawing is); an ID that is taken, or is the survey point's; a kind that is neither; a host
//! that is not there or is not a floor, a roof or a stair, or cannot be read now (with the reason);
//! a point over no part of the host, or no part of it along the view's way from `across`, or
//! `across` beyond the ends of the view's line; an `at` in a section or an `across` in a plan; a
//! level that is not there; a level for a spot coordinate; a survey point over a record of another
//! kind that holds its ID; deleting a view that holds spots ([`held_refusal`]), and a `view.set`,
//! `view.line.move` or `view.line.flip` that would leave a view unable to hold the spots it holds,
//! or not seeing them (behind its line, past an end of it or beyond its depth), naming them. An
//! undo that would leave a spot it touched (one it wrote, or one in a view it wrote or took away)
//! in a view that is not there, cannot hold one or does not see it is turned back
//! ([`undo_rules`]).
//!
//! The generic commands do not go behind these ([`generic_rules`]): `element.create` of a spot or
//! the survey point, or of anything with the survey point's ID, and `element.set`, `element.move`
//! or `element.delete` of one are refused, naming the command to use. Deleting a host or a level a
//! spot reads is not refused: the spot says so.
//!
//! Not here, with their places kept: a spot on the site (job 14.16, when the site has a host to
//! stand on: one more arm of [`top_of`]); the project base point (a coordinate reads from the
//! survey point only); the vertical datum NZVD2016 a spot elevation will also read from
//! (CON-A2-F3-P4: the survey point's height on it); a spot that moves with its host (a spot keeps
//! its point in plan; a host moved from under it is reported); the tops of sloped glazing's panels
//! and mullions (a spot reads the face they stand on); spot dimension styles (the value is
//! shown in the project's units); schedule fields for spots; the spots' warnings in the project's
//! warnings view (they are in the listing); and, in a section, the mark checked against the cut of
//! its floor (a section's drawing does not draw floors yet).

use crate::cloud::elements::{ElementTool, write_record};
use crate::cloud::tool::{Deletion, Tool};
use crate::cloud::views::{self, ViewTool, as_changed, look_in};
use construct_categories::SPOT_DIMENSIONS;
use construct_curtain::is_glazing_type;
use construct_dimensions::{
    Base, DimensionError, Heading, Heights, Patch, Reading, SURVEY_ID, SURVEY_KIND, Spot, SpotKind,
    Spots, SurveyPoint, Top, is_spot_record, survey_id,
};
use construct_grids::Point;
use construct_model::element::Element;
use construct_model::geometry::Recipe;
use construct_params::{Angle, Definition, Holder, Kind, Length, Units, Value};
use construct_regen::levels::{level_at, placed};
use construct_regen::parameters::{self as records, At};
use construct_roofs::{bottom_shape, is_roof, layers_of, roof_of, shape as roof_shape};
use construct_slabs::{Ring, is_floor, shape_of};
use construct_stairs::{Solid, is_stair, shape as stair_shape};
use construct_views::{CutLine, Edge, Side, View, Views};
use kit_core::Id;
use kit_ops::{Change, Claim, Edit};
use kit_store::{Place, Reader, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Context as Ordered, Outcome, claims};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Every command here.
pub const COMMANDS: [&str; 5] = [
    "spot.create",
    "spot.move",
    "spot.level",
    "spot.delete",
    "spot.survey",
];

/// The answer to a command that would make or change a spot as an element.
pub const BY_SPOT_COMMANDS: &str = "Spots and the survey point are made and changed by the spot \
                                    commands.";

/// The spot tool ([`Tool`]): spot elevations and spot coordinates in a view, and the document's
/// survey point. Its guard is asked before a generic element command, after the detail tool's, and
/// before a view command (a view that holds spots is not deleted, [`held_refusal`]); its undo rule
/// is asked after the detail tool's.
pub struct SpotTool;

impl Tool for SpotTool {
    const NAME: &'static str = "spot";
    const COMMANDS: &'static [&'static str] = &COMMANDS;
    const GUARDS: &'static [&'static str] = &[ElementTool::NAME, ViewTool::NAME];
    const UNDO_ORDER: u16 = 85;

    async fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        context: &Ordered<'_>,
        edit: &Edit,
        claim_ms: u64,
    ) -> Result<Outcome, StoreError> {
        apply(txn, project, context, edit, claim_ms).await
    }

    async fn guard<T: Txn>(
        txn: &mut T,
        project: &Id,
        edit: &Edit,
    ) -> Result<Result<(), String>, StoreError> {
        generic_rules(txn, project, edit).await
    }

    async fn undo_rules<T: Txn>(
        txn: &mut T,
        project: &Id,
        document: &Id,
        written: &[Element],
        deleted: &[Id],
        _whole: bool,
    ) -> Result<Result<(), String>, StoreError> {
        undo_rules(txn, project, document, written, deleted).await
    }

    fn deletion(record: &Element) -> Option<Deletion> {
        is_spot_record(record).then(|| Deletion::by("spot.delete", "spot", record))
    }
}

/// The arguments of every command here; each uses some of them.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Args {
    #[serde(default, with = "kit_ops::id::option")]
    spot: Option<Id>,
    kind: Option<String>,
    #[serde(default, with = "kit_ops::id::option")]
    view: Option<Id>,
    #[serde(default, with = "kit_ops::id::option")]
    host: Option<Id>,
    at: Option<PointArgs>,
    across: Option<String>,
    /// A level's ID, or `null` for the project datum: absent and null differ.
    #[serde(default, deserialize_with = "present")]
    level: Option<serde_json::Value>,
    north: Option<String>,
    east: Option<String>,
    angle: Option<String>,
}

/// A field that is there, null or not: `Some(Null)` for `null`, where plain `Option` would give
/// `None` for it.
fn present<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<serde_json::Value>, D::Error> {
    serde_json::Value::deserialize(deserializer).map(Some)
}

/// A point as a person sends it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PointArgs {
    x: String,
    y: String,
}

/// The part of a person's row a claim needs.
#[derive(Deserialize)]
struct Named {
    name: String,
}

/// A command's answer: a store failure, or the command's own result.
type Answer = Result<Outcome, StoreError>;

fn need<T>(value: Option<T>, what: &str) -> Result<T, String> {
    value.ok_or_else(|| format!("This command needs {what}."))
}

fn words(error: &DimensionError) -> String {
    error.to_string()
}

fn length(text: &str) -> Result<Length, String> {
    crate::cloud::hosting::length("Spot length", text)
}

fn point_of(args: &PointArgs) -> Result<Point, String> {
    Ok(Point::new(length(&args.x)?, length(&args.y)?))
}

/// A typed angle, read as construct-params reads an angle parameter's value: any angle.
fn angle(typed: &str) -> Result<Angle, String> {
    let id = Id::parse("spot-angle").map_err(|e| e.to_string())?;
    let definition = Definition::new(id, "Survey angle", Kind::Angle, Holder::Instance)
        .map_err(|e| e.to_string())?;
    match definition.parse(typed, &Units::default()) {
        Ok(Value::Angle(angle)) => Ok(angle),
        Ok(_) => Err("Survey angle takes an angle".to_owned()),
        Err(e) => Err(e.to_string()),
    }
}

fn stored(length: Length) -> String {
    Value::Length(length).stored()
}

// ---------------------------------------------------------------------------------------------
// Where a view puts a spot.

/// How a view places a spot: a plan shows its point; a section or an elevation looks along a grid
/// axis from its line, and shows the spot at its place across the drawing and its height.
#[derive(Clone, Copy, Debug)]
enum Frame {
    Plan,
    Cut {
        /// The section or elevation, by its stored key.
        kind: &'static str,
        /// The line's first end.
        from: [i64; 2],
        /// One step along the line, from its first end to its other.
        along: Heading,
        /// The line's length, in steps.
        length: i64,
        /// One step to the drawing's right: the drawing's x of a point is this times the point.
        right: [i64; 2],
        /// The way the view looks.
        look: Heading,
        /// How far it sees beyond its line, in steps.
        far: i64,
    },
}

fn dot(a: [i64; 2], b: [i64; 2]) -> Option<i64> {
    a[0].checked_mul(b[0])?.checked_add(a[1].checked_mul(b[1])?)
}

fn cut_frame(kind: &'static str, line: &CutLine) -> Result<Frame, String> {
    let (from, to) = (line.from(), line.to());
    let from = [from.x.steps(), from.y.steps()];
    let d = [
        to.x.steps().checked_sub(from[0]),
        to.y.steps().checked_sub(from[1]),
    ];
    let (Some(dx), Some(dy)) = (d[0], d[1]) else {
        return Err("The view's line is too long to read.".to_owned());
    };
    let Some(along) = Heading::of([dx, dy]) else {
        return Err(format!(
            "This {kind}'s line does not run along a grid axis, and only a view along one is drawn yet: it takes no spot."
        ));
    };
    let [ux, uy] = along.step();
    // The way it looks: the line's way turned a quarter to the left or to the right; the drawing's
    // right is that way turned a quarter clockwise (construct-drawing's frame of a section).
    let turned = match line.look() {
        Side::Left => [uy.saturating_neg(), ux],
        Side::Right => [uy, ux.saturating_neg()],
    };
    let Some(look) = Heading::of(turned) else {
        return Err("The view looks no way along a grid axis.".to_owned());
    };
    let [vx, vy] = look.step();
    Ok(Frame::Cut {
        kind,
        from,
        along,
        length: dx.saturating_abs().saturating_add(dy.saturating_abs()),
        right: [vy, vx.saturating_neg()],
        look,
        far: line.far().steps(),
    })
}

/// How the view `view` places a spot, or why it cannot hold one.
fn frame_of(views: &Views, view: &Id) -> Result<Frame, String> {
    let Some(found) = views.get(view) else {
        return Err(format!("There is no view {view} in this model."));
    };
    frame_in(found)
}

/// How `view` places a spot, or why it cannot hold one.
fn frame_in(view: &View) -> Result<Frame, String> {
    let kind = view.kind();
    if kind.plan().is_some() {
        return Ok(Frame::Plan);
    }
    match kind.cut_line() {
        Some(line) => cut_frame(kind.key(), line),
        None => Err(format!(
            "The view {} is a {}: a spot is placed in a plan, a section or an elevation.",
            view.id(),
            kind.key()
        )),
    }
}

/// Where a spot is placed in the view: `at` in a plan; in a section or an elevation the first point
/// of the host's top behind `across`, along the way the view looks.
fn placed_at(frame: Frame, args: &Args, top: &Top, host: &Id) -> Result<Point, String> {
    match frame {
        Frame::Plan => {
            if args.across.is_some() {
                return Err(
                    "A spot in a plan is placed at a point, `at`, not `across` a drawing."
                        .to_owned(),
                );
            }
            let at = point_of(need(args.at.as_ref(), "a point, `at`")?)?;
            if top.covers([at.x.steps(), at.y.steps()]) {
                Ok(at)
            } else {
                Err(format!("The point is over no part of {host}."))
            }
        }
        Frame::Cut {
            kind,
            from,
            along,
            length: run,
            right,
            look,
            far,
        } => {
            if args.at.is_some() {
                return Err(format!(
                    "A spot in a {kind} is placed `across` its drawing, not at a point in plan."
                ));
            }
            let across = length(need(
                args.across.as_deref(),
                "a place `across` the drawing",
            )?)?;
            let too_far = || "The place is too far from the model's origin.".to_owned();
            let u = along.step();
            // The line's point there: its drawing's x is `right . q`, and `right` runs with the
            // line or against it.
            let start = dot(right, from).ok_or_else(too_far)?;
            let sense = dot(right, u).ok_or_else(too_far)?;
            let t = across
                .steps()
                .checked_sub(start)
                .and_then(|a| a.checked_mul(sense))
                .ok_or_else(too_far)?;
            if t < 0 || t > run {
                return Err(format!(
                    "The place is beyond the ends of the {kind}'s line."
                ));
            }
            let q = [
                from[0]
                    .checked_add(u[0].checked_mul(t).ok_or_else(too_far)?)
                    .ok_or_else(too_far)?,
                from[1]
                    .checked_add(u[1].checked_mul(t).ok_or_else(too_far)?)
                    .ok_or_else(too_far)?,
            ];
            let found = top.first_along(q, look, far).ok_or_else(|| {
                format!("No part of {host} is behind that place, as far as the {kind} sees.")
            })?;
            Ok(Point::new(
                Length::from_steps(found[0]),
                Length::from_steps(found[1]),
            ))
        }
    }
}

/// The place of the point `at` across a section's or an elevation's drawing, its x; `None` in a
/// plan.
fn across_in(frame: Frame, at: Point) -> Option<Length> {
    match frame {
        Frame::Plan => None,
        Frame::Cut { right, .. } => {
            dot(right, [at.x.steps(), at.y.steps()]).map(Length::from_steps)
        }
    }
}

/// Where the spot is drawn in the view: its point in a plan; its place across a section's or an
/// elevation's drawing and its height there (none when it has no height to stand at).
fn place_in(frame: Frame, at: Point, height: Option<Length>) -> Option<PointView> {
    match frame {
        Frame::Plan => Some(point_view(at)),
        Frame::Cut { .. } => Some(PointView {
            x: stored(across_in(frame, at)?),
            y: stored(height?),
        }),
    }
}

/// Whether the view sees the point `at`: in a plan, anywhere; in a section or an elevation, between
/// the ends of its line and on it or beyond it the way it looks, as far as it sees (where
/// [`placed_at`] stands a spot).
fn in_sight(frame: Frame, at: Point) -> bool {
    let Frame::Cut {
        from,
        along,
        length: run,
        look,
        far,
        ..
    } = frame
    else {
        return true;
    };
    let gap = [
        at.x.steps().checked_sub(from[0]),
        at.y.steps().checked_sub(from[1]),
    ];
    let [Some(gx), Some(gy)] = gap else {
        return false;
    };
    let (Some(t), Some(d)) = (dot(along.step(), [gx, gy]), dot(look.step(), [gx, gy])) else {
        return false;
    };
    (0..=run).contains(&t) && (0..=far).contains(&d)
}

/// What a section or an elevation would not see of the spots it holds, in words, after its line
/// or its depth is changed to `frame`: they would stand behind its line, past an end of it or
/// beyond its depth. `None` when it would see them all.
fn unseen(frame: Frame, held: &[&Spot]) -> Option<String> {
    let out: Vec<String> = held
        .iter()
        .filter(|spot| !in_sight(frame, spot.at()))
        .map(|spot| spot.id().to_string())
        .collect();
    (!out.is_empty()).then(|| out.join(", "))
}

/// Where a spot is out of a view's sight, in words.
const OUT_OF_SIGHT: &str = "behind its line, past an end of it or beyond its depth";

// ---------------------------------------------------------------------------------------------
// The top faces spots stand on, as the records hold them.

/// The shift a record's placement gives its frame, in steps.
fn shift_of(record: &Element) -> Result<[i64; 2], String> {
    let steps = |mm: i64| {
        Length::checked_from_mm(mm)
            .map(Length::steps)
            .ok_or_else(|| "its placement is too far from the origin".to_owned())
    };
    Ok([steps(record.placement.x)?, steps(record.placement.y)?])
}

fn shifted(c: [i64; 3], shift: [i64; 2]) -> Option<[i64; 3]> {
    Some([
        c[0].checked_add(shift[0])?,
        c[1].checked_add(shift[1])?,
        c[2],
    ])
}

/// The patch of a flat piece whose corners are `corners`, moved by `shift`; `None` for an upright
/// one.
fn piece_patch(corners: &[[i64; 3]], shift: [i64; 2]) -> Result<Option<Patch>, String> {
    let moved: Option<Vec<[i64; 3]>> = corners.iter().map(|c| shifted(*c, shift)).collect();
    let moved = moved.ok_or_else(|| "it is too far from the origin".to_owned())?;
    Patch::of_corners(&moved).map_err(|e| words(&e))
}

fn pieces_patches<'a>(
    pieces: impl IntoIterator<Item = &'a [[i64; 3]]>,
    shift: [i64; 2],
) -> Result<Vec<Patch>, String> {
    let mut found = Vec::new();
    for piece in pieces {
        if let Some(patch) = piece_patch(piece, shift)? {
            found.push(patch);
        }
    }
    Ok(found)
}

/// `corners` moved by `shift`; `None` past 64 bits.
fn moved(corners: &[[i64; 2]], shift: [i64; 2]) -> Option<Vec<[i64; 2]>> {
    corners
        .iter()
        .map(|p| Some([p[0].checked_add(shift[0])?, p[1].checked_add(shift[1])?]))
        .collect()
}

/// A floor's top face, from its tied height: level, sloped by its arrow, or shape-edited; with
/// `cuts`, the outlines that cut it in its own frame (its openings and the shafts through it,
/// [`crate::cloud::openings::floor_cuts`]), as holes in every piece.
fn floor_patches(record: &Element, cuts: &[Vec<[i64; 2]>]) -> Result<Vec<Patch>, String> {
    let shift = shift_of(record)?;
    let shape = shape_of(&record.recipe).map_err(|e| e.to_string())?;
    let cuts: Vec<Vec<[i64; 2]>> = cuts
        .iter()
        .map(|cut| moved(cut, shift))
        .collect::<Option<_>>()
        .ok_or_else(|| "an opening or a shaft through it is too far from the origin".to_owned())?;
    if let Some(top) = shape.top() {
        return pieces_patches(top.faces().iter().map(|f| f.corners.as_slice()), shift)?
            .into_iter()
            .map(|patch| patch.cut_by(&cuts).map_err(|e| words(&e)))
            .collect();
    }
    let boundary = shape.boundary();
    let far = || "its boundary is too far from the origin".to_owned();
    let ring = |ring: Ring| -> Option<Vec<[i64; 2]>> {
        let corners: Vec<[i64; 2]> = boundary
            .corners(ring)?
            .into_iter()
            .map(|(_, p)| [p.x, p.y])
            .collect();
        moved(&corners, shift)
    };
    let outer = ring(Ring::Outer).ok_or_else(far)?;
    let mut holes: Vec<Vec<[i64; 2]>> = (0..boundary.holes().len())
        .map(|i| ring(Ring::Hole(i)))
        .collect::<Option<_>>()
        .ok_or_else(far)?;
    holes.extend(cuts);
    let patch = match shape.slope() {
        None => Patch::level(outer, holes, 0),
        Some(arrow) => {
            // The top face: through the tail at its height, rising `num / den` of the arrow's
            // own length along it (construct-slabs' `SlopeArrow::gradient`).
            let (tail, head) = (arrow.tail(), arrow.head());
            let (num, den) = arrow.gradient();
            let along = [
                i128::from(head.x.checked_sub(tail.x).ok_or_else(far)?),
                i128::from(head.y.checked_sub(tail.y).ok_or_else(far)?),
            ];
            let normal = [
                num.checked_mul(along[0])
                    .and_then(i128::checked_neg)
                    .ok_or_else(far)?,
                num.checked_mul(along[1])
                    .and_then(i128::checked_neg)
                    .ok_or_else(far)?,
                den,
            ];
            let through = [
                tail.x.checked_add(shift[0]).ok_or_else(far)?,
                tail.y.checked_add(shift[1]).ok_or_else(far)?,
                arrow.at_tail().steps(),
            ];
            Patch::plane(outer, holes, through, normal)
        }
    };
    patch.map(|p| vec![p]).map_err(|e| words(&e))
}

/// A roof's top face, from its base: a shape-edited flat roof's triangles, or every flat piece of
/// every plane. Sloped glazing (a roof of a sloped glazing type, which has no layers) is read on
/// the face its grid is laid on (construct-roofs' bottom face, which its panels and mullions stand
/// on).
async fn roof_patches<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    record: &Element,
) -> Result<Result<Vec<Patch>, String>, StoreError> {
    let shift = match shift_of(record) {
        Ok(shift) => shift,
        Err(why) => return Ok(Err(why)),
    };
    let context = match records::read_context(reader, project, document).await? {
        Ok(context) => context,
        Err(why) => return Ok(Err(why)),
    };
    let Some(type_id) = records::type_of(record) else {
        return Ok(Err(
            "it names no roof type, so its layers cannot be read".to_owned()
        ));
    };
    let ty = match records::read_type(reader, project, document, &type_id, &context).await? {
        Ok(ty) => ty,
        Err(why) => return Ok(Err(why)),
    };
    let built = if is_glazing_type(&ty) {
        roof_of(&record.recipe).and_then(|roof| bottom_shape(&roof))
    } else {
        layers_of(&ty)
            .and_then(|layers| roof_of(&record.recipe).and_then(|roof| roof_shape(&roof, &layers)))
    };
    let shape = match built {
        Ok(shape) => shape,
        Err(e) => return Ok(Err(e.to_string())),
    };
    if !shape.triangles.is_empty() {
        return Ok(pieces_patches(
            shape.triangles.iter().map(<[[i64; 3]; 3]>::as_slice),
            shift,
        ));
    }
    Ok(pieces_patches(
        shape
            .planes
            .iter()
            .flat_map(|plane| plane.pieces.iter().map(Vec::as_slice)),
        shift,
    ))
}

/// A stair's top face, from its base: every landing's top and every face of a run that is not
/// upright (its treads; its underside lies under them).
async fn stair_patches<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    record: &Element,
) -> Result<Result<Vec<Patch>, String>, StoreError> {
    let shift = match shift_of(record) {
        Ok(shift) => shift,
        Err(why) => return Ok(Err(why)),
    };
    let laid =
        construct_regen::stairs::layout_at(reader, project, document, record, At::Now).await?;
    let built =
        laid.and_then(|(stair, layout)| stair_shape(&stair, &layout).map_err(|e| e.to_string()));
    let built = match built {
        Ok(built) => built,
        Err(why) => return Ok(Err(why)),
    };
    let mut faces: Vec<Vec<[i64; 3]>> = Vec::new();
    for piece in &built.pieces {
        match &piece.solid {
            Solid::Loft {
                sections: [first, second],
            } => {
                // Each edge of the side profile, swept across to the other side: a tread, a riser
                // or a piece of the underside.
                for (i, (start, start_across)) in first.iter().zip(second).enumerate() {
                    let next = i
                        .checked_add(1)
                        .and_then(|n| n.checked_rem(first.len()))
                        .unwrap_or(0);
                    if let (Some(end), Some(end_across)) = (first.get(next), second.get(next)) {
                        faces.push(vec![*start, *end, *end_across, *start_across]);
                    }
                }
            }
            Solid::Extrude { profile, by } => {
                let top: Option<Vec<[i64; 3]>> = profile
                    .iter()
                    .map(|c| {
                        Some([
                            c[0].checked_add(by[0])?,
                            c[1].checked_add(by[1])?,
                            c[2].checked_add(by[2])?,
                        ])
                    })
                    .collect();
                match top {
                    Some(top) => faces.push(top),
                    None => return Ok(Err("its landing is too far from the origin".to_owned())),
                }
            }
        }
    }
    Ok(pieces_patches(faces.iter().map(Vec::as_slice), shift))
}

/// The top face of the floor, roof or stair `host`, as the document has it now: its pieces and the
/// height its base stands at. The inner error is a whole sentence saying why there is none.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn top_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    host: &Id,
) -> Result<Result<Top, String>, StoreError> {
    let Some((_, record)) = records::read_element(reader, project, document, host).await? else {
        return Ok(Err(format!(
            "There is no floor, roof or stair {host} in this model."
        )));
    };
    let patches = if is_floor(&record) {
        let cuts = crate::cloud::openings::floor_cuts(reader, project, document, &record).await?;
        floor_patches(&record, &cuts)
    } else if is_roof(&record) {
        roof_patches(reader, project, document, &record).await?
    } else if is_stair(&record) {
        stair_patches(reader, project, document, &record).await?
    } else {
        return Ok(Err(format!(
            "{host} is a {}: a spot stands on a floor, a roof or a stair.",
            record.kind
        )));
    };
    let patches = match patches {
        Ok(patches) => patches,
        Err(why) => return Ok(Err(format!("{host} cannot be read now: {why}."))),
    };
    let base = match placed(reader, project, document, &record, At::Now).await? {
        Ok(found) => found.elevation,
        Err(failed) => {
            return Ok(Err(format!(
                "{host} cannot be read now: {}",
                failed.message
            )));
        }
    };
    let Some(base) = base else {
        return Ok(Err(format!(
            "{host} stands on no level, so the height of its top is not known."
        )));
    };
    // Its frame stands where the drawing puts its body: its base's height and its placement's
    // own lift (the server's `to_draw`, whole millimetres, as the regenerator's joins read a wall).
    let lifted = Length::checked_from_mm(record.placement.z).and_then(|z| base.checked_add(z));
    let Some(base) = lifted else {
        return Ok(Err(format!(
            "{host} cannot be read now: it stands too high."
        )));
    };
    Ok(Ok(Top::new(base, patches)))
}

/// The elevation of the level `level` now. The inner error is a whole sentence.
async fn level_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    level: &Id,
) -> Result<Result<Length, String>, StoreError> {
    Ok(
        match level_at(reader, project, document, level, At::Now).await? {
            Ok(Some(found)) => Ok(found.elevation()),
            Ok(None) => Err(format!("There is no level {level} in this model.")),
            Err(why) => Err(format!("The level {level} cannot be read now: {why}")),
        },
    )
}

/// The tops and levels a set of spots read, as the log's head has them: what construct-dimensions
/// asks ([`Heights`]).
struct Table {
    tops: BTreeMap<Id, Result<Top, String>>,
    levels: BTreeMap<Id, Result<Length, String>>,
}

impl Table {
    async fn read<'a, R: Reader>(
        reader: &mut R,
        project: &Id,
        document: &Id,
        spots: impl IntoIterator<Item = &'a Spot>,
    ) -> Result<Self, StoreError> {
        let mut hosts = BTreeSet::new();
        let mut wanted = BTreeSet::new();
        for spot in spots {
            hosts.insert(spot.host().clone());
            if let Base::Level(level) = spot.base() {
                wanted.insert(level.clone());
            }
        }
        let mut table = Self {
            tops: BTreeMap::new(),
            levels: BTreeMap::new(),
        };
        for host in hosts {
            let top = top_of(reader, project, document, &host).await?;
            table.tops.insert(host, top);
        }
        for level in wanted {
            let found = level_of(reader, project, document, &level).await?;
            table.levels.insert(level, found);
        }
        Ok(table)
    }
}

impl Heights for Table {
    fn top(&self, host: &Id) -> Result<Top, String> {
        match self.tops.get(host) {
            Some(found) => found.clone(),
            None => Err(format!(
                "There is no floor, roof or stair {host} in this model."
            )),
        }
    }

    fn level(&self, level: &Id) -> Result<Length, String> {
        match self.levels.get(level) {
            Some(found) => found.clone(),
            None => Err(format!("There is no level {level} in this model.")),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The document's spots, and what a page reads.

/// A document as the spot commands read it: its spots, survey point and views, and each record's
/// hash.
pub struct World {
    spots: Spots,
    views: Views,
    all: BTreeMap<Id, (Id, Element)>,
}

impl World {
    fn record(&self, id: &Id) -> Option<&(Id, Element)> {
        self.all.get(id)
    }
}

/// A document's spots and views as they are now. The inner error is a record that is not as
/// written, in words.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn read_world<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Result<World, String>, StoreError> {
    let all = records::read_document(reader, project, document).await?;
    let found: Vec<&Element> = all.values().map(|(_, record)| record).collect();
    let spots = match Spots::from_records(found.iter().copied()) {
        Ok(spots) => spots,
        Err(e) => return Ok(Err(e.to_string())),
    };
    let views = match Views::from_records(found.iter().copied()) {
        Ok(views) => views,
        Err(e) => return Ok(Err(e.to_string())),
    };
    Ok(Ok(World { spots, views, all }))
}

/// A point as a page reads it: each coordinate in construct-params' stored length text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PointView {
    /// Across.
    pub x: String,
    /// Up.
    pub y: String,
}

fn point_view(point: Point) -> PointView {
    PointView {
        x: stored(point.x),
        y: stored(point.y),
    }
}

/// A warning as a page reads it (the shape construct-warnings gives every warning).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WarningView {
    /// Its kind's stable name.
    pub kind: String,
    /// `notice`, `warning` or `error`.
    pub severity: String,
    /// The elements involved: the spot, then the host or the level it reads.
    pub elements: Vec<String>,
    /// Its identity, `kind|id|id`.
    pub identity: String,
    /// A plain sentence.
    pub words: String,
}

fn warning_view(warning: &construct_dimensions::Warning) -> WarningView {
    WarningView {
        kind: warning.kind.to_owned(),
        severity: warning.severity.word().to_owned(),
        elements: warning.elements.iter().map(ToString::to_string).collect(),
        identity: warning.identity(),
        words: warning.words.clone(),
    }
}

/// The survey point as a page reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SurveyView {
    /// Its place in plan.
    pub at: PointView,
    /// The north coordinate there, a stored length.
    pub north: String,
    /// The east coordinate there, a stored length.
    pub east: String,
    /// True north anticlockwise from the plan's `+y`, a stored angle.
    pub angle: String,
    /// Whether a person set it (else it is the model's origin, north and east zero).
    pub set: bool,
}

fn survey_view(spots: &Spots) -> SurveyView {
    let survey = spots.survey();
    SurveyView {
        at: point_view(survey.at()),
        north: stored(survey.north()),
        east: stored(survey.east()),
        angle: Value::Angle(survey.angle()).stored(),
        set: spots.has_survey(),
    }
}

/// One spot with what it reads worked out, as a page reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SpotView {
    /// Its permanent ID.
    pub id: String,
    /// `elevation` or `coordinate`.
    pub kind: String,
    /// The floor, roof or stair it stands on.
    pub host: String,
    /// The level an elevation is read from; `None` for the project datum (and for a coordinate).
    pub level: Option<String>,
    /// Its point in plan.
    pub at: PointView,
    /// Where it is drawn in the view: its point in a plan; in a section or an elevation its place
    /// across the drawing (x) and its height (y). `None` in a section or an elevation when its
    /// host has no height there.
    pub place: Option<PointView>,
    /// In a section or an elevation, its place across the drawing, a stored length, whether its
    /// host has a height there or not (a page draws a spot with no height there, on the project's
    /// zero, so it can be picked and deleted); `None` in a plan.
    pub across: Option<String>,
    /// The height of its host's top there, above the project's zero, a stored length.
    pub height: Option<String>,
    /// What it shows, in the person's units: `+3150 mm`, or `N 1000 mm` and `E 2000 mm`, the value
    /// rounded once to the places the units show. Empty when it has no value (the warnings say
    /// why).
    pub text: Vec<String>,
    /// Whether the value it shows is a whole number of steps: an elevation's height, or a
    /// coordinate's north and east (true north a whole number of quarter turns from the plan's
    /// `+y`). When it is not, an elevation's `height` is the nearest step to it, and a coordinate's
    /// north and east are worked out to within 2^-72 of a step. Either way `text` is the value
    /// rounded once to the units' places.
    pub exact: bool,
    /// What it cannot read, each by name: an elevation then has no value; a coordinate keeps its
    /// north and east and carries these. A page shows them whenever there are any.
    pub warnings: Vec<WarningView>,
}

/// The spots of a view with what each reads worked out, and the document's survey point.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SpotListing {
    /// The view's ID.
    pub view: String,
    /// The view's name.
    pub view_name: String,
    /// The view's kind, as it is stored (`floor_plan`, `section`, `elevation` and the rest).
    pub view_kind: String,
    /// Whether the view can hold spots, else why not in words.
    pub refusal: Option<String>,
    /// Whether the view shows the spot dimensions category, by the one rule every drawing of it
    /// asks (its graphics rules, its hidden categories, its template): when it hides them, `spots`
    /// is empty, as its spot slopes are not drawn either.
    pub shown: bool,
    /// The document's survey point.
    pub survey: SurveyView,
    /// Its spots, by ID.
    pub spots: Vec<SpotView>,
}

fn spot_view(
    spot: &Spot,
    reading: &Reading,
    frame: Frame,
    units: &Units,
) -> Result<SpotView, String> {
    let height = reading.height.as_ref().map(|h| h.length);
    Ok(SpotView {
        id: spot.id().to_string(),
        kind: spot.kind().key().to_owned(),
        host: spot.host().to_string(),
        level: match spot.base() {
            Base::Datum => None,
            Base::Level(level) => Some(level.to_string()),
        },
        at: point_view(spot.at()),
        place: place_in(frame, spot.at(), height),
        across: across_in(frame, spot.at()).map(stored),
        height: height.map(stored),
        text: reading.text(units).map_err(|e| words(&e))?,
        exact: reading.exact(),
        warnings: reading.warnings.iter().map(warning_view).collect(),
    })
}

/// The spots of a view with what each reads worked out from the document as it is now. `None`
/// when the document has no such view.
///
/// # Errors
/// A [`StoreError`] when the store fails; the inner error is a record that does not read, or a
/// value that cannot be shown, in words.
pub async fn listing<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    view: &Id,
) -> Result<Result<Option<SpotListing>, String>, StoreError> {
    let world = match read_world(reader, project, document).await? {
        Ok(world) => world,
        Err(why) => return Ok(Err(why)),
    };
    let Some(shown) = world.views.get(view) else {
        return Ok(Ok(None));
    };
    let units = match records::read_context(reader, project, document).await? {
        Ok(context) => context.units,
        Err(why) => return Ok(Err(why)),
    };
    // The look a drawing of the view asks for the category (the server's plan asks the same for
    // its spot slopes): one that cannot be resolved there is not drawn.
    let drawn_here = match views::read_world(reader, project, document).await? {
        Ok(drawn) => look_in(&drawn, view, SPOT_DIMENSIONS, Edge::Projected)
            .is_ok_and(|look| look.style.shown),
        Err(why) => return Ok(Err(why)),
    };
    let frame = frame_of(&world.views, view);
    let here = world.spots.of_view(view);
    let table = Table::read(reader, project, document, here.iter().copied()).await?;
    let survey = world.spots.survey();
    let mut spots = Vec::new();
    if let Ok(frame) = &frame
        && drawn_here
    {
        let frame = *frame;
        for spot in here {
            let reading = spot.read(&table, &survey);
            match spot_view(spot, &reading, frame, &units) {
                Ok(one) => spots.push(one),
                Err(why) => return Ok(Err(why)),
            }
        }
    }
    Ok(Ok(Some(SpotListing {
        view: view.to_string(),
        view_name: shown.name().to_owned(),
        view_kind: shown.kind().key().to_owned(),
        refusal: frame.err(),
        shown: drawn_here,
        survey: survey_view(&world.spots),
        spots,
    })))
}

// ---------------------------------------------------------------------------------------------
// The commands.

/// A write a command makes: a record put (with the hash it replaces), or a piece taken away (with
/// the hash it had).
enum Write {
    Put(Box<Element>, Option<Id>),
    Remove(Id, Id),
}

/// What a command is run against: the store, where, who, and when the orderer says it is.
struct Run<'a, T: Txn> {
    txn: &'a mut T,
    project: &'a Id,
    document: &'a Id,
    edit: &'a Edit,
    now_ms: u64,
    claim_ms: u64,
}

impl<T: Txn> Run<'_, T> {
    /// The claim this person takes on a piece, or who else holds it.
    async fn claim(&mut self, piece: &Id) -> Result<Result<Claim, String>, StoreError> {
        let holder = claims::held_by_another(
            self.txn,
            self.project,
            self.document,
            piece,
            &self.edit.person,
            self.now_ms,
        )
        .await?;
        if let Some(claim) = holder {
            return Ok(Err(format!("{} is working on this.", claim.name)));
        }
        let person: Option<Named> =
            read_row(self.txn, &Place::Person(self.edit.person.clone()).key()).await?;
        let name = person.map_or_else(|| self.edit.person.to_string(), |person| person.name);
        Ok(Ok(Claim {
            person: self.edit.person.clone(),
            name,
            // milliseconds since 1970 plus a claim's length: far below u64::MAX
            until_ms: self.now_ms.saturating_add(self.claim_ms),
        }))
    }

    /// Makes the one write of a command, taking this person's claim on its piece first.
    async fn write(&mut self, write: Write) -> Answer {
        let piece = match &write {
            Write::Put(record, _) => record.id.clone(),
            Write::Remove(piece, _) => piece.clone(),
        };
        let claim = match self.claim(&piece).await? {
            Ok(claim) => claim,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let pointer = Place::Piece {
            project: self.project.clone(),
            document: self.document.clone(),
            piece: piece.clone(),
        };
        let (change, taken) = match write {
            Write::Put(record, before) => {
                let hash = write_record(self.txn, self.project, &record).await?;
                self.txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
                let taken =
                    claims::take(self.txn, self.project, self.document, &piece, claim).await?;
                let change = Change {
                    piece,
                    before,
                    after: Some(hash),
                };
                (change, taken)
            }
            Write::Remove(_, hash) => {
                self.txn.delete(pointer.key()).await?;
                let taken = claims::release(self.txn, self.project, self.document, &piece).await?;
                let change = Change {
                    piece,
                    before: Some(hash),
                    after: None,
                };
                (change, taken)
            }
        };
        Ok(Ok(Applied {
            changes: vec![change],
            claims: vec![taken],
            ..Applied::default()
        }))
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
    if let Err(refusal) = alone(&args, &edit.cmd) {
        return Ok(Err(refusal));
    }
    let mut run = Run {
        txn,
        project,
        document: &edit.target,
        edit,
        now_ms: context.now_ms,
        claim_ms,
    };
    let world = match read_world(run.txn, project, &edit.target).await? {
        Ok(world) => world,
        Err(refusal) => return Ok(Err(refusal)),
    };
    match edit.cmd.as_str() {
        "spot.create" => create(&mut run, &world, &args).await,
        "spot.move" => move_spot(&mut run, &world, &args).await,
        "spot.level" => set_level(&mut run, &world, &args).await,
        "spot.delete" => delete(&mut run, &world, &args).await,
        "spot.survey" => survey(&mut run, &world, &args).await,
        other => Ok(Err(format!("Unknown command {other}."))),
    }
}

/// Refuses every argument of `args` the command `cmd` does not read, naming it (as the view
/// commands do): one it would drop would leave a person believing it was made.
fn alone(args: &Args, cmd: &str) -> Result<(), String> {
    let read: &[&str] = match cmd {
        "spot.create" => &["spot", "kind", "view", "host", "at", "across", "level"],
        "spot.move" => &["spot", "at", "across"],
        "spot.level" => &["spot", "level"],
        "spot.delete" => &["spot"],
        "spot.survey" => &["at", "north", "east", "angle"],
        _ => return Ok(()),
    };
    let given = [
        ("spot", args.spot.is_some()),
        ("kind", args.kind.is_some()),
        ("view", args.view.is_some()),
        ("host", args.host.is_some()),
        ("at", args.at.is_some()),
        ("across", args.across.is_some()),
        ("level", args.level.is_some()),
        ("north", args.north.is_some()),
        ("east", args.east.is_some()),
        ("angle", args.angle.is_some()),
    ];
    for (key, there) in given {
        if there && !read.contains(&key) {
            return Err(format!("{cmd} takes no {key}."));
        }
    }
    Ok(())
}

fn found<'a>(world: &'a World, args: &Args) -> Result<&'a Spot, String> {
    let id = need(args.spot.as_ref(), "a spot")?;
    world
        .spots
        .get(id)
        .ok_or_else(|| format!("There is no spot {id} in this model."))
}

/// The level an argument names, checked to be there: `None` for the project datum.
async fn base_of<T: Txn>(
    run: &mut Run<'_, T>,
    sent: Option<&serde_json::Value>,
) -> Result<Result<Base, String>, StoreError> {
    let level = match sent {
        None | Some(serde_json::Value::Null) => return Ok(Ok(Base::Datum)),
        Some(serde_json::Value::String(text)) => match Id::parse(text) {
            Ok(level) => level,
            Err(_) => return Ok(Err(format!("{text:?} is not a level's ID."))),
        },
        Some(_) => {
            return Ok(Err(
                "A level is named by its ID, or null for the project datum.".to_owned(),
            ));
        }
    };
    Ok(
        match level_of(run.txn, run.project, run.document, &level).await? {
            Ok(_) => Ok(Base::Level(level)),
            Err(why) => Err(why),
        },
    )
}

async fn create<T: Txn>(run: &mut Run<'_, T>, world: &World, args: &Args) -> Answer {
    let asked = (|| {
        let id = need(args.spot.clone(), "a spot (the new ID)")?;
        kept_for_survey(&id)?;
        if world.record(&id).is_some() {
            return Err("That element already exists.".to_owned());
        }
        let kind = match need(args.kind.as_deref(), "a kind (elevation or coordinate)")? {
            "elevation" => SpotKind::Elevation,
            "coordinate" => SpotKind::Coordinate,
            other => {
                return Err(format!(
                    "{other:?} is not a kind of spot: elevation or coordinate."
                ));
            }
        };
        if kind == SpotKind::Coordinate && args.level.is_some() {
            return Err(
                "A spot coordinate reads north and east, not a height from a level.".to_owned(),
            );
        }
        let view = need(args.view.clone(), "a view")?;
        let frame = frame_of(&world.views, &view)?;
        let host = need(args.host.clone(), "a host (a floor, a roof or a stair)")?;
        Ok((id, kind, view, frame, host))
    })();
    let (id, kind, view, frame, host) = match asked {
        Ok(asked) => asked,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let base = match base_of(run, args.level.as_ref()).await? {
        Ok(base) => base,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let top = match top_of(run.txn, run.project, run.document, &host).await? {
        Ok(top) => top,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let made = placed_at(frame, args, &top, &host).and_then(|at| {
        let spot = match kind {
            SpotKind::Elevation => Spot::elevation(id, view, host, at, base),
            SpotKind::Coordinate => Spot::coordinate(id, view, host, at),
        };
        spot.map_err(|e| words(&e))
    });
    match made {
        Ok(spot) => {
            run.write(Write::Put(Box::new(spot.to_record(run.document)), None))
                .await
        }
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// Writes `after` over its piece, or nothing at all when it is the same.
async fn replace<T: Txn>(run: &mut Run<'_, T>, world: &World, after: Element) -> Answer {
    let Some((hash, before)) = world.record(&after.id) else {
        return Ok(Err(format!("There is no spot {} in this model.", after.id)));
    };
    if *before == after {
        return Ok(Ok(Applied::default()));
    }
    run.write(Write::Put(Box::new(after), Some(hash.clone())))
        .await
}

async fn move_spot<T: Txn>(run: &mut Run<'_, T>, world: &World, args: &Args) -> Answer {
    let old = match found(world, args)
        .and_then(|spot| frame_of(&world.views, spot.view()).map(|frame| (spot.clone(), frame)))
    {
        Ok(old) => old,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let (spot, frame) = old;
    let top = match top_of(run.txn, run.project, run.document, spot.host()).await? {
        Ok(top) => top,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let host = spot.host().clone();
    let moved = placed_at(frame, args, &top, &host)
        .and_then(|at| spot.with_point(at).map_err(|e| words(&e)));
    match moved {
        Ok(spot) => replace(run, world, spot.to_record(run.document)).await,
        Err(refusal) => Ok(Err(refusal)),
    }
}

async fn set_level<T: Txn>(run: &mut Run<'_, T>, world: &World, args: &Args) -> Answer {
    let spot = match found(world, args) {
        Ok(spot) => spot.clone(),
        Err(refusal) => return Ok(Err(refusal)),
    };
    if args.level.is_none() {
        return Ok(Err(
            "This command needs a level (its ID, or null for the project datum).".to_owned(),
        ));
    }
    let base = match base_of(run, args.level.as_ref()).await? {
        Ok(base) => base,
        Err(refusal) => return Ok(Err(refusal)),
    };
    match spot.with_base(base) {
        Ok(spot) => replace(run, world, spot.to_record(run.document)).await,
        Err(e) => Ok(Err(words(&e))),
    }
}

async fn delete<T: Txn>(run: &mut Run<'_, T>, world: &World, args: &Args) -> Answer {
    let id = match found(world, args) {
        Ok(spot) => spot.id().clone(),
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some((hash, _)) = world.record(&id) else {
        return Ok(Err(format!("There is no spot {id} in this model.")));
    };
    run.write(Write::Remove(id.clone(), hash.clone())).await
}

async fn survey<T: Txn>(run: &mut Run<'_, T>, world: &World, args: &Args) -> Answer {
    let made = (|| {
        let at = point_of(need(args.at.as_ref(), "a point, `at`")?)?;
        let north = length(need(args.north.as_deref(), "a north coordinate")?)?;
        let east = length(need(args.east.as_deref(), "an east coordinate")?)?;
        let turn = angle(need(args.angle.as_deref(), "an angle to true north")?)?;
        let point = SurveyPoint::new(at, north, east, turn).map_err(|e| words(&e))?;
        let id = survey_id().map_err(|e| words(&e))?;
        Ok::<_, String>(point.to_record(&id, run.document))
    })();
    let record = match made {
        Ok(record) => record,
        Err(refusal) => return Ok(Err(refusal)),
    };
    match world.record(&record.id) {
        Some((_, before)) if before.kind != SURVEY_KIND => Ok(Err(format!(
            "The ID {} is the survey point's, but a {} holds it: delete that first.",
            record.id, before.kind
        ))),
        Some((hash, before)) => {
            if *before == record {
                return Ok(Ok(Applied::default()));
            }
            let hash = hash.clone();
            run.write(Write::Put(Box::new(record), Some(hash))).await
        }
        None => run.write(Write::Put(Box::new(record), None)).await,
    }
}

/// Refuses `id` when it is the survey point's: no other piece may take it, or the survey point
/// could not be set ([`survey`] refuses to write over one that has).
fn kept_for_survey(id: &Id) -> Result<(), String> {
    if id.as_str() == SURVEY_ID {
        return Err(format!(
            "The ID {SURVEY_ID} is kept for the survey point (spot.survey)."
        ));
    }
    Ok(())
}

/// Why a view cannot be deleted: it holds spots. `None` when it holds none (or no spot record
/// reads, which the spot commands report).
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn held_refusal<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    view: &Id,
) -> Result<Option<String>, StoreError> {
    let Ok(world) = read_world(reader, project, document).await? else {
        return Ok(None);
    };
    let held = world.spots.of_view(view);
    Ok(held.first().map(|first| {
        format!(
            "The view holds {} spot(s), such as {}; delete them with spot.delete first.",
            held.len(),
            first.id()
        )
    }))
}

/// The part of a generic command the rules below read.
#[derive(Deserialize, Default)]
struct GenericArgs {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    kind: Option<String>,
    recipe: Option<Recipe>,
}

/// Why a `view.set`, `view.line.move` or `view.line.flip` cannot be made: the view holds spots,
/// and as the command would leave it, it could not hold them (a section's or an elevation's line
/// turned off the grid's axes) or would not see some of them (they would stand behind its line,
/// past an end of it or beyond its depth), naming them. `None` when it holds none, when it could
/// still hold and see them, or when the command is the view command's own to refuse.
///
/// # Errors
/// A [`StoreError`] when the store fails.
async fn changed_refusal<R: Reader>(
    reader: &mut R,
    project: &Id,
    edit: &Edit,
) -> Result<Option<String>, StoreError> {
    let Ok(ViewArgs { view: Some(id) }) = serde_json::from_value(edit.args.clone()) else {
        return Ok(None);
    };
    let Ok(world) = read_world(reader, project, &edit.target).await? else {
        return Ok(None);
    };
    let held = world.spots.of_view(&id);
    let Some(view) = world.views.get(&id).filter(|_| !held.is_empty()) else {
        return Ok(None);
    };
    let Some(Ok(after)) = as_changed(&edit.cmd, &edit.args, view.clone()) else {
        return Ok(None);
    };
    let frame = match frame_in(&after) {
        Ok(frame) => frame,
        Err(why) => {
            let names: Vec<String> = held.iter().map(|spot| spot.id().to_string()).collect();
            return Ok(Some(format!(
                "The view {id} holds the spots {}, which it could not hold after this: {why} \
                 Delete them with spot.delete first.",
                names.join(", ")
            )));
        }
    };
    Ok(unseen(frame, &held).map(|names| {
        format!(
            "The view {id} holds the spots {names}, which it would not see after this: they \
             would stand {OUT_OF_SIGHT}. Delete them with spot.delete first."
        )
    }))
}

/// The part of `view.delete` and `view.set` the rules below read.
#[derive(Deserialize)]
struct ViewArgs {
    #[serde(default, with = "kit_ops::id::option")]
    view: Option<Id>,
}

fn is_spot_kind(kind: &str) -> bool {
    SpotKind::of_record_kind(kind).is_some() || kind == SURVEY_KIND
}

/// The generic commands do not go behind the spot commands: `element.create` of a spot or the
/// survey point, or of anything with the survey point's ID, and `element.set`, `element.move` or
/// `element.delete` of one are refused, naming the commands to use; `view.delete` of a view that
/// holds spots is refused ([`held_refusal`]), and so is a `view.set`, `view.line.move` or
/// `view.line.flip` that would leave a view unable to hold the spots it holds, or not seeing them,
/// naming them. Anything else is left to the command.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn generic_rules<T: Txn>(
    txn: &mut T,
    project: &Id,
    edit: &Edit,
) -> Result<Result<(), String>, StoreError> {
    if matches!(
        edit.cmd.as_str(),
        "view.set" | "view.line.move" | "view.line.flip"
    ) {
        let refused = changed_refusal(txn, project, edit).await?;
        return Ok(refused.map_or(Ok(()), Err));
    }
    if edit.cmd == "view.delete" {
        // A view the command cannot name is the view command's to refuse.
        let Ok(ViewArgs { view: Some(view) }) = serde_json::from_value(edit.args.clone()) else {
            return Ok(Ok(()));
        };
        let held = held_refusal(txn, project, &edit.target, &view).await?;
        return Ok(held.map_or(Ok(()), Err));
    }
    let Ok(args) = serde_json::from_value::<GenericArgs>(edit.args.clone()) else {
        return Ok(Ok(()));
    };
    let by_recipe = args
        .recipe
        .as_ref()
        .is_some_and(|recipe| is_spot_kind(&records::kind_name(recipe)));
    let by_kind = args.kind.as_deref().is_some_and(is_spot_kind);
    let made = || format!("A spot is made: use spot.create or spot.survey. {BY_SPOT_COMMANDS}");
    Ok(match edit.cmd.as_str() {
        "element.create" if by_recipe || by_kind => Err(made()),
        "element.create" => args.element.as_ref().map_or(Ok(()), kept_for_survey),
        "element.set" | "element.move" | "element.delete" => {
            let Some(id) = &args.element else {
                return Ok(Ok(()));
            };
            match records::read_element(txn, project, &edit.target, id).await? {
                Some((_, record)) if is_spot_record(&record) => Err(match edit.cmd.as_str() {
                    "element.delete" => "A spot is deleted: use spot.delete.".to_owned(),
                    _ => "A spot is changed by the spot commands (spot.move, spot.level, \
                          spot.survey)."
                        .to_owned(),
                }),
                Some(_) if by_recipe => Err(made()),
                _ => Ok(()),
            }
        }
        _ => Ok(()),
    })
}

/// Whether the spots an undo touched still stand: every record reads, and each spot it wrote and
/// each spot in a view it wrote or took away is in a view that is there, can hold it and sees it.
/// Spots the undo did not touch are not its to answer for, so an undo of anything else is never
/// turned back by them.
///
/// # Errors
/// A store error; the inner error names what would not stand.
pub async fn undo_rules<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    written: &[Element],
    deleted: &[Id],
) -> Result<Result<(), String>, StoreError> {
    // A piece taken away may be a view or a spot: its kind is not known any more.
    let touched: BTreeSet<&Id> = written
        .iter()
        .filter(|record| is_spot_record(record) || record.kind == "view")
        .map(|record| &record.id)
        .chain(deleted)
        .collect();
    if touched.is_empty() {
        return Ok(Ok(()));
    }
    let world = match read_world(txn, project, document).await? {
        Ok(world) => world,
        Err(why) => return Ok(Err(why)),
    };
    let checked = world
        .spots
        .all()
        .into_iter()
        .filter(|spot| touched.contains(spot.id()) || touched.contains(spot.view()));
    for spot in checked {
        match frame_of(&world.views, spot.view()) {
            Err(why) => {
                return Ok(Err(format!(
                    "the spot {} would be left in a view that cannot hold it: {why}",
                    spot.id()
                )));
            }
            Ok(frame) if !in_sight(frame, spot.at()) => {
                return Ok(Err(format!(
                    "the spot {} would be left where its view does not see it: {OUT_OF_SIGHT}",
                    spot.id()
                )));
            }
            Ok(_) => {}
        }
    }
    Ok(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use construct_drawing::section::{Look, SectionView};
    use construct_model::element::Placement;

    fn mm(v: i32) -> Length {
        Length::from_mm(v)
    }

    /// A point of a view's line, in whole millimetres.
    fn cut_point(x: i32, y: i32) -> construct_views::Point {
        construct_views::Point { x: mm(x), y: mm(y) }
    }

    /// A record's placement moves its frame: whole millimetres, as grid steps.
    #[test]
    fn a_placement_shifts_a_record_s_frame() {
        let mut record = Element {
            id: Id::parse("F-1").unwrap(),
            document: Id::parse("doc").unwrap(),
            kind: "floor".to_owned(),
            name: "F".to_owned(),
            level: 0,
            placement: Placement { x: 1, y: -2, z: 5 },
            recipe: Recipe::construct("floor", BTreeMap::new()),
            props: BTreeMap::new(),
            references: Vec::new(),
        };
        assert_eq!(shift_of(&record), Ok([6400, -12_800]));
        assert_eq!(shifted([1, 2, 3], [10, -20]), Some([11, -18, 3]));
        assert_eq!(shifted([i64::MAX, 0, 0], [1, 0]), None);
        record.placement.x = i64::MAX;
        assert_eq!(
            shift_of(&record),
            Err("its placement is too far from the origin".to_owned())
        );
    }

    /// Every way a section's line runs along the axes, looking either way: the way it looks, and
    /// the drawing's x of each point of its line, which is construct-drawing's for the same line;
    /// and a place across the drawing is that point again.
    #[test]
    fn a_section_s_frame_is_its_drawing_s_own() {
        let cases = [
            ((3, -2), (13, -2), Heading::PlusY, Heading::MinusY),
            ((13, -2), (3, -2), Heading::MinusY, Heading::PlusY),
            ((3, -2), (3, 8), Heading::MinusX, Heading::PlusX),
            ((3, 8), (3, -2), Heading::PlusX, Heading::MinusX),
        ];
        // A face over everything near the lines, so the first point behind a place is the place.
        let square = vec![
            [-100_000, -100_000],
            [100_000, -100_000],
            [100_000, 100_000],
            [-100_000, 100_000],
        ]
        .into_iter()
        .map(|[x, y]| [mm(x).steps(), mm(y).steps()])
        .collect();
        let top = Top::new(mm(0), vec![Patch::level(square, Vec::new(), 0).unwrap()]);
        let host = Id::parse("F-1").unwrap();
        for (a, b, left, right) in cases {
            for (side, drawn_look, heading) in [
                (Side::Left, Look::Left, left),
                (Side::Right, Look::Right, right),
            ] {
                let line =
                    CutLine::new(cut_point(a.0, a.1), cut_point(b.0, b.1), side, mm(4)).unwrap();
                let frame = cut_frame("section", &line).unwrap();
                let Frame::Cut {
                    from,
                    along,
                    length,
                    right: r,
                    look,
                    far,
                    ..
                } = frame
                else {
                    panic!("a section's frame");
                };
                assert_eq!(look, heading, "{a:?} {b:?} {side:?}");
                assert_eq!(length, mm(10).steps());
                assert_eq!(far, mm(4).steps());
                let view = SectionView::on_line(
                    [line.from().x, line.from().y],
                    [line.to().x, line.to().y],
                    drawn_look,
                    line.far(),
                    true,
                )
                .unwrap();
                for t in [0, 3, 10] {
                    let [ux, uy] = along.step();
                    let ahead = |start: i64, way: i64| {
                        start.checked_add(way.checked_mul(mm(t).steps()).unwrap())
                    };
                    let q = [ahead(from[0], ux).unwrap(), ahead(from[1], uy).unwrap()];
                    let drawn = view.point(mm(t), mm(1)).unwrap();
                    let x = dot(r, q).unwrap();
                    assert_eq!(i128::from(x), drawn.x, "{a:?} {b:?} {side:?} {t}");
                    let args: Args = serde_json::from_value(serde_json::json!({
                        "across": format!("{} mm", x.checked_div(6400).unwrap())
                    }))
                    .unwrap();
                    let at = placed_at(frame, &args, &top, &host).unwrap();
                    assert_eq!([at.x.steps(), at.y.steps()], q, "{a:?} {b:?} {side:?} {t}");
                    assert_eq!(
                        place_in(frame, at, Some(mm(7))),
                        Some(PointView {
                            x: stored(Length::from_steps(x)),
                            y: stored(mm(7)),
                        })
                    );
                    // With no height there, it has no place, but its place across is known.
                    assert_eq!(place_in(frame, at, None), None);
                    assert_eq!(across_in(frame, at), Some(Length::from_steps(x)));
                    assert!(in_sight(frame, at));
                }
            }
        }
        let point = Point::new(mm(1), mm(2));
        assert_eq!(place_in(Frame::Plan, point, None), Some(point_view(point)));
        assert_eq!(across_in(Frame::Plan, point), None);
        let slanted = CutLine::new(cut_point(0, 0), cut_point(10, 10), Side::Left, mm(4)).unwrap();
        assert_eq!(
            cut_frame("elevation", &slanted).err(),
            Some(
                "This elevation's line does not run along a grid axis, and only a view along one is drawn yet: it takes no spot."
                    .to_owned()
            )
        );
    }

    /// What a section sees: from one end of its line to the other, on the line and beyond it the
    /// way it looks, as far as it sees; not behind it, past an end or beyond its depth, nor a
    /// point too far from it to work out. A plan sees everything.
    #[test]
    fn a_section_sees_between_its_ends_from_its_line_to_its_depth() {
        let at = |x: i64, y: i64| Point::new(Length::from_steps(x), Length::from_steps(y));
        // Along +x from (1 mm, 0) to (11 mm, 0), looking left of it: toward +y.
        let line = CutLine::new(cut_point(1, 0), cut_point(11, 0), Side::Left, mm(4)).unwrap();
        let frame = cut_frame("section", &line).unwrap();
        // In steps: the line runs from 6400 to 70 400, and sees 25 600 on.
        let cases = [
            (6400, 0, true),
            (70_400, 0, true),
            (6400, 25_600, true),
            (70_400, 25_600, true),
            (6405, 3, true),
            (6399, 0, false),
            (70_401, 0, false),
            (6400, -1, false),
            (6400, 25_601, false),
            // Its gap from the line's start does not fit 64 bits.
            (i64::MIN, 0, false),
        ];
        for (x, y, seen) in cases {
            assert_eq!(in_sight(frame, at(x, y)), seen, "{x} {y}");
        }
        // Along -x from (11 mm, 0), looking toward -y: a point whose gap fits 64 bits but whose
        // distance along the line does not.
        let back = CutLine::new(cut_point(11, 0), cut_point(1, 0), Side::Left, mm(4)).unwrap();
        let back = cut_frame("section", &back).unwrap();
        assert!(!in_sight(
            back,
            at(i64::MIN.checked_add(70_400).unwrap(), 0)
        ));
        assert!(in_sight(back, at(70_400, -25_600)));
        assert!(in_sight(Frame::Plan, at(i64::MIN, -1)));
    }
}
