//! How a room's recipe finds its loop from the walls that stand at its height (job 5.4 and job
//! 6.3c, CON-A4-F7-P1), and which rooms a changed wall or room builds again. The regenerator fills a room's recipe here
//! ([`filled`]), after its height is read from its levels; a command or a page view asks
//! [`outcome`], which reads the same walls the same way, so what is shown and what is built cannot
//! differ.
//!
//! What it promises:
//! - A room's recipe argument `{"room":"walls"}` (construct-rooms' `walls_arg`) is filled with
//!   the room's loop, found by construct-rooms from every wall that stands at the room's level's
//!   computation height, whatever level it is based on (see "Across levels" below), as the
//!   document stands at the state asked (for building, as regeneration has reached it, by
//!   the kind index, in log order). A wall is read by its outline in plan ([`bounds_on`]): a
//!   layered wall's (`wall.layered`) as its joints with the walls it meets shape it, the whole
//!   wall's outline of the recipe it is built from ([`crate::joins`], construct-walls' join rule),
//!   so where two walls join, the room's faces meet where the joint puts them (one point at a
//!   corner that points into the room, issue 1329); a layered wall no joint changes by the four
//!   corners of its outer faces, exactly as both builders lay it out ([`crate::wall_plan`]); each
//!   moved by its placement; the old box wall's (`wall.straight`) by its box. A wall that does not
//!   build (its type missing, its recipe not as written) is not there to bound a room and is
//!   passed over, as it is in every view; so is a record of another operation. A door or a window
//!   in a wall does not cut its outline here: an opening does not break a loop.
//! - What becomes of the room is construct-rooms' `assess`, with the other rooms of its level:
//!   enclosed, it is filled for the builders (construct-rooms' `filled`); not enclosed, its build
//!   fails as `NotEnclosed`; in the same loop as a room whose ID comes first, as `Redundant`,
//!   naming it; any refusal under its own code (`PointInWall`, `NoHeight`, ...).
//!   The record is never changed or dropped; its built row says what became of it.
//! - The walls a room's loop runs along are [`walls_read`] of its filled recipe: the regenerator
//!   lists them in its `reads` row. A wall that changes, is made or is deleted builds again every
//!   room on the levels it was and is on, and every room whose `reads` row lists it
//!   ([`is_spatial`] says which kinds do this), one step deep; a room that changes builds again the
//!   other rooms of its levels, since which of two rooms in one loop comes first may change.
//!
//! - A room is found among the walls near it (`found_near`): every level whose walls' outlines
//!   the plan does not all hold is read whole first (its own, and another when something based on
//!   it stands at the room's height), as a level was before, and each wall's outline held for the
//!   next ([`crate::pass_plan::Plan::held`]); then the walls read are those
//!   standing at the room's height whose outline's box meets a square round its point, the square
//!   doubled until the loop found lies strictly inside it or the walls are all that stand at that
//!   height, which gives what every one of them gives (`found_near` says why). Where one of them
//!   is an outline the search refuses, all of them are read, and the search refuses it by name.
//!   Either way the walls come from a plan read once ([`crate::pass_plan`]), each layered wall's
//!   recipe filled once while what it read stands.
//! - Only what bounds rooms is read (job 6.3b, construct-rooms' `bounding`): a wall, a curtain
//!   wall or a column bounds when its own Room Bounding says so, else its type's, else the default
//!   its category's tool declares, handed in as construct-rooms' `Bounds` with the plan
//!   ([`bounds_rooms`]). A wall that does not bound still joins the walls it meets (their faces
//!   are where their joints put them) and is then passed over; a free curtain wall that bounds is
//!   read by its line, two-sided, as a separation line ([`curtain_line`]; an embedded one stands in
//!   its host, which bounds); a column that bounds by its section's ring as the builders lay it
//!   out ([`column_ring`]): a hole in a room, or a face of one where it stands in a wall's line.
//!   A change to any of them, or to its Room Bounding, builds again the rooms it can reach
//!   ([`is_spatial`], [`reads_outline`]).
//! - Across levels (job 6.3c): a room is found at its level's computation height (construct-rooms'
//!   `plane_of`: the level's elevation plus the height a person set on it, else 1200 mm), and
//!   reads every wall, curtain wall and column that bounds rooms and stands at that height
//!   (construct-rooms' `Span::stands_at`, base included, top not), whatever level its base is on:
//!   a wall rising from the level below through the room's height bounds it, an upstand that stops
//!   below it and a bulkhead that hangs above it do not. How high each stands is read with its
//!   outline ([`span_of`]: its base's height and its filled recipe's height). The old box wall
//!   (`wall.straight`), whose height is not read, bounds the rooms of its own level only, as
//!   before. A wall's outline is the one its joints with the walls of its own level give it; a
//!   wall of another level is not joined to it, and the search takes their outlines together as
//!   solid, so a wall that runs into one from another level closes the loop as one that touches
//!   it does. A change to a wall, a curtain wall or a column finds again the rooms of every level
//!   whose height it stood or stands at (construct-regen's `regenerator`), as well as those of
//!   its own levels; a change to a level (its elevation, its computation height) finds its own
//!   rooms again, since they read it.
//! - Room separation lines (job 6.3, kind `room_line`) on the room's level are read as walls are:
//!   each is a [`Bound`] of construct-rooms' `Outline::Line`, by its two ends, so a room is bounded
//!   by a line as it is by a wall, a line that bounds nothing changes nothing, and a line that is
//!   moved or deleted builds again every room on its level ([`is_spatial`]). Their IDs are listed
//!   in a room's `reads` row beside the walls ([`walls_read`]) when the room's loop runs along
//!   one.
//! - Areas (job 14.6, kind `area`) are found the same way from the area boundary lines
//!   (`area_line`) of their level and scheme alone ([`area_bounds_on`], [`area_outcome`],
//!   [`area_filled_at`]): walls bound no area. A changed area or area boundary line builds again
//!   the areas of its level ([`is_area_spatial`]).
//! - A room is bounded above by the ceiling over it ([`ceiling_height`], job A101): the lowest
//!   ceiling of the room's level that bounds rooms (its Room Bounding, else its type's, else the
//!   default the ceiling tool declares, which is yes), whose outline holds the room's point (not
//!   on an edge, not in an opening), whose exposed face is above the room's base, caps the room's
//!   height where it is lower than the room's own upper limit, so its volume is its area times
//!   the height to the ceiling. A ceiling made, changed or deleted, or its Room Bounding changed,
//!   builds the rooms of its level again ([`is_spatial`]). A ceiling above the room's own limit
//!   changes nothing. A ceiling whose shape is edited (piece A121) is judged by its underside's
//!   exact range over the whole ceiling: wholly at or above the room's top it caps nothing; flat
//!   at one height below it, it caps at that height; otherwise the room is refused by name
//!   ([`RoomError::SlopedCeiling`]) until a room can be bounded by a sloped underside, rather
//!   than capped at the height its tie gives the ceiling. An edited ceiling that does not read
//!   (its place, its type's layers) refuses the room by name
//!   ([`RoomError::UnreadableCeiling`]), never builds it uncapped.
//!
//! Depends on construct-rooms (the search and the record), construct-levels (ties),
//! construct-model, construct-params and kit-store, and on [`crate::parameters`] and
//! [`crate::levels`] for a wall's filled recipe and [`crate::joins`] for its joints. Interim: none
//! here; a curved wall, when there is one, is to be read as construct-rooms' `Outline::Curved`,
//! which refuses the room by name.

use crate::column_plan::ColumnPlan;
use crate::joins::{self, OnLevel};
use crate::levels;
use crate::parameters::ParameterView;
use crate::parameters::{self, At};
use crate::pass_plan::{Box2, Loop, Plan, box_of};
use crate::read_memo::{Memo, Recording, Written};
use crate::wall_plan::{self, Layered};
use construct_columns::COLUMN_KIND;
use construct_curtain::CURTAIN_KIND;
use construct_levels::base_of;
use construct_model::element::{Element, Placement};
use construct_model::geometry::{GeometryError, Recipe};
use construct_model::keys::list;
use construct_params::{Definition, Holder, Kind, Length, Units, Value};
use construct_rooms::{
    AREA_KIND, AREA_LINE_KIND, Bound, Bounds, Flat, Found, HEIGHT_ARG, LIMIT, LOOPS_ARG, Measures,
    Neighbour, Outcome, Outline, ROOM_KIND, ROOM_LINE_KIND, RoomError, Setting, Span, area_at_of,
    assess, assess_flat, at_of, ends_of, find, own_of, reads_lines, reads_walls, scheme_of,
};
use construct_slabs::{Boundary, CEILING_KIND, ceiling_shape_of, contains};
use kit_core::Id;
use kit_store::{Reader, StoreError, from_row, read_row};
use serde::Serialize;

pub use construct_rooms::{is_area, is_room};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};

/// The element kind of a wall (construct-api's walls), whose outline bounds rooms.
pub const WALL_KIND: &str = "wall";

fn failure(code: &str, message: String) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message,
    }
}

fn refused(error: &RoomError) -> GeometryError {
    failure(error.code(), error.to_string())
}

/// Whether a change to an element of this kind builds the rooms or areas round it again: a wall's,
/// a curtain wall's or a column's ([`reads_outline`]) or a room separation line's (they bound
/// rooms), a ceiling's (its height bounds them above, job A101), a room's (which of two rooms in
/// one loop comes first), an area boundary line's or an area's (the same for areas:
/// [`is_area_spatial`]).
#[must_use]
pub fn is_spatial(kind: &str) -> bool {
    reads_outline(kind)
        || kind == ROOM_KIND
        || kind == ROOM_LINE_KIND
        || kind == CEILING_KIND
        || is_area_spatial(kind)
}

/// Whether a room reads an outline of an element of this kind when it bounds rooms (job 6.3b): a
/// wall's, a curtain wall's (its line) or a column's (its section). The kinds this module knows how
/// to read in plan; which of their elements bound is each one's Room Bounding ([`bounds_rooms`]).
#[must_use]
pub fn reads_outline(kind: &str) -> bool {
    kind == WALL_KIND || kind == CURTAIN_KIND || kind == COLUMN_KIND
}

/// Whether `element` bounds rooms (construct-rooms' `Bounds::setting`): its own Room Bounding,
/// else its type's as `types` holds it (a type's, when a person set it there), else the default
/// the tool of its category declares in `bounds`; never for a category no tool declares. Its
/// category is the one its record names, else its kind's. A value of its own that is not `yes`
/// or `no`, which no command writes, reads as none.
#[must_use]
pub fn bounding_of(
    bounds: &Bounds,
    types: &BTreeMap<Id, Option<bool>>,
    element: &Element,
) -> Option<Setting> {
    let category = parameters::stored_category(element)
        .or_else(|| parameters::category_of(&element.recipe).ok());
    let own = own_of(element).ok().flatten();
    let of_type = parameters::type_of(element).and_then(|ty| types.get(&ty).copied().flatten());
    bounds.setting(category, own, of_type)
}

/// [`bounding_of`], yes or no.
#[must_use]
pub fn bounds_rooms(
    bounds: &Bounds,
    types: &BTreeMap<Id, Option<bool>>,
    element: &Element,
) -> bool {
    bounding_of(bounds, types, element).is_some_and(|setting| setting.bounds)
}

/// [`bounding_of`] of one element as the document stands `at` that state, its type's Room
/// Bounding read from its type record: what a page shows and what a floor in a room's volume is
/// asked. `None` for an element of a category no tool declares in `bounds`.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn bounding_at<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    at: At,
    bounds: &Bounds,
) -> Result<Option<Setting>, StoreError> {
    let mut types = BTreeMap::new();
    if let Some(ty) = parameters::type_of(element) {
        let record = parameters::read_at(
            reader,
            project,
            document,
            construct_types::TYPE_KIND,
            &ty,
            at,
        )
        .await?;
        let set = record.as_ref().and_then(|record| {
            record
                .props
                .get(construct_types::ROOM_BOUNDING_KEY)
                .and_then(|text| construct_types::read_yes_no(text))
        });
        types.insert(ty, set);
    }
    Ok(bounding_of(bounds, &types, element))
}

/// What a page shows of an element's Room Bounding (job 6.3b): whether it bounds rooms and where
/// that comes from, what its type says and what its category's tool declares.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BoundingView {
    /// Whether it bounds rooms.
    pub bounds: bool,
    /// Where that comes from: `element`, `type` or `category` (construct-rooms' `Source`).
    pub from: &'static str,
    /// Its type's Room Bounding, when a person set it on the type.
    pub type_bounds: Option<bool>,
    /// Its type's ID, when it has a type record whose Room Bounding can be set.
    pub type_id: Option<String>,
    /// What its category's tool declares.
    pub default: bool,
}

/// [`BoundingView`] of `element` as the document stands `at` that state, its type read from its
/// type record and its category's default from `bounds`; `None` for an element of a category no
/// tool declares.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn bounding_view<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    at: At,
    bounds: &Bounds,
) -> Result<Option<BoundingView>, StoreError> {
    if element.kind == construct_types::TYPE_KIND {
        return Ok(None);
    }
    let Some(setting) = bounding_at(reader, project, document, element, at, bounds).await? else {
        return Ok(None);
    };
    let category = parameters::stored_category(element)
        .or_else(|| parameters::category_of(&element.recipe).ok());
    let default = category
        .and_then(|category| bounds.default_of(category))
        .unwrap_or(false);
    let mut type_bounds = None;
    let mut type_id = None;
    if let Some(ty) = parameters::type_of(element)
        && let Some(record) = parameters::read_at(
            reader,
            project,
            document,
            construct_types::TYPE_KIND,
            &ty,
            at,
        )
        .await?
    {
        type_bounds = record
            .props
            .get(construct_types::ROOM_BOUNDING_KEY)
            .and_then(|text| construct_types::read_yes_no(text));
        type_id = Some(ty.to_string());
    }
    Ok(Some(BoundingView {
        bounds: setting.bounds,
        from: setting.from.word(),
        type_bounds,
        type_id,
        default,
    }))
}

/// A free curtain wall's line as a room reads it, its two ends in grid steps (construct-curtain's
/// `line_of`); `None` for an embedded one, which stands in its host's outline, or a record that
/// does not read.
#[must_use]
pub fn curtain_line(curtain: &Element) -> Option<Vec<[i64; 2]>> {
    let [start, end] = construct_curtain::line_of(&curtain.recipe).ok()?;
    Some(vec![start.map(Length::steps), end.map(Length::steps)])
}

/// A column's section as a room reads it: the ring of its filled recipe as the builders lay it
/// out ([`ColumnPlan`]), in the model's plan, read `at` that state; `None` for a column that does
/// not build.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn column_ring<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    column: &Element,
    at: At,
) -> Result<Option<Vec<[i64; 2]>>, StoreError> {
    Ok(standing(reader, project, document, column, at)
        .await?
        .and_then(|(recipe, _)| ring_of(&recipe)))
}

/// A curtain wall's or a column's recipe as the builders take it (its parameters and its top tie
/// read; a column's ring worked out from its section and grid lines), and the height of its base,
/// `at` that state: what a room reads its line or section and its height from. `None` for one
/// that does not build.
async fn standing<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    at: At,
) -> Result<Option<(Recipe, Option<Length>)>, StoreError> {
    let Ok(placed) = levels::placed(reader, project, document, element, at).await? else {
        return Ok(None);
    };
    let Ok(recipe) = parameters::recipe_at(reader, project, document, element, at).await? else {
        return Ok(None);
    };
    let Ok(recipe) = levels::filled(&recipe, &placed) else {
        return Ok(None);
    };
    let Ok(recipe) = crate::columns::finished(reader, project, document, recipe, at).await? else {
        return Ok(None);
    };
    Ok(Some((recipe, placed.elevation)))
}

/// A curtain wall's line (from its record) or a column's section (from its finished recipe) as a
/// room reads it, and how high it stands ([`span_of`]), `at` that state.
async fn standing_shape<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    at: At,
) -> Result<(Option<Vec<[i64; 2]>>, Option<Span>), StoreError> {
    let read = standing(reader, project, document, element, at).await?;
    let span = read
        .as_ref()
        .and_then(|(recipe, elevation)| span_of(recipe, *elevation));
    let corners = if element.kind == CURTAIN_KIND {
        curtain_line(element)
    } else {
        read.as_ref().and_then(|(recipe, _)| ring_of(recipe))
    };
    Ok((corners, span))
}

/// How high an element a room reads stands (job 6.3c), from its filled recipe (a column's
/// finished) and the height of its base: a layered wall, a column or a curtain wall from its base
/// up its own height. `None` for any other recipe, one that does not read, or a base not known: a
/// room reads such an element by its level ([`crate::pass_plan::Shape::read_at`]).
#[must_use]
pub fn span_of(recipe: &Recipe, elevation: Option<Length>) -> Option<Span> {
    let base = elevation?;
    let height = if wall_plan::is_layered(recipe) {
        Length::from_steps(Layered::of(recipe).ok()?.height)
    } else if crate::column_plan::is_column(recipe) {
        Length::from_steps(ColumnPlan::of(recipe).ok()?.height)
    } else if construct_curtain::is_curtain(recipe) {
        construct_curtain::height_of(recipe).ok()?
    } else {
        return None;
    };
    Span::up(base, height)
}

/// The ring of a column's finished recipe, as a room reads it; `None` for one that does not read.
#[must_use]
pub fn ring_of(recipe: &Recipe) -> Option<Vec<[i64; 2]>> {
    ColumnPlan::of(recipe).ok().map(|plan| plan.ring)
}

/// Whether a change to an element of this kind builds the areas of its level again.
#[must_use]
pub fn is_area_spatial(kind: &str) -> bool {
    kind == AREA_KIND || kind == AREA_LINE_KIND
}

/// The walls a room's filled recipe runs along, by ID, ascending: its `reads` row lists them.
/// Nothing for a recipe that is not a filled room's.
#[must_use]
pub fn walls_read(filled: &Recipe) -> BTreeSet<String> {
    let mut walls = BTreeSet::new();
    if !construct_rooms::is_room_recipe(filled) && !construct_rooms::is_area_recipe(filled) {
        return walls;
    }
    let loops = filled.args.get(LOOPS_ARG).and_then(Json::as_array);
    for corner in loops
        .into_iter()
        .flatten()
        .filter_map(Json::as_array)
        .flatten()
    {
        if let Some(wall) = corner.get("wall").and_then(Json::as_str) {
            walls.insert(wall.to_owned());
        }
    }
    walls
}

/// The records of a document of one kind, as the kind index lists them: what regeneration has
/// reached, in log order.
async fn listed<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    kind: &str,
) -> Result<Vec<Element>, StoreError> {
    let Ok(kind) = Id::parse(kind) else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for (_, row) in reader.scan(&list::kind(project, document, &kind)).await? {
        let hash: String = from_row(&row)?;
        let hash = Id::parse(&hash).map_err(|e| StoreError::Damaged(e.to_string()))?;
        let record = kit_store::Place::Record {
            project: project.clone(),
            hash,
        };
        let element: Option<Element> = read_row(reader, &record.key()).await?;
        found.push(element.ok_or_else(|| StoreError::Damaged("record missing".into()))?);
    }
    Ok(found)
}

/// The records of a document of one kind, `at` that state.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn of_kind<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    kind: &str,
    at: At,
) -> Result<Vec<Element>, StoreError> {
    if at == At::Regenerated {
        return listed(reader, project, document, kind).await;
    }
    Ok(parameters::read_document(reader, project, document)
        .await?
        .into_values()
        .map(|(_, record)| record)
        .filter(|record| record.kind == kind)
        .collect())
}

/// The level an element's base is tied to, if it can be read.
#[must_use]
pub fn level_of(element: &Element) -> Option<Id> {
    base_of(element).ok().flatten().map(|tie| tie.level)
}

/// A whole number of millimetres in grid steps, if it fits.
fn mm(value: i64) -> Option<i64> {
    Length::checked_from_mm(value).map(Length::steps)
}

/// A wall in plan as the builders lay it out, in the model's grid steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallPlan {
    /// The corners of its outline, in the order the builders give them.
    pub corners: Vec<[i64; 2]>,
    /// The direction its reference line runs, from its start to its end.
    pub direction: [i64; 2],
}

/// The old box wall's plan: the box from its placement, `length` along x (or y when its `axis`
/// is `y`) and `thickness` across, in whole millimetres, as the stand-in builds it.
fn straight_outline(wall: &Element) -> Option<WallPlan> {
    let args = &wall.recipe.args;
    let whole = |key: &str| args.get(key).and_then(Json::as_i64).filter(|v| *v > 0);
    let (long, across) = (mm(whole("length")?)?, mm(whole("thickness")?)?);
    let along_y = args.get("axis").and_then(Json::as_str) == Some("y");
    let (w, d) = if along_y {
        (across, long)
    } else {
        (long, across)
    };
    let (x, y) = (wall.placement.x()?, wall.placement.y()?);
    let (x1, y1) = (x.checked_add(w)?, y.checked_add(d)?);
    Some(WallPlan {
        corners: vec![[x, y], [x1, y], [x1, y1], [x, y1]],
        direction: if along_y { [0, 1] } else { [1, 0] },
    })
}

/// An old box wall's outline as a room reads it (`straight_outline`).
#[must_use]
pub fn box_outline(wall: &Element) -> Option<Vec<[i64; 2]>> {
    straight_outline(wall).map(|plan| plan.corners)
}

/// A layered wall's filled recipe, its layers and height read as the builders read them but its
/// joints not yet made, and the height of its base; `None` for a wall that does not build, or a
/// record of another operation.
async fn layered_recipe<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    wall: &Element,
    at: At,
) -> Result<Option<(Recipe, Option<Length>)>, StoreError> {
    if !crate::arc::is_wall(&wall.recipe) {
        return Ok(None);
    }
    let Ok(recipe) = parameters::recipe_at(reader, project, document, wall, at).await? else {
        return Ok(None);
    };
    let Ok(placed) = levels::placed(reader, project, document, wall, at).await? else {
        return Ok(None);
    };
    let Ok(recipe) = levels::filled(&recipe, &placed) else {
        return Ok(None);
    };
    Ok(Some((recipe, placed.elevation)))
}

/// Each layered wall's recipe as a room reads it (`layered_recipe`), kept with the rows it read
/// ([`crate::read_memo`]): a wall of a level that many rooms are found on is filled once while
/// what it read stands.
pub type Recipes = Memo<Option<(Recipe, Option<Length>)>>;

/// [`layered_recipe`], or what `recipes` kept of it while every row it read reads the same.
async fn layered_recipe_kept<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    wall: &Element,
    at: At,
    recipes: &mut Recipes,
    written: Option<&Written>,
) -> Result<Option<(Recipe, Option<Length>)>, StoreError> {
    if !crate::arc::is_wall(&wall.recipe) {
        return Ok(None);
    }
    if let Some(kept) = recipes.kept(reader, wall, written).await? {
        return Ok(kept);
    }
    let mut recording = Recording::new(reader);
    let made = layered_recipe(&mut recording, project, document, wall, at).await?;
    let noted = recording.noted();
    recipes.keep(wall, noted, made.clone(), written);
    Ok(made)
}

/// `corners` of an element's frame moved by its placement into the model's plan.
fn moved(corners: &[[i64; 2]], placement: &Placement) -> Option<Vec<[i64; 2]>> {
    let (dx, dy) = (placement.x()?, placement.y()?);
    corners
        .iter()
        .map(|&[x, y]| Some([x.checked_add(dx)?, y.checked_add(dy)?]))
        .collect()
}

/// A layered wall's strip as drawn, between its two finish faces, in its frame: its outline
/// before any joint shapes its ends.
fn strip(layered: &Layered) -> Option<Vec<[i64; 2]>> {
    let (exterior, interior) = layered.outer();
    let (corners, _) = layered.plan.strip(exterior, interior).ok()?;
    Some(corners.to_vec())
}

/// The outline a room reads of a layered wall whose recipe is filled with its joints
/// ([`joins::on_level`]), in the model's plan: the whole wall's outline as its joints shape it
/// when any does, else its strip; `None` for a recipe the builders refuse. Whatever way the wall
/// runs: the outline is the join rule's polygon, read as it is.
#[must_use]
pub fn joined_outline(recipe: &Recipe, placement: &Placement) -> Option<Vec<[i64; 2]>> {
    if crate::arc::is_arc(recipe) {
        // A curved wall by its pieces' outline: its facets (interim) and its joints.
        let wall = crate::arc::ArcWall::of(recipe).ok()?;
        return moved(&wall.pieces().ok()?.outline, placement);
    }
    let layered = Layered::of(recipe).ok()?;
    let corners = match &layered.joined {
        Some(joints) => joints.outline.clone(),
        None => strip(&layered)?,
    };
    moved(&corners, placement)
}

/// What a room on `level` reads as the document stands `at` that state: every wall, curtain wall
/// and column that bounds rooms and stands at the level's computation height, whatever level it
/// is based on (the module header, "Across levels"), in the order of their IDs, then the level's
/// room separation lines; each by its outline in plan as the builders lay it out, in the model's
/// grid steps: a layered wall's outline as its joints with the walls it meets shape it
/// ([`joins::on_level`], the recipe the regenerator builds it from), so a room's faces are the
/// walls' faces as joined and meet where the joint puts them; a layered wall no joint changes by
/// its strip; the old box wall's (`wall.straight`) by its box. A wall that does not build is
/// passed over. It reads the document's walls first ([`Plan::read`]); a reader that finds many
/// rooms keeps a plan and calls [`bounds_among`].
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn bounds_on<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    level: &Id,
    at: At,
    bounds: Bounds,
) -> Result<Vec<Bound>, StoreError> {
    let mut plan = Plan::read(reader, project, document, at, bounds).await?;
    bounds_among(reader, project, document, level, at, &mut plan).await
}

/// [`bounds_on`] with the document's walls as `at` that state already read, in `plan`: every level
/// whose walls' outlines the plan does not all hold, and from which something may stand at the
/// level's height, is read whole first ([`hold_levels`]), then what stands at that height is taken
/// from the outlines held, in the order of their IDs, then the separation lines.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn bounds_among<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    level: &Id,
    at: At,
    plan: &mut Plan,
) -> Result<Vec<Bound>, StoreError> {
    hold_levels(reader, project, document, at, plan, level).await?;
    Ok(read_at(plan, level))
}

/// What a room on `room_level` reads, held in `plan`: every level a wall, a curtain wall or a
/// column is based on whose outlines `plan` does not all hold ([`Plan::held`]) is read whole
/// (`outlines_among`: its walls joined among themselves, every outline held with how high it
/// stands), the room's own level always and another only when something based on it stands at
/// the room's height (`stands_at_from`). A level passed over holds nothing the room reads, so
/// the outlines held are all it reads.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn hold_levels<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    at: At,
    plan: &mut Plan,
    room_level: &Id,
) -> Result<(), StoreError> {
    let plane = plan.plane_of(room_level);
    let unheld: Vec<Id> = plan
        .bounding_levels()
        .into_iter()
        .filter(|level| !plan.held(level))
        .collect();
    for level in &unheld {
        let read = match plane {
            Some(plane) if level != room_level => {
                stands_at_from(reader, project, document, level, plane, at, plan).await?
            }
            _ => true,
        };
        if read {
            outlines_among(reader, project, document, level, at, plan, true).await?;
        }
    }
    Ok(())
}

/// Whether a wall, a curtain wall or a column based on `level` that bounds rooms stands at
/// `plane` ([`span_of`]), read as [`outlines_among`] reads it but not joined: what tells whether a
/// room at that height needs the level read whole. An old box wall bounds the rooms of its own
/// level only, so it never does.
async fn stands_at_from<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    level: &Id,
    plane: Length,
    at: At,
    plan: &mut Plan,
) -> Result<bool, StoreError> {
    let Plan {
        walls,
        curtains,
        columns,
        types,
        bounds: defaults,
        recipes,
        written,
        ..
    } = plan;
    let (defaults, types) = (&*defaults, &*types);
    let written = (at == At::Regenerated).then_some(&*written);
    let stands = |read: Option<(Recipe, Option<Length>)>| {
        read.and_then(|(recipe, elevation)| span_of(&recipe, elevation))
            .is_some_and(|span| span.stands_at(plane))
    };
    for wall in walls.on_level(Some(level)) {
        if !bounds_rooms(defaults, types, wall) {
            continue;
        }
        let read =
            layered_recipe_kept(reader, project, document, wall, at, recipes, written).await?;
        if stands(read) {
            return Ok(true);
        }
    }
    for element in curtains
        .on_level(Some(level))
        .chain(columns.on_level(Some(level)))
    {
        if bounds_rooms(defaults, types, element)
            && stands(standing(reader, project, document, element, at).await?)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Every outline `plan` holds that a room on `level` reads at its height, in the order of their
/// IDs, then the level's separation lines: all the search reads, as a room's whole answer gives.
fn read_at(plan: &Plan, level: &Id) -> Vec<Bound> {
    let plane = plan.plane_of(level);
    let mut bounds: Vec<Bound> = plan
        .outlines
        .outlined_at(level, plane)
        .filter_map(|id| plan.outlines.get(id)?.bound(id))
        .collect();
    bounds.extend(lines_on(plan, level));
    bounds
}

/// Every wall of `level` by its outline in plan as its joints shape it, as the document stands
/// `at` that state, whether it bounds rooms or not, in the order of their IDs: what a line picked
/// from a wall's face (an area boundary) reads. No curtain wall, column or line.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn walls_on<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    level: &Id,
    at: At,
) -> Result<Vec<Bound>, StoreError> {
    let mut plan = Plan::read(reader, project, document, at, Bounds::NONE).await?;
    let all = outlines_among(reader, project, document, level, at, &mut plan, false).await?;
    Ok(all
        .into_iter()
        .filter(|bound| matches!(bound.outline, Outline::Polygon(_)))
        .collect())
}

/// The walls, curtain walls and columns based on `level`, each by its outline (the walls joined
/// among themselves, whether they bound rooms or not), the walls kept whether they bound rooms or
/// not unless `only_bounding`, in the order of their IDs, then the level's separation lines; each
/// outline held in `plan` with how high it stands ([`span_of`]).
async fn outlines_among<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    level: &Id,
    at: At,
    plan: &mut Plan,
    only_bounding: bool,
) -> Result<Vec<Bound>, StoreError> {
    /// A wall of the level as it is read: the old box's outline, or a layered wall's filled
    /// recipe and the height of its base, for the join rule.
    enum Read {
        Boxed(Vec<[i64; 2]>),
        Layered(Recipe, Option<Length>, Option<Span>),
    }
    let Plan {
        walls: layered,
        boxes,
        curtains,
        columns,
        types,
        bounds: defaults,
        recipes,
        outlines,
        written,
        ..
    } = plan;
    let (defaults, types) = (&*defaults, &*types);
    // A regeneration pass logs what it writes to the kind index; another reader's plan is its own.
    let written = (at == At::Regenerated).then_some(&*written);
    let mut on: Vec<&Element> = layered
        .on_level(Some(level))
        .chain(boxes.on_level(Some(level)))
        .collect();
    on.sort_by(|a, b| a.id.cmp(&b.id));
    let mut walls = Vec::new();
    for wall in on {
        let read = if wall.recipe.op == "wall.straight" {
            straight_outline(wall).map(|plan| Read::Boxed(plan.corners))
        } else {
            layered_recipe_kept(reader, project, document, wall, at, recipes, written)
                .await?
                .map(|(recipe, elevation)| {
                    let span = span_of(&recipe, elevation);
                    Read::Layered(recipe, elevation, span)
                })
        };
        match read {
            Some(read) => walls.push((wall, read)),
            // A wall that does not build bounds no room: what is held of it says so.
            None => outlines.set(&wall.id, Some(level.clone()), None, None),
        }
    }
    let level_walls: Vec<OnLevel<'_>> = walls
        .iter()
        .filter_map(|(wall, read)| match read {
            Read::Layered(recipe, elevation, _) => Some(OnLevel {
                id: wall.id.as_str(),
                placement: &wall.placement,
                recipe,
                elevation: *elevation,
            }),
            Read::Boxed(_) => None,
        })
        .collect();
    let mut joined = joins::on_level(&level_walls).into_iter();
    let mut bounds = Vec::with_capacity(walls.len());
    for (wall, read) in &walls {
        let (corners, span) = match read {
            // The old box wall's height is not read: it bounds the rooms of its own level.
            Read::Boxed(corners) => (Some(corners.clone()), None),
            Read::Layered(_, _, span) => (
                joined
                    .next()
                    .and_then(|recipe| joined_outline(&recipe, &wall.placement)),
                *span,
            ),
        };
        // A wall that does not bound rooms has joined its neighbours and is passed over.
        let corners = corners.filter(|_| !only_bounding || bounds_rooms(defaults, types, wall));
        // Worked out whole from the level as it stands: what the plan holds of the wall now.
        outlines.set(&wall.id, Some(level.clone()), corners.clone(), span);
        if let Some(corners) = corners {
            bounds.push(Bound {
                wall: wall.id.clone(),
                outline: Outline::Polygon(corners),
            });
        }
    }
    let mut others: Vec<&Element> = curtains
        .on_level(Some(level))
        .chain(columns.on_level(Some(level)))
        .collect();
    others.sort_by(|a, b| a.id.cmp(&b.id));
    for element in others {
        let line = element.kind == CURTAIN_KIND;
        let (corners, span) = if bounds_rooms(defaults, types, element) {
            standing_shape(reader, project, document, element, at).await?
        } else {
            (None, None)
        };
        outlines.set_shape(&element.id, Some(level.clone()), corners, line, span);
        if let Some(bound) = outlines
            .get(&element.id)
            .and_then(|shape| shape.bound(&element.id))
        {
            bounds.push(bound);
        }
    }
    // In the order of their IDs, as the search among the walls near a room reads them.
    bounds.sort_by(|a, b| a.wall.cmp(&b.wall));
    bounds.extend(lines_on(plan, level));
    Ok(bounds)
}

/// The room separation lines of `level` that `plan` holds, as bounds of the search, in the order
/// of their IDs: they bound a room as walls do, so the search among the walls near a room takes
/// them too ([`found_near`]).
fn lines_on(plan: &Plan, level: &Id) -> Vec<Bound> {
    plan.lines
        .on_level(Some(level))
        .filter_map(line_bound)
        .collect()
}

/// A line record as a bound of the search, moved by its placement into the model's plan; `None`
/// for a record that does not read as a line (it is passed over, as a wall that does not build is).
fn line_bound(line: &Element) -> Option<Bound> {
    let ends = ends_of(&line.recipe).ok()?;
    let moved = moved(&ends, &line.placement)?;
    Some(Bound {
        wall: line.id.clone(),
        outline: Outline::Line([*moved.first()?, *moved.get(1)?]),
    })
}

/// The area boundary lines of `scheme` on `level` as the document stands `at` that state, as
/// bounds of the search: all that bounds an area (walls bound none).
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn area_bounds_on<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    level: &Id,
    scheme: &Id,
    at: At,
) -> Result<Vec<Bound>, StoreError> {
    let mut bounds = Vec::new();
    for line in of_kind(reader, project, document, AREA_LINE_KIND, at).await? {
        if level_of(&line).as_ref() == Some(level)
            && scheme_of(&line).as_ref() == Some(scheme)
            && let Some(bound) = line_bound(&line)
        {
            bounds.push(bound);
        }
    }
    Ok(bounds)
}

/// The half side of the first square round a room's point that it is looked for in: 10 m.
const NEAR: Length = Length::from_mm(10_000);

/// Whether every corner of `found`'s outer boundary is strictly inside `area`.
fn strictly_inside(found: &Found, (low, high): Box2) -> bool {
    found.outer.iter().all(|corner| {
        let [x, y] = corner.at;
        low[0] < x && x < high[0] && low[1] < y && y < high[1]
    })
}

/// What becomes of room `room` at `point` on `level` among the walls whose outlines `plan` holds,
/// as [`assess`] gives it among every wall that stands at the level's height (whatever level it
/// is based on), reading only the walls near it.
///
/// It needs the outline of every wall, curtain wall and column that may stand at the room's
/// height held ([`hold_levels`]), and none the room reads that the search refuses. The walls are those that
/// stand at the room's height whose outline's box meets a square round the point, 10 m from it
/// each way and doubled until the answer is the whole height's: a loop found strictly inside the
/// square is the one every wall gives, since every wall left out lies wholly outside the square,
/// so adding it changes no edge round the room nor inside it (construct-rooms' search keeps the
/// pieces of each outline's edges that bound the walls taken together, and joins them into loops;
/// the smallest loop round the point is the room). A point inside a wall is refused naming the
/// first wall in order whose outline holds it, and every such wall's box holds the point, so it
/// is among those read. Anything else (not enclosed, a loop reaching the square's edge, a corner
/// off the grid) looks again in a square twice the size, until the walls read are all that stand
/// at that height: that answer is the whole one by definition.
fn found_near(
    plan: &Plan,
    room: &Id,
    point: [i64; 2],
    height: Length,
    level: &Id,
    others: &[Neighbour],
) -> Result<Outcome, GeometryError> {
    let plane = plan.plane_of(level);
    let all = plan.outlines.outlined_at(level, plane).count();
    let lines = lines_on(plan, level);
    let bound_of = |id: &Id| plan.outlines.get(id)?.bound(id);
    let mut half = Some(NEAR.steps());
    loop {
        let area = half.and_then(|h| {
            let [x, y] = point;
            Some((
                [x.checked_sub(h)?, y.checked_sub(h)?],
                [x.checked_add(h)?, y.checked_add(h)?],
            ))
        });
        let (ids, whole) = match area {
            Some(area) => {
                let near = plan.outlines.near_at(level, plane, area);
                let whole = near.len() >= all;
                (near.into_iter().collect::<Vec<_>>(), whole)
            }
            None => (
                plan.outlines
                    .outlined_at(level, plane)
                    .cloned()
                    .collect::<Vec<_>>(),
                true,
            ),
        };
        // The level's separation lines bound rooms as walls do; one far from the room changes
        // nothing, as a wall left out does not.
        let mut bounds: Vec<Bound> = ids.iter().filter_map(bound_of).collect();
        bounds.extend(lines.iter().cloned());
        let trusted = whole
            || match (find(&bounds, point), area) {
                (Err(RoomError::PointInWall { .. } | RoomError::TooBig), _) => true,
                (Ok(Some(found)), Some(area)) => strictly_inside(&found, area),
                _ => false,
            };
        if trusted {
            return assess(room, point, height, &bounds, others).map_err(|e| refused(&e));
        }
        half = half.and_then(|h| h.checked_mul(2)).filter(|h| *h <= LIMIT);
    }
}

/// What a room's filled recipe, or its build failure, says of its loop, as a [`Plan`] keeps it.
#[must_use]
pub fn loop_of(filled: &Result<Recipe, GeometryError>) -> Loop {
    let recipe = match filled {
        Ok(recipe) => recipe,
        Err(failed) => return Loop::Failed(failed.code.clone()),
    };
    let corners: Option<Vec<[i64; 2]>> = recipe
        .args
        .get(LOOPS_ARG)
        .and_then(Json::as_array)
        .and_then(|loops| loops.first())
        .and_then(Json::as_array)
        .and_then(|outer| {
            outer
                .iter()
                .map(|corner| {
                    let at = corner.get("at")?.as_array()?;
                    Some([at.first()?.as_i64()?, at.get(1)?.as_i64()?])
                })
                .collect()
        });
    match corners.as_deref().and_then(box_of) {
        Some(area) => Loop::Around(area),
        None => Loop::Failed("Unread".to_owned()),
    }
}

/// A wall's plan as drawn: its strip between its finish faces before any joint shapes its ends,
/// and the direction of its reference line; `None` for a wall that does not build, or a record
/// of another operation. What the warnings read walls by (two walls joined at a corner do not
/// overlap along their length); a room reads each wall's outline as joined ([`bounds_on`]).
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn wall_plan_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    wall: &Element,
    at: At,
) -> Result<Option<WallPlan>, StoreError> {
    wall_plan_among(reader, project, document, wall, at, &mut Recipes::default()).await
}

/// [`wall_plan_of`], each layered wall's recipe kept in `recipes` while what it read stands: what
/// a reader of many walls of one state calls.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn wall_plan_among<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    wall: &Element,
    at: At,
    recipes: &mut Recipes,
) -> Result<Option<WallPlan>, StoreError> {
    if wall.recipe.op == "wall.straight" {
        return Ok(straight_outline(wall));
    }
    let Some((recipe, _)) =
        layered_recipe_kept(reader, project, document, wall, at, recipes, None).await?
    else {
        return Ok(None);
    };
    // A curved wall runs along no one direction: what reads walls so passes it over.
    if crate::arc::is_arc(&recipe) {
        return Ok(None);
    }
    let Ok(layered) = Layered::of(&recipe) else {
        return Ok(None);
    };
    let corners = strip(&layered).and_then(|corners| moved(&corners, &wall.placement));
    Ok(corners.map(|corners| WallPlan {
        corners,
        direction: layered.plan.direction(),
    }))
}

/// The height from a room's base to the lowest ceiling over its point, if any: the ceilings of
/// `level` that bound rooms ([`bounding_at`], with the tools' defaults `bounds`), whose outline
/// holds `point` and whose exposed face is above the room's base, as the document stands `at`
/// that state. A ceiling that is not edited and does not read (its tie, its type) is passed over, as
/// a wall that does not build is; an edited one that does not read is refused, below.
///
/// # Errors
/// A [`StoreError`] when the store fails; the inner error is [`RoomError::SlopedCeiling`] for a
/// ceiling over the point whose shape is edited (piece A121) and whose underside is not flat and
/// reaches below `top`, the room's own height above its base, while reaching above the base, and
/// [`RoomError::UnreadableCeiling`] for an edited ceiling over the point whose place, type's layers
/// do not read.
#[allow(
    clippy::too_many_arguments,
    reason = "a room's point and level, the state it is read at, and the tools' room bounding defaults"
)]
pub async fn ceiling_height<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    room: &Element,
    point: [i64; 2],
    level: &Id,
    top: Length,
    at: At,
    bounds: &Bounds,
) -> Result<Result<Option<Length>, RoomError>, StoreError> {
    let Ok(own) = levels::placed(reader, project, document, room, at).await? else {
        return Ok(Ok(None));
    };
    let Some(base) = own.elevation else {
        return Ok(Ok(None));
    };
    let mut lowest: Option<i64> = None;
    for ceiling in of_kind(reader, project, document, CEILING_KIND, at).await? {
        if level_of(&ceiling).as_ref() != Some(level) {
            continue;
        }
        // The ceiling's recipe, whole. An edited one (its recipe's version) whose recipe does not
        // read as a whole may still hold an outline that reads, which says whether it is over the
        // room's point; one that is not edited, or whose outline does not read either, is passed
        // over.
        let shape = ceiling_shape_of(&ceiling.recipe);
        let edited = ceiling.recipe.op_version == construct_slabs::EDITED_VERSION;
        let outline;
        let boundary = match (&shape, edited) {
            (Ok(shape), _) => shape.boundary(),
            (Err(_), true) => {
                match ceiling
                    .recipe
                    .args
                    .get(construct_slabs::BOUNDARY_ARG)
                    .map(Boundary::from_value)
                {
                    Some(Ok(read)) => {
                        outline = read;
                        &outline
                    }
                    _ => continue,
                }
            }
            (Err(_), false) => continue,
        };
        if !contains(boundary, point) {
            continue;
        }
        let bounding = bounding_at(reader, project, document, &ceiling, at, bounds).await?;
        if !bounding.is_some_and(|setting| setting.bounds) {
            continue;
        }
        let placed = levels::placed(reader, project, document, &ceiling, at).await?;
        // A ceiling whose shape is edited (piece A121, its recipe's version) has no one height.
        // Over the whole ceiling (the room's outline is found after this cap, so it is not known
        // here) its underside runs from `lowest` to `highest`: wholly at or above the room's top it
        // caps nothing and the room builds as it did; wholly at or below the room's base it is not
        // over the room and is passed over; flat (one height) it caps at that height, exactly;
        // otherwise it reaches below the room's top at some place above the base and the room is
        // refused by name, never capped at its tie's height. An edited ceiling that does not read
        // (its place or its type's layers) is refused by name too: a room never builds
        // uncapped under an edited ceiling that could not be read. A ceiling that is not edited
        // and does not read is passed over, as a wall that does not build is.
        let height = if edited {
            let range = match (&shape, &placed) {
                (Err(_), _) => Err("its shape edits".to_owned()),
                (Ok(shape), Ok(placed)) => levels::ceiling_underside(
                    reader, project, document, &ceiling, shape, placed, at,
                )
                .await?
                .map_err(str::to_owned),
                (Ok(_), Err(failure)) => Err(format!("its place ({})", failure.message)),
            };
            let (lowest, highest) = match range {
                Ok(range) => range,
                Err(what) => {
                    return Ok(Err(RoomError::UnreadableCeiling {
                        ceiling: ceiling.name.clone(),
                        what,
                    }));
                }
            };
            // (The sum saturates only past what a length holds, where it still stands above `lowest`.)
            if lowest >= base.steps().saturating_add(top.steps()) || highest <= base.steps() {
                continue;
            }
            if lowest != highest {
                return Ok(Err(RoomError::SlopedCeiling {
                    ceiling: ceiling.name.clone(),
                }));
            }
            // Flat, and above the room's base and below its top here (a ceiling at or above the top,
            // or at or below the base, was passed over above): the height to it is between the two,
            // so the difference cannot be saturated, and it is above nothing.
            Some(lowest.saturating_sub(base.steps()))
        } else {
            let Some(under) = placed.ok().and_then(|placed| placed.underside()) else {
                continue;
            };
            under.steps().checked_sub(base.steps()).filter(|h| *h > 0)
        };
        let Some(height) = height else {
            continue;
        };
        lowest = Some(lowest.map_or(height, |most| most.min(height)));
    }
    Ok(Ok(lowest.map(Length::from_steps)))
}

/// `recipe` with its height lowered to the ceiling over the room's point ([`ceiling_height`]),
/// when that is lower than the height it holds; as it is otherwise, and when its height is not
/// yet a stored length or its point is not read. The inner error is [`ceiling_height`]'s refusal.
#[allow(
    clippy::too_many_arguments,
    reason = "a room, its recipe and level, the state it is read at, and the tools' room bounding defaults"
)]
async fn under_ceiling<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    room: &Element,
    recipe: Recipe,
    level: &Id,
    at: At,
    bounds: &Bounds,
) -> Result<Result<Recipe, RoomError>, StoreError> {
    let own = match recipe.args.get(HEIGHT_ARG) {
        Some(Json::String(text)) => match Value::from_stored(text) {
            Some(Value::Length(length)) => length,
            _ => return Ok(Ok(recipe)),
        },
        _ => return Ok(Ok(recipe)),
    };
    let Ok(point) = at_of(&recipe) else {
        return Ok(Ok(recipe));
    };
    let ceiling = match ceiling_height(
        reader, project, document, room, point, level, own, at, bounds,
    )
    .await?
    {
        Ok(ceiling) => ceiling,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some(lower) = ceiling.filter(|ceiling| ceiling.steps() < own.steps()) else {
        return Ok(Ok(recipe));
    };
    let mut out = recipe;
    out.args.insert(
        HEIGHT_ARG.to_owned(),
        Json::String(Value::Length(lower).stored()),
    );
    Ok(Ok(out))
}

/// The loop of walls of `level` round the grid point `point`, as the document stands `at` that
/// state, found by the very search a room uses ([`construct_rooms::find`]) among the walls'
/// outlines as joined ([`bounds_on`]): `None` when the walls do not close round it. What a
/// ceiling placed by clicking in a room is outlined by (job A101). The inner error is the
/// search's refusal, in words.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn loop_at<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    level: &Id,
    point: [i64; 2],
    at: At,
    settings: Bounds,
) -> Result<Result<Option<construct_rooms::Found>, String>, StoreError> {
    let bounds = bounds_on(reader, project, document, level, at, settings).await?;
    Ok(construct_rooms::find(&bounds, point).map_err(|e| e.to_string()))
}

/// [`loop_at`] with the document's walls already read, in `plan` ([`bounds_among`]): what a reader
/// that checks many ceilings keeps one plan for.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn loop_among<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    level: &Id,
    point: [i64; 2],
    at: At,
    plan: &mut Plan,
) -> Result<Result<Option<construct_rooms::Found>, String>, StoreError> {
    let bounds = bounds_among(reader, project, document, level, at, plan).await?;
    Ok(construct_rooms::find(&bounds, point).map_err(|e| e.to_string()))
}

/// What becomes of the room `room`, its recipe `recipe` with its height already read from its
/// levels, standing on `level`: its loop among the walls of that level and the other rooms on
/// it, as the module header says. The inner error is a refusal, in words, under its code.
///
/// # Errors
/// A [`StoreError`] when the store fails.
#[allow(
    clippy::too_many_arguments,
    reason = "a room, the state it is read at, and the tools' room bounding defaults"
)]
pub async fn outcome<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    room: &Element,
    recipe: &Recipe,
    level: Option<&Id>,
    at: At,
    bounds: Bounds,
) -> Result<Result<Outcome, GeometryError>, StoreError> {
    if level.is_none() {
        return outcome_among(
            reader,
            project,
            document,
            room,
            recipe,
            level,
            at,
            &mut Plan::new(bounds),
        )
        .await;
    }
    let mut plan = Plan::read(reader, project, document, at, bounds).await?;
    outcome_among(
        reader, project, document, room, recipe, level, at, &mut plan,
    )
    .await
}

/// [`outcome`] with the document's walls and rooms as `at` that state already read, in `plan`.
///
/// # Errors
/// A [`StoreError`] when the store fails.
#[allow(
    clippy::too_many_arguments,
    reason = "outcome's arguments and the plan it reads them among"
)]
pub async fn outcome_among<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    room: &Element,
    recipe: &Recipe,
    level: Option<&Id>,
    at: At,
    plan: &mut Plan,
) -> Result<Result<Outcome, GeometryError>, StoreError> {
    let Some(level) = level else {
        return Ok(Err(failure(
            "NoLevel",
            format!("room {}: a room stands on a level", room.name),
        )));
    };
    let point = match at_of(recipe) {
        Ok(point) => point,
        Err(e) => return Ok(Err(refused(&e))),
    };
    let capped = match under_ceiling(
        reader,
        project,
        document,
        room,
        recipe.clone(),
        level,
        at,
        &plan.bounds,
    )
    .await?
    {
        Ok(capped) => capped,
        Err(refusal) => return Ok(Err(refused(&refusal))),
    };
    let recipe = &capped;
    let height = match recipe.args.get(HEIGHT_ARG) {
        Some(Json::String(text)) => match Value::from_stored(text) {
            Some(Value::Length(length)) => length,
            _ => {
                return Ok(Err(refused(&RoomError::Malformed(format!(
                    "its height is {text}"
                )))));
            }
        },
        Some(other) if other.as_object().is_some_and(|o| o.contains_key("slope")) => {
            return Ok(Err(refused(&RoomError::SlopedLimit)));
        }
        _ => {
            return Ok(Err(refused(&RoomError::Malformed(
                "its height was not read from its levels".to_owned(),
            ))));
        }
    };
    // Every level's walls held as this state stands: the room is found among those near it that
    // stand at its height, unless the search refuses one of them, which reading them all names.
    hold_levels(reader, project, document, at, plan, level).await?;
    let near = !plan.outlines.any_bad_at(level, plan.plane_of(level));
    let bounds = if near {
        Vec::new()
    } else {
        read_at(plan, level)
    };
    let mut others = Vec::new();
    for other in plan.rooms.on_level(Some(level)) {
        if other.id == room.id {
            continue;
        }
        if let Ok(at) = at_of(&other.recipe) {
            others.push(Neighbour {
                id: other.id.clone(),
                at,
            });
        }
    }
    if near {
        return Ok(found_near(plan, &room.id, point, height, level, &others));
    }
    Ok(assess(&room.id, point, height, &bounds, &others).map_err(|e| refused(&e)))
}

/// What becomes of the room `room` as the document stands `at` that state, from its record alone:
/// its height read from its levels as the regenerator reads it, then [`outcome`]. What a page or a
/// command reads a room's area, perimeter and volume by.
///
/// # Errors
/// A [`StoreError`] when the store fails. The inner error is a level that cannot be read, or a
/// refusal, in words.
pub async fn found_at<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    room: &Element,
    at: At,
    bounds: Bounds,
) -> Result<Result<Outcome, GeometryError>, StoreError> {
    let placed = match levels::placed(reader, project, document, room, at).await? {
        Ok(placed) => placed,
        Err(e) => return Ok(Err(e)),
    };
    let recipe = match levels::filled(&room.recipe, &placed) {
        Ok(recipe) => recipe,
        Err(e) => return Ok(Err(e)),
    };
    outcome(
        reader,
        project,
        document,
        room,
        &recipe,
        placed.level.as_ref(),
        at,
        bounds,
    )
    .await
}

/// [`found_at`] with the document's walls and rooms as `at` that state already read, in `plan`:
/// what a reader of many rooms, or of one room more than once, of one state calls.
///
/// # Errors
/// As [`found_at`].
pub async fn found_among<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    room: &Element,
    at: At,
    plan: &mut Plan,
) -> Result<Result<Outcome, GeometryError>, StoreError> {
    let placed = match levels::placed(reader, project, document, room, at).await? {
        Ok(placed) => placed,
        Err(e) => return Ok(Err(e)),
    };
    let recipe = match levels::filled(&room.recipe, &placed) {
        Ok(recipe) => recipe,
        Err(e) => return Ok(Err(e)),
    };
    let level = placed.level.as_ref();
    outcome_among(reader, project, document, room, &recipe, level, at, plan).await
}

/// The recipe a room is built from: `{"room":"walls"}` filled with its loop ([`outcome`], at the
/// state regeneration has reached). A recipe that reads no walls is returned as it is.
///
/// # Errors
/// A [`StoreError`] when the store fails. The inner error is the room's build failure:
/// `NotEnclosed`, `Redundant` or a refusal, in words.
pub async fn filled<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    room: &Element,
    recipe: Recipe,
    level: Option<&Id>,
    bounds: Bounds,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    if reads_lines(&recipe) {
        let (filled, _) = area_filled_at(
            reader,
            project,
            document,
            room,
            recipe,
            level,
            At::Regenerated,
        )
        .await?;
        return Ok(filled);
    }
    let (filled, _) = filled_at(
        reader,
        project,
        document,
        room,
        recipe,
        level,
        At::Regenerated,
        bounds,
    )
    .await?;
    Ok(filled)
}

/// [`filled`] with the document's walls and rooms as regeneration has reached them already read,
/// in `plan`: what the regenerator builds a room from.
///
/// # Errors
/// As [`filled`].
pub async fn filled_among<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    room: &Element,
    recipe: Recipe,
    level: Option<&Id>,
    plan: &mut Plan,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    let at = At::Regenerated;
    let (filled, _) =
        filled_at_among(reader, project, document, room, recipe, level, at, plan).await?;
    Ok(filled)
}

/// A room's loop worked out at the state asked, with what it measures: the recipe the builders
/// take (or the build failure, in words), and the measures when it is enclosed.
pub type Worked = (Result<Recipe, GeometryError>, Option<Measures>);

/// [`filled`] as the document stands `at` the state asked, with the room's measures: what a page
/// is told a room is built from (`At::Now`), the same walls read the same way.
///
/// # Errors
/// As [`filled`].
#[allow(
    clippy::too_many_arguments,
    reason = "a room, the state it is read at, and the tools' room bounding defaults"
)]
pub async fn filled_at<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    room: &Element,
    recipe: Recipe,
    level: Option<&Id>,
    at: At,
    bounds: Bounds,
) -> Result<Worked, StoreError> {
    if !reads_walls(&recipe) || level.is_none() {
        let mut plan = Plan::new(bounds);
        return filled_at_among(
            reader, project, document, room, recipe, level, at, &mut plan,
        )
        .await;
    }
    let mut plan = Plan::read(reader, project, document, at, bounds).await?;
    filled_at_among(
        reader, project, document, room, recipe, level, at, &mut plan,
    )
    .await
}

/// [`filled_at`] with the document's walls and rooms as `at` that state already read, in `plan`.
///
/// # Errors
/// As [`filled`].
#[allow(
    clippy::too_many_arguments,
    reason = "filled_at's arguments and the plan it reads them among"
)]
pub async fn filled_at_among<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    room: &Element,
    recipe: Recipe,
    level: Option<&Id>,
    at: At,
    plan: &mut Plan,
) -> Result<Worked, StoreError> {
    if !reads_walls(&recipe) {
        return Ok((Ok(recipe), None));
    }
    let recipe = match level {
        Some(level) => {
            match under_ceiling(
                reader,
                project,
                document,
                room,
                recipe,
                level,
                at,
                &plan.bounds,
            )
            .await?
            {
                Ok(capped) => capped,
                Err(refusal) => return Ok((Err(refused(&refusal)), None)),
            }
        }
        None => recipe,
    };
    let outcome = outcome_among(reader, project, document, room, &recipe, level, at, plan).await?;
    let who = match construct_rooms::number_of(room) {
        Some(number) if !number.is_empty() => format!("room {number} {}", room.name),
        _ => format!("room {}", room.name),
    };
    Ok(match outcome {
        Ok(Outcome::Enclosed { found, measures }) => (
            construct_rooms::filled(&recipe, &found).map_err(|e| refused(&e)),
            Some(measures),
        ),
        Ok(Outcome::NotEnclosed) => (
            Err(failure(
                "NotEnclosed",
                format!("{who} is not enclosed: the walls round its point do not close"),
            )),
            None,
        ),
        Ok(Outcome::Redundant { first }) => (
            Err(failure(
                "Redundant",
                format!("{who} is redundant: room {first} is already in the same loop"),
            )),
            None,
        ),
        Err(e) => (Err(e), None),
    })
}

/// What a page is told of a room besides its record: its state, in a word and in words, and what
/// it measures, shown in the document's units. Worked out each time it is read, never stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RoomView {
    /// `enclosed`, `not enclosed`, `redundant`, or `refused` for a room the search refuses.
    pub state: &'static str,
    /// Why the room has no area, in words; empty when it is enclosed.
    pub words: String,
    /// Its floor area, as `12.5 m²`; none unless enclosed.
    pub area: Option<String>,
    /// Its perimeter; none unless enclosed.
    pub perimeter: Option<String>,
    /// Its volume; none unless enclosed.
    pub volume: Option<String>,
}

impl RoomView {
    /// The view of a room from what became of it ([`filled_at`]), its measures shown in `units`.
    #[must_use]
    pub fn of(worked: &Worked, units: &Units) -> Self {
        let (filled, measures) = worked;
        let shown = |definition: Option<Definition>, value: Value| {
            definition.and_then(|def| def.format(&value, units).ok())
        };
        let (state, words) = match filled {
            Ok(_) => ("enclosed", String::new()),
            Err(failed) if failed.code == "NotEnclosed" => ("not enclosed", failed.message.clone()),
            Err(failed) if failed.code == "Redundant" => ("redundant", failed.message.clone()),
            Err(failed) => ("refused", failed.message.clone()),
        };
        let measures = measures.filter(|_| filled.is_ok());
        Self {
            state,
            words,
            area: measures
                .and_then(|m| shown(definition(AREA, "Area", Kind::Area), Value::Area(m.area))),
            perimeter: measures.and_then(|m| {
                shown(
                    definition(PERIMETER, "Perimeter", Kind::Length),
                    Value::Length(m.perimeter),
                )
            }),
            volume: measures.and_then(|m| {
                shown(
                    definition(VOLUME, "Volume", Kind::Volume),
                    Value::Volume(m.volume),
                )
            }),
        }
    }

    /// The same as read-only parameters, as `/parameters/<room>` lists them after the ones its
    /// category has: its state (in words when it is not enclosed), then, when enclosed, its area,
    /// perimeter and volume. Each is marked `read-only`: nobody sets it.
    #[must_use]
    pub fn rows(&self) -> Vec<ParameterView> {
        let row =
            |id: &str, name: &str, kind: &str, shown: &str, reason: Option<String>| ParameterView {
                id: id.to_owned(),
                name: name.to_owned(),
                kind: kind.to_owned(),
                holder: "instance",
                value: Some(shown.to_owned()),
                shown: Some(shown.to_owned()),
                from: crate::slabs::READ_ONLY,
                formula: None,
                reason,
            };
        let mut rows = vec![row(
            STATE,
            "State",
            "text",
            self.state,
            (!self.words.is_empty()).then(|| self.words.clone()),
        )];
        for (id, name, kind, shown) in [
            (AREA, "Area", "area", &self.area),
            (PERIMETER, "Perimeter", "length", &self.perimeter),
            (VOLUME, "Volume", "volume", &self.volume),
        ] {
            if let Some(shown) = shown {
                rows.push(row(id, name, kind, shown, None));
            }
        }
        rows
    }
}

/// The read-only parameter of a room's state.
pub const STATE: &str = "room.state";
/// The read-only parameter of a room's floor area.
pub const AREA: &str = "room.area";
/// The read-only parameter of a room's perimeter.
pub const PERIMETER: &str = "room.perimeter";
/// The read-only parameter of a room's volume.
pub const VOLUME: &str = "room.volume";

fn definition(id: &str, name: &str, kind: Kind) -> Option<Definition> {
    let id = Id::parse(id).ok()?;
    Definition::new(id, name, kind, Holder::Instance).ok()
}

/// What becomes of a room as the document stands `at` that state, from its record alone: its
/// levels read, then [`filled_at`]. What the page is told a room is built from. The inner error
/// is a level that cannot be read, in words.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn worked_at<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    room: &Element,
    at: At,
    bounds: Bounds,
) -> Result<Result<Worked, GeometryError>, StoreError> {
    let placed = match levels::placed(reader, project, document, room, at).await? {
        Ok(placed) => placed,
        Err(e) => return Ok(Err(e)),
    };
    let recipe = match levels::filled(&room.recipe, &placed) {
        Ok(recipe) => recipe,
        Err(e) => return Ok(Err(e)),
    };
    Ok(Ok(filled_at(
        reader,
        project,
        document,
        room,
        recipe,
        placed.level.as_ref(),
        at,
        bounds,
    )
    .await?))
}

/// What becomes of the area `area`, its recipe `recipe`, standing on `level` in its scheme: its loop
/// among the area boundary lines of that level and scheme and the other areas on it, as the module
/// header says. The inner error is a refusal, in words, under its code.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn area_outcome<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    area: &Element,
    recipe: &Recipe,
    level: Option<&Id>,
    at: At,
) -> Result<Result<Outcome<Flat>, GeometryError>, StoreError> {
    let Some(level) = level else {
        return Ok(Err(failure(
            "NoLevel",
            format!("area {}: an area stands on a level", area.name),
        )));
    };
    let Some(scheme) = scheme_of(area) else {
        return Ok(Err(failure(
            "NoScheme",
            format!("area {}: an area is measured in an area scheme", area.name),
        )));
    };
    let point = match area_at_of(recipe) {
        Ok(point) => point,
        Err(e) => return Ok(Err(refused(&e))),
    };
    let bounds = area_bounds_on(reader, project, document, level, &scheme, at).await?;
    let mut others = Vec::new();
    for other in of_kind(reader, project, document, AREA_KIND, at).await? {
        if other.id == area.id
            || level_of(&other).as_ref() != Some(level)
            || scheme_of(&other).as_ref() != Some(&scheme)
        {
            continue;
        }
        if let Ok(at) = area_at_of(&other.recipe) {
            others.push(Neighbour {
                id: other.id.clone(),
                at,
            });
        }
    }
    Ok(assess_flat(&area.id, point, &bounds, &others).map_err(|e| refused(&e)))
}

/// What becomes of an area as the document stands `at` that state, from its record alone: its level
/// read, then [`area_outcome`]. What a command or a warning reads by.
///
/// # Errors
/// A [`StoreError`] when the store fails. The inner error is a level that cannot be read, or a
/// refusal, in words.
pub async fn area_found_at<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    area: &Element,
    at: At,
) -> Result<Result<Outcome<Flat>, GeometryError>, StoreError> {
    let placed = match levels::placed(reader, project, document, area, at).await? {
        Ok(placed) => placed,
        Err(e) => return Ok(Err(e)),
    };
    area_outcome(
        reader,
        project,
        document,
        area,
        &area.recipe,
        placed.level.as_ref(),
        at,
    )
    .await
}

/// An area's loop worked out at the state asked, with what it measures: the recipe the builders
/// take (or the build failure, in words), and the measures when it is enclosed.
pub type AreaWorked = (Result<Recipe, GeometryError>, Option<Flat>);

/// The recipe an area is built from: `{"area":"lines"}` filled with its loop ([`area_outcome`])
/// as the document stands `at` the state asked, with the area's measures. A recipe that reads no
/// lines is returned as it is.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn area_filled_at<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    area: &Element,
    recipe: Recipe,
    level: Option<&Id>,
    at: At,
) -> Result<AreaWorked, StoreError> {
    if !reads_lines(&recipe) {
        return Ok((Ok(recipe), None));
    }
    let outcome = area_outcome(reader, project, document, area, &recipe, level, at).await?;
    let who = match construct_rooms::area_number_of(area) {
        Some(number) if !number.is_empty() => format!("area {number} {}", area.name),
        _ => format!("area {}", area.name),
    };
    Ok(match outcome {
        Ok(Outcome::Enclosed { found, measures }) => (
            construct_rooms::filled_area(&recipe, &found).map_err(|e| refused(&e)),
            Some(measures),
        ),
        Ok(Outcome::NotEnclosed) => (
            Err(failure(
                "NotEnclosed",
                format!(
                    "{who} is not enclosed: the area boundary lines round its point do not close"
                ),
            )),
            None,
        ),
        Ok(Outcome::Redundant { first }) => (
            Err(failure(
                "Redundant",
                format!("{who} is redundant: area {first} is already in the same loop"),
            )),
            None,
        ),
        Err(e) => (Err(e), None),
    })
}

/// What becomes of an area as the document stands `at` that state, from its record alone: its
/// level read, then [`area_filled_at`]. What the page is told an area is built from. The inner
/// error is a level that cannot be read, in words.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn area_worked_at<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    area: &Element,
    at: At,
) -> Result<Result<AreaWorked, GeometryError>, StoreError> {
    let placed = match levels::placed(reader, project, document, area, at).await? {
        Ok(placed) => placed,
        Err(e) => return Ok(Err(e)),
    };
    Ok(Ok(area_filled_at(
        reader,
        project,
        document,
        area,
        area.recipe.clone(),
        placed.level.as_ref(),
        at,
    )
    .await?))
}

/// What a page is told of an area besides its record: its state and what it measures, in the
/// document's units. Worked out each time it is read, never stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AreaView {
    /// `enclosed`, `not enclosed`, `redundant`, or `refused`.
    pub state: &'static str,
    /// Why the area has no measure, in words; empty when it is enclosed.
    pub words: String,
    /// Its area, as `12.5 m²`; none unless enclosed.
    pub area: Option<String>,
    /// Its perimeter; none unless enclosed.
    pub perimeter: Option<String>,
}

impl AreaView {
    /// The view of an area from what became of it ([`area_filled_at`]), shown in `units`.
    #[must_use]
    pub fn of(worked: &AreaWorked, units: &Units) -> Self {
        let (filled, measures) = worked;
        let shown = |definition: Option<Definition>, value: Value| {
            definition.and_then(|def| def.format(&value, units).ok())
        };
        let (state, words) = match filled {
            Ok(_) => ("enclosed", String::new()),
            Err(failed) if failed.code == "NotEnclosed" => ("not enclosed", failed.message.clone()),
            Err(failed) if failed.code == "Redundant" => ("redundant", failed.message.clone()),
            Err(failed) => ("refused", failed.message.clone()),
        };
        let measures = measures.filter(|_| filled.is_ok());
        Self {
            state,
            words,
            area: measures.and_then(|m| {
                shown(
                    definition(AREA_AREA, "Area", Kind::Area),
                    Value::Area(m.area),
                )
            }),
            perimeter: measures.and_then(|m| {
                shown(
                    definition(AREA_PERIMETER, "Perimeter", Kind::Length),
                    Value::Length(m.perimeter),
                )
            }),
        }
    }

    /// The same as read-only parameters, as `/parameters/<area>` lists them after the ones its
    /// category has: its state, then, when enclosed, its area and perimeter.
    #[must_use]
    pub fn rows(&self) -> Vec<ParameterView> {
        let row =
            |id: &str, name: &str, kind: &str, shown: &str, reason: Option<String>| ParameterView {
                id: id.to_owned(),
                name: name.to_owned(),
                kind: kind.to_owned(),
                holder: "instance",
                value: Some(shown.to_owned()),
                shown: Some(shown.to_owned()),
                from: crate::slabs::READ_ONLY,
                formula: None,
                reason,
            };
        let mut rows = vec![row(
            AREA_STATE,
            "State",
            "text",
            self.state,
            (!self.words.is_empty()).then(|| self.words.clone()),
        )];
        for (id, name, kind, shown) in [
            (AREA_AREA, "Area", "area", &self.area),
            (AREA_PERIMETER, "Perimeter", "length", &self.perimeter),
        ] {
            if let Some(shown) = shown {
                rows.push(row(id, name, kind, shown, None));
            }
        }
        rows
    }
}

/// The read-only parameter of an area's state.
pub const AREA_STATE: &str = "area.state";
/// The read-only parameter of an area's floor area.
pub const AREA_AREA: &str = "area.area";
/// The read-only parameter of an area's perimeter.
pub const AREA_PERIMETER: &str = "area.perimeter";

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "tests; a broken fixture must stop the test loudly"
)]
mod tests {
    use super::*;
    use crate::wall_plan;
    use serde_json::json;
    use std::collections::BTreeMap;

    const MM: i64 = Length::STEPS_PER_MM;

    fn stored(steps: i64) -> Json {
        Json::String(Value::Length(Length::from_steps(steps)).stored())
    }

    fn point([x, y]: [i64; 2]) -> Json {
        json!([stored(x), stored(y)])
    }

    fn polygon(corners: &[[i64; 2]]) -> Json {
        Json::Array(corners.iter().copied().map(point).collect())
    }

    /// A one-layer wall 1000 steps thick from (0, 0) to (30000, 40000) steps, along neither axis
    /// (its direction is 3-4-5), with `joins` as given.
    fn slanted(joins: Option<Json>) -> Recipe {
        let mut args = BTreeMap::new();
        args.insert("start".to_owned(), point([0, 0]));
        args.insert("end".to_owned(), point([30_000, 40_000]));
        args.insert("height".to_owned(), stored(2700 * MM));
        args.insert(
            "layers".to_owned(),
            json!([{
                "function": "structure",
                "material": "concrete-regular",
                "exterior": stored(500),
                "interior": stored(-500),
            }]),
        );
        if let Some(joins) = joins {
            args.insert(wall_plan::JOINS.to_owned(), joins);
        }
        Recipe::construct(wall_plan::OP, args)
    }

    /// An old box wall `length` by `thickness` mm, along y when `along_y`, standing at `at`.
    fn box_wall(length: i64, thickness: i64, along_y: bool, at: Placement) -> Element {
        let mut args = BTreeMap::new();
        args.insert("length".to_owned(), json!(length));
        args.insert("thickness".to_owned(), json!(thickness));
        if along_y {
            args.insert("axis".to_owned(), json!("y"));
        }
        Element {
            id: Id::parse("W-1").unwrap(),
            document: Id::parse("doc").unwrap(),
            kind: "wall".to_owned(),
            name: "W-1".to_owned(),
            level: 0,
            placement: at,
            recipe: Recipe::construct("box", args),
            props: BTreeMap::new(),
            references: Vec::new(),
        }
    }

    /// An old box wall's outline is its box from where it stands: `length` along x (or y), its
    /// thickness across, in grid steps.
    #[test]
    fn an_old_box_wall_is_read_as_its_box_where_it_stands() {
        let at = Placement::from_mm(1000, -2000, 0);
        assert_eq!(
            box_outline(&box_wall(4000, 200, false, at)),
            Some(vec![
                [1000 * MM, -2000 * MM],
                [5000 * MM, -2000 * MM],
                [5000 * MM, -1800 * MM],
                [1000 * MM, -1800 * MM],
            ])
        );
        assert_eq!(
            box_outline(&box_wall(4000, 200, true, at)),
            Some(vec![
                [1000 * MM, -2000 * MM],
                [1200 * MM, -2000 * MM],
                [1200 * MM, 2000 * MM],
                [1000 * MM, 2000 * MM],
            ])
        );
        // No length, or none of it: no box.
        assert_eq!(box_outline(&box_wall(0, 200, false, at)), None);
    }

    /// A room reads a joined wall by the joint's own outline, whatever way the wall runs: here a
    /// wall at 3-4-5 with its start mitred (its exterior corner 500 steps back along the line, its
    /// interior corner 500 on), moved by its placement. Without a joint it is read by its strip.
    #[test]
    fn a_joined_wall_at_an_angle_is_read_by_its_joined_outline() {
        // Its faces 500 steps either side: (4, -3) / 5 to the right of (3, 4).
        let strip = [[400, -300], [30_400, 39_700], [29_600, 40_300], [-400, 300]];
        let mitred = [[100, -700], [30_400, 39_700], [29_600, 40_300], [-100, 700]];
        let placement = Placement::from_mm(1000, -2000, 0);
        let moved = |corners: &[[i64; 2]]| -> Vec<[i64; 2]> {
            corners
                .iter()
                .map(|&[x, y]| [x + 1000 * MM, y - 2000 * MM])
                .collect()
        };
        assert_eq!(
            joined_outline(&slanted(None), &placement),
            Some(moved(&strip))
        );
        let joins = json!({
            "layers": [[polygon(&mitred)]],
            "outline": polygon(&mitred),
            "with": ["W-2"],
        });
        assert_eq!(
            joined_outline(&slanted(Some(joins)), &placement),
            Some(moved(&mitred))
        );
    }
}
