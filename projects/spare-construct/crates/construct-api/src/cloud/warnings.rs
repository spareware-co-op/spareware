//! The problems a model holds, read-only (job 5.8, CON-A2-F7-P1). There are no commands here: a
//! warning is worked out from the document each time it is asked, never stored, so it is always
//! the list for the document as it stands and undo and redo need nothing of it.
//! [`read_warnings`] reads the walls and rooms the way rooms and the regenerator do
//! ([`construct_regen::rooms`]: a wall's outline as the builders lay it out, a room's outcome from
//! the same search), once, into one model, asks every tool's warning rules of it
//! ([`Tools::rules`](crate::cloud::Tools::rules), through construct-warnings' [`warnings_by`],
//! so no rule reads the store and the list is the same whichever order the tools come in), and
//! returns the list in its
//! order as a view a page, a script or an AI reads: each warning's identity, kind, severity,
//! elements and sentence.
//!
//! A column let go of the grid lines it stood on (they were deleted) is a notice, read from the
//! note its record keeps ([`construct_columns::released_from`]).
//!
//! A dimension's warnings (a reference that is gone or has no place) are measured the way the
//! dimension listing measures them and handed over as they are ([`Model::dimensions`]); a
//! railing's (a top rail too low, an opening a sphere passes, a handrail out of its heights) are
//! worked out the way its own listing works them out ([`Model::railings`]).
//!
//! A wall that does not build (its type missing, its recipe not as written) is not there, as in
//! every view; a wall with no level is not on one, so it overlaps nothing. A room the search
//! refuses is read as refused, not as a warning of this list (the refusal has its own words on
//! the room's view). The doors, windows and openings hosted in a wall are read as the wall's
//! builder places them ([`construct_regen::inserts`]), each with the stretch of its host its
//! opening takes, so an opening that crosses a wall joined to its host is a warning; and in the
//! same pass each joint of a wall at an angle with openings that its builder makes without for
//! now ([`construct_regen::inserts::Unjoined`]), so each such joint is a warning naming the wall
//! and the wall it is joined with, on every edition alike.

use crate::cloud::Tools;
use construct_model::element::Element;
use construct_regen::parameters::At;
use construct_regen::pass_plan::Plan;
use construct_regen::rooms::{found_among, level_of, loop_among, of_kind, wall_plan_among};
use construct_rooms::Outcome;
use construct_slabs::{CEILING_KIND, ceiling_boundary, interior_point};
use construct_warnings::{
    Ceiling, Insert, Model, ReleasedColumn, Room, RoomState, UnjoinedJoint, Wall, warnings_by,
};
use kit_core::Id;
use kit_store::{Reader, StoreError};
use serde::Serialize;

/// One warning, as it is read.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct WarningView {
    /// Its kind plus its elements (`kind|id|id`): the same problem keeps it across edits.
    pub identity: String,
    /// Its kind's stable name.
    pub kind: &'static str,
    /// `notice`, `warning` or `error`.
    pub severity: &'static str,
    /// The elements involved, by permanent ID, in the kind's stated order.
    pub elements: Vec<String>,
    /// A plain sentence for people.
    pub words: String,
}

/// What the page asks of a document's warnings: the list now, in order.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct WarningsView {
    /// The warnings, by kind then elements.
    pub warnings: Vec<WarningView>,
}

/// The warnings of a document as it stands now.
///
/// # Errors
/// A store error.
pub async fn read_warnings<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<WarningsView, StoreError> {
    let at = At::Now;
    let mut model = Model::default();
    // The document read once: every wall's plan and every room's loop are worked out from it.
    let mut read = Plan::read(reader, project, document, at, Tools::bounds()).await?;
    let mut walls: Vec<Element> = read.walls.all().chain(read.boxes.all()).cloned().collect();
    walls.sort_by(|a, b| a.id.cmp(&b.id));
    for wall in walls {
        let Some(level) = level_of(&wall) else {
            continue;
        };
        let recipes = &mut read.recipes;
        let Some(plan) = wall_plan_among(reader, project, document, &wall, at, recipes).await?
        else {
            continue;
        };
        if let Ok(wall) = Wall::new(wall.id.clone(), level, plan.direction, &plan.corners) {
            model.walls.push(wall);
        }
    }
    let found = construct_regen::inserts::found_in_document(reader, project, document).await?;
    model.unjoined = found
        .unjoined
        .into_iter()
        .map(|joint| UnjoinedJoint {
            wall: joint.wall,
            with: joint.with,
        })
        .collect();
    for insert in found.inserts {
        if let Ok(insert) = Insert::new(
            insert.id,
            insert.who,
            insert.host,
            insert.axis,
            insert.low,
            insert.high,
        ) {
            model.inserts.push(insert);
        }
    }
    let rooms: Vec<Element> = read.rooms.all().cloned().collect();
    for room in rooms {
        let state = match found_among(reader, project, document, &room, at, &mut read).await? {
            Ok(Outcome::Enclosed { .. }) => RoomState::Enclosed,
            Ok(Outcome::NotEnclosed) => RoomState::NotEnclosed,
            Ok(Outcome::Redundant { first }) => RoomState::Redundant(first),
            Err(refusal) => RoomState::Refused(refusal.message),
        };
        let who = match construct_rooms::number_of(&room) {
            Some(number) if !number.is_empty() => format!("room {number} {}", room.name),
            _ => format!("room {}", room.name),
        };
        model.rooms.push(Room {
            id: room.id,
            who,
            state,
        });
    }
    model.areas = areas_of(reader, project, document, at).await?;
    model.released_columns = released_columns_of(reader, project, document, at).await?;
    // A ceiling is enclosed when the walls of its level close a loop round a point inside its
    // outline, found by the search a room uses. One whose outline holds no such point, or whose
    // point the search refuses, is left out, as a room the search refuses is.
    for ceiling in of_kind(reader, project, document, CEILING_KIND, at).await? {
        let (Some(level), Ok(boundary)) = (level_of(&ceiling), ceiling_boundary(&ceiling.recipe))
        else {
            continue;
        };
        let Some(point) = interior_point(&boundary) else {
            continue;
        };
        let enclosed =
            match loop_among(reader, project, document, &level, point, at, &mut read).await? {
                Ok(found) => found.is_some(),
                Err(_) => continue,
            };
        model.ceilings.push(Ceiling {
            id: ceiling.id.clone(),
            who: format!("ceiling {}", ceiling.name),
            enclosed,
        });
    }
    model.dimensions =
        crate::cloud::dimensions::measured_warnings(reader, project, document).await?;
    model.railings = crate::cloud::railings::measured_warnings(reader, project, document).await?;
    Ok(WarningsView {
        warnings: warnings_by(Tools::rules(), &model)
            .into_iter()
            .map(|w| WarningView {
                identity: w.identity(),
                kind: w.kind,
                severity: w.severity.word(),
                elements: w.elements.iter().map(|e| e.as_str().to_owned()).collect(),
                words: w.words,
            })
            .collect(),
    })
}

/// The areas of a document, each with what became of it (piece A92), for the one model.
async fn areas_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    at: At,
) -> Result<Vec<Room>, StoreError> {
    let mut areas = Vec::new();
    for area in of_kind(reader, project, document, construct_rooms::AREA_KIND, at).await? {
        let state =
            match construct_regen::rooms::area_found_at(reader, project, document, &area, at)
                .await?
            {
                Ok(Outcome::Enclosed { .. }) => RoomState::Enclosed,
                Ok(Outcome::NotEnclosed) => RoomState::NotEnclosed,
                Ok(Outcome::Redundant { first }) => RoomState::Redundant(first),
                Err(refusal) => RoomState::Refused(refusal.message),
            };
        let who = match construct_rooms::area_number_of(&area) {
            Some(number) if !number.is_empty() => format!("area {number} {}", area.name),
            _ => format!("area {}", area.name),
        };
        areas.push(Room {
            id: area.id,
            who,
            state,
        });
    }
    Ok(areas)
}

/// The columns of a document whose grid lines were deleted (piece A87), for the one model.
async fn released_columns_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    at: At,
) -> Result<Vec<ReleasedColumn>, StoreError> {
    let mut released = Vec::new();
    for column in of_kind(
        reader,
        project,
        document,
        construct_columns::COLUMN_KIND,
        at,
    )
    .await?
    {
        if let Some(grids) = construct_columns::released_from(&column) {
            released.push(ReleasedColumn {
                id: column.id.clone(),
                who: format!("column {}", column.name),
                grids: grids.to_owned(),
            });
        }
    }
    Ok(released)
}
