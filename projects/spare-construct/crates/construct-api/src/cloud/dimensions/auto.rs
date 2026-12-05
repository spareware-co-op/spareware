//! `dimension.auto` (CON-A9-F1-P3, job 14.13, piece A131): one step dimensions a wall's openings,
//! walls side by side, or a run of grid lines, as one linear dimension string. What it writes is a
//! dimension record as `dimension.create` writes one, bound to the model's own references, so its
//! values are worked out from them every time and follow the model when it moves; one entry, so one
//! undo takes it back.
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `dimension.auto` | `dimension` (the new ID), `view` (a plan), `what` (`openings`, `walls` or `grid`), `through` (`{"x","y"}`: a point the string's line passes through), optional `style`; for `openings`: `walls` (the IDs of straight walls that run one way), optional `openings` (`centres`, the default, `edges` or `none`), `meeting` (`faces`, the default, `centres`, `lines` or `none`), `grids` (yes or no, default no); for `walls`: `walls`, optional `measure` (`faces`, the default, `centres` or `lines`), `grids`; for `grid`: `grid` (an ID) | One dimension record |
//!
//! What each takes, chosen exactly ([`construct_dimensions::auto_string`] orders them):
//! - `openings`: along the walls, each one's doors, windows and openings hosted on it (their
//!   centres or both edges; a curtain wall embedded in it is one of them), each end of its
//!   reference line, and the walls that meet it square on its own base level (their faces, centre
//!   lines or reference lines; a wall that runs the same way carries the run on and is not one).
//!   Where a wall that meets it covers an end (the end lies between that wall's faces), the string
//!   measures to that wall and not to the end. With `grids`, every straight grid line that crosses
//!   a wall's reference line square to it.
//! - `walls`: across the walls picked, each one's faces, centre line or reference line; with
//!   `grids`, every straight grid line that runs with them between the first and the last.
//! - `grid`: across the grid line picked, it and every straight grid line that runs with it.
//!
//! A string of linear dimensions measures only to lines square to it, so a wall that meets the run
//! or a grid line that crosses it at an angle is left out (it would be measured where it crosses
//! the string's line, which moves with the place clicked): the dimension's note
//! ([`construct_dimensions::NOTE_KEY`]) says how many were left out and names each, in words. A
//! command answers with what it wrote and no words, so the note on what it wrote is its answer.
//!
//! References at one place are one: a grid line is kept before a wall, a wall before a wall's own
//! end, an end before an opening. A curved grid line is never in a linear string.
//!
//! Refused by name, in words, and nothing is written: an argument the kind does not read; a wall
//! that is not there or not a wall; a curved wall, a stacked wall or a curtain wall picked, and one
//! that meets the run square to it when the walls that meet are asked for (leave them out with
//! `meeting` none);
//! walls that do not run one way; a curved grid picked; a reference that cannot be found now (a
//! door on a wall at an angle, a centre line that falls between two steps); a reference that runs
//! along the string; fewer than two places or more than a string holds; and as `dimension.create`
//! refuses (a view that is not a plan, a taken ID, a style that is not there).

use super::{
    Answer, PointArgs, Run, World, Write, filled, locate, measure_now, need, plan_refusal,
    point_of, read_world, steps_of, style_refusal, unusable_among, wall_of, words,
};
use crate::cloud::tool::Tool;
use construct_categories::{DOORS, OPENINGS, WINDOWS};
use construct_dimensions::{
    Candidate, Dimension, Feature, Locus, MAX_REFERENCES, NONE_KEY, OpeningPart, Rank, Reference,
    Side, WallPart, What, auto_string, between, covers, crosses, layout_along, parallel, square,
    square_to,
};
use construct_grids::{Datum, Point, Shape, datum_of_recipe};
use construct_model::element::Element;
use construct_model::geometry::Recipe;
use construct_params::Length;
use construct_regen::hosting::{self, Hosting};
use construct_regen::parameters as records;
use construct_regen::{arc, stack, wall_index, wall_plan};
use kit_core::Id;
use kit_store::{StoreError, Txn};
use kit_sync::Outcome;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// Every command here.
pub const COMMANDS: [&str; 1] = ["dimension.auto"];

/// The auto dimension tool ([`Tool`]): one step, one string of linear dimensions.
pub struct AutoDimensionTool;

impl Tool for AutoDimensionTool {
    const NAME: &'static str = "auto-dimension";
    const COMMANDS: &'static [&'static str] = &COMMANDS;

    async fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        context: &kit_sync::Context<'_>,
        edit: &kit_ops::Edit,
        claim_ms: u64,
    ) -> Result<Outcome, StoreError> {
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
        let args: Args = match serde_json::from_value(edit.args.clone()) {
            Ok(args) => args,
            Err(e) => return Ok(Err(format!("That edit isn't valid: {e}"))),
        };
        auto(&mut run, &world, args).await
    }
}

/// The arguments, as the table in the module header says.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    #[serde(default, with = "kit_ops::id::option")]
    dimension: Option<Id>,
    #[serde(default, with = "kit_ops::id::option")]
    view: Option<Id>,
    what: Option<String>,
    through: Option<PointArgs>,
    walls: Option<Vec<String>>,
    #[serde(default, with = "kit_ops::id::option")]
    grid: Option<Id>,
    openings: Option<String>,
    meeting: Option<String>,
    measure: Option<String>,
    grids: Option<bool>,
    #[serde(default, with = "kit_ops::id::option")]
    style: Option<Id>,
}

/// An argument the kind asked for does not read.
fn unread(args: &Args, what: What) -> Result<(), String> {
    let sent = [
        ("walls", args.walls.is_some(), what != What::Grid),
        ("grid", args.grid.is_some(), what == What::Grid),
        ("openings", args.openings.is_some(), what == What::Openings),
        ("meeting", args.meeting.is_some(), what == What::Openings),
        ("measure", args.measure.is_some(), what == What::Walls),
        ("grids", args.grids.is_some(), what != What::Grid),
    ];
    match sent.iter().find(|(_, given, read)| *given && !*read) {
        Some((name, ..)) => Err(format!(
            "An auto dimension of {} does not read `{name}`.",
            what.key()
        )),
        None => Ok(()),
    }
}

fn what_of(sent: Option<&str>) -> Result<What, String> {
    let text = need(sent, "what to measure (`what`)")?;
    What::from_key(text).ok_or_else(|| {
        format!("{text:?} is not what an auto dimension measures: openings, walls or grid.")
    })
}

/// Which places of openings: `None` for none.
fn openings_of(sent: Option<&str>) -> Result<Option<OpeningPart>, String> {
    match sent {
        None => Ok(Some(OpeningPart::Centres)),
        Some(NONE_KEY) => Ok(None),
        Some(text) => OpeningPart::from_key(text).map(Some).ok_or_else(|| {
            format!("{text:?} is not which places of openings to measure: centres, edges or none.")
        }),
    }
}

/// Which lines of the walls that meet the run: `None` for none.
fn meeting_of(sent: Option<&str>) -> Result<Option<WallPart>, String> {
    match sent {
        None => Ok(Some(WallPart::Faces)),
        Some(NONE_KEY) => Ok(None),
        Some(text) => WallPart::from_key(text).map(Some).ok_or_else(|| {
            format!(
                "{text:?} is not which lines of the walls that meet to measure: faces, centres, \
                 lines or none."
            )
        }),
    }
}

fn measure_of(sent: Option<&str>) -> Result<WallPart, String> {
    match sent {
        None => Ok(WallPart::Faces),
        Some(text) => WallPart::from_key(text).ok_or_else(|| {
            format!("{text:?} is not which lines of the walls to measure: faces, centres or lines.")
        }),
    }
}

/// The walls a command lists: each an ID, none twice, at least one and at most a string's
/// references.
fn listed_walls(sent: Option<Vec<String>>) -> Result<Vec<Id>, String> {
    let sent = need(sent, "the walls (`walls`)")?;
    if sent.is_empty() {
        return Err("This command needs at least one wall.".to_owned());
    }
    if sent.len() > MAX_REFERENCES {
        return Err(format!(
            "This command takes at most {MAX_REFERENCES} walls, and {} were sent.",
            sent.len()
        ));
    }
    let mut seen = BTreeSet::new();
    let mut ids = Vec::with_capacity(sent.len());
    for text in sent {
        let id = Id::parse(&text).map_err(|_| format!("{text:?} is not an element's ID."))?;
        if !seen.insert(id.clone()) {
            return Err(format!("{id} is listed twice."));
        }
        ids.push(id);
    }
    Ok(ids)
}

/// What a wall's record is, as a string measures it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WallShape {
    /// A straight layered wall, or the old box wall: measured.
    Straight,
    /// A curved wall (`wall.arc`).
    Curved,
    /// A stacked wall (`wall.stacked`).
    Stacked,
    /// A curtain wall on its own line.
    Curtain,
    /// A curtain wall embedded in a wall, or a curtain system on a wall's face: part of its host.
    Hosted,
}

fn shape_of(recipe: &Recipe) -> Option<WallShape> {
    if wall_plan::is_layered(recipe)
        || (recipe.owner == "construct" && recipe.op == hosting::HOST_OP)
    {
        Some(WallShape::Straight)
    } else if arc::is_arc(recipe) {
        Some(WallShape::Curved)
    } else if stack::is_stacked(recipe) {
        Some(WallShape::Stacked)
    } else if construct_curtain::is_embedded(recipe) || construct_curtain::is_system(recipe) {
        Some(WallShape::Hosted)
    } else if construct_curtain::is_curtain(recipe) {
        Some(WallShape::Curtain)
    } else {
        None
    }
}

/// Why a string does not measure a wall of this shape, in words; `None` for one it measures.
fn not_measured(shape: WallShape) -> Option<&'static str> {
    match shape {
        WallShape::Straight => None,
        WallShape::Curved => Some(
            "a curved wall: a string of linear dimensions has no straight line to measure to on \
             it",
        ),
        WallShape::Stacked => Some(
            "a stacked wall: its parts' faces lie at different places at different heights, and \
             an auto dimension does not measure stacked walls yet",
        ),
        WallShape::Curtain => Some(
            "a curtain wall: an auto dimension does not measure curtain walls, and one embedded in \
             a wall is measured as one of that wall's openings",
        ),
        WallShape::Hosted => Some(
            "a curtain wall in a wall: it is measured as one of that wall's openings (`what` \
             openings, with its host picked)",
        ),
    }
}

/// `the exterior face of W-1` as the start of a sentence.
fn sentence(reference: &Reference) -> String {
    let words = reference.describe();
    match words.strip_prefix("the ") {
        Some(rest) => format!("The {rest}"),
        None => words,
    }
}

/// A location line in the model's plan, as the joins read one.
type Line = [[Length; 2]; 2];

fn corner(point: Point) -> [Length; 2] {
    [point.x, point.y]
}

fn direction_of(line: &Line) -> Option<[i64; 2]> {
    let [[x0, y0], [x1, y1]] = *line;
    Some([
        x1.steps().checked_sub(x0.steps())?,
        y1.steps().checked_sub(y0.steps())?,
    ])
}

/// A straight wall picked: its frame and its reference line in the model.
struct Picked {
    id: Id,
    level: Option<Id>,
    line: Line,
    direction: [i64; 2],
}

/// The straight wall `id` names, or why a string does not measure it.
async fn picked<T: Txn>(
    run: &mut Run<'_, T>,
    world: &World,
    id: &Id,
) -> Result<Result<Picked, String>, StoreError> {
    let Some((_, record)) = world.record(id) else {
        return Ok(Err(format!("There is no wall {id} in this model.")));
    };
    let Some(shape) = shape_of(&record.recipe) else {
        return Ok(Err(format!("{id} is not a wall.")));
    };
    if let Some(why) = not_measured(shape) {
        return Ok(Err(format!("{id} is {why}.")));
    }
    let recipe = match filled(run.txn, run.project, run.document, record).await? {
        Ok(recipe) => recipe,
        Err(missing) => return Ok(Err(format!("{id} cannot be read: {}.", missing.detail))),
    };
    let wall = match wall_of(record, &recipe) {
        Ok(Some(wall)) => wall,
        Ok(None) => return Ok(Err(format!("{id} is not a wall."))),
        Err(missing) => return Ok(Err(format!("{id} cannot be read: {}.", missing.detail))),
    };
    let [sx, sy] = wall.start;
    let [dx, dy] = wall.direction;
    let ends = (|| {
        let end = [
            sx.checked_add(dx).ok_or_else(super::too_far)?,
            sy.checked_add(dy).ok_or_else(super::too_far)?,
        ];
        Ok::<_, construct_dimensions::Missing>([
            corner(wall.in_model(wall.start)?),
            corner(wall.in_model(end)?),
        ])
    })();
    match ends {
        Ok(line) => Ok(Ok(Picked {
            id: id.clone(),
            level: wall_index::base_level(record),
            line,
            direction: wall.direction,
        })),
        Err(missing) => Ok(Err(format!("{id} cannot be read: {}.", missing.detail))),
    }
}

/// The walls picked, each straight, all running one way.
async fn picked_all<T: Txn>(
    run: &mut Run<'_, T>,
    world: &World,
    ids: &[Id],
    across: bool,
) -> Result<Result<Vec<Picked>, String>, StoreError> {
    let mut walls: Vec<Picked> = Vec::with_capacity(ids.len());
    for id in ids {
        let wall = match picked(run, world, id).await? {
            Ok(wall) => wall,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if let Some(first) = walls.first()
            && !parallel(first.direction, wall.direction)
        {
            let how = if across {
                "a string across walls measures walls that run one way"
            } else {
                "one string measures along walls that run one way"
            };
            return Ok(Err(format!(
                "{} does not run the way {} does: {how}.",
                wall.id, first.id
            )));
        }
        walls.push(wall);
    }
    Ok(Ok(walls))
}

/// Locates `reference` and adds it to `into` with `rank`, or says why it cannot be found.
async fn take<T: Txn>(
    run: &mut Run<'_, T>,
    reference: Reference,
    rank: Rank,
    into: &mut Vec<Candidate>,
) -> Result<Result<(), String>, StoreError> {
    match locate(run.txn, run.project, run.document, &reference).await? {
        Ok(locus) => {
            into.push(Candidate {
                reference,
                locus,
                rank,
            });
            Ok(Ok(()))
        }
        Err(missing) => Ok(Err(format!(
            "{} cannot be found: {}.",
            sentence(&reference),
            missing.detail
        ))),
    }
}

/// The location lines a wall's record is found by, in the model's plan: a straight wall's line, a
/// curved wall's short line at each end, a stacked or a curtain wall's line. None for a curtain
/// wall that is part of its host, and none for one that does not read.
async fn lines_of<T: Txn>(
    run: &mut Run<'_, T>,
    record: &Element,
    shape: WallShape,
) -> Result<Vec<Line>, StoreError> {
    let (Ok(px), Ok(py)) = (steps_of(record.placement.x), steps_of(record.placement.y)) else {
        return Ok(Vec::new());
    };
    let placed = |[x, y]: [i64; 2]| -> Option<[Length; 2]> {
        Some([
            Length::from_steps(x.checked_add(px)?),
            Length::from_steps(y.checked_add(py)?),
        ])
    };
    let line = |start: [i64; 2], end: [i64; 2]| -> Vec<Line> {
        placed(start)
            .zip(placed(end))
            .map(|(a, b)| [a, b])
            .into_iter()
            .collect()
    };
    Ok(match shape {
        WallShape::Straight if wall_plan::is_layered(&record.recipe) => {
            wall_index::line_in_model(record).into_iter().collect()
        }
        WallShape::Straight => match wall_of(record, &record.recipe) {
            Ok(Some(wall)) => {
                let [sx, sy] = wall.start;
                let [dx, dy] = wall.direction;
                match (sx.checked_add(dx), sy.checked_add(dy)) {
                    (Some(ex), Some(ey)) => line(wall.start, [ex, ey]),
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        },
        WallShape::Curved => wall_index::lines_in_model(record),
        WallShape::Stacked => match filled(run.txn, run.project, run.document, record).await? {
            Ok(recipe) => match stack::Stacked::of(&recipe) {
                Ok(stacked) => line(stacked.plan.start(), stacked.plan.end()),
                Err(_) => Vec::new(),
            },
            Err(_) => Vec::new(),
        },
        WallShape::Curtain => match construct_curtain::line_of(&record.recipe) {
            Ok([start, end]) => line(start.map(Length::steps), end.map(Length::steps)),
            Err(_) => Vec::new(),
        },
        WallShape::Hosted => Vec::new(),
    })
}

/// The walls that meet `wall` on its base level square to it, by ID, and those that meet it at an
/// angle, which are left out; or the refusal for one square to it that a string does not measure.
async fn meeting_walls<T: Txn>(
    run: &mut Run<'_, T>,
    world: &World,
    wall: &Picked,
    picked: &BTreeSet<Id>,
) -> Result<Result<(Vec<Id>, Vec<Id>), String>, StoreError> {
    let mut met = Vec::new();
    let mut angled = Vec::new();
    for (id, (_, record)) in &world.all {
        if picked.contains(id) {
            continue;
        }
        let Some(shape) = shape_of(&record.recipe) else {
            continue;
        };
        if shape == WallShape::Hosted || wall_index::base_level(record) != wall.level {
            continue;
        }
        let lines = lines_of(run, record, shape).await?;
        let Some(line) = lines
            .iter()
            .find(|line| construct_walls::lines_meet(wall.line, **line))
        else {
            continue;
        };
        // A wall that runs the same way (one that carries the run on) has no place along it,
        // whatever it is.
        let Some(direction) = direction_of(line).filter(|d| !parallel(*d, wall.direction)) else {
            continue;
        };
        // A string of linear dimensions measures only to lines square to it: one that meets the
        // run at an angle would be measured where it crosses the string's line, which moves with
        // the place clicked.
        if !square(direction, wall.direction) {
            angled.push(id.clone());
            continue;
        }
        if let Some(why) = not_measured(shape) {
            return Ok(Err(format!(
                "{id} meets {} and is {why}. Leave the walls that meet out (`meeting` none) to \
                 dimension the rest.",
                wall.id
            )));
        }
        met.push(id.clone());
    }
    Ok(Ok((met, angled)))
}

/// Whether a hosted element is one of the openings a string measures: a door, a window or an
/// opening, or a curtain wall embedded in the wall.
fn is_opening(record: &Element) -> bool {
    construct_curtain::is_embedded(&record.recipe)
        || matches!(
            records::Context::category_of_element(record),
            Some(category) if category == DOORS || category == WINDOWS || category == OPENINGS
        )
}

/// The straight grid lines of the document, by ID: where each starts and the way it runs.
fn straight_grids(world: &World) -> Vec<(Id, Point, [i64; 2])> {
    world
        .all
        .iter()
        .filter_map(|(id, (_, record))| match datum_of_recipe(&record.recipe) {
            Some(Ok(Datum::Grid(Shape::Line { from, to }))) => {
                let direction = [
                    to.x.steps().checked_sub(from.x.steps())?,
                    to.y.steps().checked_sub(from.y.steps())?,
                ];
                Some((id.clone(), from, direction))
            }
            _ => None,
        })
        .collect()
}

/// A wall's line as two points of the plan.
fn ends_of(line: &Line) -> [Point; 2] {
    line.map(|[x, y]| Point::new(x, y))
}

/// The walls that meet the run walls.
#[derive(Default)]
struct Meeting {
    /// The two faces of each wall that meets a run wall square to it, which say which of that run
    /// wall's ends it covers.
    faces: BTreeMap<Id, [Locus; 2]>,
    /// Those walls, one list for each run wall, in order.
    met_by: Vec<Vec<Id>>,
    /// The walls that meet a run wall at an angle, each with the first run wall it meets: left out.
    angled: BTreeMap<Id, Id>,
}

/// The walls that meet the run walls, as [`Meeting`] says.
async fn meeting_faces<T: Txn>(
    run: &mut Run<'_, T>,
    world: &World,
    walls: &[Picked],
) -> Result<Result<Meeting, String>, StoreError> {
    let ids: BTreeSet<Id> = walls.iter().map(|wall| wall.id.clone()).collect();
    let mut faces: BTreeMap<Id, [Locus; 2]> = BTreeMap::new();
    let mut met_by: Vec<Vec<Id>> = Vec::with_capacity(walls.len());
    let mut angled: BTreeMap<Id, Id> = BTreeMap::new();
    for wall in walls {
        let (met, at_an_angle) = match meeting_walls(run, world, wall, &ids).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        };
        for id in at_an_angle {
            angled.entry(id).or_insert_with(|| wall.id.clone());
        }
        for id in &met {
            if faces.contains_key(id) {
                continue;
            }
            let mut found = Vec::with_capacity(2);
            for side in [Side::Exterior, Side::Interior] {
                let reference = Reference::new(id.clone(), Feature::WallFace(side));
                if let Err(refusal) = take(run, reference, Rank::Wall, &mut found).await? {
                    return Ok(Err(refusal));
                }
            }
            if let [exterior, interior] = found.as_slice() {
                faces.insert(id.clone(), [exterior.locus, interior.locus]);
            }
        }
        met_by.push(met);
    }
    Ok(Ok(Meeting {
        faces,
        met_by,
        angled,
    }))
}

/// What a string takes, and in words each thing it leaves out, as a string of linear dimensions
/// measures only to lines square to it.
type Found = (Vec<Candidate>, Vec<String>);

/// The note a string carries when it left things out: how many, and why.
fn left_out_note(left: &[String]) -> Option<String> {
    if left.is_empty() {
        return None;
    }
    Some(format!(
        "{} left out, as a string of linear dimensions measures only to lines square to it: {}.",
        left.len(),
        left.join("; ")
    ))
}

/// The references along walls that run one way, as the module header says, and what is left out:
/// the walls that meet the run and the grid lines that cross it at an angle.
async fn along_walls<T: Txn>(
    run: &mut Run<'_, T>,
    world: &World,
    args: &Args,
    walls: &[Picked],
) -> Result<Result<Found, String>, StoreError> {
    let parts = (|| {
        Ok::<_, String>((
            openings_of(args.openings.as_deref())?,
            meeting_of(args.meeting.as_deref())?,
        ))
    })();
    let (openings, meeting) = match parts {
        Ok(parts) => parts,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Meeting {
        faces,
        met_by,
        angled,
    } = if meeting.is_some() {
        match meeting_faces(run, world, walls).await? {
            Ok(found) => found,
            Err(refusal) => return Ok(Err(refusal)),
        }
    } else {
        Meeting {
            met_by: vec![Vec::new(); walls.len()],
            ..Meeting::default()
        }
    };
    let mut left: Vec<String> = angled
        .iter()
        .map(|(id, run_wall)| format!("{id} meets {run_wall} at an angle"))
        .collect();
    let mut candidates = Vec::new();
    for (wall, met) in walls.iter().zip(&met_by) {
        let [start, end] = ends_of(&wall.line);
        for (edge, at) in [
            (construct_dimensions::Edge::Start, start),
            (construct_dimensions::Edge::End, end),
        ] {
            let covered = met
                .iter()
                .filter_map(|id| faces.get(id))
                .any(|[a, b]| covers(start, wall.direction, at, [a, b]));
            if !covered {
                let reference = Reference::new(wall.id.clone(), Feature::WallEnd(edge));
                if let Err(refusal) = take(run, reference, Rank::End, &mut candidates).await? {
                    return Ok(Err(refusal));
                }
            }
        }
        if let Some(part) = openings {
            for (id, (_, record)) in &world.all {
                let hosted_here = matches!(
                    hosting::read(record),
                    Ok(Some(Hosting::OnFace { ref host, .. })) if *host == wall.id
                );
                if !hosted_here || !is_opening(record) {
                    continue;
                }
                for feature in part.features() {
                    let reference = Reference::new(id.clone(), *feature);
                    if let Err(refusal) =
                        take(run, reference, Rank::Opening, &mut candidates).await?
                    {
                        return Ok(Err(refusal));
                    }
                }
            }
        }
    }
    if let Some(part) = meeting {
        for id in faces.keys() {
            for feature in part.features() {
                let reference = Reference::new(id.clone(), *feature);
                if let Err(refusal) = take(run, reference, Rank::Wall, &mut candidates).await? {
                    return Ok(Err(refusal));
                }
            }
        }
    }
    if args.grids == Some(true) {
        for (id, from, direction) in straight_grids(world) {
            let crossed = walls.iter().find(|wall| {
                let [start, end] = ends_of(&wall.line);
                crosses(from, direction, start, end)
            });
            let Some(wall) = crossed else {
                continue;
            };
            if !square(direction, wall.direction) {
                left.push(format!("grid {id} crosses {} at an angle", wall.id));
                continue;
            }
            let reference = Reference::new(id, Feature::GridLine);
            if let Err(refusal) = take(run, reference, Rank::Grid, &mut candidates).await? {
                return Ok(Err(refusal));
            }
        }
    }
    Ok(Ok((candidates, left)))
}

/// The references across walls side by side, as the module header says.
async fn across_walls<T: Txn>(
    run: &mut Run<'_, T>,
    world: &World,
    args: &Args,
    walls: &[Picked],
    layout: &construct_dimensions::Layout,
) -> Result<Result<Vec<Candidate>, String>, StoreError> {
    let part = match measure_of(args.measure.as_deref()) {
        Ok(part) => part,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut candidates = Vec::new();
    for wall in walls {
        for feature in part.features() {
            let reference = Reference::new(wall.id.clone(), *feature);
            if let Err(refusal) = take(run, reference, Rank::Wall, &mut candidates).await? {
                return Ok(Err(refusal));
            }
        }
    }
    if args.grids == Some(true) {
        let direction = walls.first().map_or([0, 0], |wall| wall.direction);
        let mut grids = Vec::new();
        for (id, _, way) in straight_grids(world) {
            if parallel(way, direction) {
                let reference = Reference::new(id, Feature::GridLine);
                if let Err(refusal) = take(run, reference, Rank::Grid, &mut grids).await? {
                    return Ok(Err(refusal));
                }
            }
        }
        let span: Vec<&Locus> = candidates.iter().map(|c| &c.locus).collect();
        let inside: Vec<Candidate> = grids
            .into_iter()
            .filter(|grid| between(layout, &span, &grid.locus))
            .collect();
        candidates.extend(inside);
    }
    Ok(Ok(candidates))
}

/// The way the straight grid `id` names runs, or why it is not one.
fn grid_picked(world: &World, id: &Id) -> Result<[i64; 2], String> {
    let Some((_, record)) = world.record(id) else {
        return Err(format!("There is no grid {id} in this model."));
    };
    match datum_of_recipe(&record.recipe) {
        Some(Ok(Datum::Grid(Shape::Line { from, to }))) => {
            to.x.steps()
                .checked_sub(from.x.steps())
                .zip(to.y.steps().checked_sub(from.y.steps()))
                .map(|(dx, dy)| [dx, dy])
                .ok_or_else(|| format!("{id} is beyond the kernel's grid."))
        }
        Some(Ok(Datum::Grid(Shape::Arc { .. }))) => Err(format!(
            "{id} is a curved grid line: a string of linear dimensions measures straight grid \
             lines."
        )),
        Some(Err(e)) => Err(format!("{id} cannot be read: {e}.")),
        Some(Ok(Datum::Plane(_))) | None => Err(format!("{id} is not a grid line.")),
    }
}

/// The references across a grid line: it and every straight one that runs with it.
async fn across_grids<T: Txn>(
    run: &mut Run<'_, T>,
    world: &World,
    direction: [i64; 2],
) -> Result<Result<Vec<Candidate>, String>, StoreError> {
    let mut candidates = Vec::new();
    for (id, _, way) in straight_grids(world) {
        if parallel(way, direction) {
            let reference = Reference::new(id, Feature::GridLine);
            if let Err(refusal) = take(run, reference, Rank::Grid, &mut candidates).await? {
                return Ok(Err(refusal));
            }
        }
    }
    Ok(Ok(candidates))
}

async fn auto<T: Txn>(run: &mut Run<'_, T>, world: &World, args: Args) -> Answer {
    let asked = (|| {
        let id = need(args.dimension.clone(), "a dimension")?;
        let view = need(args.view.clone(), "a view")?;
        let what = what_of(args.what.as_deref())?;
        unread(&args, what)?;
        let through = point_of(need(
            args.through.as_ref(),
            "a point to put the string through (`through`)",
        )?)?;
        plan_refusal(world, &view)?;
        style_refusal(world, args.style.as_ref())?;
        if world.record(&id).is_some() {
            return Err("That element already exists.".to_owned());
        }
        Ok((id, view, what, through))
    })();
    let (id, view, what, through) = match asked {
        Ok(asked) => asked,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let found = match what {
        What::Openings | What::Walls => {
            let ids = match listed_walls(args.walls.clone()) {
                Ok(ids) => ids,
                Err(refusal) => return Ok(Err(refusal)),
            };
            let across = what == What::Walls;
            let walls = match picked_all(run, world, &ids, across).await? {
                Ok(walls) => walls,
                Err(refusal) => return Ok(Err(refusal)),
            };
            let along = walls.first().map_or([0, 0], |wall| wall.direction);
            let direction = if across {
                square_to(along)
            } else {
                Some(along)
            };
            let layout = match direction
                .ok_or_else(|| "The walls are beyond the kernel's grid.".to_owned())
                .and_then(|d| layout_along(d, through).map_err(|e| words(&e)))
            {
                Ok(layout) => layout,
                Err(refusal) => return Ok(Err(refusal)),
            };
            let found = if across {
                across_walls(run, world, &args, &walls, &layout)
                    .await?
                    .map(|candidates| (candidates, Vec::new()))
            } else {
                along_walls(run, world, &args, &walls).await?
            };
            found.map(|found| (layout, found))
        }
        What::Grid => {
            let grid = match need(args.grid.as_ref(), "a grid line (`grid`)")
                .and_then(|grid| grid_picked(world, grid))
            {
                Ok(direction) => direction,
                Err(refusal) => return Ok(Err(refusal)),
            };
            let layout = match square_to(grid)
                .ok_or_else(|| "The grid line is beyond the kernel's grid.".to_owned())
                .and_then(|d| layout_along(d, through).map_err(|e| words(&e)))
            {
                Ok(layout) => layout,
                Err(refusal) => return Ok(Err(refusal)),
            };
            across_grids(run, world, grid)
                .await?
                .map(|candidates| (layout, (candidates, Vec::new())))
        }
    };
    let made = found.and_then(|(layout, (candidates, left))| {
        let references = auto_string(&layout, &candidates).map_err(|e| words(&e))?;
        Dimension::new(id, view, layout, references)
            .map(|dimension| {
                dimension
                    .with_style(args.style.clone())
                    .with_note(left_out_note(&left))
            })
            .map_err(|e| words(&e))
    });
    let dimension = match made {
        Ok(dimension) => dimension,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let measured = measure_now(run, &dimension).await?;
    let every: Vec<usize> = (0..dimension.references().len()).collect();
    if let Err(refusal) = unusable_among(&measured, &every) {
        return Ok(Err(refusal));
    }
    run.write_all(vec![Write::Put(
        Box::new(dimension.to_record(run.document)),
        None,
    )])
    .await
}
