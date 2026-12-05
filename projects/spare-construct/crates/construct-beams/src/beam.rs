//! A beam as an element record (construct-model's, unchanged), and its recipe.
//!
//! **The record**: kind [`BEAM_KIND`], `level` 0, placement at the origin (the ends are in the
//! recipe, in exact steps), no references, and in `props` its category
//! ([`construct_categories::BEAMS`]), its type, and its tie to its level (construct-levels' keys:
//! the level, and the offset that is its start's height above that level). Its recipe: op
//! [`BEAM_OP`] version [`OP_VERSION`], args:
//!
//! | Argument | Holds |
//! | --- | --- |
//! | [`START_ARG`], [`END_ARG`] | [`End`]: `{"point":[x,y]}` (stored lengths) or `{"grids":[a,b],"cross":n}` (two grid lines' IDs and which of their crossings, counted from 0 in order of x then y) |
//! | [`RISE_ARG`] | how far its end is above its start, a stored length (below for less than zero) |
//! | [`SECTION_ARG`] | `{"type":"section"}`: read from the beam's type when it is built |
//!
//! **Filled** ([`filled_by_type`], then the regenerator hands it the profile it names and finds
//! what its ends meet, then [`finish`]), the recipe the builders take holds only [`LINE_ARG`]
//! (its line once cut back, in grid steps: `[[x,y,z],[x,y,z]]`, z above the beam's base),
//! [`SECTION_ARG`] (the type's section as the type holds it), construct-profiles' `profiles` (the
//! named profile's text, when it names one), [`MATERIAL_ARG`], [`GRIDS_ARG`] (the grid lines its
//! ends stand on, and those the members its ends were found to meet stand on) and [`MEETS_ARG`]
//! (what its ends were cut back at, by ID), the last two for the regenerator's reads.

use crate::error::BeamError;
use crate::section::{BeamSection, read_length};
use crate::stored::BeamSpec;
use crate::sweep::Line;
use construct_categories::BEAMS;
use construct_grids::Datums;
use construct_levels::{Tie, write_base};
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_params::{Length, Value};
use construct_profiles::{PROFILES_ARG, Profile, with_profiles};
use construct_types::{CATEGORY_KEY, TYPE_KEY};
use kit_core::Id;
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

/// A beam's element kind.
pub const BEAM_KIND: &str = "beam";
/// A beam's recipe operation.
pub const BEAM_OP: &str = "beam";
/// The version of a beam's recipe this crate writes.
pub const OP_VERSION: u32 = 1;
/// The recipe argument that holds where the beam starts.
pub const START_ARG: &str = "start";
/// The recipe argument that holds where the beam ends.
pub const END_ARG: &str = "end";
/// The recipe argument that holds how far its end is above its start.
pub const RISE_ARG: &str = "rise";
/// The recipe argument that reads the type's section, and, filled by the type, holds it.
pub const SECTION_ARG: &str = "section";
/// The filled recipe's argument that holds the line, once cut back.
pub const LINE_ARG: &str = "line";
/// The filled recipe's argument that holds the material's ID.
pub const MATERIAL_ARG: &str = "material";
/// The filled recipe's argument that lists the grid lines the beam's ends stand on, and those the
/// members it was cut back at stand on.
pub const GRIDS_ARG: &str = "grids";
/// The filled recipe's argument that lists what its ends were cut back at.
pub const MEETS_ARG: &str = "meets";
/// The record's `props` key that says a beam's end was let go of a grid line: the text it holds is
/// the line's name, so a page can say which ([`released`]).
pub const RELEASED_KEY: &str = "released_from";
/// The longest a beam is, end to end: 100 m.
pub const MOST_LENGTH: Length = Length::from_mm(100_000);

/// Where one end of a beam stands in plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// At a point, in exact steps.
    Point {
        /// Along x.
        x: Length,
        /// Along y.
        y: Length,
    },
    /// Where two grid lines cross, and it follows them when they move.
    Grids {
        /// The first grid line's ID.
        first: Id,
        /// The second grid line's ID.
        second: Id,
        /// Which of their crossings, counted from 0 in order of x then y.
        cross: usize,
    },
}

fn stored_length(length: Length) -> String {
    Value::Length(length).stored()
}

impl End {
    fn to_value(&self) -> Json {
        match self {
            Self::Point { x, y } => json!({ "point": [stored_length(*x), stored_length(*y)] }),
            Self::Grids {
                first,
                second,
                cross,
            } => json!({ "grids": [first.as_str(), second.as_str()], "cross": cross }),
        }
    }

    fn from_value(value: &Json, which: &str) -> Result<Self, BeamError> {
        let bad = |why: &str| BeamError::NotABeam(format!("its {which} {why}"));
        let object = value.as_object().ok_or_else(|| bad("is not an object"))?;
        if let Some(point) = object.get("point").filter(|_| object.len() == 1) {
            let point = point.as_array().ok_or_else(|| bad("has no point"))?;
            let (Some(x), Some(y), 2) = (
                point.first().and_then(read_length),
                point.get(1).and_then(read_length),
                point.len(),
            ) else {
                return Err(bad("holds a point that is not two stored lengths"));
            };
            return Ok(Self::Point { x, y });
        }
        let grids = object
            .get("grids")
            .and_then(Json::as_array)
            .filter(|_| object.len() == 2)
            .ok_or_else(|| bad("is neither a point nor two grids"))?;
        let cross = object
            .get("cross")
            .and_then(Json::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| bad("holds a crossing that is not a whole number"))?;
        let id = |at: usize| {
            grids
                .get(at)
                .and_then(Json::as_str)
                .and_then(|text| Id::parse(text).ok())
        };
        let (Some(first), Some(second), 2) = (id(0), id(1), grids.len()) else {
            return Err(bad("names grids that are not two IDs"));
        };
        Ok(Self::Grids {
            first,
            second,
            cross,
        })
    }

    /// The IDs of the grid lines it stands on: none for a point.
    #[must_use]
    pub fn grids(&self) -> Vec<&Id> {
        match self {
            Self::Point { .. } => Vec::new(),
            Self::Grids { first, second, .. } => vec![first, second],
        }
    }

    /// The point it stands at, in grid steps, as `datums` have the grid lines now.
    ///
    /// # Errors
    /// [`BeamError::Grid`] for a grid `datums` lack; [`BeamError::NoCrossing`] when the two do
    /// not cross; [`BeamError::NoSuchCrossing`] when they cross fewer times than `cross`.
    pub fn resolve(&self, datums: &Datums) -> Result<[i64; 2], BeamError> {
        match self {
            Self::Point { x, y } => Ok([x.steps(), y.steps()]),
            Self::Grids {
                first,
                second,
                cross,
            } => {
                let found = datums.crossings_of(first, second)?;
                let at = found.get(*cross).ok_or_else(|| {
                    if found.is_empty() {
                        BeamError::NoCrossing {
                            first: first.clone(),
                            second: second.clone(),
                        }
                    } else {
                        BeamError::NoSuchCrossing {
                            first: first.clone(),
                            second: second.clone(),
                            wanted: *cross,
                            found: found.len(),
                        }
                    }
                })?;
                Ok([at.point.x.steps(), at.point.y.steps()])
            }
        }
    }
}

/// What a beam's record says apart from its type and its level: where its ends stand and how far
/// its end is above its start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beam {
    /// Where it starts in plan.
    pub start: End,
    /// Where it ends in plan.
    pub end: End,
    /// How far its end is above its start (below for less than zero).
    pub rise: Length,
}

impl Beam {
    /// The grid lines its ends stand on, each once, in order.
    #[must_use]
    pub fn grids(&self) -> Vec<Id> {
        let mut out: Vec<Id> = self
            .start
            .grids()
            .into_iter()
            .chain(self.end.grids())
            .cloned()
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

/// The argument a beam's recipe reads its type's section with: `{"type":"section"}`.
#[must_use]
pub fn section_arg() -> Json {
    json!({ "type": "section" })
}

/// Whether a recipe is a beam's, filled or not.
#[must_use]
pub fn is_beam_recipe(recipe: &Recipe) -> bool {
    recipe.owner == "construct" && recipe.op == BEAM_OP
}

/// Whether a recipe reads its type's section, so it is built from its type.
#[must_use]
pub fn reads_section(recipe: &Recipe) -> bool {
    is_beam_recipe(recipe) && recipe.args.get(SECTION_ARG) == Some(&section_arg())
}

/// A beam's recipe from its ends and rise.
#[must_use]
pub fn beam_recipe(beam: &Beam) -> Recipe {
    let mut args = BTreeMap::new();
    args.insert(START_ARG.to_owned(), beam.start.to_value());
    args.insert(END_ARG.to_owned(), beam.end.to_value());
    args.insert(RISE_ARG.to_owned(), Json::from(stored_length(beam.rise)));
    args.insert(SECTION_ARG.to_owned(), section_arg());
    let mut recipe = Recipe::construct(BEAM_OP, args);
    recipe.op_version = OP_VERSION;
    recipe
}

/// The ends and the rise a beam's recipe holds, filled or not.
fn parts_of(recipe: &Recipe) -> Result<Beam, BeamError> {
    if recipe.owner != "construct" || recipe.op != BEAM_OP || recipe.op_version != OP_VERSION {
        return Err(BeamError::NotABeam(format!(
            "a recipe of {}/{} version {} is not a beam's",
            recipe.owner, recipe.op, recipe.op_version
        )));
    }
    let arg = |key: &str| {
        recipe
            .args
            .get(key)
            .ok_or_else(|| BeamError::NotABeam(format!("its recipe holds no {key}")))
    };
    let start = End::from_value(arg(START_ARG)?, START_ARG)?;
    let end = End::from_value(arg(END_ARG)?, END_ARG)?;
    let rise = read_length(arg(RISE_ARG)?)
        .ok_or_else(|| BeamError::NotABeam("its rise is not a stored length".to_owned()))?;
    Ok(Beam { start, end, rise })
}

/// What a beam's record says: its ends and its rise.
///
/// # Errors
/// [`BeamError::NotABeam`] for a record that is not a beam's, or whose recipe is not as this
/// crate writes it.
pub fn beam_of(record: &Element) -> Result<Beam, BeamError> {
    if record.kind != BEAM_KIND {
        return Err(BeamError::NotABeam(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    if record.level != 0 || record.placement != (Placement { x: 0, y: 0, z: 0 }) {
        return Err(BeamError::NotABeam(
            "it has a level or a placement of its own".to_owned(),
        ));
    }
    if !record.references.is_empty() {
        return Err(BeamError::NotABeam("it has references".to_owned()));
    }
    let beam = parts_of(&record.recipe)?;
    if beam_recipe(&beam) != record.recipe {
        return Err(BeamError::NotABeam(
            "its recipe is not as a beam's is written".to_owned(),
        ));
    }
    Ok(beam)
}

/// Whether a record is a beam: of the kind and with a beam's recipe.
#[must_use]
pub fn is_beam(record: &Element) -> bool {
    record.kind == BEAM_KIND && is_beam_recipe(&record.recipe)
}

/// A new beam's element record: of type `beam_type`, tied to its level by `base` (whose offset is
/// its start's height above the level), with `beam`.
#[must_use]
pub fn beam_record(
    id: &Id,
    document: &Id,
    name: &str,
    beam_type: &Id,
    base: &Tie,
    beam: &Beam,
) -> Element {
    let mut props = BTreeMap::new();
    props.insert(CATEGORY_KEY.to_owned(), BEAMS.0.to_string());
    props.insert(TYPE_KEY.to_owned(), beam_type.to_string());
    write_base(&mut props, Some(base));
    Element {
        id: id.clone(),
        document: document.clone(),
        kind: BEAM_KIND.to_owned(),
        name: name.to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: beam_recipe(beam),
        props,
        references: Vec::new(),
    }
}

/// A beam's record with `beam` in place of its own ends and rise: its recipe changes, nothing
/// else.
///
/// # Errors
/// [`BeamError::NotABeam`] for a record that is not a beam's.
pub fn with_beam(mut record: Element, beam: &Beam) -> Result<Element, BeamError> {
    if !is_beam(&record) {
        return Err(BeamError::NotABeam(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    record.recipe = beam_recipe(beam);
    Ok(record)
}

/// A beam let go of grid lines that were deleted: each end that stood on one of them stands at
/// the point given for it (grid steps) instead, with `grids` (what was deleted, as a person reads
/// it: `grid A`) kept in its `props` under [`RELEASED_KEY`]. Used when a grid is deleted under a
/// beam: it keeps its place, never fails to build. An end given no point is as it was.
///
/// # Errors
/// [`BeamError::NotABeam`] for a record that is not a beam's.
pub fn released(
    record: Element,
    at: [Option<[i64; 2]>; 2],
    grids: &str,
) -> Result<Element, BeamError> {
    let mut beam = beam_of(&record)?;
    let [start, end] = at;
    let point = |[x, y]: [i64; 2]| End::Point {
        x: Length::from_steps(x),
        y: Length::from_steps(y),
    };
    if let Some(at) = start {
        beam.start = point(at);
    }
    if let Some(at) = end {
        beam.end = point(at);
    }
    let mut record = with_beam(record, &beam)?;
    record
        .props
        .insert(RELEASED_KEY.to_owned(), grids.to_owned());
    Ok(record)
}

/// What a beam's end was let go of, when one was ([`released`]).
#[must_use]
pub fn released_from(record: &Element) -> Option<&str> {
    if record.kind != BEAM_KIND {
        return None;
    }
    record.props.get(RELEASED_KEY).map(String::as_str)
}

/// A beam's record with the note that an end was let go of its grid lines taken away (a person
/// has placed it again).
#[must_use]
pub fn kept(mut record: Element) -> Element {
    record.props.remove(RELEASED_KEY);
    record
}

/// The recipe with its section read from the type's `spec`: [`SECTION_ARG`] filled with the
/// section as the type holds it, [`MATERIAL_ARG`] with its material, and, for a section that
/// names one of the document's profiles, that profile asked for under construct-profiles'
/// `profiles` (the regenerator hands it its text). A recipe that reads no type this way is
/// returned as it is.
#[must_use]
pub fn filled_by_type(recipe: &Recipe, spec: &BeamSpec) -> Recipe {
    if !reads_section(recipe) {
        return recipe.clone();
    }
    let mut out = recipe.clone();
    out.args
        .insert(SECTION_ARG.to_owned(), spec.section.to_value());
    out.args
        .insert(MATERIAL_ARG.to_owned(), Json::from(spec.material.as_str()));
    match spec.section.named() {
        Some(id) => with_profiles(&out, &BTreeMap::from([(id.clone(), None)])),
        None => out,
    }
}

/// The section a recipe filled by its type holds.
///
/// # Errors
/// [`BeamError::NotABeam`] for a recipe not so filled; the section's refusals.
pub fn section_of(recipe: &Recipe) -> Result<BeamSection, BeamError> {
    match recipe.args.get(SECTION_ARG) {
        Some(value) if *value != section_arg() => BeamSection::from_value(value),
        _ => Err(BeamError::NotABeam(
            "its section is read from its type, and was not".to_owned(),
        )),
    }
}

/// The profile a recipe filled by its type is swept from: a rectangle's own, or the named one as
/// the regenerator handed it.
///
/// # Errors
/// As [`section_of`], and [`BeamError::Profile`] for a named profile the recipe was not handed.
pub fn profile_of(recipe: &Recipe) -> Result<Profile, BeamError> {
    section_of(recipe)?.profile(recipe)
}

/// A beam's line before it is cut back: its ends where `datums` put them, its start at `z = 0`
/// (its base) and its end at its rise; checked ([`Line::check`]).
///
/// # Errors
/// [`BeamError::NotABeam`] for a recipe that is not a beam's; the ends' refusals
/// ([`End::resolve`]); the line's ([`Line::check`]).
pub fn line_of(recipe: &Recipe, datums: &Datums) -> Result<Line, BeamError> {
    let beam = parts_of(recipe)?;
    let [x0, y0] = beam.start.resolve(datums)?;
    let [x1, y1] = beam.end.resolve(datums)?;
    let line = Line {
        start: [x0, y0, 0],
        end: [x1, y1, beam.rise.steps()],
    };
    line.check()?;
    Ok(line)
}

/// The recipe the builders take, as the module header says: `line` (cut back), the section, the
/// profiles handed, the material, the grid lines read (its ends' own and `grids`, those the
/// members it meets stand on) and `meets`, what its ends were cut back at. `recipe` is filled by
/// its type ([`filled_by_type`]).
///
/// # Errors
/// [`BeamError::NotABeam`] for a recipe not so filled; the line's refusals ([`Line::check`]).
pub fn finish(
    recipe: &Recipe,
    line: &Line,
    meets: &[Id],
    grids: &[Id],
) -> Result<Recipe, BeamError> {
    let beam = parts_of(recipe)?;
    section_of(recipe)?;
    line.check()?;
    let material = recipe.args.get(MATERIAL_ARG).cloned().ok_or_else(|| {
        BeamError::NotABeam("its material is read from its type, and was not".to_owned())
    })?;
    let mut out = recipe.clone();
    out.args = BTreeMap::new();
    out.args.insert(
        LINE_ARG.to_owned(),
        json!([line.start.to_vec(), line.end.to_vec()]),
    );
    for key in [SECTION_ARG, PROFILES_ARG] {
        if let Some(value) = recipe.args.get(key) {
            out.args.insert(key.to_owned(), value.clone());
        }
    }
    out.args.insert(MATERIAL_ARG.to_owned(), material);
    let mut read = beam.grids();
    read.extend(grids.iter().cloned());
    read.sort();
    read.dedup();
    out.args.insert(
        GRIDS_ARG.to_owned(),
        Json::Array(read.iter().map(|id| Json::from(id.as_str())).collect()),
    );
    let mut meets: Vec<&Id> = meets.iter().collect();
    meets.sort();
    meets.dedup();
    out.args.insert(
        MEETS_ARG.to_owned(),
        Json::Array(
            meets
                .into_iter()
                .map(|id| Json::from(id.as_str()))
                .collect(),
        ),
    );
    Ok(out)
}

/// The IDs a filled recipe lists under `key` ([`GRIDS_ARG`] or [`MEETS_ARG`]).
fn listed(recipe: &Recipe, key: &str) -> Vec<Id> {
    recipe
        .args
        .get(key)
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter_map(Json::as_str)
        .filter_map(|text| Id::parse(text).ok())
        .collect()
}

/// The grid lines a beam's recipe reads, whether or not it is filled: from its own recipe, the
/// grid lines its ends stand on; from a filled one, those and the ones the members it was found to
/// meet stand on. What the regenerator lists as read, so a moved or made grid builds the beam
/// again even when the beam failed to build before.
#[must_use]
pub fn grids_read(recipe: &Recipe) -> Vec<Id> {
    if !is_beam_recipe(recipe) {
        return Vec::new();
    }
    match parts_of(recipe) {
        Ok(beam) => beam.grids(),
        Err(_) => listed(recipe, GRIDS_ARG),
    }
}

/// What a filled beam's ends were cut back at, by ID: what the regenerator lists as read.
#[must_use]
pub fn meets_read(recipe: &Recipe) -> Vec<Id> {
    if !is_beam_recipe(recipe) {
        return Vec::new();
    }
    listed(recipe, MEETS_ARG)
}

/// The line a filled recipe holds ([`finish`]).
///
/// # Errors
/// [`BeamError::NotABeam`] for a recipe that holds none, or one not as [`finish`] writes it.
pub fn filled_line(recipe: &Recipe) -> Result<Line, BeamError> {
    let bad = || BeamError::NotABeam("its line was not worked out".to_owned());
    let points = recipe
        .args
        .get(LINE_ARG)
        .and_then(Json::as_array)
        .filter(|points| points.len() == 2)
        .ok_or_else(bad)?;
    let point = |at: usize| -> Result<[i64; 3], BeamError> {
        let xyz = points
            .get(at)
            .and_then(Json::as_array)
            .filter(|xyz| xyz.len() == 3)
            .ok_or_else(bad)?;
        let mut out = [0_i64; 3];
        for (slot, value) in out.iter_mut().zip(xyz) {
            *slot = value.as_i64().ok_or_else(bad)?;
        }
        Ok(out)
    };
    let line = Line {
        start: point(0)?,
        end: point(1)?,
    };
    line.check()?;
    Ok(line)
}
