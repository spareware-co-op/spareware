//! The doors, windows and plain openings hosted in a document's walls, and the stretch of their
//! wall each one opens (issues about warnings and wall quantities). What the warnings read to find
//! an opening that crosses a wall joined to its host, and what a wall's quantities read to take
//! its openings out.
//!
//! What it promises:
//! - An [`Insert`] is one element hosted on a wall, placed as the wall's builder places it:
//!   [`crate::hosting::seat`] puts it in its host's frame, and [`crate::kernel::openings`] asks
//!   the builder's own rules, without the engine, where its opening lies. So what is read here is
//!   what is built, and a door the builder would refuse is not read (its wall's build failure says
//!   why; a refused set of inserts gives none).
//! - Every number is a whole number of the building's grid steps ([`construct_params::Length`]),
//!   exact: the plan stretch in the model's own coordinates (the host's placement added), the
//!   foot and the head up from the host's base. Nothing is rounded here.
//! - It reads the document as it stands now ([`crate::parameters::read_document`]), so the same
//!   call after an edit gives the new inserts.
//! - In the same pass ([`found_in_document`]), each joint of a wall at an angle with openings
//!   that the wall's builder makes without for now ([`Unjoined`],
//!   [`crate::kernel::joints_built_unjoined`]): what the warnings name, so a person sees which
//!   joints of such a wall are not made yet. A wall whose inserts the builder would refuse has
//!   none, as it does not build.
//!
//! Depends on this crate's [`crate::hosting`], [`crate::joins`], [`crate::kernel`] and
//! [`crate::rooms`], and on construct-model's records. Interim: the joints built unjoined are the
//! layered builder's interim, until piece A91 part 5 makes them; nothing else here is.

use crate::families;
use crate::hosting::{self, Hosting};
use crate::joins::{self, Fills};
use crate::kernel::{self, Opened};
use crate::levels;
use crate::parameters::{self, At};
use crate::rooms::{WALL_KIND, level_of};
use crate::wall_index::WallIndex;
use construct_categories::{DOORS, WINDOWS};
use construct_model::element::{Element, Placement};
use construct_model::geometry::{Edition, Hosted as HostedAt, Recipe};
use construct_model::keys::Place;
use construct_model::rows::Model;
use construct_params::Length;
use kit_core::Id;
use kit_store::{Reader, StoreError, read_row};
use std::collections::BTreeMap;

/// One element hosted on a wall, and the opening it cuts in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insert {
    /// The hosted element's permanent ID.
    pub id: Id,
    /// What it is called in a sentence: `door D-1`, `window W-3`, `opening O-2`.
    pub who: String,
    /// The wall that hosts it.
    pub host: Id,
    /// The level its wall stands on, when the wall's base is tied to one.
    pub level: Option<Id>,
    /// The plan axis the wall runs along: 0 for x, 1 for y.
    pub axis: usize,
    /// Where its opening starts along that axis, in the model's plan, in grid steps.
    pub low: i64,
    /// Where it ends.
    pub high: i64,
    /// Its foot, up from the wall's base, in grid steps.
    pub foot: i64,
    /// Its head, up from the wall's base.
    pub head: i64,
}

/// What a hosted element is called: a door or a window by its category, else by what hosts it.
fn who_of(element: &Element, recipe: &Recipe, noun: &str) -> String {
    let category =
        parameters::stored_category(element).or_else(|| parameters::category_of(recipe).ok());
    let word = match category {
        Some(c) if c == DOORS => "door",
        Some(c) if c == WINDOWS => "window",
        _ => noun,
    };
    format!("{word} {}", element.id)
}

/// The model's grid steps of a placement's whole millimetres, if they fit.
fn steps_of(mm: i64) -> Option<i64> {
    Length::checked_from_mm(mm).map(Length::steps)
}

/// The edition a document records, from its model row.
async fn edition_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Option<Edition>, StoreError> {
    let place = Place::Model {
        project: project.clone(),
        model: document.clone(),
    };
    let model: Option<Model> = read_row(reader, &place.key()).await?;
    Ok(model.map(|m| m.edition))
}

/// Every insert hosted on a wall of the document, as it stands now, sorted by wall then by the
/// insert's ID. A wall that does not build, or whose inserts the builder would refuse, has none.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn in_document<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Vec<Insert>, StoreError> {
    Ok(found_in_document(reader, project, document).await?.inserts)
}

/// A joint of a wall at an angle with openings that its builder makes without for now: the wall
/// is built unjoined there ([`crate::kernel::joints_built_unjoined`]; interim, until piece A91
/// part 5 makes such joints).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unjoined {
    /// The wall at an angle with openings.
    pub wall: Id,
    /// The wall it is joined with at that joint.
    pub with: Id,
}

/// What [`found_in_document`] reads of a document's walls in one pass.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// Every insert hosted on a wall, as [`in_document`] gives them.
    pub inserts: Vec<Insert>,
    /// Every joint built unjoined for now, sorted by wall then by the wall it is joined with.
    pub unjoined: Vec<Unjoined>,
}

/// [`in_document`], and every joint of a wall at an angle with openings that is built unjoined
/// for now ([`Unjoined`]), read in one pass: what the warnings read. A wall that does not build,
/// or whose inserts the builder would refuse, has neither.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn found_in_document<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Found, StoreError> {
    let Some(edition) = edition_of(reader, project, document).await? else {
        return Ok(Found::default());
    };
    let records = parameters::read_document(reader, project, document).await?;
    // The document's walls as they are now, read once for every wall's joints.
    let mut walls = WallIndex::default();
    for (_, record) in records.values() {
        walls.put(record.clone());
    }
    let mut fills = Fills::default();
    let mut found = Found::default();
    for (_, wall) in records.values() {
        if wall.kind == WALL_KIND {
            let among = (&walls, &mut fills);
            let (inserts, unjoined) =
                on_wall(reader, project, document, &edition, &records, wall, among).await?;
            found.inserts.extend(inserts);
            found.unjoined.extend(unjoined);
        }
    }
    Ok(found)
}

/// The inserts hosted on `wall`, as they stand now, sorted by ID.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn of_wall<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    wall: &Element,
) -> Result<Vec<Insert>, StoreError> {
    let Some(edition) = edition_of(reader, project, document).await? else {
        return Ok(Vec::new());
    };
    let records = parameters::read_document(reader, project, document).await?;
    let mut walls = WallIndex::default();
    for (_, record) in records.values() {
        walls.put(record.clone());
    }
    let among = (&walls, &mut Fills::default());
    Ok(
        on_wall(reader, project, document, &edition, &records, wall, among)
            .await?
            .0,
    )
}

async fn on_wall<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    edition: &Edition,
    records: &BTreeMap<Id, (Id, Element)>,
    wall: &Element,
    (walls, fills): (&WallIndex, &mut Fills),
) -> Result<(Vec<Insert>, Vec<Unjoined>), StoreError> {
    let at = At::Now;
    let Ok(host_recipe) =
        joins::recipe_among(reader, project, document, wall, at, walls, fills).await?
    else {
        return Ok((Vec::new(), Vec::new()));
    };
    let seated = hosted_on(
        reader,
        project,
        document,
        edition,
        records,
        wall,
        &host_recipe,
    )
    .await?;
    if seated.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let list: Vec<HostedAt<'_>> = seated
        .iter()
        .map(|(key, recipe, place, _)| HostedAt {
            key,
            recipe,
            at: *place,
        })
        .collect();
    Ok(on_wall_seated(edition, wall, &host_recipe, &seated, &list))
}

/// What is hosted on `wall`, its recipe `host_recipe` as built: each element's ID, its recipe
/// filled, where the wall's builder seats it in the wall's frame, and its record.
async fn hosted_on<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    edition: &Edition,
    records: &BTreeMap<Id, (Id, Element)>,
    wall: &Element,
    host_recipe: &Recipe,
) -> Result<Vec<(String, Recipe, Placement, Element)>, StoreError> {
    let at = At::Now;
    // What is hosted on this wall: each element's recipe filled, and where the wall's builder
    // seats it in the wall's frame.
    let mut seated: Vec<(String, Recipe, Placement, Element)> = Vec::new();
    for (id, (_, element)) in records {
        let Ok(Some(hosting)) = hosting::read(element) else {
            continue;
        };
        if !matches!(hosting, Hosting::OnFace { .. } | Hosting::ByPosition { .. })
            || *hosting.host() != wall.id
        {
            continue;
        }
        let Ok(recipe) = levels::recipe_at(reader, project, document, element, at).await? else {
            continue;
        };
        if let Ok((place, recipe)) =
            hosting::seat(edition, wall, host_recipe, element, &recipe, &hosting)
        {
            seated.push((id.to_string(), recipe, place, element.clone()));
        }
    }
    Ok(seated)
}

/// The curved wall `wall`'s layers cut round the openings hosted in it, as they stand now, as its
/// builder cuts them ([`kernel::arc_cells`]); `None` for a wall that is not curved, does not
/// build, or whose openings the builder would refuse.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn arc_cells_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    wall: &Element,
) -> Result<Option<kernel::ArcCells>, StoreError> {
    let Some(edition) = edition_of(reader, project, document).await? else {
        return Ok(None);
    };
    let records = parameters::read_document(reader, project, document).await?;
    let Ok(host_recipe) = joins::recipe_at(reader, project, document, wall, At::Now).await? else {
        return Ok(None);
    };
    if !crate::arc::is_arc(&host_recipe) {
        return Ok(None);
    }
    let seated = hosted_on(
        reader,
        project,
        document,
        &edition,
        &records,
        wall,
        &host_recipe,
    )
    .await?;
    let list: Vec<HostedAt<'_>> = seated
        .iter()
        .map(|(key, recipe, place, _)| HostedAt {
            key,
            recipe,
            at: *place,
        })
        .collect();
    Ok(kernel::arc_cells(&edition, &host_recipe, &list, &*families::baked()).ok())
}

/// The inserts and the joints built unjoined of what is `seated` on `wall` (`list`, as its
/// builder is handed them).
fn on_wall_seated(
    edition: &Edition,
    wall: &Element,
    host_recipe: &Recipe,
    seated: &[(String, Recipe, Placement, Element)],
    list: &[HostedAt<'_>],
) -> (Vec<Insert>, Vec<Unjoined>) {
    // The joints it is built without for now, when it builds with what it hosts.
    let mut unjoined: Vec<Unjoined> = kernel::joints_built_unjoined(host_recipe, list)
        .iter()
        .filter_map(|with| Id::parse(with).ok())
        .map(|with| Unjoined {
            wall: wall.id.clone(),
            with,
        })
        .collect();
    if !unjoined.is_empty()
        && kernel::fits_with(edition, host_recipe, list, &*families::baked()).is_err()
    {
        unjoined.clear();
    }
    unjoined.sort_by(|a, b| a.with.cmp(&b.with));
    let Ok(opened) = kernel::openings(edition, host_recipe, list, &*families::baked()) else {
        return (Vec::new(), unjoined);
    };
    let level = level_of(wall);
    let mut out = Vec::with_capacity(opened.len());
    for Opened {
        key,
        noun,
        axis,
        low,
        high,
        foot,
        head,
    } in opened
    {
        let Some((_, recipe, _, element)) = seated.iter().find(|(k, ..)| *k == key) else {
            continue;
        };
        let origin = [wall.placement.x, wall.placement.y]
            .get(axis)
            .copied()
            .and_then(steps_of);
        let (Some(origin), Ok(id)) = (origin, Id::parse(&key)) else {
            continue;
        };
        let (Some(low), Some(high)) = (low.checked_add(origin), high.checked_add(origin)) else {
            continue;
        };
        out.push(Insert {
            id,
            who: who_of(element, recipe, noun),
            host: wall.id.clone(),
            level: level.clone(),
            axis,
            low,
            high,
            foot,
            head,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    (out, unjoined)
}
