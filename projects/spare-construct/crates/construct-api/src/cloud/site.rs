//! The commands that make and change a site (job 14.16, CON-A17-F1-P1): the ground as solids from
//! its survey points, a cell of its grid to a tile, and its contours. They go through the same
//! edit log as `element.*`, with the same access check (`model.edit`) and the same claims: a site
//! another person is working on is refused, and one person's edits land in log order. Each is one
//! entry listing every record it writes or takes away, so one undo takes back all of it
//! ([`crate::cloud::undo`]).
//!
//! A site is many records (construct-site's FORMAT.md): its own (settings, outline, lowest and
//! highest elevations, the cells holding points), one for the points of each cell that holds any,
//! and one tile for each cell its outline reaches into. A command's work grows with what it
//! changes, not with the site: a point added, moved or taken away reads and writes the cells it
//! stands in (and, when it was a corner of the outline, the cells under the corner's triangle, to
//! find the outline without it; when it was the lowest or highest, every cell, to find the new
//! one), rewrites the site's record only when the outline, the elevations or the cells holding
//! points change, and adds or takes away only the tiles the outline comes to reach or no longer
//! reaches. The tiles are worked out by the regenerator (construct-regen's `sites`).
//!
//! Each command checks the change with construct-site's own rules (the points, the settings, the
//! contour count, the bottom, the cells' and the tiles' limits). That every tile of a site passing
//! them fills and builds is construct-site's promise, held by its property tests, so a command
//! does not build tiles. A refusal is the command's result, in construct-site's words after the
//! site's name, and changes nothing. Nothing here reads a clock or a random number: the claim's
//! time is the orderer's.
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `site.create` | `element`, `name` (default the ID), `points` (at most [`MOST_SENT`]), and any of `cell` (default 50 m), `thickness` (default 1 m), `material` (default `earth-average`), `interval` (default 1 m), `major` (default 5) | A new site: its record, its cells' points, its tiles |
//! | `site.point` | `element`, `x`, `y`, `elevation`, and `from_x` and `from_y` to move a point | A point added at its place, or the point there given that elevation; with `from_*`, the point there moved |
//! | `site.point.delete` | `element`, `x`, `y` | The point there taken away |
//! | `site.set` | `element` and any of `name`, `cell`, `thickness`, `material`, `interval`, `major` | Those changed; a new name or cell size rewrites every record of the site |
//! | `site.delete` | `element` | Every record of the site taken away |
//!
//! `points` is a list of `{"x":<length>,"y":<length>,"elevation":<length>}`, each length typed
//! text (`6000`, `6 m`, `-450`), read with construct-params' metric units. A point is known by
//! its place in plan: two never stand at one place. A point's `x` and `y` are where it stands in
//! the model's plan, and its `elevation` is from the project's zero, never from a level, so a site
//! is tied to no level and moving a level never moves the ground. `cell` is the size of the cells
//! its points and tiles are kept in, `thickness` how far the solid reaches below the lowest point,
//! `material` a material of construct-materials' default library (until a project keeps its own),
//! `interval` the contour interval and `major` how many contours make one major contour.
//!
//! The generic commands do not go behind these ([`generic_rules`]): `element.create` of any of a
//! site's kinds or recipes; `element.move`, `element.set` and `element.delete` of any of a site's
//! records; `level.tie` and `level.top` of one; and `modify.*` of a selection holding one are
//! refused, naming what to do instead.

use crate::cloud::elements::{ElementTool, write_record};
use crate::cloud::levels::LevelTool;
use crate::cloud::modify::ModifyTool;
use crate::cloud::tool::Tool;
use construct_levels::parse_length;
use construct_materials::{MaterialId, Materials};
use construct_model::element::Element;
use construct_params::{Length, Units};
use construct_regen::parameters as records;
use construct_site::{
    Cell, ContourRule, DEFAULT_CELL, DEFAULT_MATERIAL, DEFAULT_THICKNESS, POINTS_OP, Point, Points,
    SITE_KIND, SITE_OP, Settings, Site, SiteError, SitePoint, TILE_OP, cells_of_triangle, is_site,
    is_site_part, is_tile_recipe, outline_hole, outline_with, outline_without, place, points_id,
    points_of, points_record, site_of_record, site_record, tile_id, tile_record, with_site,
};
use kit_core::Id;
use kit_ops::{Change, Claim, ClaimChange, Edit};
use kit_store::{Place, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Context as Ordered, Outcome, claims};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// Every command here.
pub const COMMANDS: [&str; 5] = [
    "site.create",
    "site.point",
    "site.point.delete",
    "site.set",
    "site.delete",
];

/// The most points one `site.create` sends, so that one entry of the log stays a few megabytes.
pub const MOST_SENT: usize = 50_000;

/// The site tool ([`Tool`]): a site's ground from its points, and its contours.
pub struct SiteTool;

impl Tool for SiteTool {
    const NAME: &'static str = "site";
    const COMMANDS: &'static [&'static str] = &COMMANDS;
    const GUARDS: &'static [&'static str] = &[ElementTool::NAME, LevelTool::NAME, ModifyTool::NAME];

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

/// One point as `site.create` sends it: its place and elevation as typed text.
#[derive(Deserialize)]
struct PointArgs {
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
    x: Option<String>,
    y: Option<String>,
    elevation: Option<String>,
    from_x: Option<String>,
    from_y: Option<String>,
    cell: Option<String>,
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

/// A store failure, or a result whose error is a refusal in words.
type Read<T> = Result<Result<T, String>, StoreError>;

fn need<T>(value: Option<T>, what: &str) -> Result<T, String> {
    value.ok_or_else(|| format!("This command needs {what}."))
}

/// Typed text as a length, with the metric units; `what` names it in a refusal.
fn length(text: Option<&str>, what: &str) -> Result<Length, String> {
    let text = need(text, what)?;
    parse_length(text, &Units::metric()).map_err(|e| format!("Its {what}: {e}."))
}

/// A refusal of construct-site's after the site's name.
fn words(name: &str, why: &SiteError) -> String {
    format!("{name}: {why}")
}

/// A place in plan from typed text.
fn place_of(x: Option<&str>, y: Option<&str>, what: &str) -> Result<Point, String> {
    Ok(Point {
        x: length(x, &format!("{what}x"))?.steps(),
        y: length(y, &format!("{what}y"))?.steps(),
    })
}

/// A point from its typed place and elevation, `what` naming it in a refusal, checked alone
/// (within the grid's reach and the elevation limit); a refusal follows the site's `name`.
fn point(
    x: Option<&str>,
    y: Option<&str>,
    elevation: Option<&str>,
    what: &str,
    name: &str,
) -> Result<SitePoint, String> {
    let p = SitePoint {
        at: place_of(x, y, what)?,
        elevation: length(elevation, &format!("{what}elevation"))?,
    };
    Points::new(vec![p]).map_err(|e| words(name, &e))?;
    Ok(p)
}

/// A material of the library, by its ID.
fn material(text: &str) -> Result<MaterialId, String> {
    let id = MaterialId::parse(text).map_err(|e| e.to_string())?;
    if Materials::default_metric().get(&id).is_none() {
        return Err(format!("There is no material {text}."));
    }
    Ok(id)
}

/// The settings `args` give, `current`'s where they leave one out; a refusal follows the site's
/// `name`.
fn settings_of(args: &Args, current: &Settings, name: &str) -> Result<Settings, String> {
    let typed = |text: Option<&String>, what: &str, kept: Length| match text {
        Some(text) => length(Some(text), what),
        None => Ok(kept),
    };
    let interval = typed(
        args.interval.as_ref(),
        "contour interval",
        current.contours.interval(),
    )?;
    Ok(Settings {
        cell: typed(args.cell.as_ref(), "cell size", current.cell)?,
        thickness: typed(args.thickness.as_ref(), "thickness", current.thickness)?,
        material: match args.material.as_deref() {
            Some(text) => material(text)?,
            None => current.material.clone(),
        },
        contours: ContourRule::new(
            interval,
            args.major.unwrap_or(current.contours.major_every()),
        )
        .map_err(|e| words(name, &e))?,
    })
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
    async fn claim(&mut self, piece: &Id) -> Read<Claim> {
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

    /// The record `id` points at now, and its hash.
    async fn read(&mut self, id: &Id) -> Result<Option<(Id, Element)>, StoreError> {
        records::read_element(self.txn, self.project, self.document, id).await
    }

    /// The site `element` names, as it is now: its record's hash, its record and its site.
    async fn site(&mut self, element: Option<Id>) -> Read<(Id, Element, Site)> {
        let id = match need(element, "a site") {
            Ok(id) => id,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let Some((hash, record)) = self.read(&id).await? else {
            return Ok(Err(format!("There is no element {id}.")));
        };
        if !is_site(&record) {
            let site = record
                .recipe
                .args
                .get(construct_site::SITE_ARG)
                .and_then(serde_json::Value::as_str)
                .filter(|_| is_site_part(&record));
            return Ok(Err(match site {
                Some(site) => format!("{id} is part of the site {site}: send the site's own ID."),
                None => format!("{} is not a site.", record.name),
            }));
        }
        Ok(site_of_record(&record)
            .map(|site| (hash, record.clone(), site))
            .map_err(|e| words(&record.name, &e)))
    }

    /// The points of cell `cell` of the site `site` (cells `width` steps across, named `name`),
    /// and its record's hash; none for a cell with no record.
    async fn cell(
        &mut self,
        site: &Id,
        width: i64,
        cell: Cell,
        name: &str,
    ) -> Read<(Option<Id>, Points)> {
        let Some(id) = points_id(site, cell) else {
            return Ok(Err(words(name, &SiteError::IdLong)));
        };
        Ok(match self.read(&id).await? {
            None => Ok((None, Points::default())),
            Some((hash, record)) => points_of(&record, site, width, cell)
                .map(|points| (Some(hash), points))
                .map_err(|e| words(name, &e)),
        })
    }

    /// Writes `record` in place of the record of hash `before` (none: a new one), listing the
    /// change unless it is the very record.
    async fn write(
        &mut self,
        record: &Element,
        before: Option<Id>,
        changes: &mut Vec<Change>,
    ) -> Result<(), StoreError> {
        let hash = write_record(self.txn, self.project, record).await?;
        if before.as_ref() == Some(&hash) {
            return Ok(());
        }
        let pointer = Place::Piece {
            project: self.project.clone(),
            document: self.document.clone(),
            piece: record.id.clone(),
        };
        self.txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
        changes.push(Change {
            piece: record.id.clone(),
            before,
            after: Some(hash),
        });
        Ok(())
    }

    /// Takes the record `id` away, if there is one, listing the change.
    async fn remove(&mut self, id: &Id, changes: &mut Vec<Change>) -> Result<(), StoreError> {
        let Some((hash, _)) = self.read(id).await? else {
            return Ok(());
        };
        let pointer = Place::Piece {
            project: self.project.clone(),
            document: self.document.clone(),
            piece: id.clone(),
        };
        self.txn.delete(pointer.key()).await?;
        changes.push(Change {
            piece: id.clone(),
            before: Some(hash),
            after: None,
        });
        Ok(())
    }

    /// Refuses when any of `ids` names a record already.
    async fn free(&mut self, ids: &[Id]) -> Read<()> {
        for id in ids {
            if self.read(id).await?.is_some() {
                return Ok(Err("That element already exists.".to_owned()));
            }
        }
        Ok(Ok(()))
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
        "site.point" | "site.point.delete" => point_change(&mut run, args).await,
        "site.set" => set(&mut run, args).await,
        "site.delete" => delete(&mut run, args).await,
        other => Ok(Err(format!("Unknown command {other}."))),
    }
}

/// Every record of a new site, or a site made again: its own, its cells' points, its tiles, each
/// named `name`.
fn every_record(
    id: &Id,
    document: &Id,
    name: &str,
    site: &Site,
    points: &Points,
) -> Result<Vec<Element>, String> {
    let fault = |e: SiteError| words(name, &e);
    let width = site.cell().steps();
    let mut by_cell: BTreeMap<Cell, Vec<SitePoint>> = BTreeMap::new();
    for p in points.points() {
        by_cell.entry(site.cell_of(p.at)).or_default().push(*p);
    }
    let mut out = vec![site_record(id, document, name, site).map_err(fault)?];
    for (cell, held) in by_cell {
        let held = Points::new(held).map_err(fault)?;
        out.push(points_record(id, document, name, width, cell, &held).map_err(fault)?);
    }
    for cell in site.tiles().map_err(fault)? {
        out.push(tile_record(id, document, name, cell).map_err(fault)?);
    }
    Ok(out)
}

async fn create<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let made = (|| {
        let id = need(args.element.clone(), "a site")?;
        let name = args.name.clone().unwrap_or_else(|| id.to_string());
        let sent = need(args.points.as_ref(), "the site's points")?;
        if sent.len() > MOST_SENT {
            return Err(format!(
                "{name}: one site.create sends at most {MOST_SENT} points, and this one sends {}",
                sent.len()
            ));
        }
        let mut points = Vec::with_capacity(sent.len());
        for (n, p) in sent.iter().enumerate() {
            let what = format!("point {}'s ", n.saturating_add(1));
            let at = place_of(p.x.as_deref(), p.y.as_deref(), &what)?;
            let elevation = length(p.elevation.as_deref(), &format!("{what}elevation"))?;
            points.push(SitePoint { at, elevation });
        }
        let points = Points::new(points).map_err(|e| words(&name, &e))?;
        let plain = Settings {
            cell: DEFAULT_CELL,
            thickness: DEFAULT_THICKNESS,
            material: material(DEFAULT_MATERIAL)?,
            contours: ContourRule::DEFAULT,
        };
        let settings = settings_of(&args, &plain, &name)?;
        let site = Site::of_points(settings, &points).map_err(|e| words(&name, &e))?;
        every_record(&id, run.document, &name, &site, &points)
    })();
    let made = match made {
        Ok(made) => made,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let ids: Vec<Id> = made.iter().map(|record| record.id.clone()).collect();
    if let Err(refusal) = run.free(&ids).await? {
        return Ok(Err(refusal));
    }
    let Some(site_id) = ids.first() else {
        return Ok(Err("This command needs a site.".to_owned()));
    };
    let claim = match run.claim(site_id).await? {
        Ok(claim) => claim,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut changes = Vec::new();
    for record in &made {
        run.write(record, None, &mut changes).await?;
    }
    let claim = claims::take(run.txn, run.project, run.document, site_id, claim).await?;
    Ok(Ok(Applied {
        changes,
        claims: vec![claim],
        ..Applied::default()
    }))
}

/// A site as a point command changes it: the cells read and changed, and the outline,
/// elevations and cells holding points kept in step.
struct Work {
    id: Id,
    name: String,
    width: i64,
    hash: Id,
    record: Element,
    site: Site,
    /// Each cell read: its record's hash (none: no record) and its points.
    read: BTreeMap<Cell, (Option<Id>, Points)>,
    /// Each cell changed: its points now.
    now: BTreeMap<Cell, Points>,
    outline: Vec<[i64; 3]>,
    low: Length,
    high: Length,
    held: BTreeSet<Cell>,
    /// Whether the lowest or highest point was taken away or moved, so every cell is read for
    /// the new ones.
    rescan: bool,
}

impl Work {
    fn of(hash: Id, record: Element, site: Site) -> Self {
        let (low, high) = site.range();
        Self {
            id: record.id.clone(),
            name: record.name.clone(),
            width: site.cell().steps(),
            hash,
            outline: site.outline().to_vec(),
            held: site.held().clone(),
            record,
            site,
            read: BTreeMap::new(),
            now: BTreeMap::new(),
            low,
            high,
            rescan: false,
        }
    }

    /// The points of `cell` as the command has them so far.
    async fn points<T: Txn>(&mut self, run: &mut Run<'_, T>, cell: Cell) -> Read<Points> {
        if let Some(points) = self.now.get(&cell) {
            return Ok(Ok(points.clone()));
        }
        if !self.read.contains_key(&cell) {
            match run.cell(&self.id, self.width, cell, &self.name).await? {
                Ok(found) => {
                    self.read.insert(cell, found);
                }
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
        Ok(Ok(self
            .read
            .get(&cell)
            .map(|(_, points)| points.clone())
            .unwrap_or_default()))
    }

    /// Takes away the point at `at`, if one stands there, keeping the outline, the elevations and
    /// the cells holding points in step: the point taken away.
    async fn take<T: Txn>(&mut self, run: &mut Run<'_, T>, at: Point) -> Read<Option<SitePoint>> {
        let cell = Cell::of(at, self.width);
        let points = match self.points(run, cell).await? {
            Ok(points) => points,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let Some(old) = points.at(at).copied() else {
            return Ok(Ok(None));
        };
        let rest: Vec<SitePoint> = points
            .points()
            .iter()
            .filter(|p| p.at != at)
            .copied()
            .collect();
        let rest = match Points::new(rest) {
            Ok(rest) => rest,
            Err(e) => return Ok(Err(words(&self.name, &e))),
        };
        if rest.is_empty() {
            self.held.remove(&cell);
        }
        self.now.insert(cell, rest);
        let spot = [at.x, at.y];
        let mut found = Vec::new();
        if let Some(hole) = outline_hole(&self.outline, spot) {
            for near in cells_of_triangle(hole, self.width) {
                if !self.held.contains(&near) {
                    continue;
                }
                match self.points(run, near).await? {
                    Ok(points) => found.extend(points.points().iter().map(SitePoint::corner)),
                    Err(refusal) => return Ok(Err(refusal)),
                }
            }
        }
        self.outline = outline_without(&self.outline, spot, &found);
        if old.elevation == self.low || old.elevation == self.high {
            self.rescan = true;
        }
        Ok(Ok(Some(old)))
    }

    /// Puts `p` at its place, in place of any point there, keeping the outline, the elevations and
    /// the cells holding points in step.
    async fn put<T: Txn>(&mut self, run: &mut Run<'_, T>, p: SitePoint) -> Read<()> {
        let cell = Cell::of(p.at, self.width);
        let points = match self.points(run, cell).await? {
            Ok(points) => points,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if let Some(old) = points.at(p.at) {
            let lower = old.elevation == self.low && p.elevation.steps() > old.elevation.steps();
            let higher = old.elevation == self.high && p.elevation.steps() < old.elevation.steps();
            self.rescan |= lower || higher;
        }
        let mut list: Vec<SitePoint> = points
            .points()
            .iter()
            .filter(|q| q.at != p.at)
            .copied()
            .collect();
        list.push(p);
        let points = match Points::new(list) {
            Ok(points) => points,
            Err(e) => return Ok(Err(words(&self.name, &e))),
        };
        self.now.insert(cell, points);
        self.held.insert(cell);
        self.outline = outline_with(&self.outline, p.corner());
        if p.elevation.steps() < self.low.steps() {
            self.low = p.elevation;
        }
        if p.elevation.steps() > self.high.steps() {
            self.high = p.elevation;
        }
        Ok(Ok(()))
    }

    /// The lowest and highest elevations of every point, every cell holding points read.
    async fn range<T: Txn>(&mut self, run: &mut Run<'_, T>) -> Read<Option<(Length, Length)>> {
        let mut range: Option<(Length, Length)> = None;
        for cell in self.held.clone() {
            let points = match self.points(run, cell).await? {
                Ok(points) => points,
                Err(refusal) => return Ok(Err(refusal)),
            };
            if let Some((lo, hi)) = points.range() {
                range = Some(match range {
                    None => (lo, hi),
                    Some((a, b)) => (
                        if lo.steps() < a.steps() { lo } else { a },
                        if hi.steps() > b.steps() { hi } else { b },
                    ),
                });
            }
        }
        Ok(Ok(range))
    }

    /// Writes what the command changed, if construct-site takes the site it makes: the site's
    /// record when it changed, each changed cell's points (taken away when it holds none), and
    /// the tiles the outline comes to reach or no longer reaches; one claim on the site.
    async fn finish<T: Txn>(mut self, run: &mut Run<'_, T>) -> Answer {
        if self.rescan {
            match self.range(run).await? {
                Ok(Some((low, high))) => {
                    self.low = low;
                    self.high = high;
                }
                Ok(None) => {
                    return Ok(Err(words(&self.name, &SiteError::TooFew { count: 0 })));
                }
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
        let name = self.name.clone();
        let fault = |e: SiteError| words(&name, &e);
        let site = match self.site.with_ground(
            self.outline.clone(),
            self.low,
            self.high,
            self.held.clone(),
        ) {
            Ok(site) => site,
            Err(e) => return Ok(Err(fault(e))),
        };
        let mut written = Vec::new();
        for (cell, points) in &self.now {
            let before = self.read.get(cell).and_then(|(hash, _)| hash.clone());
            if points.is_empty() {
                written.push((cell, None, before));
                continue;
            }
            match points_record(
                &self.id,
                run.document,
                &self.name,
                self.width,
                *cell,
                points,
            ) {
                Ok(record) => written.push((cell, Some(record), before)),
                Err(e) => return Ok(Err(fault(e))),
            }
        }
        let (old_tiles, new_tiles) = match (self.site.tiles(), site.tiles()) {
            (Ok(old), Ok(new)) => (
                old.into_iter().collect::<BTreeSet<Cell>>(),
                new.into_iter().collect::<BTreeSet<Cell>>(),
            ),
            (Err(e), _) | (_, Err(e)) => return Ok(Err(fault(e))),
        };
        let mut added = Vec::new();
        for cell in new_tiles.difference(&old_tiles) {
            match tile_record(&self.id, run.document, &self.name, *cell) {
                Ok(record) => added.push(record),
                Err(e) => return Ok(Err(fault(e))),
            }
        }
        let ids: Vec<Id> = added.iter().map(|record| record.id.clone()).collect();
        if let Err(refusal) = run.free(&ids).await? {
            return Ok(Err(refusal));
        }
        let claim = match run.claim(&self.id).await? {
            Ok(claim) => claim,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let mut changes = Vec::new();
        if site != self.site {
            match with_site(self.record.clone(), &site) {
                Ok(record) => {
                    run.write(&record, Some(self.hash.clone()), &mut changes)
                        .await?;
                }
                Err(e) => return Ok(Err(fault(e))),
            }
        }
        for (cell, record, before) in written {
            match record {
                Some(record) => run.write(&record, before, &mut changes).await?,
                None => {
                    if let Some(id) = points_id(&self.id, *cell) {
                        run.remove(&id, &mut changes).await?;
                    }
                }
            }
        }
        for record in &added {
            run.write(record, None, &mut changes).await?;
        }
        for cell in old_tiles.difference(&new_tiles) {
            if let Some(id) = tile_id(&self.id, *cell) {
                run.remove(&id, &mut changes).await?;
            }
        }
        let claim = claims::take(run.txn, run.project, run.document, &self.id, claim).await?;
        Ok(Ok(Applied {
            changes,
            claims: vec![claim],
            ..Applied::default()
        }))
    }
}

/// `site.point` and `site.point.delete`.
async fn point_change<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let (hash, record, site) = match run.site(args.element.clone()).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut work = Work::of(hash, record, site);
    let name = work.name.clone();
    if run.edit.cmd == "site.point.delete" {
        let at = match place_of(args.x.as_deref(), args.y.as_deref(), "") {
            Ok(at) => at,
            Err(refusal) => return Ok(Err(refusal)),
        };
        return match work.take(run, at).await? {
            Ok(Some(_)) => work.finish(run).await,
            Ok(None) => Ok(Err(words(&name, &SiteError::NoPoint { at: place(at) }))),
            Err(refusal) => Ok(Err(refusal)),
        };
    }
    let p = match point(
        args.x.as_deref(),
        args.y.as_deref(),
        args.elevation.as_deref(),
        "",
        &name,
    ) {
        Ok(p) => p,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let from = match (&args.from_x, &args.from_y) {
        (None, None) => None,
        _ => match place_of(args.from_x.as_deref(), args.from_y.as_deref(), "from_") {
            Ok(from) => Some(from),
            Err(refusal) => return Ok(Err(refusal)),
        },
    };
    if let Some(from) = from.filter(|from| *from != p.at) {
        match work.take(run, from).await? {
            Ok(Some(_)) => {}
            Ok(None) => return Ok(Err(words(&name, &SiteError::NoPoint { at: place(from) }))),
            Err(refusal) => return Ok(Err(refusal)),
        }
        let cell = Cell::of(p.at, work.width);
        match work.points(run, cell).await? {
            Ok(points) if points.at(p.at).is_some() => {
                return Ok(Err(words(
                    &name,
                    &SiteError::PointsMeet { at: place(p.at) },
                )));
            }
            Ok(_) => {}
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
    match work.put(run, p).await? {
        Ok(()) => work.finish(run).await,
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// Every point of `site` (record `id`, named `name`), each cell holding points read.
async fn every_point<T: Txn>(
    run: &mut Run<'_, T>,
    id: &Id,
    site: &Site,
    name: &str,
) -> Read<Points> {
    let width = site.cell().steps();
    let mut all = Vec::new();
    for cell in site.held() {
        match run.cell(id, width, *cell, name).await? {
            Ok((_, points)) => all.extend_from_slice(points.points()),
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
    Ok(Points::new(all).map_err(|e| words(name, &e)))
}

/// Every record ID of `site` (record `id`): its own, its cells' points and its tiles.
fn every_id(id: &Id, site: &Site) -> Vec<Id> {
    let mut out = vec![id.clone()];
    out.extend(site.held().iter().filter_map(|cell| points_id(id, *cell)));
    out.extend(
        site.tiles()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|cell| tile_id(id, cell)),
    );
    out
}

/// `site.set`.
async fn set<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let (hash, record, site) = match run.site(args.element.clone()).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let id = record.id.clone();
    let none = [
        &args.name,
        &args.cell,
        &args.thickness,
        &args.material,
        &args.interval,
    ]
    .iter()
    .all(|a| a.is_none())
        && args.major.is_none();
    if none {
        return Ok(Err(
            "This command needs a name, a cell size, a thickness, a material, an interval or a \
             major count."
                .to_owned(),
        ));
    }
    let name = args.name.clone().unwrap_or_else(|| record.name.clone());
    let settings = match settings_of(&args, &site.settings(), &name) {
        Ok(settings) => settings,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let claim = match run.claim(&id).await? {
        Ok(claim) => claim,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut changes = Vec::new();
    if settings.cell == site.cell() && name == record.name {
        // The settings alone: the site's record, which every tile reads.
        let next = match site.with_settings(settings) {
            Ok(next) => next,
            Err(e) => return Ok(Err(words(&name, &e))),
        };
        match with_site(record, &next) {
            Ok(record) => run.write(&record, Some(hash), &mut changes).await?,
            Err(e) => return Ok(Err(words(&name, &e))),
        }
    } else {
        // Another name or cell size: every record of the site made again.
        let points = match every_point(run, &id, &site, &record.name).await? {
            Ok(points) => points,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let made = Site::of_points(settings, &points)
            .map_err(|e| words(&name, &e))
            .and_then(|again| every_record(&id, run.document, &name, &again, &points));
        let made = match made {
            Ok(made) => made,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let kept: BTreeSet<Id> = made.iter().map(|record| record.id.clone()).collect();
        let old = every_id(&id, &site);
        let had: BTreeSet<&Id> = old.iter().collect();
        let fresh: Vec<Id> = kept
            .iter()
            .filter(|new| !had.contains(new))
            .cloned()
            .collect();
        if let Err(refusal) = run.free(&fresh).await? {
            return Ok(Err(refusal));
        }
        // The site's record and its cells' points first, old ones taken away, then its tiles: the
        // regenerator builds a tile written after every other change once, from them all.
        let old_tiles: BTreeSet<Id> = site
            .tiles()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|cell| tile_id(&id, cell))
            .collect();
        for tiles in [false, true] {
            for record in made
                .iter()
                .filter(|record| is_tile_recipe(&record.recipe) == tiles)
            {
                let before = run.read(&record.id).await?.map(|(hash, _)| hash);
                run.write(record, before, &mut changes).await?;
            }
            for gone in old
                .iter()
                .filter(|old| !kept.contains(*old) && old_tiles.contains(*old) == tiles)
            {
                run.remove(gone, &mut changes).await?;
            }
        }
    }
    let claim = claims::take(run.txn, run.project, run.document, &id, claim).await?;
    Ok(Ok(Applied {
        changes,
        claims: vec![claim],
        ..Applied::default()
    }))
}

/// `site.delete`: every record of the site taken away, and its claim let go.
async fn delete<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let (_, record, site) = match run.site(args.element.clone()).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Err(refusal) = run.claim(&record.id).await? {
        return Ok(Err(refusal));
    }
    let mut changes = Vec::new();
    for id in every_id(&record.id, &site) {
        run.remove(&id, &mut changes).await?;
    }
    let claim: ClaimChange =
        claims::release(run.txn, run.project, run.document, &record.id).await?;
    Ok(Ok(Applied {
        changes,
        claims: vec![claim],
        ..Applied::default()
    }))
}

/// The part of a generic command's arguments these rules read.
#[derive(Deserialize, Default)]
struct GenericArgs {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    kind: Option<String>,
    recipe: Option<construct_model::geometry::Recipe>,
    #[serde(default)]
    elements: Vec<String>,
}

/// The words for a site made another way.
const BY_SITE_CREATE: &str = "A site is made with site.create, which checks it as a site.";

/// Whether `recipe` is one of a site's records'.
fn a_site_recipe(recipe: &construct_model::geometry::Recipe) -> bool {
    recipe.owner == "construct" && [SITE_OP, POINTS_OP, TILE_OP].contains(&recipe.op.as_str())
}

/// The words refusing a generic command of the site record `record`, or one of its parts.
fn behind(record: &Element) -> String {
    if record.kind == SITE_KIND {
        format!(
            "{} is a site: its points are changed with site.point and site.point.delete, its \
             name and settings with site.set, and it is deleted with site.delete, which keep its \
             ground in step.",
            record.name
        )
    } else {
        format!(
            "{} is part of a site, changed and deleted only with the site's own commands, which \
             keep its ground in step.",
            record.name
        )
    }
}

/// The site rules of the generic commands, asked before one runs: a site is made by
/// `site.create`, not `element.create` of any of its kinds or recipes; its records are moved,
/// changed and deleted by the site commands alone, not by `element.move`, `element.set`,
/// `element.delete` or `modify.*`; and it is tied to no level, so `level.tie` and `level.top` of
/// one are refused. The inner error is the refusal. An edit these rules have nothing to say of
/// (another command, arguments that do not read, an element that is not there) is left to the
/// command, which answers it as it always has.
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
    let cmd = edit.cmd.as_str();
    if cmd == "element.create" {
        let kind = args.kind.as_deref().is_some_and(|kind| {
            [
                SITE_KIND,
                construct_site::POINTS_KIND,
                construct_site::TILE_KIND,
            ]
            .contains(&kind)
        });
        return Ok(if kind || args.recipe.as_ref().is_some_and(a_site_recipe) {
            Err(BY_SITE_CREATE.to_owned())
        } else {
            Ok(())
        });
    }
    let named: Vec<Id> = match cmd {
        "element.move" | "element.set" | "element.delete" | "level.tie" | "level.top" => {
            args.element.into_iter().collect()
        }
        _ if crate::cloud::modify::is_command(cmd) => args
            .elements
            .iter()
            .filter_map(|text| Id::parse(text).ok())
            .collect(),
        _ => Vec::new(),
    };
    for id in named {
        let Some((_, record)) = records::read_element(txn, project, &edit.target, &id).await?
        else {
            if cmd == "element.set" && args.recipe.as_ref().is_some_and(a_site_recipe) {
                return Ok(Err(BY_SITE_CREATE.to_owned()));
            }
            continue;
        };
        if is_site_part(&record) {
            return Ok(Err(if cmd == "level.tie" || cmd == "level.top" {
                format!(
                    "{} stands at its points' elevations from the project's zero, so it is tied \
                     to no level.",
                    record.name
                )
            } else {
                behind(&record)
            }));
        }
        if cmd == "element.set" && args.recipe.as_ref().is_some_and(a_site_recipe) {
            return Ok(Err(BY_SITE_CREATE.to_owned()));
        }
    }
    Ok(Ok(()))
}
