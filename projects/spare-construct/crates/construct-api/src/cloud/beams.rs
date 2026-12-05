//! The commands that make and change beam types and beams (job 18.1, CON-A5-F1-P2). They go
//! through the same edit log as `element.*`, with the same access check (`model.edit`) and the
//! same claims: a piece another person is working on is refused, and one person's edits land in log
//! order. Each is one entry, so one undo takes back all it wrote ([`crate::cloud::undo`]), however
//! many beams it placed or changed. They read as the column commands do
//! ([`crate::cloud::columns`]).
//!
//! Each command checks the change with construct-beams' own rules (a type's section, a beam's
//! line), construct-types' (types), construct-levels' (ties) and construct-grids' (crossings), and
//! a beam with the very reader and plan the builders use ([`construct_regen::levels::recipe_at`],
//! [`construct_regen::beams::finished`] among the document's plan, and
//! [`construct_regen::beam_plan::BeamPlan::of`]), so a beam a command takes is one the builders
//! take, cut back where it meets the columns and beams there. A refusal is the command's result,
//! in the data crate's words after the beam's name, and changes nothing. Nothing here reads a
//! clock or a random number: the claim's time is the orderer's.
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `beam.type.create` | `type`, `name`, `section`, `material` | A beam type: of the beams category, its section and material in its `@system.beam` block |
//! | `beam.type.section` | `type`; `section` and/or `material` | The beam type: its section and/or its material |
//! | `beam.type.rename` | `type`, `name` | The beam type, as `type.rename` |
//! | `beam.type.duplicate` | `type`, `new`, `name` | A copy of the beam type, as `type.duplicate` |
//! | `beam.type.delete` | `type` | Its pointer goes, as `type.delete`: refused while a beam is of it |
//! | `beam.defaults` | none (`{}`) | Each of construct-beams' default beam types the document lacks (by ID, or by name among its beam types); nothing when it lacks none |
//! | `beam.place` | `element`, `name` (default the ID), `type`, `level`, `offset` (default `0`), `start`, `end`, `rise` (default `0`) | A new beam from its start to its end |
//! | `beam.place.grids` | `type`, `level`, `offset` and `rise` as `beam.place`, `beams`: a list of `{"element","name","start","end"}` | One new beam for each listed, in one step: the bays along a grid line, each from one crossing to the next |
//! | `beam.type` | `elements` (IDs), `type` | The beams: their type |
//! | `beam.levels` | `elements`; any of `level`, `offset` (the start's height), `rise` | The beams: their base and/or their rise. `level` alone moves the base to that level at offset 0; `offset` alone changes the offset |
//! | `beam.move` | `elements`, `dx`, `dy` (typed text) | The beams, each moved by that much from where it stands now. An end on grid lines is let go of them and stands at the point it was moved to |
//! | `beam.delete` | `elements` | Their pointers go |
//!
//! `section` is `{"kind":"rect","width":<text>,"depth":<text>}` or `{"kind":"profile","profile":<ID>}`
//! (one of the document's profiles, job 14.1c); an end is a point `[x, y]` (typed text) or where
//! two grid lines cross, `{"first":<ID>,"second":<ID>,"cross":<n>}` (`cross` the crossing, default
//! `0`). Lengths are typed text, read with construct-params' metric units until a project keeps
//! its own: `400`, `0.4 m`, `12.5 mm`. A beam's top runs along its line: its start stands `offset`
//! above its level and its end `rise` above its start.
//!
//! `beam.place`: the record is kind `beam`, `level` 0, its type and category, its base tie, and the
//! recipe `construct/beam` (construct-beams' FORMAT.md). Refused: an element of that ID, a type the
//! document lacks or one that is not a beam type, a level not in the model, two grids the model
//! lacks or that do not cross, a beam with no run in plan, longer than 100 m or steeper than 60
//! degrees, a section of a profile that is not flat at its angle in plan, a beam cut back to
//! nothing where its ends meet columns or beams, and anything else the builders would refuse, in
//! their words. `beam.place.grids` refuses, naming the beam, any of its beams so, and nothing is
//! written when any is refused; its beams are checked among each other as well. At most
//! [`MOST_AT_ONCE`] beams are placed or changed in one command.
//!
//! The generic commands do not go behind these ([`generic_rules`]): `element.create` of a beam,
//! `element.set` of a beam's recipe, `element.move` of a beam, `type.create` of a beams type and
//! `type.rename`, `type.duplicate` or `type.delete` of a beam type are refused, naming the command
//! to use. A grid line deleted under a beam lets go of the beam's ends on it ([`release_grid`]).
//!
//! For the page, without the log: [`read_beams`], a document's beam types and beams with what each
//! stands on and reads back (the server's read-only view). A schedule of beams lists their cut
//! length, section area, volume and mass ([`BeamTool`]'s fields).

use crate::cloud::columns::{
    AtView, CrossingView, QuantityView, TieView, crossings_of_grids, tie_view,
};
use crate::cloud::elements::ElementTool;
use crate::cloud::floors::{Answer, Run, length, need, units, why};
use crate::cloud::params::ParamTool;
use crate::cloud::stairs::{LengthView, PlanCutView, plan_cuts};
use crate::cloud::tool::Tool;
use crate::cloud::{levels, params};
use construct_beams::{
    Beam, BeamError, BeamSection, BeamSpec, End, beam_of, beam_record, default_beam_types, is_beam,
    kept, new_beam_type, released, spec_of, with_beam, with_spec,
};
use construct_categories::{BEAMS, CategoryId};
use construct_levels::{Length, Tie};
use construct_materials::MaterialId;
use construct_model::element::Element;
use construct_model::geometry::GeometryError;
use construct_model::keys::Place as ModelPlace;
use construct_model::rows::{BuiltElement, BuiltResult};
use construct_params::{Kind, Units};
use construct_regen::beam_plan::BeamPlan;
use construct_regen::beams as building;
use construct_regen::levels as placing;
use construct_regen::parameters::{self as records, At, Context, TYPE_KIND};
use construct_regen::pass_plan::Plan;
use construct_schedules::Quantity;
use construct_types::{ElementType, TypeError, Types};
use kit_core::Id;
use kit_ops::{Change, Claim, Edit};
use kit_store::{Place, Reader, StoreError, Txn, read_row};
use kit_sync::{Context as Ordered, Outcome};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::collections::BTreeSet;

/// Every command here.
pub const COMMANDS: [&str; 12] = [
    "beam.type.create",
    "beam.type.section",
    "beam.type.rename",
    "beam.type.duplicate",
    "beam.type.delete",
    "beam.defaults",
    "beam.place",
    "beam.place.grids",
    "beam.type",
    "beam.levels",
    "beam.move",
    "beam.delete",
];

/// The most beams one command places or changes.
pub const MOST_AT_ONCE: usize = 2_000;

/// A beam's cut length, as construct-beams' read-only rows carry it.
pub const BEAM_LENGTH: Quantity = Quantity {
    category: BEAMS,
    id: construct_beams::LENGTH,
    name: "Cut length",
    kind: Kind::Length,
};
/// A beam's section area.
pub const BEAM_AREA: Quantity = Quantity {
    category: BEAMS,
    id: construct_beams::AREA,
    name: "Section area",
    kind: Kind::Area,
};
/// A beam's volume: its section area times its cut length.
pub const BEAM_VOLUME: Quantity = Quantity {
    category: BEAMS,
    id: construct_beams::VOLUME,
    name: "Volume",
    kind: Kind::Volume,
};
/// A beam's mass in kilograms, from its material's density.
pub const BEAM_MASS: Quantity = Quantity {
    category: BEAMS,
    id: construct_beams::MASS,
    name: "Mass (kg)",
    kind: Kind::Number,
};

/// Whether a command is one of these.
#[must_use]
pub fn is_command(cmd: &str) -> bool {
    COMMANDS.contains(&cmd)
}

/// The beam tool ([`Tool`]): beam types and beams between two points or grid crossings, by level,
/// offset and rise.
pub struct BeamTool;

impl Tool for BeamTool {
    const NAME: &'static str = "beam";
    const COMMANDS: &'static [&'static str] = &COMMANDS;
    const GUARDS: &'static [&'static str] = &[ElementTool::NAME, ParamTool::NAME];
    const FIELDS: &'static [Quantity] = &[BEAM_LENGTH, BEAM_AREA, BEAM_VOLUME, BEAM_MASS];

    async fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        context: &kit_sync::Context<'_>,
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
}

/// A beam type's section as a person sends it.
#[derive(Deserialize, Clone)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum SectionArgs {
    Rect {
        width: String,
        depth: String,
    },
    Profile {
        #[serde(with = "kit_ops::id")]
        profile: Id,
    },
}

/// Where two grid lines cross, as a person sends a beam's end on them.
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct GridEnd {
    #[serde(with = "kit_ops::id")]
    first: Id,
    #[serde(with = "kit_ops::id")]
    second: Id,
    #[serde(default)]
    cross: usize,
}

/// A beam's end as a person sends it: a point, or where two grid lines cross.
#[derive(Deserialize, Clone)]
#[serde(untagged)]
enum EndArgs {
    Point([String; 2]),
    Grids(GridEnd),
}

/// One beam of a `beam.place.grids`: its ID, its name and its two ends.
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct NewBeam {
    #[serde(with = "kit_ops::id")]
    element: Id,
    name: Option<String>,
    start: EndArgs,
    end: EndArgs,
}

/// The arguments of every command here; each uses some of them.
#[derive(Deserialize, Default)]
struct Args {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    name: Option<String>,
    #[serde(default, rename = "type", with = "kit_ops::id::option")]
    type_id: Option<Id>,
    section: Option<SectionArgs>,
    material: Option<String>,
    level: Option<Json>,
    offset: Option<String>,
    start: Option<EndArgs>,
    end: Option<EndArgs>,
    rise: Option<String>,
    elements: Option<Vec<String>>,
    beams: Option<Vec<NewBeam>>,
    dx: Option<String>,
    dy: Option<String>,
}

/// A beam's end from what a person sent, a point's coordinates read as typed lengths.
fn end_of(sent: &EndArgs) -> Result<End, String> {
    Ok(match sent {
        EndArgs::Point([x, y]) => End::Point {
            x: length(x)?,
            y: length(y)?,
        },
        EndArgs::Grids(on) => End::Grids {
            first: on.first.clone(),
            second: on.second.clone(),
            cross: on.cross,
        },
    })
}

/// A beam type of the document: a type of the beams category with a section in its block. The
/// inner error is why not, in construct-types' or construct-beams' words.
async fn beam_type<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    context: &Context,
    id: &Id,
) -> Result<Result<ElementType, String>, StoreError> {
    let ty = match records::read_type(txn, project, document, id, context).await? {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    Ok(spec_of(&ty).map(|_| ty).map_err(why))
}

/// A new beam type that lists every parameter bound to beams, as `type.create` makes one.
fn listed(ty: ElementType, context: &Context) -> Result<ElementType, String> {
    let mut ty = ty;
    for applicable in context.table.parameters_of(&context.categories, BEAMS) {
        let parameter = applicable.definition.id();
        if !ty.has(parameter) {
            ty.add_parameter(&context.params, parameter).map_err(why)?;
        }
    }
    Ok(ty)
}

/// The IDs a command lists, each an ID, none twice, at least one and at most [`MOST_AT_ONCE`].
fn listed_ids(sent: Option<Vec<String>>) -> Result<Vec<Id>, String> {
    let sent = need(sent, "the beams (`elements`)")?;
    if sent.is_empty() {
        return Err("This command needs at least one beam.".to_owned());
    }
    if sent.len() > MOST_AT_ONCE {
        return Err(format!(
            "This command takes at most {MOST_AT_ONCE} beams, and {} were sent.",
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

/// Where a beam's ends stand in plan now, in grid steps: a point as it is, an end on grid lines
/// where they cross as the document's grid records are now. The inner error is why not, after the
/// beam's name.
///
/// # Errors
/// A store error.
pub(crate) async fn plan_ends<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    record: &Element,
) -> Result<Result<[[i64; 2]; 2], String>, StoreError> {
    let beam = match beam_of(record) {
        Ok(beam) => beam,
        Err(e) => return Ok(Err(format!("{}: {e}", record.name))),
    };
    let mut found = Vec::new();
    for id in beam.grids() {
        match records::read_element(reader, project, document, &id).await? {
            Some((_, grid)) => found.push(grid),
            None => {
                return Ok(Err(format!(
                    "{}: it ends on grid {id}, which is not in this model.",
                    record.name
                )));
            }
        }
    }
    let datums = match construct_grids::Datums::from_records(&found) {
        Ok(datums) => datums,
        Err(e) => return Ok(Err(format!("{}: {e}", record.name))),
    };
    let at = |end: &End| {
        end.resolve(&datums)
            .map_err(|e| format!("{}: {e}", record.name))
    };
    Ok(at(&beam.start).and_then(|start| Ok([start, at(&beam.end)?])))
}

impl<T: Txn> Run<'_, T> {
    /// The document's plan as it stands now, which a beam's ends are cut back among.
    async fn beam_plan(&mut self) -> Result<Plan, StoreError> {
        Plan::read(
            self.txn,
            self.project,
            self.document,
            At::Now,
            construct_rooms::Bounds::NONE,
        )
        .await
    }

    /// What the builders would make of `record` among `plan`, read the way they read it: the
    /// refusal, after its name, when they would refuse it.
    async fn beam_buildable(
        &mut self,
        record: &Element,
        plan: &Plan,
    ) -> Result<Result<(), String>, StoreError> {
        let refused = |failed: GeometryError| format!("{}: {}", record.name, failed.message);
        let filled =
            match placing::recipe_at(self.txn, self.project, self.document, record, At::Now).await?
            {
                Ok(filled) => filled,
                Err(failed) => return Ok(Err(refused(failed))),
            };
        let placed =
            match placing::placed(self.txn, self.project, self.document, record, At::Now).await? {
                Ok(placed) => placed,
                Err(failed) => return Ok(Err(refused(failed))),
            };
        let done = building::finished(
            self.txn,
            self.project,
            self.document,
            &record.id,
            filled,
            placed.elevation,
            plan,
            At::Now,
        )
        .await?;
        Ok(done
            .and_then(|done| BeamPlan::of(&done).map(|_| ()))
            .map_err(refused))
    }

    /// Checks each of `beams` as the builders would, among the document's plan with all of them
    /// in it.
    async fn beams_buildable(
        &mut self,
        beams: &[Element],
    ) -> Result<Result<(), String>, StoreError> {
        let mut plan = self.beam_plan().await?;
        for record in beams {
            plan.listed(record, None);
        }
        for record in beams {
            if let Err(refusal) = self.beam_buildable(record, &plan).await? {
                return Ok(Err(refusal));
            }
        }
        Ok(Ok(()))
    }

    /// The beam a record is, or the refusal that it is not one.
    async fn the_beam(&mut self, id: &Id) -> Result<Result<Element, String>, StoreError> {
        Ok(match self.current(id).await? {
            None => Err(format!("{id} no longer exists.")),
            Some((_, record)) if !is_beam(&record) => {
                Err(format!("{} is not a beam.", record.name))
            }
            Some((_, record)) => Ok(record),
        })
    }

    /// Writes `made` (new beams) and `changed` (beams that were there), each changed piece claimed
    /// first so another person's claim turns it all back, as the command's whole result.
    async fn put_beams(&mut self, made: &[Element], changed: &[Element]) -> Answer {
        let mut held: Vec<(Id, Claim)> = Vec::with_capacity(changed.len());
        for record in changed {
            match self.claim(&record.id).await? {
                Ok(claim) => held.push((record.id.clone(), claim)),
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
        let mut written: Vec<Change> = Vec::with_capacity(made.len().saturating_add(changed.len()));
        for record in made.iter().chain(changed) {
            written.push(self.put(record).await?);
        }
        let mut taken = Vec::with_capacity(held.len());
        for (piece, claim) in held {
            taken.push(
                kit_sync::claims::take(self.txn, self.project, self.document, &piece, claim)
                    .await?,
            );
        }
        Ok(Ok(kit_sync::Applied {
            changes: written,
            claims: taken,
            ..kit_sync::Applied::default()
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
    let document = match records::read_context(txn, project, &edit.target).await? {
        Ok(document) => document,
        Err(refusal) => return Ok(Err(refusal)),
    };
    // Renaming, copying and deleting a beam type are the type commands' own, once it is known to be
    // a beam type: the same rules, the same words.
    if let Some(as_type) = edit.cmd.strip_prefix("beam.")
        && matches!(as_type, "type.rename" | "type.duplicate" | "type.delete")
    {
        let id = match need(args.type_id, "a beam type") {
            Ok(id) => id,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if let Err(refusal) = beam_type(txn, project, &edit.target, &document, &id).await? {
            return Ok(Err(refusal));
        }
        let mut by_type = edit.clone();
        as_type.clone_into(&mut by_type.cmd);
        return params::apply(txn, project, context, &by_type, claim_ms).await;
    }
    let mut run = Run {
        txn,
        project,
        document: &edit.target,
        edit,
        now_ms: context.now_ms,
        claim_ms,
    };
    match edit.cmd.as_str() {
        "beam.type.create" => create_type(&mut run, &document, args).await,
        "beam.type.section" => set_section(&mut run, &document, args).await,
        "beam.defaults" => defaults(&mut run, &document).await,
        "beam.place" => place(&mut run, &document, args).await,
        "beam.place.grids" => place_grids(&mut run, &document, args).await,
        "beam.type" => set_type(&mut run, &document, args).await,
        "beam.levels" => set_levels(&mut run, args).await,
        "beam.move" => move_beams(&mut run, args).await,
        "beam.delete" => delete_beams(&mut run, args).await,
        other => Ok(Err(format!("Unknown command {other}."))),
    }
}

/// A section from what a person sent: a rectangle's sizes read as typed lengths and checked, or
/// one of the document's profiles, which must be there.
async fn section_of<T: Txn>(
    run: &mut Run<'_, T>,
    sent: &SectionArgs,
) -> Result<Result<BeamSection, String>, StoreError> {
    match sent {
        SectionArgs::Rect { width, depth } => Ok((|| {
            BeamSection::rectangle(length(width)?, length(depth)?).map_err(why)
        })()),
        SectionArgs::Profile { profile } => {
            let found = construct_regen::profiles::read_profile_at(
                run.txn,
                run.project,
                run.document,
                profile,
                At::Now,
            )
            .await?;
            Ok(match found {
                Some(_) => Ok(BeamSection::Profile(profile.clone())),
                None => Err(format!("The document has no profile {profile}.")),
            })
        }
    }
}

/// A material from its typed ID.
fn material_of(text: &str) -> Result<MaterialId, String> {
    MaterialId::parse(text).map_err(|e| why(BeamError::from(e)))
}

async fn create_type<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let sent = (|| {
        let id = need(args.type_id, "a beam type")?;
        let name = need(args.name, "a name")?;
        let section = need(args.section, "the section")?;
        let material = material_of(&need(args.material, "the material")?)?;
        Ok::<_, String>((id, name, section, material))
    })();
    let (id, name, section, material) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if run.current(&id).await?.is_some() {
        return Ok(Err("That element already exists.".to_owned()));
    }
    let section = match section_of(run, &section).await? {
        Ok(section) => section,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let spec = BeamSpec { section, material };
    let made = new_beam_type(id, &name, &spec, &context.categories)
        .map_err(why)
        .and_then(|ty| listed(ty, context));
    let ty = match made {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut types = match run.types(context).await? {
        Ok(types) => types,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Err(e) = types.add(ty.clone()) {
        return Ok(Err(why(e)));
    }
    run.put_types(&[ty]).await
}

async fn set_section<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let id = match need(args.type_id, "a beam type") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if args.section.is_none() && args.material.is_none() {
        return Ok(Err("This command needs a section or a material.".to_owned()));
    }
    let ty = match beam_type(run.txn, run.project, run.document, context, &id).await? {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let old = match spec_of(&ty) {
        Ok(old) => old,
        Err(e) => return Ok(Err(why(e))),
    };
    let section = match &args.section {
        Some(sent) => match section_of(run, sent).await? {
            Ok(section) => section,
            Err(refusal) => return Ok(Err(refusal)),
        },
        None => old.section,
    };
    let material = match args.material.as_deref().map(material_of).transpose() {
        Ok(material) => material.unwrap_or(old.material),
        Err(refusal) => return Ok(Err(refusal)),
    };
    match with_spec(ty, &BeamSpec { section, material }) {
        Ok(changed) => run.put_claimed(&changed.to_record(run.document)).await,
        Err(e) => Ok(Err(why(e))),
    }
}

/// Each default beam type the document lacks: none of its ID is in the document and no beam type
/// of the document has its name. None lacking writes nothing, which is no step.
async fn defaults<T: Txn>(run: &mut Run<'_, T>, context: &Context) -> Answer {
    let defaults = match default_beam_types(&context.categories) {
        Ok(defaults) => defaults,
        Err(e) => return Ok(Err(why(e))),
    };
    let mut types = match run.types(context).await? {
        Ok(types) => types,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut made = Vec::new();
    for ty in defaults {
        let named = types
            .in_category(BEAMS)
            .iter()
            .any(|other| other.name() == ty.name());
        if named || run.current(ty.id()).await?.is_some() {
            continue;
        }
        let ty = match listed(ty, context) {
            Ok(ty) => ty,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if let Err(e) = types.add(ty.clone()) {
            return Ok(Err(why(e)));
        }
        made.push(ty);
    }
    run.put_types(&made).await
}

/// The type of a new beam: in the document and a beam type.
async fn the_type<T: Txn>(
    run: &mut Run<'_, T>,
    context: &Context,
    type_id: Option<Id>,
) -> Result<Result<Id, String>, StoreError> {
    let type_id = match need(type_id, "a beam type") {
        Ok(type_id) => type_id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let ty = match records::read_type(run.txn, run.project, run.document, &type_id, context).await?
    {
        Ok(ty) if ty.category() != BEAMS => {
            let refusal = TypeError::OtherCategory {
                from: BEAMS,
                to: ty.category(),
            };
            return Ok(Err(why(refusal)));
        }
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    Ok(spec_of(&ty).map(|_| type_id).map_err(why))
}

/// A level and an offset typed as a person sends them: the level's ID and the offset text.
async fn tie_of<T: Txn>(
    run: &mut Run<'_, T>,
    level: Option<&Json>,
    offset: Option<&str>,
) -> Result<Result<Tie, String>, StoreError> {
    let base = match levels::tie_of_new(run.txn, run.project, run.document, level).await? {
        Ok(Some(base)) => base,
        Ok(None) => return Ok(Err("This command needs a level.".to_owned())),
        Err(refusal) => return Ok(Err(refusal)),
    };
    Ok(match offset {
        None => Ok(base),
        Some(text) => length(text).map(|offset| Tie { offset, ..base }),
    })
}

/// A new beam's shared settings: its type, base tie and rise.
struct Shared {
    type_id: Id,
    base: Tie,
    rise: Length,
}

async fn shared<T: Txn>(
    run: &mut Run<'_, T>,
    context: &Context,
    args: &Args,
) -> Result<Result<Shared, String>, StoreError> {
    let type_id = match the_type(run, context, args.type_id.clone()).await? {
        Ok(type_id) => type_id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let base = match tie_of(run, args.level.as_ref(), args.offset.as_deref()).await? {
        Ok(base) => base,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let rise = match args.rise.as_deref().map(length).transpose() {
        Ok(rise) => rise.unwrap_or(Length::from_steps(0)),
        Err(refusal) => return Ok(Err(refusal)),
    };
    Ok(Ok(Shared {
        type_id,
        base,
        rise,
    }))
}

async fn place<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let id = match need(args.element.clone(), "an element") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if run.current(&id).await?.is_some() {
        return Ok(Err("That element already exists.".to_owned()));
    }
    let name = args.name.clone().unwrap_or_else(|| id.to_string());
    let shared = match shared(run, context, &args).await? {
        Ok(shared) => shared,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let ends = (|| {
        let start = end_of(need(args.start.as_ref(), "where it starts (`start`)")?)?;
        let end = end_of(need(args.end.as_ref(), "where it ends (`end`)")?)?;
        Ok::<_, String>((start, end))
    })();
    let (start, end) = match ends {
        Ok(ends) => ends,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let record = beam_record(
        &id,
        run.document,
        &name,
        &shared.type_id,
        &shared.base,
        &Beam {
            start,
            end,
            rise: shared.rise,
        },
    );
    let made = [record];
    if let Err(refusal) = run.beams_buildable(&made).await? {
        return Ok(Err(refusal));
    }
    run.put_beams(&made, &[]).await
}

async fn place_grids<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let sent = match need(args.beams.clone(), "the beams (`beams`)") {
        Ok(sent) if sent.is_empty() => {
            return Ok(Err("This command needs at least one beam.".to_owned()));
        }
        Ok(sent) if sent.len() > MOST_AT_ONCE => {
            return Ok(Err(format!(
                "This command takes at most {MOST_AT_ONCE} beams, and {} were sent.",
                sent.len()
            )));
        }
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let shared = match shared(run, context, &args).await? {
        Ok(shared) => shared,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut made: Vec<Element> = Vec::with_capacity(sent.len());
    let mut seen = BTreeSet::new();
    for one in sent {
        if !seen.insert(one.element.clone()) {
            return Ok(Err(format!("{} is listed twice.", one.element)));
        }
        if run.current(&one.element).await?.is_some() {
            return Ok(Err(format!("{} already exists.", one.element)));
        }
        let name = one.name.clone().unwrap_or_else(|| one.element.to_string());
        let (start, end) = match end_of(&one.start).and_then(|s| Ok((s, end_of(&one.end)?))) {
            Ok(ends) => ends,
            Err(refusal) => return Ok(Err(format!("{name}: {refusal}"))),
        };
        made.push(beam_record(
            &one.element,
            run.document,
            &name,
            &shared.type_id,
            &shared.base,
            &Beam {
                start,
                end,
                rise: shared.rise,
            },
        ));
    }
    if let Err(refusal) = run.beams_buildable(&made).await? {
        return Ok(Err(refusal));
    }
    run.put_beams(&made, &[]).await
}

/// Every beam of `ids`, read as it stands now, or the first refusal.
async fn the_beams<T: Txn>(
    run: &mut Run<'_, T>,
    ids: &[Id],
) -> Result<Result<Vec<Element>, String>, StoreError> {
    let mut found = Vec::with_capacity(ids.len());
    for id in ids {
        match run.the_beam(id).await? {
            Ok(record) => found.push(record),
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
    Ok(Ok(found))
}

/// Checks `changed` as the builders would, then writes them as one step.
async fn put_checked<T: Txn>(run: &mut Run<'_, T>, changed: Vec<Element>) -> Answer {
    if let Err(refusal) = run.beams_buildable(&changed).await? {
        return Ok(Err(refusal));
    }
    run.put_beams(&[], &changed).await
}

async fn set_type<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let ids = match listed_ids(args.elements.clone()) {
        Ok(ids) => ids,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let type_id = match the_type(run, context, args.type_id.clone()).await? {
        Ok(type_id) => type_id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let beams = match the_beams(run, &ids).await? {
        Ok(beams) => beams,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let changed = beams
        .into_iter()
        .map(|mut record| {
            record
                .props
                .insert(construct_types::TYPE_KEY.to_owned(), type_id.to_string());
            record
        })
        .collect();
    put_checked(run, changed).await
}

async fn set_levels<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let ids = match listed_ids(args.elements.clone()) {
        Ok(ids) => ids,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if args.level.is_none() && args.offset.is_none() && args.rise.is_none() {
        return Ok(Err(
            "This command needs a base (`level`, `offset`) or a `rise`.".to_owned(),
        ));
    }
    let new_base = if args.level.is_some() {
        match tie_of(run, args.level.as_ref(), args.offset.as_deref()).await? {
            Ok(base) => Some(base),
            Err(refusal) => return Ok(Err(refusal)),
        }
    } else {
        None
    };
    let sent = (|| {
        let offset_only = match (&args.level, &args.offset) {
            (None, Some(text)) => Some(length(text)?),
            _ => None,
        };
        let rise = args.rise.as_deref().map(length).transpose()?;
        Ok::<_, String>((offset_only, rise))
    })();
    let (offset_only, rise) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let beams = match the_beams(run, &ids).await? {
        Ok(beams) => beams,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut changed = Vec::with_capacity(beams.len());
    for record in beams {
        let mut record = record;
        let mut beam = match beam_of(&record) {
            Ok(beam) => beam,
            Err(e) => return Ok(Err(format!("{}: {e}", record.name))),
        };
        if let Some(base) = &new_base {
            construct_levels::write_base(&mut record.props, Some(base));
        } else if let Some(offset) = offset_only {
            match construct_levels::base_of(&record) {
                Ok(Some(base)) => {
                    construct_levels::write_base(&mut record.props, Some(&Tie { offset, ..base }));
                }
                Ok(None) => return Ok(Err(format!("{} stands on no level.", record.name))),
                Err(e) => return Ok(Err(format!("{}: {e}", record.name))),
            }
        }
        if let Some(rise) = rise {
            beam.rise = rise;
        }
        match with_beam(record, &beam) {
            Ok(record) => changed.push(record),
            Err(e) => return Ok(Err(why(e))),
        }
    }
    put_checked(run, changed).await
}

async fn move_beams<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let ids = match listed_ids(args.elements.clone()) {
        Ok(ids) => ids,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let by = (|| {
        let dx = length(&need(args.dx.clone(), "dx")?)?;
        let dy = length(&need(args.dy.clone(), "dy")?)?;
        Ok::<_, String>((dx, dy))
    })();
    let (dx, dy) = match by {
        Ok(by) => by,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let beams = match the_beams(run, &ids).await? {
        Ok(beams) => beams,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut changed = Vec::with_capacity(beams.len());
    for record in beams {
        let mut beam = match beam_of(&record) {
            Ok(beam) => beam,
            Err(e) => return Ok(Err(format!("{}: {e}", record.name))),
        };
        let ends = match plan_ends(run.txn, run.project, run.document, &record).await? {
            Ok(ends) => ends,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let moved = |[x, y]: [i64; 2]| -> Result<End, String> {
            let by = |from: i64, by: Length| {
                from.checked_add(by.steps())
                    .map(Length::from_steps)
                    .ok_or_else(|| format!("{}: {}", record.name, BeamError::OutOfRange))
            };
            Ok(End::Point {
                x: by(x, dx)?,
                y: by(y, dy)?,
            })
        };
        let [start, end] = ends;
        match moved(start).and_then(|start| Ok((start, moved(end)?))) {
            Ok((start, end)) => {
                beam.start = start;
                beam.end = end;
            }
            Err(refusal) => return Ok(Err(refusal)),
        }
        match with_beam(record, &beam) {
            Ok(record) => changed.push(kept(record)),
            Err(e) => return Ok(Err(why(e))),
        }
    }
    put_checked(run, changed).await
}

async fn delete_beams<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let ids = match listed_ids(args.elements.clone()) {
        Ok(ids) => ids,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let beams = match the_beams(run, &ids).await? {
        Ok(beams) => beams,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut held = Vec::with_capacity(beams.len());
    for record in &beams {
        match run.claim(&record.id).await? {
            Ok(claim) => held.push((record.id.clone(), claim)),
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
    let mut changes = Vec::with_capacity(beams.len());
    for record in &beams {
        let before = run.current(&record.id).await?.map(|(hash, _)| hash);
        let pointer = Place::Piece {
            project: run.project.clone(),
            document: run.document.clone(),
            piece: record.id.clone(),
        };
        run.txn.delete(pointer.key()).await?;
        changes.push(Change {
            piece: record.id.clone(),
            before,
            after: None,
        });
    }
    let mut taken = Vec::with_capacity(held.len());
    for (piece, claim) in held {
        taken
            .push(kit_sync::claims::take(run.txn, run.project, run.document, &piece, claim).await?);
    }
    Ok(Ok(kit_sync::Applied {
        changes,
        claims: taken,
        ..kit_sync::Applied::default()
    }))
}

/// Lets go of the beam ends that stand on grid `grid`, which is about to be deleted: each such end
/// keeps the place it stands at now as a plain point, with a note of the grids it stood on (the
/// beam's view reads it, construct-beams' [`released`]), so deleting a grid never leaves a beam
/// that cannot be built. A beam that cannot be read or whose ends do not resolve now is left as
/// it is. Called by `grid.delete` in the same step, so undo puts the beams back with the grid.
/// Returns what was written, for the step's changes.
///
/// # Errors
/// A store error.
pub(crate) async fn release_grid<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    grid: &Id,
) -> Result<Vec<Change>, StoreError> {
    let all = records::read_document(txn, project, document).await?;
    let records_of: Vec<Element> = all.into_values().map(|(_, record)| record).collect();
    let grids: Vec<&Element> = records_of
        .iter()
        .filter(|record| record.kind == construct_grids::GRID_KIND)
        .collect();
    let Ok(datums) = construct_grids::Datums::from_records(grids.iter().copied()) else {
        return Ok(Vec::new());
    };
    let name = grids
        .iter()
        .find(|g| g.id == *grid)
        .map_or_else(|| grid.to_string(), |g| format!("grid {}", g.name));
    let mut changes = Vec::new();
    for record in records_of.iter().filter(|record| is_beam(record)) {
        let Ok(beam) = beam_of(record) else {
            continue;
        };
        let on = |end: &End| end.grids().contains(&grid);
        if !on(&beam.start) && !on(&beam.end) {
            continue;
        }
        let at = |end: &End| -> Result<Option<[i64; 2]>, ()> {
            if on(end) {
                end.resolve(&datums).map(Some).map_err(|_| ())
            } else {
                Ok(None)
            }
        };
        let (Ok(start), Ok(end)) = (at(&beam.start), at(&beam.end)) else {
            continue;
        };
        let Ok(letgo) = released(record.clone(), [start, end], &name) else {
            continue;
        };
        let before = records::read_element(txn, project, document, &letgo.id)
            .await?
            .map(|(hash, _)| hash);
        let hash = crate::cloud::elements::write_record(txn, project, &letgo).await?;
        let pointer = Place::Piece {
            project: project.clone(),
            document: document.clone(),
            piece: letgo.id.clone(),
        };
        txn.put(pointer.key(), kit_store::to_row(&hash.as_str())?)
            .await?;
        changes.push(Change {
            piece: letgo.id.clone(),
            before,
            after: Some(hash),
        });
    }
    Ok(changes)
}

/// The words for a generic command that should have been a beam command.
fn use_instead(what: &str, command: &str) -> String {
    format!("{what} with {command}, which checks it as a beam.")
}

/// The part of a generic command's arguments these rules read.
#[derive(Deserialize, Default)]
struct GenericArgs {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    recipe: Option<construct_model::geometry::Recipe>,
    #[serde(default, rename = "type", with = "kit_ops::id::option")]
    type_id: Option<Id>,
    category: Option<CategoryId>,
}

/// The beam rules of the generic commands, asked before one runs: a beam is made by `beam.place`,
/// not `element.create`; its recipe is changed by the beam commands, not by `element.set`; it is
/// moved by `beam.move`, not `element.move`; a beam type is made by `beam.type.create`, not
/// `type.create`, and renamed, copied and deleted by `beam.type.rename`, `beam.type.duplicate`
/// and `beam.type.delete`. The inner error is the refusal, naming the command to use. An edit
/// these rules have nothing to say of is left to the command, which answers it as it always has.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn generic_rules<T: Txn>(
    txn: &mut T,
    project: &Id,
    edit: &Edit,
) -> Result<Result<(), String>, StoreError> {
    let Ok(args) = serde_json::from_value::<GenericArgs>(edit.args.clone()) else {
        return Ok(Ok(()));
    };
    let document = &edit.target;
    let a_beam_recipe = args
        .recipe
        .as_ref()
        .is_some_and(construct_beams::is_beam_recipe);
    Ok(match edit.cmd.as_str() {
        "element.create" if a_beam_recipe => Err(use_instead("A beam is made", "beam.place")),
        "element.set" | "element.move" | "element.delete"
            if edit.cmd != "element.set" || args.recipe.is_some() =>
        {
            let Some(id) = &args.element else {
                return Ok(Ok(()));
            };
            match records::read_element(txn, project, document, id).await? {
                Some((_, record)) if is_beam(&record) && edit.cmd == "element.move" => Err(
                    use_instead(&format!("{} is moved", record.name), "beam.move"),
                ),
                Some((_, record)) if is_beam(&record) && edit.cmd == "element.set" => Err(
                    use_instead(&format!("{} is changed", record.name), "the beam commands"),
                ),
                Some(_) if a_beam_recipe => Err(use_instead("A beam is made", "beam.place")),
                _ => Ok(()),
            }
        }
        "type.create" if args.category == Some(BEAMS) => {
            Err(use_instead("A beam type is made", "beam.type.create"))
        }
        cmd @ ("type.rename" | "type.duplicate" | "type.delete") => {
            let Some(id) = &args.type_id else {
                return Ok(Ok(()));
            };
            match records::read_element(txn, project, document, id).await? {
                Some((_, record))
                    if record.kind == TYPE_KIND
                        && records::stored_category(&record) == Some(BEAMS) =>
                {
                    let what = match cmd {
                        "type.rename" => "A beam type is renamed",
                        "type.duplicate" => "A beam type is copied",
                        _ => "A beam type is deleted",
                    };
                    Err(use_instead(what, &format!("beam.{cmd}")))
                }
                _ => Ok(()),
            }
        }
        _ => Ok(()),
    })
}

/// A beam type as a page lists it.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct BeamTypeView {
    /// Its ID.
    pub id: String,
    /// Its name.
    pub name: String,
    /// `rect` or `profile`.
    pub section: &'static str,
    /// A rectangle's width, as typed text; none for a profile.
    pub width: Option<String>,
    /// A rectangle's depth, as typed text; none for a profile.
    pub depth: Option<String>,
    /// The ID of the document's profile it is made from; none for a rectangle.
    pub profile: Option<String>,
    /// Its material's ID.
    pub material: String,
}

/// One beam as a page lists it, worked out from the document as it stands now, never stored.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct BeamView {
    /// Its ID.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its type's ID, if it names one.
    #[serde(rename = "type")]
    pub type_id: Option<String>,
    /// The level its base is tied to, and the start's offset as typed text.
    pub base: Option<TieView>,
    /// Where it starts.
    pub start: AtView,
    /// Where it ends.
    pub end: AtView,
    /// How far its end stands above its start, as typed text.
    pub rise: String,
    /// `built`, or `failed` when the builder could not make it.
    pub state: &'static str,
    /// Why it did not build, in the builder's words; empty when it built.
    pub words: String,
    /// What it reads back (cut length, section area, volume, mass), each shown in the document's
    /// units.
    pub quantities: Vec<QuantityView>,
    /// How high its start's top stands above the project's zero, as its levels are now; none where
    /// they cannot be read.
    pub top: Option<LengthView>,
    /// What an end was let go of when that was deleted (`grid A`), as a notice; none otherwise.
    pub released: Option<String>,
}

/// One of the document's profiles, which a beam type may be made from.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ProfileChoice {
    /// Its ID.
    pub id: String,
    /// Its name.
    pub name: String,
}

/// A document's beam types and beams, for the server's read-only view.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct BeamsView {
    /// Every type of the beams category with a section, by name, then ID.
    pub types: Vec<BeamTypeView>,
    /// Every beam, by ID.
    pub beams: Vec<BeamView>,
    /// Where the grid lines cross, by the pair's IDs, so a page can place beams between them
    /// without working any geometry out.
    pub crossings: Vec<CrossingView>,
    /// Every floor plan's cut plane.
    pub plans: Vec<PlanCutView>,
    /// The document's profiles, by name, then ID.
    pub profiles: Vec<ProfileChoice>,
}

fn type_view(ty: &ElementType, spec: &BeamSpec) -> BeamTypeView {
    let (section, width, depth, profile) = match &spec.section {
        BeamSection::Rectangle { width, depth } => (
            "rect",
            Some(width.to_string()),
            Some(depth.to_string()),
            None,
        ),
        BeamSection::Profile(id) => ("profile", None, None, Some(id.to_string())),
    };
    BeamTypeView {
        id: ty.id().to_string(),
        name: ty.name().to_owned(),
        section,
        width,
        depth,
        profile,
        material: spec.material.as_str().to_owned(),
    }
}

fn at_view(end: &End) -> AtView {
    match end {
        End::Point { x, y } => AtView::Point {
            x: x.to_string(),
            y: y.to_string(),
        },
        End::Grids {
            first,
            second,
            cross,
        } => AtView::Grids {
            first: first.to_string(),
            second: second.to_string(),
            cross: *cross,
        },
    }
}

/// A document's beam types and beams as they are now: construct-materials' default library until
/// a project keeps its own. A type of the beams category without a section is not listed. A beam
/// that cannot be read is listed with the builder's words as its state. The document's plan is
/// read once for every beam's quantities. The inner error is a record the document's rules can't
/// read, in their words.
///
/// # Errors
/// A store error.
pub async fn read_beams<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Result<BeamsView, String>, StoreError> {
    let context = match records::read_context(reader, project, document).await? {
        Ok(context) => context,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let all = records::read_document(reader, project, document).await?;
    let type_records: Vec<Element> = all
        .values()
        .map(|(_, record)| record.clone())
        .filter(|record| record.kind == TYPE_KIND)
        .collect();
    let types = match Types::from_records(&type_records, &context.params, &context.categories) {
        Ok(types) => types,
        Err(e) => return Ok(Err(why(e))),
    };
    let mut listed: Vec<BeamTypeView> = types
        .in_category(BEAMS)
        .into_iter()
        .filter_map(|ty| Some(type_view(ty, &spec_of(ty).ok()?)))
        .collect();
    listed.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    let shown = units();
    let mut beams = Vec::new();
    let found: Vec<&Element> = all
        .values()
        .map(|(_, record)| record)
        .filter(|record| is_beam(record))
        .collect();
    if !found.is_empty() {
        let plan = Plan::read(
            reader,
            project,
            document,
            At::Now,
            construct_rooms::Bounds::NONE,
        )
        .await?;
        for record in found {
            beams.push(beam_view(reader, project, document, record, &plan, &shown).await?);
        }
    }
    beams.sort_by(|a, b| a.id.cmp(&b.id));
    let mut profiles: Vec<ProfileChoice> = all
        .values()
        .map(|(_, record)| record)
        .filter(|record| construct_profiles::is_record(record))
        .map(|record| ProfileChoice {
            id: record.id.to_string(),
            name: record.name.clone(),
        })
        .collect();
    profiles.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    Ok(Ok(BeamsView {
        types: listed,
        beams,
        crossings: crossings_of_grids(&all),
        plans: plan_cuts(reader, project, document).await?,
        profiles,
    }))
}

/// One beam as a page lists it: its record, its built row and what it reads back among `plan`.
async fn beam_view<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    record: &Element,
    plan: &Plan,
    shown: &Units,
) -> Result<BeamView, StoreError> {
    let rows =
        building::view_rows_among(reader, project, document, record, shown, plan, At::Now).await?;
    let built: Option<BuiltElement> = read_row(
        reader,
        &ModelPlace::Built {
            project: project.clone(),
            document: document.clone(),
            element: record.id.clone(),
        }
        .key(),
    )
    .await?;
    let (state, words) = match built.map(|built| built.result) {
        Some(BuiltResult::Shape { .. }) => ("built", String::new()),
        Some(BuiltResult::Failed { code, message }) => ("failed", format!("{code}: {message}")),
        None => ("failed", "it is not built yet".to_owned()),
    };
    let Ok(beam) = beam_of(record) else {
        let nowhere = || AtView::Point {
            x: String::new(),
            y: String::new(),
        };
        return Ok(BeamView {
            id: record.id.to_string(),
            name: record.name.clone(),
            type_id: None,
            base: None,
            start: nowhere(),
            end: nowhere(),
            rise: String::new(),
            state: "failed",
            words: "its record is not a beam's as this server writes it".to_owned(),
            quantities: Vec::new(),
            top: None,
            released: None,
        });
    };
    let top = match placing::placed(reader, project, document, record, At::Now).await? {
        Ok(placed) => placed.elevation.map(LengthView::of),
        Err(_) => None,
    };
    Ok(BeamView {
        id: record.id.to_string(),
        name: record.name.clone(),
        type_id: records::type_of(record).map(|id| id.to_string()),
        base: construct_levels::base_of(record)
            .ok()
            .flatten()
            .as_ref()
            .map(tie_view),
        start: at_view(&beam.start),
        end: at_view(&beam.end),
        rise: beam.rise.to_string(),
        state,
        words,
        quantities: rows
            .into_iter()
            .map(|row| QuantityView {
                id: row.id,
                name: row.name,
                shown: row.shown,
            })
            .collect(),
        top,
        released: construct_beams::released_from(record).map(ToOwned::to_owned),
    })
}
