//! The commands that make and change a site (job 14.16, CON-A17-F1-P1): the ground as a solid
//! from its survey points, and its contours. They go through the same edit log as `element.*`,
//! with the same access check (`model.edit`) and the same claims: a piece another person is
//! working on is refused, and one person's edits land in log order. Each is one entry, so one
//! undo takes back all it wrote ([`crate::cloud::undo`]).
//!
//! Each command checks the change with construct-site's own rules (the points, the thickness,
//! the contour rule) and a site with the very reader and plan the builders use
//! ([`construct_regen::levels::recipe_at`] and [`construct_regen::site_plan::SitePlan::of`]), so a
//! site the command takes is one the builders take: three points at least, not all on one line,
//! and no more contours than a plan draws. A refusal is the command's result, in construct-site's
//! words after the site's name, and changes nothing. Nothing here reads a clock or a random
//! number: the claim's time is the orderer's.
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `site.create` | `element`, `name` (default the ID), `points`, and any of `thickness` (default 1 m), `material` (default `earth-average`), `interval` (default 1 m), `major` (default 5) | A new site |
//! | `site.point` | `element`, `point` (its ID), `x`, `y`, `elevation` | The site: that point added, or moved and given that elevation |
//! | `site.point.delete` | `element`, `point` | The site: that point taken away |
//! | `site.set` | `element` and any of `thickness`, `material`, `interval`, `major` | The site: those changed |
//!
//! `points` is a list of `{"id":<ID>,"x":<length>,"y":<length>,"elevation":<length>}`, each
//! length typed text (`6000`, `6 m`, `-450`), read with construct-params' metric units. A point's
//! `x` and `y` are where it stands in the model's plan, and its `elevation` is from the project's
//! zero, never from a level, so a site is tied to no level and moving a level never moves the
//! ground. `thickness` is how far the solid reaches below the lowest point, `material` a material
//! of construct-materials' default library (until a project keeps its own), `interval` the
//! contour interval and `major` how many contours make one major contour.
//!
//! The record: kind `site`, `level` 0, placement 0, its category (Topography), and the recipe
//! `construct/site` (construct-site's FORMAT.md). Refused: an element of that ID, a point named
//! twice or two at one place, a point too far away, too few points or all on one line, a
//! thickness, interval or major count out of its range, a material the library lacks, a point
//! the site lacks, an element that is not a site, and anything the builders would refuse, in
//! their words.
//!
//! The generic commands do not go behind these ([`generic_rules`]): `element.create` of a site,
//! `element.set` of a site's recipe, and `level.tie` or `level.top` of a site are refused, naming
//! what to do instead. A site is deleted with `element.delete`, as any element.

use crate::cloud::elements::{ElementTool, write_record};
use crate::cloud::levels::LevelTool;
use crate::cloud::tool::Tool;
use construct_levels::parse_length;
use construct_materials::{MaterialId, Materials};
use construct_model::element::Element;
use construct_params::{Length, Units};
use construct_regen::levels as placing;
use construct_regen::parameters::{self as records, At};
use construct_regen::site_plan::{self, SitePlan};
use construct_site::{
    ContourRule, DEFAULT_MATERIAL, DEFAULT_THICKNESS, Point, Points, Site, SitePoint, is_site,
    site_of_record, site_record, with_site,
};
use kit_core::Id;
use kit_ops::{Change, Claim, Edit};
use kit_store::{Place, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Context as Ordered, Outcome, claims};
use serde::Deserialize;

/// Every command here.
pub const COMMANDS: [&str; 4] = ["site.create", "site.point", "site.point.delete", "site.set"];

/// The site tool ([`Tool`]): a site's ground from its points, and its contours.
pub struct SiteTool;

impl Tool for SiteTool {
    const NAME: &'static str = "site";
    const COMMANDS: &'static [&'static str] = &COMMANDS;
    const GUARDS: &'static [&'static str] = &[ElementTool::NAME, LevelTool::NAME];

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

/// One point as a command sends it: its ID and its place and elevation as typed text.
#[derive(Deserialize)]
struct PointArgs {
    #[serde(default, with = "kit_ops::id::option")]
    id: Option<Id>,
    x: Option<String>,
    y: Option<String>,
    elevation: Option<String>,
}

/// The arguments of every command here; each uses some of them.
#[derive(Deserialize, Default)]
struct Args {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    name: Option<String>,
    points: Option<Vec<PointArgs>>,
    #[serde(default, with = "kit_ops::id::option")]
    point: Option<Id>,
    x: Option<String>,
    y: Option<String>,
    elevation: Option<String>,
    thickness: Option<String>,
    material: Option<String>,
    interval: Option<String>,
    major: Option<u32>,
}

/// The part of a person's row a claim needs.
#[derive(Deserialize)]
struct Named {
    name: String,
}

/// A command's answer: a store failure, or the command's own result.
type Answer = Result<Outcome, StoreError>;

fn why(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn need<T>(value: Option<T>, what: &str) -> Result<T, String> {
    value.ok_or_else(|| format!("This command needs {what}."))
}

/// Typed text as a length, with the metric units; `what` names it in a refusal.
fn length(text: Option<&str>, what: &str) -> Result<Length, String> {
    let text = need(text, what)?;
    parse_length(text, &Units::metric()).map_err(|e| format!("Its {what}: {e}."))
}

/// A point from its ID and its typed place and elevation.
fn point(
    id: Option<Id>,
    x: Option<&str>,
    y: Option<&str>,
    elevation: Option<&str>,
) -> Result<SitePoint, String> {
    let id = need(id, "a point's ID")?;
    Ok(SitePoint {
        at: Point {
            x: length(x, &format!("point {id}'s x"))?.steps(),
            y: length(y, &format!("point {id}'s y"))?.steps(),
        },
        elevation: length(elevation, &format!("point {id}'s elevation"))?,
        id,
    })
}

/// A material of the library, by its ID.
fn material(text: &str) -> Result<MaterialId, String> {
    let id = MaterialId::parse(text).map_err(why)?;
    if Materials::default_metric().get(&id).is_none() {
        return Err(format!("There is no material {text}."));
    }
    Ok(id)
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

    /// Writes the site's record, if the builders would take it, as the command's whole result:
    /// its piece claimed, its pointer moved from `before`.
    async fn put_site(&mut self, record: &Element, before: Option<Id>) -> Answer {
        if let Err(refusal) = self.buildable(record).await? {
            return Ok(Err(refusal));
        }
        let claim = match self.claim(&record.id).await? {
            Ok(claim) => claim,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let hash = write_record(self.txn, self.project, record).await?;
        let pointer = Place::Piece {
            project: self.project.clone(),
            document: self.document.clone(),
            piece: record.id.clone(),
        };
        self.txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
        let claim = claims::take(self.txn, self.project, self.document, &record.id, claim).await?;
        Ok(Ok(Applied {
            changes: vec![Change {
                piece: record.id.clone(),
                before,
                after: Some(hash),
            }],
            claims: vec![claim],
            ..Applied::default()
        }))
    }

    /// What the builders would make of `record`, read the way they read it: the refusal, after
    /// its name, when they would refuse it.
    async fn buildable(&mut self, record: &Element) -> Result<Result<(), String>, StoreError> {
        let filled =
            placing::recipe_at(self.txn, self.project, self.document, record, At::Now).await?;
        let built = filled.and_then(|filled| SitePlan::of(&filled).map(|_| ()));
        Ok(built.map_err(|failed| format!("{}: {}", record.name, failed.message)))
    }

    /// The site `element` names, as it is now, and its record's hash.
    async fn site(
        &mut self,
        element: Option<Id>,
    ) -> Result<Result<(Id, Element, Site), String>, StoreError> {
        let id = match need(element, "a site") {
            Ok(id) => id,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let Some((hash, record)) =
            records::read_element(self.txn, self.project, self.document, &id).await?
        else {
            return Ok(Err(format!("There is no element {id}.")));
        };
        if !is_site(&record) {
            return Ok(Err(format!("{} is not a site.", record.name)));
        }
        Ok(site_of_record(&record)
            .map(|site| (hash, record.clone(), site))
            .map_err(|e| format!("{}: {e}", record.name)))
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
    let mut run = Run {
        txn,
        project,
        document: &edit.target,
        edit,
        now_ms: context.now_ms,
        claim_ms,
    };
    match edit.cmd.as_str() {
        "site.create" => create(&mut run, args).await,
        "site.point" | "site.point.delete" | "site.set" => change(&mut run, args).await,
        other => Ok(Err(format!("Unknown command {other}."))),
    }
}

/// The contour rule `args` give, from `rule` for what they leave out; a refusal follows the
/// site's `name`.
fn rule_of(args: &Args, rule: ContourRule, name: &str) -> Result<ContourRule, String> {
    let interval = match args.interval.as_deref() {
        Some(text) => length(Some(text), "contour interval")?,
        None => rule.interval(),
    };
    ContourRule::new(interval, args.major.unwrap_or(rule.major_every()))
        .map_err(|e| format!("{name}: {e}"))
}

/// The site `args` make of `site`'s settings: its thickness, material and contour rule, each
/// kept where they leave it out.
fn settings(args: &Args, site: &Site, name: &str) -> Result<Site, String> {
    let thickness = match args.thickness.as_deref() {
        Some(text) => length(Some(text), "thickness")?,
        None => site.thickness(),
    };
    let material = match args.material.as_deref() {
        Some(text) => material(text)?,
        None => site.material().clone(),
    };
    let rule = rule_of(args, *site.contour_rule(), name)?;
    Site::new(site.points().clone(), thickness, material, rule).map_err(|e| format!("{name}: {e}"))
}

async fn create<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let made = (|| {
        let id = need(args.element.clone(), "a site")?;
        let name = args.name.clone().unwrap_or_else(|| id.to_string());
        let sent = need(args.points.as_ref(), "the site's points")?;
        let mut points = Vec::with_capacity(sent.len());
        for p in sent {
            points.push(point(
                p.id.clone(),
                p.x.as_deref(),
                p.y.as_deref(),
                p.elevation.as_deref(),
            )?);
        }
        let points = Points::new(points).map_err(|e| format!("{name}: {e}"))?;
        let plain = Site::new(
            points,
            DEFAULT_THICKNESS,
            material(DEFAULT_MATERIAL)?,
            ContourRule::DEFAULT,
        )
        .map_err(|e| format!("{name}: {e}"))?;
        let site = settings(&args, &plain, &name)?;
        Ok::<_, String>(site_record(&id, run.document, &name, &site))
    })();
    let record = match made {
        Ok(record) => record,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if records::read_element(run.txn, run.project, run.document, &record.id)
        .await?
        .is_some()
    {
        return Ok(Err("That element already exists.".to_owned()));
    }
    run.put_site(&record, None).await
}

/// `site.point`, `site.point.delete` and `site.set`: each changes one site.
async fn change<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let (hash, record, site) = match run.site(args.element.clone()).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let name = record.name.clone();
    let changed = (|| match run.edit.cmd.as_str() {
        "site.point" => {
            let moved = point(
                args.point.clone(),
                args.x.as_deref(),
                args.y.as_deref(),
                args.elevation.as_deref(),
            )?;
            let mut points = site.points().points().to_vec();
            match points.iter_mut().find(|p| p.id == moved.id) {
                Some(slot) => *slot = moved,
                None => points.push(moved),
            }
            let points = Points::new(points).map_err(|e| format!("{name}: {e}"))?;
            Ok(site.with_points(points))
        }
        "site.point.delete" => {
            let id = need(args.point.clone(), "a point")?;
            let mut points = site.points().points().to_vec();
            let before = points.len();
            points.retain(|p| p.id != id);
            if points.len() == before {
                return Err(format!("{name} has no point {id}."));
            }
            let points = Points::new(points).map_err(|e| format!("{name}: {e}"))?;
            Ok(site.with_points(points))
        }
        _ => {
            let none = [&args.thickness, &args.material, &args.interval]
                .iter()
                .all(|a| a.is_none())
                && args.major.is_none();
            if none {
                return Err(
                    "This command needs a thickness, a material, an interval or a major count."
                        .to_owned(),
                );
            }
            settings(&args, &site, &name)
        }
    })();
    let site = match changed {
        Ok(site) => site,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let record = match with_site(record, &site) {
        Ok(record) => record,
        Err(refusal) => return Ok(Err(why(refusal))),
    };
    run.put_site(&record, Some(hash)).await
}

/// The part of a generic command's arguments these rules read.
#[derive(Deserialize, Default)]
struct GenericArgs {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    kind: Option<String>,
    recipe: Option<construct_model::geometry::Recipe>,
}

/// The words for a site made another way.
const BY_SITE_CREATE: &str = "A site is made with site.create, which checks it as a site.";

/// The site rules of the generic commands, asked before one runs: a site is made by
/// `site.create`, not `element.create`; its points and settings are changed by `site.point`,
/// `site.point.delete` and `site.set`, not by `element.set` of its recipe; and it is tied to no
/// level, so `level.tie` and `level.top` of it are refused. The inner error is the refusal. An
/// edit these rules have nothing to say of (another command, arguments that do not read, an
/// element that is not there) is left to the command, which answers it as it always has.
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
    let a_site_recipe = args.recipe.as_ref().is_some_and(site_plan::is_site);
    let record = match (&args.element, edit.cmd.as_str()) {
        (Some(id), "element.set" | "level.tie" | "level.top") => {
            records::read_element(txn, project, &edit.target, id)
                .await?
                .map(|(_, record)| record)
        }
        _ => None,
    };
    let site = record.as_ref().filter(|record| is_site(record));
    Ok(match edit.cmd.as_str() {
        "element.create"
            if a_site_recipe || args.kind.as_deref() == Some(construct_site::SITE_KIND) =>
        {
            Err(BY_SITE_CREATE.to_owned())
        }
        "element.set" if args.recipe.is_some() => match site {
            Some(site) => Err(format!(
                "{}'s points are changed with site.point and site.point.delete, and its \
                 thickness, material and contours with site.set, which check it as a site.",
                site.name
            )),
            None if a_site_recipe => Err(BY_SITE_CREATE.to_owned()),
            None => Ok(()),
        },
        "level.tie" | "level.top" => match site {
            Some(site) => Err(format!(
                "{} stands at its points' elevations from the project's zero, so it is tied to \
                 no level.",
                site.name
            )),
            None => Ok(()),
        },
        _ => Ok(()),
    })
}
