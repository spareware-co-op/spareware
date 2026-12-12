//! How a beam's recipe reads its section from its type, its ends from the grid lines they stand
//! on, and what its ends meet (job 18.1, CON-A5-F1-P2). The regenerator fills a beam's recipe
//! through this one module before it is built, so a beam is built from what construct-beams says
//! it is, and a command or a page view asks the same functions, so what is checked and what is
//! built cannot differ.
//!
//! What it promises:
//! - A beam's recipe argument written `{"type":"section"}` (construct-beams' `section_arg`) is
//!   filled, before the shape is built, with the section and the material of the element's beam
//!   type (its `@system.beam` block, construct-beams' `spec_of`), and a section made from one of
//!   the document's profiles asks for it, so it is handed its text as every member's is
//!   ([`filled`], then [`crate::profiles::filled`]).
//! - Last, [`finished`] works out the line the builders take: its ends where the grid lines they
//!   stand on cross, and each end cut back where it meets a column or frames into another beam
//!   (construct-beams' `cut`), everything as the document's plan holds it ([`Plan`]: as
//!   regeneration has reached it, for building). Only the columns and beams that stand within
//!   reach of an end are filled from their types and levels, the same way their own builds are,
//!   so a beam reads what is near its ends and not every record of the document: a column whose
//!   centre is within the largest a column is across ([`construct_columns::MOST_SIDE`]), a beam
//!   whose line is within half the largest a section is ([`construct_profiles::MOST_SIZE`]). One
//!   that does not fill (its own build says why) is met by nothing. A recipe that is not a
//!   beam's, or already has its line, is returned as it is.
//! - A beam's `reads` row lists its type and the parameter table ([`reads_type`], through
//!   [`crate::parameters::reads_records`]), its levels, the profile its type names, the grid lines
//!   its ends stand on and, once built, the grid lines the columns and beams its ends met stand on
//!   ([`reads`]). The regenerator builds a beam again when any of them changes, and when a column
//!   or a beam that stood or stands within reach of its ends is made, changed or deleted
//!   ([`meeting`]), so its cut-backs follow what it meets.
//! - A failure is the beam's build failure, in construct-beams' words under its code:
//!   `NoBeamType`, `BadBeamType`, `BadProfile`, `BadGrid`, `NoRun`, `BadSize`, `NotFlat`,
//!   `CutToNothing`.
//! - What a page shows of a beam besides its parameters ([`view_rows`]): its cut length, section
//!   area, volume and mass (construct-beams' `quantities` and `read_only`), worked out from its
//!   finished recipe each time it is read, never stored, each shown in the document's units and
//!   marked `read-only`.
//!
//! Depends on construct-beams (the rules), construct-columns (where a column stands),
//! construct-grids (the datums), construct-types (the type), construct-model and kit-store, and on
//! [`crate::parameters`], [`crate::levels`], [`crate::columns`], [`crate::column_plan`] and
//! [`crate::pass_plan`]. Nothing here is interim.

use crate::column_plan::ColumnPlan;
use crate::levels;
use crate::parameters::{At, ParameterView};
use crate::pass_plan::Plan;
use construct_beams::{
    BeamError, LINE_ARG, MATERIAL_ARG, Member, Sweep, beam_of, filled_line, finish, is_beam,
    is_beam_recipe, line_of, profile_of, quantities, read_only, spec_of,
};
use construct_grids::Datums;
use construct_materials::{MaterialId, Materials};
use construct_model::element::Element;
use construct_model::geometry::{GeometryError, Recipe};
use construct_params::{Length, Units};
use construct_types::ElementType;
use kit_core::Id;
use kit_store::{Reader, StoreError};
use std::collections::BTreeSet;

pub use construct_beams::reads_section as reads_type;

fn failure(code: &str, message: String) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message,
    }
}

fn refused(error: &BeamError) -> GeometryError {
    failure(error.code(), error.to_string())
}

/// The recipe a beam is built from, with its section and material read from its beam type `ty`. A
/// recipe that reads no type ([`reads_type`]) is returned as it is.
///
/// # Errors
/// A build failure, which is model state like any other: `NoBeamType` for a beam that names no
/// type, `BadBeamType` for a type that is not a beam type or whose section does not read, in
/// construct-beams' words.
pub fn filled(recipe: &Recipe, ty: Option<&ElementType>) -> Result<Recipe, GeometryError> {
    if !reads_type(recipe) {
        return Ok(recipe.clone());
    }
    let Some(ty) = ty else {
        return Err(failure(
            "NoBeamType",
            "its section is read from its beam type, and it names none".to_owned(),
        ));
    };
    let spec =
        spec_of(ty).map_err(|e| failure("BadBeamType", format!("its type {}: {e}", ty.id())))?;
    Ok(construct_beams::filled_by_type(recipe, &spec))
}

/// The grid lines a beam reads, by ID, ascending: the ones its own recipe stands on, so that it
/// builds again when one is made or moved even if it failed to build before, and from its
/// `finished` recipe the ones the columns and beams its ends met stand on, so that it builds again
/// when one of those moves. Nothing for a recipe that is not a beam's.
#[must_use]
pub fn reads(own: &Recipe, finished: Option<&Recipe>) -> BTreeSet<String> {
    let mut ids = construct_beams::grids_read(own);
    ids.extend(
        finished
            .map(construct_beams::grids_read)
            .unwrap_or_default(),
    );
    ids.iter().map(ToString::to_string).collect()
}

/// A box in plan, in grid steps, that what stands outside cannot reach into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reach {
    lo: [i64; 2],
    hi: [i64; 2],
}

impl Reach {
    /// The box round `points` grown by `by` on every side; none for no points, or one past the
    /// grid.
    fn round(points: &[[i64; 2]], by: Length) -> Option<Reach> {
        let grow = by.steps();
        let (first, rest) = points.split_first()?;
        let mut reach = Reach {
            lo: *first,
            hi: *first,
        };
        for &[x, y] in rest {
            reach.lo = [reach.lo[0].min(x), reach.lo[1].min(y)];
            reach.hi = [reach.hi[0].max(x), reach.hi[1].max(y)];
        }
        Some(Reach {
            lo: [
                reach.lo[0].checked_sub(grow)?,
                reach.lo[1].checked_sub(grow)?,
            ],
            hi: [
                reach.hi[0].checked_add(grow)?,
                reach.hi[1].checked_add(grow)?,
            ],
        })
    }

    /// Whether `point` is in it, its edge included.
    fn holds(&self, [x, y]: [i64; 2]) -> bool {
        (self.lo[0]..=self.hi[0]).contains(&x) && (self.lo[1]..=self.hi[1]).contains(&y)
    }
}

/// The datums of the grid lines `ids`, as `plan` holds them; the ones it lacks are left out (what
/// stands on them does not resolve).
fn datums_of(plan: &Plan, ids: &[Id]) -> Result<Datums, GeometryError> {
    Datums::from_records(ids.iter().filter_map(|id| plan.framing.grids.get(id)))
        .map_err(|e| failure("BadGrid", e.to_string()))
}

/// Where a column or a beam (`record`) can reach a beam's end from, with the grid lines it stands
/// on; none for one of another kind, or one whose position does not resolve.
fn reach_of(plan: &Plan, record: &Element) -> Option<(Reach, Vec<Id>)> {
    if construct_columns::is_column(record) {
        let grids = construct_columns::grids_read(&record.recipe);
        let datums = datums_of(plan, &grids).ok()?;
        let centre = construct_columns::column_of(record)
            .ok()?
            .position
            .resolve(&datums)
            .ok()?;
        return Some((
            Reach::round(&[centre], construct_columns::MOST_SIDE)?,
            grids,
        ));
    }
    if is_beam(record) {
        let grids = construct_beams::grids_read(&record.recipe);
        let datums = datums_of(plan, &grids).ok()?;
        let beam = beam_of(record).ok()?;
        let ends = [
            beam.start.resolve(&datums).ok()?,
            beam.end.resolve(&datums).ok()?,
        ];
        let half = construct_profiles::MOST_SIZE.steps().checked_div(2)?;
        return Some((Reach::round(&ends, Length::from_steps(half))?, grids));
    }
    None
}

/// The plan ends of a beam's recipe, as `plan` holds the grid lines they stand on; none for one
/// that does not resolve.
fn ends_of(plan: &Plan, record: &Element) -> Option<[[i64; 2]; 2]> {
    let datums = datums_of(plan, &construct_beams::grids_read(&record.recipe)).ok()?;
    let beam = beam_of(record).ok()?;
    Some([
        beam.start.resolve(&datums).ok()?,
        beam.end.resolve(&datums).ok()?,
    ])
}

/// How far `elevation` stands above `base`, in grid steps; none for no elevation.
fn above(elevation: Option<Length>, base: Length) -> Option<i64> {
    elevation?.steps().checked_sub(base.steps())
}

/// A column as a member a beam's end can meet: its ring, and how high it stands above `base` (the
/// beam's base height). None for one that does not build (its own build says why).
async fn column_member<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    record: &Element,
    base: Length,
    at: At,
) -> Result<Option<Member>, StoreError> {
    let Ok(placed) = levels::placed(reader, project, document, record, at).await? else {
        return Ok(None);
    };
    let Ok(recipe) = levels::recipe_at(reader, project, document, record, at).await? else {
        return Ok(None);
    };
    let Ok(recipe) = crate::columns::finished(reader, project, document, recipe, at).await? else {
        return Ok(None);
    };
    let Ok(column) = ColumnPlan::of(&recipe) else {
        return Ok(None);
    };
    let span =
        above(placed.elevation, base).and_then(|low| Some([low, low.checked_add(column.height)?]));
    Ok(span.map(|span| Member {
        id: record.id.clone(),
        outline: column.ring,
        span,
        ends: None,
    }))
}

/// Another beam as a member a beam's end can meet: its footprint as drawn (its own ends not cut
/// back), how high it stands above `base`, and its line's ends in plan. None for one that does
/// not build.
async fn beam_member<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    plan: &Plan,
    record: &Element,
    base: Length,
    at: At,
) -> Result<Option<Member>, StoreError> {
    let Ok(placed) = levels::placed(reader, project, document, record, at).await? else {
        return Ok(None);
    };
    let Ok(recipe) = levels::recipe_at(reader, project, document, record, at).await? else {
        return Ok(None);
    };
    let Ok(datums) = datums_of(plan, &construct_beams::grids_read(&recipe)) else {
        return Ok(None);
    };
    let (Ok(line), Ok(profile)) = (line_of(&recipe, &datums), profile_of(&recipe)) else {
        return Ok(None);
    };
    let Ok(sweep) = Sweep::of(&line, &profile) else {
        return Ok(None);
    };
    let ([x0, y0, z0], [x1, y1, z1]) = (line.start, line.end);
    let span = above(placed.elevation, base).and_then(|shift| {
        let low = z0.min(z1).checked_sub(sweep.below)?.checked_add(shift)?;
        Some([low, z0.max(z1).checked_add(shift)?])
    });
    Ok(span.map(|span| Member {
        id: record.id.clone(),
        outline: sweep.footprint.to_vec(),
        span,
        ends: Some([[x0, y0], [x1, y1]]),
    }))
}

/// The recipe the builders take: `recipe` (filled by its type and handed its profile; its base
/// stands at `elevation`, as its levels place it) with its line worked out and cut back where its
/// ends meet the columns and beams of `plan`; `element` is the beam, and what is read besides the
/// plan is read `at` that state, the plan's own. A recipe that is not a beam's, or already has
/// its line, is returned as it is.
///
/// # Errors
/// A [`StoreError`] when the store fails. The inner error is the build failure: `BadGrid` for a
/// grid the plan lacks or two that do not cross, and construct-beams' own refusals, in words.
#[allow(
    clippy::too_many_arguments,
    reason = "the beam, its recipe and base, the document's plan, and the state they are read at"
)]
pub async fn finished<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Id,
    recipe: Recipe,
    elevation: Option<Length>,
    plan: &Plan,
    at: At,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    if !is_beam_recipe(&recipe) || recipe.args.contains_key(LINE_ARG) {
        return Ok(Ok(recipe));
    }
    let own = construct_beams::grids_read(&recipe);
    if let Some(id) = own.iter().find(|id| plan.framing.grids.get(id).is_none()) {
        return Ok(Err(failure(
            "BadGrid",
            format!("the beam ends on grid {id}, which is not in this model"),
        )));
    }
    let made = datums_of(plan, &own).and_then(|datums| {
        let line = line_of(&recipe, &datums).map_err(|e| refused(&e))?;
        let profile = profile_of(&recipe).map_err(|e| refused(&e))?;
        let sweep = Sweep::of(&line, &profile).map_err(|e| refused(&e))?;
        Ok((line, sweep))
    });
    let (line, sweep) = match made {
        Ok(made) => made,
        Err(e) => return Ok(Err(e)),
    };
    let base = elevation.unwrap_or(Length::from_steps(0));
    let ends = [line.start, line.end].map(|[x, y, _]| [x, y]);
    let mut members: Vec<(Member, Vec<Id>)> = Vec::new();
    let near = plan
        .columns
        .all()
        .chain(plan.framing.beams.all().filter(|beam| beam.id != *element));
    for record in near {
        let Some((reach, grids)) = reach_of(plan, record) else {
            continue;
        };
        if !ends.iter().any(|&end| reach.holds(end)) {
            continue;
        }
        let member = if is_beam(record) {
            beam_member(reader, project, document, plan, record, base, at).await?
        } else {
            column_member(reader, project, document, record, base, at).await?
        };
        if let Some(member) = member {
            members.push((member, grids));
        }
    }
    let all: Vec<Member> = members.iter().map(|(member, _)| member.clone()).collect();
    let cut = match construct_beams::cut::cut(&line, &sweep, &all) {
        Ok(cut) => cut,
        Err(e) => return Ok(Err(refused(&e))),
    };
    let met: Vec<Id> = cut.start.iter().chain(&cut.end).cloned().collect();
    let grids: Vec<Id> = members
        .into_iter()
        .filter(|(member, _)| met.contains(&member.id))
        .flat_map(|(_, grids)| grids)
        .collect();
    Ok(finish(&recipe, &cut.line, &met, &grids).map_err(|e| refused(&e)))
}

/// The beams of `plan` other than `record` (a column or a beam) that have an end within its reach
/// as it stands now: with the beams whose `reads` row lists it (what met it before), what the
/// regenerator builds again when `record` is made, changed or deleted. Nothing for a record of
/// another kind, or one whose position does not resolve.
#[must_use]
pub fn meeting(plan: &Plan, record: &Element) -> Vec<Id> {
    let Some((reach, _)) = reach_of(plan, record) else {
        return Vec::new();
    };
    plan.framing
        .beams
        .all()
        .filter(|beam| beam.id != record.id)
        .filter(|beam| ends_of(plan, beam).is_some_and(|ends| ends.iter().any(|&e| reach.holds(e))))
        .map(|beam| beam.id.clone())
        .collect()
}

/// A beam's read-only parameters as a page shows them, as the module header says: its cut length,
/// section area, volume and mass, from its `finished` recipe ([`finished`]). Not a beam, or one
/// that does not build (its built row says why): none.
#[must_use]
pub fn view_rows(element: &Element, finished: &Recipe, units: &Units) -> Vec<ParameterView> {
    if !is_beam(element) {
        return Vec::new();
    }
    let rows = (|| {
        let line = filled_line(finished).ok()?;
        let profile = profile_of(finished).ok()?;
        let material = finished
            .args
            .get(MATERIAL_ARG)
            .and_then(serde_json::Value::as_str)
            .and_then(|text| MaterialId::parse(text).ok())?;
        let q = quantities(&line, &profile, &material, &Materials::default_metric()).ok()?;
        read_only(&q).ok()
    })();
    rows.into_iter()
        .flatten()
        .map(|(def, value)| crate::slabs::shown(&def, value, units))
        .collect()
}

/// A beam's read-only parameters as a page shows them `at` that state ([`view_rows`]): its recipe
/// filled from its type, levels and profiles ([`levels::recipe_at`]) and finished among `plan`,
/// the document's plan as it stands then, so a page that lists many beams reads the plan once.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn view_rows_among<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    units: &Units,
    plan: &Plan,
    at: At,
) -> Result<Vec<ParameterView>, StoreError> {
    if !is_beam(element) {
        return Ok(Vec::new());
    }
    let Ok(recipe) = levels::recipe_at(reader, project, document, element, at).await? else {
        return Ok(Vec::new());
    };
    let Ok(placed) = levels::placed(reader, project, document, element, at).await? else {
        return Ok(Vec::new());
    };
    let done = finished(
        reader,
        project,
        document,
        &element.id,
        recipe,
        placed.elevation,
        plan,
        at,
    )
    .await?;
    Ok(done
        .map(|recipe| view_rows(element, &recipe, units))
        .unwrap_or_default())
}

/// The recipe the builders take for `element`, read on its own `at` that state ([`finished`]):
/// `recipe` (filled as [`levels::recipe_at`] fills it) with its base where its levels place it,
/// among the document's plan read for it alone, so a page builds what the server builds. A recipe
/// that is not a beam's is returned as it is, and reads no plan.
///
/// # Errors
/// A [`StoreError`] when the store fails. The inner error is the build failure, as
/// [`finished`]'s, or its levels' (`BadLevel`).
pub async fn finished_at<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    recipe: Recipe,
    at: At,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    if !is_beam_recipe(&recipe) {
        return Ok(Ok(recipe));
    }
    let placed = match levels::placed(reader, project, document, element, at).await? {
        Ok(placed) => placed,
        Err(failed) => return Ok(Err(failed)),
    };
    let plan = Plan::read(reader, project, document, at, construct_rooms::Bounds::NONE).await?;
    finished(
        reader,
        project,
        document,
        &element.id,
        recipe,
        placed.elevation,
        &plan,
        at,
    )
    .await
}

/// A beam's read-only parameters as a page shows them `at` that state ([`view_rows_among`]), the
/// document's plan read for it alone; none for anything but a beam, which reads no plan.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn view_rows_at<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    units: &Units,
    at: At,
) -> Result<Vec<ParameterView>, StoreError> {
    if !is_beam(element) {
        return Ok(Vec::new());
    }
    let plan = Plan::read(reader, project, document, at, construct_rooms::Bounds::NONE).await?;
    view_rows_among(reader, project, document, element, units, &plan, at).await
}
