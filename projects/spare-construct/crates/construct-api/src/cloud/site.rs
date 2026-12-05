//! The commands that make and change a site (job 14.16, CON-A17-F1-P1): the ground as solids from
//! its survey points, a cell of its grid to a tile, and its contours. They go through the same
//! edit log as `element.*`, with the same access check (`model.edit`) and the same claims: a site
//! another person is working on is refused, and one person's edits land in log order. Each is one
//! entry listing every record it writes or takes away, so one undo takes back all of it
//! ([`crate::cloud::undo`]).
//!
//! A site is many records (construct-site's FORMAT.md): its own (settings and lowest elevation),
//! its outline's, its summary's (highest elevation and the blocks holding points), one for each
//! block of 4 by 4 cells its outline reaches (which cells hold points, and how the outline reaches
//! each), one for the points of each cell that holds any, and one tile for each cell its outline
//! reaches into. A command's work grows with what it changes, not with the site: a point added,
//! moved or taken away reads and writes the cells it stands in and their blocks (and, when it was a
//! corner of the outline, the cells under the corner's triangle, to find the outline without it;
//! when it was the lowest or highest, every cell holding points, to find the new one). It rewrites
//! the site's own record only when the lowest elevation changes, the outline's only when the
//! outline does, the summary only when the highest elevation or the blocks holding points change,
//! a block only when one of its cells comes to hold points or no longer does or the outline comes
//! to reach it another way, and adds or takes away only the tiles the outline comes to reach or no
//! longer reaches. The tiles are worked out by the regenerator (construct-regen's `sites`), each
//! from the records round it, so a change to a point inside the outline builds again only the
//! tiles near it.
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
//! | `site.create` | `element`, `name` (default the ID), `points` (at most [`MOST_SENT`]), and any of `cell` (default 50 m), `thickness` (default 1 m), `material` (default `earth-average`), `interval` (default 1 m), `major` (default 5), `longest` (the longest side a triangle of its ground may have, default none: every side kept; note CON-A17-F1-P4) | A new site: its record, its outline, its summary, its blocks, its cells' points, its tiles |
//! | `site.point` | `element`, `x`, `y`, `elevation`, and `from_x` and `from_y` to move a point | A point added at its place, or the point there given that elevation; with `from_*`, the point there moved |
//! | `site.points` | `element`, `points` (at most [`MOST_SENT`]) | Each point added at its place, or the point there given its elevation: a survey of more than [`MOST_SENT`] points is one `site.create` and a `site.points` for each [`MOST_SENT`] more |
//! | `site.point.delete` | `element`, `x`, `y` | The point there taken away, and the segments of breaklines ending at it |
//! | `site.breaklines` | `element`, `lines` (each two or more `{"x":<length>,"y":<length>}`, the places of the site's points, at most [`MOST_SENT`] segments in all) | Each segment from one corner to the next kept as an edge of the ground's triangles, in the records of the cells its line meets (construct-site's `breaks`) |
//! | `site.breaklines.delete` | `element`, `lines` (as `site.breaklines` sends them) | Each such segment taken away |
//! | `site.subdivision` | `element`, `subdivision` (the sub-division's own ID), and for a new one `rings` (one or more, each three or more `{"x":<length>,"y":<length>}`) and `material`, with `name` (default the ID) and `elevation` (a pad's, typed; empty for plain ground); for one there already any of those | The sub-division made, or drawn again: its record, the lists of the blocks it reaches, the site's listing of those blocks and the site's sub-divided mark |
//! | `site.subdivision.delete` | `element`, `subdivision` | The sub-division taken away, and the lists, the listing and the mark with it |
//! | `site.set` | `element` and any of `name`, `cell`, `thickness`, `material`, `interval`, `major`, `longest` (`""` for none) | Those changed; a new name or cell size rewrites every record of the site |
//! | `site.delete` | `element` | Every record of the site taken away, its sub-divisions too |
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
//! A breakline (note CON-A17-F1-P4) is a line the ground's triangles follow, a kerb or the top of a
//! bank, from point to point of the site. Its segments are refused, in construct-site's words, when
//! a corner is not a point of the site, two corners in a row stand at one place, a segment is there
//! already, meets another other than at an end they share, or passes over a point that is not one
//! of its ends; a point added or moved onto a segment's middle is refused the same way. A point
//! moved takes the segments ending at it along, checked again; a point given another elevation
//! gives it to them; a point taken away takes them away. A cell only breaklines meet has a record
//! with no points, and counts as holding points in its block and the summary, so a tile reads it.
//!
//! A sub-division (piece A135, construct-site's `subdivision`) is a path, a lawn or a bed drawn on
//! a site's ground as an outline in plan, one or more rings (a ring inside another a hole), of its
//! own material: the ground inside it is built of that material in the site's tiles. Its corners
//! need not be points of the site, and the ground cuts it at the site's edge. Two sub-divisions of
//! a site may share sides but no ground: one overlapping another is refused, naming the other. A
//! command reads only the blocks the sub-division reaches (and reached), and the sub-divisions
//! those list, so its work grows with the sub-division, not the site. The first sub-division marks
//! the site's own record, so every tile is built again once; the last taken away clears the mark.
//! An ID kept for the site's own records (`<site>.` and more) is refused as a sub-division's.
//!
//! The generic commands do not go behind these ([`generic_rules`]): `element.create` of any of a
//! site's kinds or recipes; `element.move`, `element.set` and `element.delete` of any of a site's
//! records; `level.tie` and `level.top` of one; and `modify.*` of a selection holding one are
//! refused, naming what to do instead.

use crate::cloud::elements::{ElementTool, write_record};
use crate::cloud::levels::LevelTool;
use crate::cloud::modify::{self, ModifyTool};
use crate::cloud::tool::Tool;
use construct_levels::parse_length;
use construct_materials::{MaterialId, Materials};
use construct_model::element::Element;
use construct_params::{Length, Units};
use construct_regen::parameters as records;
use construct_site::{
    BLOCK_KIND, BLOCK_OP, Block, Breaks, Cell, Class, ContourRule, DEFAULT_CELL, DEFAULT_MATERIAL,
    DEFAULT_THICKNESS, INDEX_KIND, INDEX_OP, LISTING_KIND, LISTING_OP, Mark, Marks, OUTLINE_KIND,
    OUTLINE_OP, POINTS_KIND, POINTS_OP, Point, Points, SITE_KIND, SITE_OP, SUBDIVISION_KIND,
    SUBDIVISION_OP, SUMMARY_KIND, SUMMARY_OP, Segment, Settings, Site, SiteError, SitePoint,
    Subdivision, TILE_KIND, TILE_OP, block_id, block_record, cell_of_record, cell_record,
    cells_meeting, cells_of_segment, cells_of_triangle, check_breaks, check_point, edge_cells,
    index_id, index_of, index_record, is_site, is_site_part, is_subdivision_part, is_tile_recipe,
    line, listing_id, listing_of, listing_record, marks_of, outline_hole, outline_id,
    outline_record, outline_with, outline_without, place, points_id, segment, site_of_records,
    site_record, subdivision_of, subdivision_record, summary_id, summary_record, tile_id,
    tile_record, with_site, with_subdivided,
};
use kit_core::Id;
use kit_ops::{Change, Claim, ClaimChange, Edit};
use kit_store::{Place, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Context as Ordered, Outcome, claims};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// Every command here.
pub const COMMANDS: [&str; 10] = [
    "site.create",
    "site.point",
    "site.points",
    "site.point.delete",
    "site.breaklines",
    "site.breaklines.delete",
    "site.subdivision",
    "site.subdivision.delete",
    "site.set",
    "site.delete",
];

/// The most points one `site.create` sends, and the most segments one `site.breaklines` sends, so
/// that one entry of the log stays a few megabytes.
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

/// One corner of a breakline as `site.breaklines` sends it: its place as typed text.
#[derive(Deserialize)]
struct PlaceArgs {
    x: Option<String>,
    y: Option<String>,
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
    longest: Option<String>,
    lines: Option<Vec<Vec<PlaceArgs>>>,
    #[serde(default, with = "kit_ops::id::option")]
    subdivision: Option<Id>,
    rings: Option<Vec<Vec<PlaceArgs>>>,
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
        longest: match args.longest.as_deref() {
            Some("") => None,
            Some(text) => Some(length(Some(text), "longest side kept")?),
            None => current.longest,
        },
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

    /// The site `element` names, as it is now, from its own record, its outline's and its
    /// summary's.
    async fn site(&mut self, element: Option<Id>) -> Read<Found> {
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
                .filter(|_| is_site_part(&record) || is_subdivision_part(&record));
            return Ok(Err(match site {
                Some(site) => format!("{id} is part of the site {site}: send the site's own ID."),
                None => format!("{} is not a site.", record.name),
            }));
        }
        let (outline_hash, outline) =
            match self.part(outline_id(&id), &record.name, "outline").await? {
                Ok(found) => found,
                Err(refusal) => return Ok(Err(refusal)),
            };
        let (summary_hash, summary) =
            match self.part(summary_id(&id), &record.name, "summary").await? {
                Ok(found) => found,
                Err(refusal) => return Ok(Err(refusal)),
            };
        Ok(site_of_records(&record, &outline, &summary)
            .map(|(site, held)| Found {
                hash,
                record: record.clone(),
                site,
                outline: outline_hash,
                summary: summary_hash,
                held,
            })
            .map_err(|e| words(&record.name, &e)))
    }

    /// The record `id` of a site named `name` (its `what`), and its hash: one every site has.
    async fn part(&mut self, id: Option<Id>, name: &str, what: &str) -> Read<(Id, Element)> {
        let Some(id) = id else {
            return Ok(Err(words(name, &SiteError::IdLong)));
        };
        Ok(self
            .read(&id)
            .await?
            .ok_or_else(|| format!("{name}: its {what} is not in this document")))
    }

    /// The marks of block `block` of the site `site` (named `name`), and its record's hash; every
    /// cell outside and holding none for a block with no record.
    async fn marks(&mut self, site: &Id, block: Block, name: &str) -> Read<(Option<Id>, Marks)> {
        let Some(id) = block_id(site, block) else {
            return Ok(Err(words(name, &SiteError::IdLong)));
        };
        Ok(match self.read(&id).await? {
            None => Ok((None, Marks::outside(block))),
            Some((hash, record)) => marks_of(&record, site, block)
                .map(|marks| (Some(hash), marks))
                .map_err(|e| words(name, &e)),
        })
    }

    /// The points of cell `cell` of the site `site` (cells `width` steps across, named `name`),
    /// the segments of breaklines meeting it, and its record's hash; none for a cell with no
    /// record.
    async fn cell(
        &mut self,
        site: &Id,
        width: i64,
        cell: Cell,
        name: &str,
    ) -> Read<(Option<Id>, Points, Breaks)> {
        let Some(id) = points_id(site, cell) else {
            return Ok(Err(words(name, &SiteError::IdLong)));
        };
        Ok(match self.read(&id).await? {
            None => Ok((None, Points::default(), Breaks::default())),
            Some((hash, record)) => cell_of_record(&record, site, width, cell)
                .map(|(points, breaks)| (Some(hash), points, breaks))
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

    /// The blocks the listing of the site `site` (named `name`) names, and its record's hash;
    /// none for a site with no listing.
    async fn listing(&mut self, site: &Id, name: &str) -> Read<(Option<Id>, BTreeSet<Block>)> {
        let Some(id) = listing_id(site) else {
            return Ok(Err(words(name, &SiteError::IdLong)));
        };
        Ok(match self.read(&id).await? {
            None => Ok((None, BTreeSet::new())),
            Some((hash, record)) => listing_of(&record, site)
                .map(|listed| (Some(hash), listed))
                .map_err(|e| words(name, &e)),
        })
    }

    /// The sub-divisions block `block` of the site `site` (named `name`) lists, and its record's
    /// hash; none for a block with no record.
    async fn listed(&mut self, site: &Id, block: Block, name: &str) -> Read<Listed> {
        let Some(id) = index_id(site, block) else {
            return Ok(Err(words(name, &SiteError::IdLong)));
        };
        Ok(match self.read(&id).await? {
            None => Ok((None, BTreeSet::new())),
            Some((hash, record)) => index_of(&record, site, block)
                .map(|ids| (Some(hash), ids))
                .map_err(|e| words(name, &e)),
        })
    }

    /// The sub-division `id` of the site `site` (named `name`): its record's hash, its record and
    /// it; none when there is no record `id`. A record of another kind, or a sub-division of
    /// another site, is refused.
    async fn division(&mut self, site: &Id, id: &Id, name: &str) -> Read<Option<Division>> {
        let Some((hash, record)) = self.read(id).await? else {
            return Ok(Ok(None));
        };
        if record.kind != SUBDIVISION_KIND {
            return Ok(Err(format!("{id} is not a sub-division of {name}.")));
        }
        Ok(match subdivision_of(&record) {
            Ok(sub) if sub.site() == site => Ok(Some((hash, record, sub))),
            Ok(_) => Err(format!("{id} is not a sub-division of {name}.")),
            Err(e) => Err(words(name, &e)),
        })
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
        "site.points" => points_added(&mut run, args).await,
        "site.breaklines" => breaklines_added(&mut run, args).await,
        "site.breaklines.delete" => breaklines_taken(&mut run, args).await,
        "site.subdivision" => subdivision(&mut run, args).await,
        "site.subdivision.delete" => subdivision_taken(&mut run, args).await,
        "site.set" => set(&mut run, args).await,
        "site.delete" => delete(&mut run, args).await,
        other => Ok(Err(format!("Unknown command {other}."))),
    }
}

/// What a block lists: its record's hash (none: no record) and the sub-divisions it lists.
type Listed = (Option<Id>, BTreeSet<Id>);

/// A sub-division as it is now: its record's hash, its record and it.
type Division = (Id, Element, Subdivision);

/// A site as it is now: its own record and its hash, the site, its outline's and its summary's
/// hashes, and the blocks holding points.
struct Found {
    hash: Id,
    record: Element,
    site: Site,
    outline: Id,
    summary: Id,
    held: BTreeSet<Block>,
}

/// Every record of a new site, or a site made again: its own, its outline, its summary, its
/// blocks, its cells' points and breaklines (`breaks`, each segment in every cell it meets), its
/// tiles, each named `name`.
fn every_record(
    id: &Id,
    document: &Id,
    name: &str,
    site: &Site,
    points: &Points,
    breaks: &Breaks,
) -> Result<Vec<Element>, String> {
    let fault = |e: SiteError| words(name, &e);
    let width = site.cell().steps();
    let mut by_cell: BTreeMap<Cell, Vec<SitePoint>> = BTreeMap::new();
    for p in points.points() {
        by_cell.entry(site.cell_of(p.at)).or_default().push(*p);
    }
    let mut crossed: BTreeMap<Cell, Vec<Segment>> = BTreeMap::new();
    for s in breaks.segments() {
        for cell in cells_of_segment(*s, width) {
            by_cell.entry(cell).or_default();
            crossed.entry(cell).or_default().push(*s);
        }
    }
    let cells: BTreeSet<Cell> = by_cell.keys().copied().collect();
    let blocks: BTreeSet<Block> = cells.iter().map(|cell| Block::of(*cell)).collect();
    let (_, high) = site.range();
    let mut out = vec![
        site_record(id, document, name, site).map_err(fault)?,
        outline_record(id, document, name, site).map_err(fault)?,
        summary_record(id, document, name, high, &blocks).map_err(fault)?,
    ];
    for marks in site.marks(&cells).values() {
        out.extend(block_record(id, document, name, marks).map_err(fault)?);
    }
    for (cell, held) in by_cell {
        let held = Points::new(held).map_err(fault)?;
        let crossing = Breaks::new(crossed.remove(&cell).unwrap_or_default()).map_err(fault)?;
        out.push(cell_record(id, document, name, width, cell, &held, &crossing).map_err(fault)?);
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
        let points = sent_points(args.points.as_deref(), "site.create", &name)?;
        let plain = Settings {
            cell: DEFAULT_CELL,
            thickness: DEFAULT_THICKNESS,
            material: material(DEFAULT_MATERIAL)?,
            contours: ContourRule::DEFAULT,
            longest: None,
        };
        let settings = settings_of(&args, &plain, &name)?;
        let site = Site::of_points(settings, &points).map_err(|e| words(&name, &e))?;
        every_record(&id, run.document, &name, &site, &points, &Breaks::default())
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

/// A record a command writes, with its record's hash before (none: a new one), or takes away.
enum Put {
    Write(Box<Element>, Option<Id>),
    Remove(Id),
}

/// A site as a point command changes it: the cells and blocks read, the cells changed, and the
/// outline and elevations kept in step.
struct Work {
    id: Id,
    name: String,
    width: i64,
    found: Found,
    /// Each cell read: its record's hash (none: no record), its points and the segments of
    /// breaklines meeting it.
    read: BTreeMap<Cell, (Option<Id>, Points, Breaks)>,
    /// Each cell whose points changed: its points now.
    now: BTreeMap<Cell, Points>,
    /// Each cell whose segments of breaklines changed: its segments now.
    now_breaks: BTreeMap<Cell, Breaks>,
    /// The segments of breaklines taken away with a point taken away.
    cut: Vec<Segment>,
    /// Each block read: its record's hash (none: no record) and its marks.
    blocks: BTreeMap<Block, (Option<Id>, Marks)>,
    outline: Vec<[i64; 3]>,
    low: Length,
    high: Length,
    /// Whether the lowest or highest point was taken away or moved, so every cell holding points
    /// is read for the new ones.
    rescan: bool,
}

impl Work {
    fn of(found: Found) -> Self {
        let (low, high) = found.site.range();
        Self {
            id: found.record.id.clone(),
            name: found.record.name.clone(),
            width: found.site.cell().steps(),
            outline: found.site.outline().to_vec(),
            found,
            read: BTreeMap::new(),
            now: BTreeMap::new(),
            now_breaks: BTreeMap::new(),
            cut: Vec::new(),
            blocks: BTreeMap::new(),
            low,
            high,
            rescan: false,
        }
    }

    /// The marks of `block` as they were before the command.
    async fn marks<T: Txn>(&mut self, run: &mut Run<'_, T>, block: Block) -> Read<Marks> {
        if !self.blocks.contains_key(&block) {
            match run.marks(&self.id, block, &self.name).await? {
                Ok(found) => {
                    self.blocks.insert(block, found);
                }
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
        Ok(Ok(self.blocks.get(&block).map_or_else(
            || Marks::outside(block),
            |(_, marks)| marks.clone(),
        )))
    }

    /// Whether `cell`, changed by the command, holds points or segments of breaklines now; `None`
    /// for a cell it has not changed. A changed cell was read first.
    fn holds_now(&self, cell: Cell) -> Option<bool> {
        if !self.now.contains_key(&cell) && !self.now_breaks.contains_key(&cell) {
            return None;
        }
        let read = self.read.get(&cell);
        let points = self.now.get(&cell).or_else(|| read.map(|(_, p, _)| p));
        let breaks = self
            .now_breaks
            .get(&cell)
            .or_else(|| read.map(|(_, _, b)| b));
        Some(points.is_some_and(|p| !p.is_empty()) || breaks.is_some_and(|b| !b.is_empty()))
    }

    /// Whether `cell` holds points or segments of breaklines as the command has it so far: a block
    /// the summary does not list holds none.
    async fn held<T: Txn>(&mut self, run: &mut Run<'_, T>, cell: Cell) -> Read<bool> {
        if let Some(holds) = self.holds_now(cell) {
            return Ok(Ok(holds));
        }
        let block = Block::of(cell);
        if !self.found.held.contains(&block) {
            return Ok(Ok(false));
        }
        Ok(self
            .marks(run, block)
            .await?
            .map(|marks| marks.mark(cell).held))
    }

    /// Reads `cell`'s record, once.
    async fn load<T: Txn>(&mut self, run: &mut Run<'_, T>, cell: Cell) -> Read<()> {
        if !self.read.contains_key(&cell) {
            match run.cell(&self.id, self.width, cell, &self.name).await? {
                Ok(found) => {
                    self.read.insert(cell, found);
                }
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
        Ok(Ok(()))
    }

    /// The points of `cell` as the command has them so far.
    async fn points<T: Txn>(&mut self, run: &mut Run<'_, T>, cell: Cell) -> Read<Points> {
        if let Some(points) = self.now.get(&cell) {
            return Ok(Ok(points.clone()));
        }
        if let Err(refusal) = self.load(run, cell).await? {
            return Ok(Err(refusal));
        }
        Ok(Ok(self
            .read
            .get(&cell)
            .map(|(_, points, _)| points.clone())
            .unwrap_or_default()))
    }

    /// The segments of breaklines meeting `cell` as the command has them so far.
    async fn breaks<T: Txn>(&mut self, run: &mut Run<'_, T>, cell: Cell) -> Read<Breaks> {
        if let Some(breaks) = self.now_breaks.get(&cell) {
            return Ok(Ok(breaks.clone()));
        }
        if let Err(refusal) = self.load(run, cell).await? {
            return Ok(Err(refusal));
        }
        Ok(Ok(self
            .read
            .get(&cell)
            .map(|(_, _, breaks)| breaks.clone())
            .unwrap_or_default()))
    }

    /// The point standing at `at`, as `[x, y, z]`.
    async fn corner<T: Txn>(&mut self, run: &mut Run<'_, T>, at: Point) -> Read<[i64; 3]> {
        let cell = Cell::of(at, self.width);
        Ok(match self.points(run, cell).await? {
            Ok(points) => points
                .at(at)
                .map(SitePoint::corner)
                .ok_or_else(|| words(&self.name, &SiteError::NoPoint { at: place(at) })),
            Err(refusal) => Err(refusal),
        })
    }

    /// The segments of breaklines ending at `at`, as the command has them so far.
    async fn ending<T: Txn>(&mut self, run: &mut Run<'_, T>, at: Point) -> Read<Vec<Segment>> {
        let cell = Cell::of(at, self.width);
        Ok(self.breaks(run, cell).await?.map(|breaks| {
            breaks
                .segments()
                .iter()
                .filter(|s| s.iter().any(|end| end[0] == at.x && end[1] == at.y))
                .copied()
                .collect()
        }))
    }

    /// Takes the segments `gone` away from every cell each meets.
    async fn drop_breaks<T: Txn>(&mut self, run: &mut Run<'_, T>, gone: &[Segment]) -> Read<()> {
        for s in gone {
            for cell in cells_of_segment(*s, self.width) {
                let breaks = match self.breaks(run, cell).await? {
                    Ok(breaks) => breaks,
                    Err(refusal) => return Ok(Err(refusal)),
                };
                let rest: Vec<Segment> = breaks
                    .segments()
                    .iter()
                    .filter(|t| *t != s)
                    .copied()
                    .collect();
                match Breaks::new(rest) {
                    Ok(rest) => {
                        self.now_breaks.insert(cell, rest);
                    }
                    Err(e) => return Ok(Err(words(&self.name, &e))),
                }
            }
        }
        Ok(Ok(()))
    }

    /// Puts the segments `new` in every cell each meets, unchecked.
    async fn put_breaks<T: Txn>(&mut self, run: &mut Run<'_, T>, new: &[Segment]) -> Read<()> {
        for s in new {
            for cell in cells_of_segment(*s, self.width) {
                let breaks = match self.breaks(run, cell).await? {
                    Ok(breaks) => breaks,
                    Err(refusal) => return Ok(Err(refusal)),
                };
                let mut list = breaks.segments().to_vec();
                list.push(*s);
                match Breaks::new(list) {
                    Ok(list) => {
                        self.now_breaks.insert(cell, list);
                    }
                    Err(e) => return Ok(Err(words(&self.name, &e))),
                }
            }
        }
        Ok(Ok(()))
    }

    /// Adds the segments `new` to every cell each meets once construct-site's checks pass against
    /// the segments and points of those cells.
    async fn add_breaks<T: Txn>(&mut self, run: &mut Run<'_, T>, new: &[Segment]) -> Read<()> {
        let cells: BTreeSet<Cell> = new
            .iter()
            .flat_map(|s| cells_of_segment(*s, self.width))
            .collect();
        let mut near: BTreeSet<Segment> = BTreeSet::new();
        let mut points: Vec<[i64; 3]> = Vec::new();
        for cell in cells {
            match self.held(run, cell).await? {
                Ok(true) => {}
                Ok(false) => continue,
                Err(refusal) => return Ok(Err(refusal)),
            }
            match self.breaks(run, cell).await? {
                Ok(breaks) => near.extend(breaks.segments().iter().copied()),
                Err(refusal) => return Ok(Err(refusal)),
            }
            match self.points(run, cell).await? {
                Ok(held) => points.extend(held.points().iter().map(SitePoint::corner)),
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
        let near: Vec<Segment> = near.into_iter().collect();
        if let Err(e) = check_breaks(new, &near, &points, self.width) {
            return Ok(Err(words(&self.name, &e)));
        }
        self.put_breaks(run, new).await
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
        self.now.insert(cell, rest);
        let spot = [at.x, at.y];
        let mut found = Vec::new();
        if let Some(hole) = outline_hole(&self.outline, spot) {
            for near in cells_of_triangle(hole, self.width) {
                match self.held(run, near).await? {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(refusal) => return Ok(Err(refusal)),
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
        let ending = match self.ending(run, at).await? {
            Ok(ending) => ending,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if let Err(refusal) = self.drop_breaks(run, &ending).await? {
            return Ok(Err(refusal));
        }
        self.cut.extend(ending);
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
        if let Some(old) = points.at(p.at).copied() {
            let lower = old.elevation == self.low && p.elevation.steps() > old.elevation.steps();
            let higher = old.elevation == self.high && p.elevation.steps() < old.elevation.steps();
            self.rescan |= lower || higher;
            if old.elevation != p.elevation {
                // Its segments of breaklines take its new elevation.
                let ending = match self.ending(run, p.at).await? {
                    Ok(ending) => ending,
                    Err(refusal) => return Ok(Err(refusal)),
                };
                let moved: Vec<Segment> = ending
                    .iter()
                    .map(|s| reended(*s, p.at, p.corner()))
                    .collect();
                if let Err(refusal) = self.drop_breaks(run, &ending).await? {
                    return Ok(Err(refusal));
                }
                if let Err(refusal) = self.put_breaks(run, &moved).await? {
                    return Ok(Err(refusal));
                }
            }
        } else {
            let breaks = match self.breaks(run, cell).await? {
                Ok(breaks) => breaks,
                Err(refusal) => return Ok(Err(refusal)),
            };
            if let Err(e) = check_point([p.at.x, p.at.y], breaks.segments()) {
                return Ok(Err(words(&self.name, &e)));
            }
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
        self.outline = outline_with(&self.outline, p.corner());
        self.low = self.low.min(p.elevation);
        self.high = self.high.max(p.elevation);
        Ok(Ok(()))
    }

    /// The lowest and highest elevations of every point, every cell holding points read: those
    /// of the blocks the summary lists, and those the command changed.
    async fn range<T: Txn>(&mut self, run: &mut Run<'_, T>) -> Read<Option<(Length, Length)>> {
        let mut cells: BTreeSet<Cell> = self.now.keys().copied().collect();
        for block in self.found.held.clone() {
            match self.marks(run, block).await? {
                Ok(marks) => cells.extend(marks.held()),
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
        let mut range: Option<(Length, Length)> = None;
        for cell in cells {
            let points = match self.points(run, cell).await? {
                Ok(points) => points,
                Err(refusal) => return Ok(Err(refusal)),
            };
            if let Some((lo, hi)) = points.range() {
                range = Some(match range {
                    None => (lo, hi),
                    Some((a, b)) => (lo.min(a), hi.max(b)),
                });
            }
        }
        Ok(Ok(range))
    }

    /// How the outline reaches each cell whose way may have changed with it, `site` the site the
    /// command makes: the cells on the old or the new outline's edge, and those one outline meets
    /// and the other does not ([`construct_site::site_marks`]'s reading); none when the outline is
    /// the same.
    fn classes(&self, site: &Site) -> BTreeMap<Cell, Class> {
        let mut out = BTreeMap::new();
        if site.outline() == self.found.site.outline() {
            return out;
        }
        let meeting = |ring: &[[i64; 3]]| -> BTreeSet<Cell> {
            cells_meeting(ring, self.width, false, u64::MAX)
                .unwrap_or_default()
                .into_iter()
                .collect()
        };
        let (old_meet, new_meet) = (meeting(self.found.site.outline()), meeting(site.outline()));
        let old_edge = edge_cells(self.found.site.outline(), self.width);
        let new_edge = edge_cells(site.outline(), self.width);
        for cell in old_edge
            .iter()
            .chain(&new_edge)
            .chain(old_meet.symmetric_difference(&new_meet))
        {
            let class = if !new_meet.contains(cell) {
                Class::Outside
            } else if new_edge.contains(cell) {
                Class::Edge
            } else {
                Class::Inside
            };
            out.insert(*cell, class);
        }
        out
    }

    /// The records of the blocks whose marks change, `site` being the site the command makes (a
    /// block left with every cell outside and holding none taken away), and the blocks holding
    /// points now.
    async fn blocks_changed<T: Txn>(
        &mut self,
        run: &mut Run<'_, T>,
        site: &Site,
    ) -> Read<(Vec<Put>, BTreeSet<Block>)> {
        let classes = self.classes(site);
        let touched: BTreeSet<Block> = classes
            .keys()
            .chain(self.now.keys())
            .chain(self.now_breaks.keys())
            .map(|cell| Block::of(*cell))
            .collect();
        let mut held = self.found.held.clone();
        let mut out = Vec::new();
        for block in touched {
            let old = match self.marks(run, block).await? {
                Ok(marks) => marks,
                Err(refusal) => return Ok(Err(refusal)),
            };
            let mut new = old.clone();
            for cell in block.cells() {
                let was = old.mark(cell);
                new.set(
                    cell,
                    Mark {
                        class: classes.get(&cell).copied().unwrap_or(was.class),
                        held: self.holds_now(cell).unwrap_or(was.held),
                    },
                );
            }
            if new.held().is_empty() {
                held.remove(&block);
            } else {
                held.insert(block);
            }
            if new == old {
                continue;
            }
            let before = self.blocks.get(&block).and_then(|(hash, _)| hash.clone());
            match block_record(&self.id, run.document, &self.name, &new) {
                Ok(Some(record)) => out.push(Put::Write(Box::new(record), before)),
                Ok(None) => out.extend(block_id(&self.id, block).map(Put::Remove)),
                Err(e) => return Ok(Err(words(&self.name, &e))),
            }
        }
        Ok(Ok((out, held)))
    }

    /// The site's own record when its lowest elevation changed, the outline's when the outline
    /// did, the summary when the highest elevation or the blocks holding points (`held`) did, and
    /// each changed cell's points and breaklines (taken away when it holds neither), `site` being
    /// the site the command makes.
    fn records(
        &self,
        document: &Id,
        site: &Site,
        held: &BTreeSet<Block>,
    ) -> Result<Vec<Put>, SiteError> {
        let was = &self.found;
        let mut out = Vec::new();
        if site.base() != was.site.base() {
            let record = with_site(was.record.clone(), site)?;
            out.push(Put::Write(Box::new(record), Some(was.hash.clone())));
        }
        if site.outline() != was.site.outline() {
            let record = outline_record(&self.id, document, &self.name, site)?;
            out.push(Put::Write(Box::new(record), Some(was.outline.clone())));
        }
        if site.range().1 != was.site.range().1 || *held != was.held {
            let record = summary_record(&self.id, document, &self.name, site.range().1, held)?;
            out.push(Put::Write(Box::new(record), Some(was.summary.clone())));
        }
        let cells: BTreeSet<Cell> = self
            .now
            .keys()
            .chain(self.now_breaks.keys())
            .copied()
            .collect();
        for cell in cells {
            let read = self.read.get(&cell);
            let before = read.and_then(|(hash, _, _)| hash.clone());
            let points = self
                .now
                .get(&cell)
                .or_else(|| read.map(|(_, p, _)| p))
                .cloned()
                .unwrap_or_default();
            let breaks = self
                .now_breaks
                .get(&cell)
                .or_else(|| read.map(|(_, _, b)| b))
                .cloned()
                .unwrap_or_default();
            if points.is_empty() && breaks.is_empty() {
                out.extend(points_id(&self.id, cell).map(Put::Remove));
            } else {
                let record = cell_record(
                    &self.id, document, &self.name, self.width, cell, &points, &breaks,
                )?;
                out.push(Put::Write(Box::new(record), before));
            }
        }
        Ok(out)
    }

    /// The tiles the outline comes to reach, and those it no longer reaches, `site` being the site
    /// the command makes.
    fn tiles(&self, document: &Id, site: &Site) -> Result<(Vec<Element>, Vec<Put>), SiteError> {
        let old: BTreeSet<Cell> = self.found.site.tiles()?.into_iter().collect();
        let new: BTreeSet<Cell> = site.tiles()?.into_iter().collect();
        let added = new
            .difference(&old)
            .map(|cell| tile_record(&self.id, document, &self.name, *cell))
            .collect::<Result<Vec<Element>, SiteError>>()?;
        let gone = old
            .difference(&new)
            .filter_map(|cell| tile_id(&self.id, *cell))
            .map(Put::Remove)
            .collect();
        Ok((added, gone))
    }

    /// Writes what the command changed, if construct-site takes the site it makes: its records
    /// ([`Work::records`]), each block whose marks changed, and the tiles the outline comes to
    /// reach or no longer reaches; one claim on the site.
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
        let fault = |name: &str, e: SiteError| words(name, &e);
        let site = match self
            .found
            .site
            .with_ground(self.outline.clone(), self.low, self.high)
        {
            Ok(site) => site,
            Err(e) => return Ok(Err(fault(&self.name, e))),
        };
        let (blocks, held) = match self.blocks_changed(run, &site).await? {
            Ok(changed) => changed,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let made = self
            .records(run.document, &site, &held)
            .and_then(|mut puts| {
                let (added, gone) = self.tiles(run.document, &site)?;
                puts.extend(blocks);
                Ok((puts, added, gone))
            });
        let (puts, added, gone) = match made {
            Ok(made) => made,
            Err(e) => return Ok(Err(fault(&self.name, e))),
        };
        let ids: Vec<Id> = added.iter().map(|record| record.id.clone()).collect();
        if let Err(refusal) = run.free(&ids).await? {
            return Ok(Err(refusal));
        }
        let claim = match run.claim(&self.id).await? {
            Ok(claim) => claim,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let added = added
            .into_iter()
            .map(|record| Put::Write(Box::new(record), None));
        let mut changes = Vec::new();
        for put in puts.into_iter().chain(added).chain(gone) {
            match put {
                Put::Write(record, before) => run.write(&record, before, &mut changes).await?,
                Put::Remove(id) => run.remove(&id, &mut changes).await?,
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
    let found = match run.site(args.element.clone()).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut work = Work::of(found);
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
    let moved = from.filter(|from| *from != p.at);
    if let Some(from) = moved {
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
    if let Err(refusal) = work.put(run, p).await? {
        return Ok(Err(refusal));
    }
    if let Some(from) = moved {
        // The segments of breaklines that ended at the point end at its new place, checked again.
        let along: Vec<Segment> = work
            .cut
            .iter()
            .map(|s| reended(*s, from, p.corner()))
            .collect();
        if let Err(refusal) = work.add_breaks(run, &along).await? {
            return Ok(Err(refusal));
        }
    }
    work.finish(run).await
}

/// The segment `s` with its end at `at` put at `to` instead.
fn reended(s: Segment, at: Point, to: [i64; 3]) -> Segment {
    let [a, b] = s;
    if a[0] == at.x && a[1] == at.y {
        segment(to, b)
    } else {
        segment(a, to)
    }
}

/// The points `sent`, as `cmd` sends them (at most [`MOST_SENT`]), each read and all checked
/// together, a refusal following the site's `name`.
fn sent_points(sent: Option<&[PointArgs]>, cmd: &str, name: &str) -> Result<Points, String> {
    let sent = need(sent, "the site's points")?;
    if sent.len() > MOST_SENT {
        return Err(format!(
            "{name}: one {cmd} sends at most {MOST_SENT} points, and this one sends {}",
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
    Points::new(points).map_err(|e| words(name, &e))
}

/// `site.points`: each point sent put at its place, in place of any point there, as `site.point`
/// puts one, and the site's records written once for all of them.
async fn points_added<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let found = match run.site(args.element.clone()).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut work = Work::of(found);
    let points = match sent_points(args.points.as_deref(), "site.points", &work.name) {
        Ok(points) if points.is_empty() => {
            return Ok(Err(format!("{}: site.points sends no point", work.name)));
        }
        Ok(points) => points,
        Err(refusal) => return Ok(Err(refusal)),
    };
    for p in points.points() {
        if let Err(refusal) = work.put(run, *p).await? {
            return Ok(Err(refusal));
        }
    }
    work.finish(run).await
}

/// The breaklines `sent`, as `cmd` sends them, as the segments from each corner's place to the
/// next's: each line two corners or more, at most [`MOST_SENT`] segments in all, a refusal
/// following the site's `name`.
fn sent_lines(
    sent: Option<&[Vec<PlaceArgs>]>,
    cmd: &str,
    name: &str,
) -> Result<Vec<[Point; 2]>, String> {
    let sent = need(sent, "the breaklines")?;
    let mut out = Vec::new();
    for (n, corners) in sent.iter().enumerate() {
        let number = n.saturating_add(1);
        if corners.len() < 2 {
            return Err(format!(
                "{name}: breakline {number} has {} corner{}, and a breakline has two or more",
                corners.len(),
                if corners.len() == 1 { "" } else { "s" }
            ));
        }
        let mut places = Vec::with_capacity(corners.len());
        for (k, c) in corners.iter().enumerate() {
            let what = format!("breakline {number}'s corner {}'s ", k.saturating_add(1));
            places.push(place_of(c.x.as_deref(), c.y.as_deref(), &what)?);
        }
        out.extend(places.windows(2).filter_map(|pair| match pair {
            [p, q] => Some([*p, *q]),
            _ => None,
        }));
    }
    if out.len() > MOST_SENT {
        return Err(format!(
            "{name}: one {cmd} sends at most {MOST_SENT} segments, and this one sends {}",
            out.len()
        ));
    }
    Ok(out)
}

/// `site.breaklines`: each segment of the breaklines sent, from point to point of the site, kept
/// in every cell its line meets once construct-site's checks pass.
async fn breaklines_added<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let found = match run.site(args.element.clone()).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut work = Work::of(found);
    let pairs = match sent_lines(args.lines.as_deref(), "site.breaklines", &work.name) {
        Ok(pairs) => pairs,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut new = Vec::with_capacity(pairs.len());
    for [p, q] in pairs {
        if p == q {
            return Ok(Err(words(
                &work.name,
                &SiteError::BreakShort { at: place(p) },
            )));
        }
        let mut ends = [[0; 3]; 2];
        for (slot, at) in ends.iter_mut().zip([p, q]) {
            *slot = match work.corner(run, at).await? {
                Ok(corner) => corner,
                Err(refusal) => return Ok(Err(refusal)),
            };
        }
        let [a, b] = ends;
        new.push(segment(a, b));
    }
    match work.add_breaks(run, &new).await? {
        Ok(()) => work.finish(run).await,
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// `site.breaklines.delete`: each segment of the breaklines sent taken away from every cell it
/// meets.
async fn breaklines_taken<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let found = match run.site(args.element.clone()).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut work = Work::of(found);
    let pairs = match sent_lines(args.lines.as_deref(), "site.breaklines.delete", &work.name) {
        Ok(pairs) => pairs,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut gone: Vec<Segment> = Vec::new();
    for [p, q] in pairs {
        let ending = match work.ending(run, p).await? {
            Ok(ending) => ending,
            Err(refusal) => return Ok(Err(refusal)),
        };
        // A segment from a point to itself is none of the site's.
        let found = ending.into_iter().find(|s| {
            [p.x, p.y] != [q.x, q.y] && s.iter().any(|end| end[0] == q.x && end[1] == q.y)
        });
        match found {
            Some(s) if !gone.contains(&s) => gone.push(s),
            Some(_) => {}
            None => {
                let named = segment([p.x, p.y, 0], [q.x, q.y, 0]);
                return Ok(Err(words(
                    &work.name,
                    &SiteError::NoBreak { line: line(named) },
                )));
            }
        }
    }
    match work.drop_breaks(run, &gone).await? {
        Ok(()) => work.finish(run).await,
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// The cells of the site `found` holding points, read from the blocks its summary lists.
async fn held_cells<T: Txn>(run: &mut Run<'_, T>, found: &Found) -> Read<Vec<Cell>> {
    let mut out = Vec::new();
    for block in &found.held {
        match run
            .marks(&found.record.id, *block, &found.record.name)
            .await?
        {
            Ok((_, marks)) => out.extend(marks.held()),
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
    Ok(Ok(out))
}

/// Every point of the site `found` and every segment of its breaklines, each cell holding either
/// read.
async fn every_ground<T: Txn>(run: &mut Run<'_, T>, found: &Found) -> Read<(Points, Breaks)> {
    let (id, name) = (&found.record.id, &found.record.name);
    let width = found.site.cell().steps();
    let cells = match held_cells(run, found).await? {
        Ok(cells) => cells,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut all = Vec::new();
    let mut segments: BTreeSet<Segment> = BTreeSet::new();
    for cell in cells {
        match run.cell(id, width, cell, name).await? {
            Ok((_, points, breaks)) => {
                all.extend_from_slice(points.points());
                segments.extend(breaks.segments().iter().copied());
            }
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
    Ok(Points::new(all)
        .and_then(|points| Ok((points, Breaks::new(segments.into_iter().collect())?)))
        .map_err(|e| words(name, &e)))
}

/// Every sub-division of the site `found`, by ID, and the blocks its listing names: the listing,
/// each block it names and each sub-division those list read.
async fn every_division<T: Txn>(
    run: &mut Run<'_, T>,
    found: &Found,
) -> Read<(BTreeSet<Block>, BTreeMap<Id, Division>)> {
    let (id, name) = (&found.record.id, &found.record.name);
    let listed = match run.listing(id, name).await? {
        Ok((_, listed)) => listed,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut ids: BTreeSet<Id> = BTreeSet::new();
    for block in &listed {
        match run.listed(id, *block, name).await? {
            Ok((_, there)) => ids.extend(there),
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
    let mut out = BTreeMap::new();
    for sub in ids {
        match run.division(id, &sub, name).await? {
            Ok(Some(division)) => {
                out.insert(sub, division);
            }
            Ok(None) => {
                return Ok(Err(format!(
                    "{name}: its sub-division {sub} is not in this document"
                )));
            }
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
    Ok(Ok((listed, out)))
}

/// Every record ID of the site `found`: its own, its outline's, its summary's, its blocks', its
/// cells' points, its tiles, and its sub-divisions', their blocks' lists and its listing.
async fn every_id<T: Txn>(run: &mut Run<'_, T>, found: &Found) -> Read<Vec<Id>> {
    let id = &found.record.id;
    let cells = match held_cells(run, found).await? {
        Ok(cells) => cells,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let (listed, divisions) = match every_division(run, found).await? {
        Ok(divided) => divided,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut out = vec![id.clone()];
    out.extend(outline_id(id));
    out.extend(summary_id(id));
    out.extend(
        found
            .site
            .blocks()
            .into_iter()
            .filter_map(|block| block_id(id, block)),
    );
    out.extend(cells.into_iter().filter_map(|cell| points_id(id, cell)));
    out.extend(
        found
            .site
            .tiles()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|cell| tile_id(id, cell)),
    );
    if !listed.is_empty() {
        out.extend(listing_id(id));
        out.extend(listed.into_iter().filter_map(|block| index_id(id, block)));
        out.extend(divisions.into_keys());
    }
    Ok(Ok(out))
}

/// The records listing the sub-divisions `divisions` of the site `id` named `name` in `document`,
/// its cells `size` grid steps across: each block's list and the listing, with each sub-division's
/// record as it is; none for none.
fn division_records(
    id: &Id,
    document: &Id,
    name: &str,
    size: i64,
    divisions: BTreeMap<Id, Division>,
) -> Result<Vec<Element>, SiteError> {
    let mut lists: BTreeMap<Block, BTreeSet<Id>> = BTreeMap::new();
    for (sub, (_, _, division)) in &divisions {
        for block in division.blocks(size)? {
            lists.entry(block).or_default().insert(sub.clone());
        }
    }
    let mut out = Vec::with_capacity(lists.len().saturating_add(divisions.len()));
    for (block, ids) in &lists {
        out.push(index_record(id, document, name, *block, ids)?);
    }
    if !lists.is_empty() {
        out.push(listing_record(
            id,
            document,
            name,
            &lists.keys().copied().collect::<BTreeSet<Block>>(),
        )?);
    }
    out.extend(divisions.into_values().map(|(_, record, _)| record));
    Ok(out)
}

/// The site `found` made again from all its points with `settings`, named `name`: every record
/// written, those it no longer has taken away, listed in `changes`.
async fn remake<T: Txn>(
    run: &mut Run<'_, T>,
    found: &Found,
    settings: Settings,
    name: &str,
    changes: &mut Vec<Change>,
) -> Read<()> {
    let id = &found.record.id;
    let size = settings.cell.steps();
    let (points, breaks) = match every_ground(run, found).await? {
        Ok(ground) => ground,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let made = Site::of_points(settings, &points)
        .map_err(|e| words(name, &e))
        .and_then(|again| every_record(id, run.document, name, &again, &points, &breaks));
    let mut made = match made {
        Ok(made) => made,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let divisions = match every_division(run, found).await? {
        Ok((_, divisions)) => divisions,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if !divisions.is_empty() {
        // Each sub-division listed again in the blocks of the cells as they are now, named after
        // the site as it is now; the site's own record keeps its mark.
        let listed = division_records(id, run.document, name, size, divisions).and_then(|more| {
            for record in made.iter_mut().filter(|record| is_site(record)) {
                *record = with_subdivided(record.clone(), true)?;
            }
            made.extend(more);
            Ok(())
        });
        if let Err(e) = listed {
            return Ok(Err(words(name, &e)));
        }
    }
    let kept: BTreeSet<Id> = made.iter().map(|record| record.id.clone()).collect();
    let old = match every_id(run, found).await? {
        Ok(old) => old,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let had: BTreeSet<&Id> = old.iter().collect();
    let fresh: Vec<Id> = kept
        .iter()
        .filter(|new| !had.contains(new))
        .cloned()
        .collect();
    if let Err(refusal) = run.free(&fresh).await? {
        return Ok(Err(refusal));
    }
    // The site's other records first, old ones taken away, then its tiles: the regenerator
    // builds a tile written after every other change once, from them all.
    let old_tiles: BTreeSet<Id> = found
        .site
        .tiles()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|cell| tile_id(id, cell))
        .collect();
    for tiles in [false, true] {
        for record in made
            .iter()
            .filter(|record| is_tile_recipe(&record.recipe) == tiles)
        {
            let before = run.read(&record.id).await?.map(|(hash, _)| hash);
            run.write(record, before, changes).await?;
        }
        for gone in old
            .iter()
            .filter(|old| !kept.contains(*old) && old_tiles.contains(*old) == tiles)
        {
            run.remove(gone, changes).await?;
        }
    }
    Ok(Ok(()))
}

/// The rings of a sub-division's outline as `site.subdivision` sends them, each corner a place
/// in plan; a refusal follows the site's `name`.
fn sent_rings(sent: &[Vec<PlaceArgs>], name: &str) -> Result<Vec<Vec<[i64; 2]>>, String> {
    let mut out = Vec::with_capacity(sent.len());
    for (n, corners) in sent.iter().enumerate() {
        let number = n.saturating_add(1);
        let mut ring = Vec::with_capacity(corners.len());
        for (k, c) in corners.iter().enumerate() {
            let what = format!("ring {number}'s corner {}'s ", k.saturating_add(1));
            let at = place_of(c.x.as_deref(), c.y.as_deref(), &what)
                .map_err(|refusal| format!("{name}: {refusal}"))?;
            ring.push([at.x, at.y]);
        }
        out.push(ring);
    }
    Ok(out)
}

/// The records of the site `found` that follow from the sub-division `sub` reaching the blocks
/// `after` where it reached `before` (each block's list as `lists` holds it, read already): each
/// list written with it added or taken away, or taken away once it lists none; the site's listing
/// of the blocks that list any; and the site's own record marked while it has any.
fn relisted(
    found: &Found,
    document: &Id,
    sub: &Id,
    before: &BTreeSet<Block>,
    after: &BTreeSet<Block>,
    lists: BTreeMap<Block, Listed>,
    listing: (Option<Id>, BTreeSet<Block>),
) -> Result<Vec<Put>, SiteError> {
    let (site, name) = (&found.record.id, &found.record.name);
    let (listing_hash, mut listed) = listing;
    let mut out = Vec::new();
    for (block, (hash, mut ids)) in lists {
        if after.contains(&block) {
            ids.insert(sub.clone());
        } else if before.contains(&block) {
            ids.remove(sub);
        } else {
            continue;
        }
        if ids.is_empty() {
            out.push(Put::Remove(index_id(site, block).ok_or(SiteError::IdLong)?));
            listed.remove(&block);
        } else {
            let record = index_record(site, document, name, block, &ids)?;
            out.push(Put::Write(Box::new(record), hash));
            listed.insert(block);
        }
    }
    if listed.is_empty() {
        out.push(Put::Remove(listing_id(site).ok_or(SiteError::IdLong)?));
    } else {
        let record = listing_record(site, document, name, &listed)?;
        out.push(Put::Write(Box::new(record), listing_hash));
    }
    let marked = with_subdivided(found.record.clone(), !listed.is_empty())?;
    out.push(Put::Write(Box::new(marked), Some(found.hash.clone())));
    Ok(out)
}

/// The records `puts` written and taken away under a claim on the site `found`, as one entry.
async fn put_all<T: Txn>(run: &mut Run<'_, T>, found: &Found, puts: Vec<Put>) -> Answer {
    let site = found.record.id.clone();
    let claim = match run.claim(&site).await? {
        Ok(claim) => claim,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut changes = Vec::new();
    for put in puts {
        match put {
            Put::Write(record, before) => run.write(&record, before, &mut changes).await?,
            Put::Remove(id) => run.remove(&id, &mut changes).await?,
        }
    }
    let claim = claims::take(run.txn, run.project, run.document, &site, claim).await?;
    Ok(Ok(Applied {
        changes,
        claims: vec![claim],
        ..Applied::default()
    }))
}

/// The lists of the blocks `blocks` of the site `found`, read.
async fn lists_of<T: Txn>(
    run: &mut Run<'_, T>,
    found: &Found,
    blocks: impl Iterator<Item = Block>,
) -> Read<BTreeMap<Block, Listed>> {
    let mut out = BTreeMap::new();
    for block in blocks {
        match run
            .listed(&found.record.id, block, &found.record.name)
            .await?
        {
            Ok(list) => {
                out.insert(block, list);
            }
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
    Ok(Ok(out))
}

/// What `site.subdivision` is to make: its outline, its material and a pad's elevation.
type Wanted = (Vec<Vec<[i64; 2]>>, MaterialId, Option<Length>);

/// What `site.subdivision` is sent for a sub-division, in the order they are checked, each part
/// left out taken from what it was (`old`): its outline, its material, and a pad's elevation (typed;
/// empty for plain ground). Refused, in the command's words, for a part it needs and does not have.
fn wanted(args: &Args, old: Option<&Subdivision>, name: &str) -> Result<Wanted, String> {
    let rings = match (args.rings.as_deref(), old) {
        (Some(sent), _) => sent_rings(sent, name)?,
        (None, Some(old)) => old.rings().clone(),
        (None, None) => return Err("This command needs the sub-division's outline.".to_owned()),
    };
    let chosen = match (args.material.as_deref(), old) {
        (Some(text), _) => material(text)?,
        (None, Some(old)) => old.material().clone(),
        (None, None) => return Err("This command needs a material.".to_owned()),
    };
    let level = match (args.elevation.as_deref(), old) {
        (Some(""), _) | (None, None) => None,
        (Some(text), _) => Some(length(Some(text), "elevation")?),
        (None, Some(old)) => old.elevation(),
    };
    Ok((rings, chosen, level))
}

/// `site.subdivision`: the sub-division made, or drawn again, once construct-site's checks pass
/// and it overlaps none of the others its blocks list.
async fn subdivision<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let found = match run.site(args.element.clone()).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let (site, name) = (found.record.id.clone(), found.record.name.clone());
    let id = match need(args.subdivision.clone(), "a sub-division's ID") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if id.as_str().starts_with(&format!("{site}.")) {
        return Ok(Err(format!(
            "{id} is kept for {name}'s own records: give the sub-division another ID."
        )));
    }
    let was = match run.division(&site, &id, &name).await? {
        Ok(was) => was,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if was.is_some()
        && args.rings.is_none()
        && args.material.is_none()
        && args.elevation.is_none()
        && args.name.is_none()
    {
        return Ok(Err(
            "This command needs an outline, a material, an elevation or a name.".to_owned(),
        ));
    }
    let old = was.as_ref().map(|(_, _, old)| old);
    let (rings, chosen, level) = match wanted(&args, old, &name) {
        Ok(wanted) => wanted,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let label = args.name.clone().unwrap_or_else(|| {
        was.as_ref()
            .map_or_else(|| id.to_string(), |(_, record, _)| record.name.clone())
    });
    let cell_size = found.site.cell().steps();
    let base = found.site.base();
    let made = Subdivision::new(site.clone(), chosen, rings).and_then(|sub| {
        let sub = sub.with_elevation(level)?;
        if let Some(level) = level {
            base.under(level)?;
        }
        let after: BTreeSet<Block> = sub.blocks(cell_size)?.into_iter().collect();
        let before: BTreeSet<Block> = match &was {
            Some((_, _, old)) => old.blocks(cell_size)?.into_iter().collect(),
            None => BTreeSet::new(),
        };
        Ok((sub, after, before))
    });
    let (sub, after, before) = match made {
        Ok(made) => made,
        Err(e) => return Ok(Err(words(&name, &e))),
    };
    let lists = match lists_of(run, &found, after.union(&before).copied()).await? {
        Ok(lists) => lists,
        Err(refusal) => return Ok(Err(refusal)),
    };
    // Two that overlap share some ground, so some block lists both.
    let mut others: BTreeSet<&Id> = BTreeSet::new();
    for (block, (_, ids)) in &lists {
        if after.contains(block) {
            others.extend(ids.iter().filter(|other| **other != id));
        }
    }
    for other in others {
        match run.division(&site, other, &name).await? {
            Ok(Some((_, record, division))) => {
                if sub.overlaps(&division) {
                    let why = SiteError::Overlaps { other: record.name };
                    return Ok(Err(words(&name, &why)));
                }
            }
            Ok(None) => {
                return Ok(Err(format!(
                    "{name}: its sub-division {other} is not in this document"
                )));
            }
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
    let listing = match run.listing(&site, &name).await? {
        Ok(listing) => listing,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let record = subdivision_record(&id, run.document, &label, &sub);
    let before_hash = was.map(|(hash, _, _)| hash);
    let more = match relisted(&found, run.document, &id, &before, &after, lists, listing) {
        Ok(more) => more,
        Err(e) => return Ok(Err(words(&name, &e))),
    };
    let mut puts = vec![Put::Write(Box::new(record), before_hash)];
    puts.extend(more);
    put_all(run, &found, puts).await
}

/// `site.subdivision.delete`: the sub-division taken away, and every block's list of it.
async fn subdivision_taken<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let found = match run.site(args.element.clone()).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let (site, name) = (found.record.id.clone(), found.record.name.clone());
    let id = match need(args.subdivision.clone(), "a sub-division's ID") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let old = match run.division(&site, &id, &name).await? {
        Ok(Some((_, _, old))) => old,
        Ok(None) => return Ok(Err(format!("{name} has no sub-division {id}."))),
        Err(refusal) => return Ok(Err(refusal)),
    };
    let before: BTreeSet<Block> = match old.blocks(found.site.cell().steps()) {
        Ok(blocks) => blocks.into_iter().collect(),
        Err(e) => return Ok(Err(words(&name, &e))),
    };
    let lists = match lists_of(run, &found, before.iter().copied()).await? {
        Ok(lists) => lists,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let listing = match run.listing(&site, &name).await? {
        Ok(listing) => listing,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let after = BTreeSet::new();
    match relisted(&found, run.document, &id, &before, &after, lists, listing) {
        Ok(more) => {
            let mut puts = vec![Put::Remove(id)];
            puts.extend(more);
            put_all(run, &found, puts).await
        }
        Err(e) => Ok(Err(words(&name, &e))),
    }
}

/// `site.set`.
async fn set<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let found = match run.site(args.element.clone()).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let (record, site) = (&found.record, &found.site);
    let id = record.id.clone();
    let none = [
        &args.name,
        &args.cell,
        &args.thickness,
        &args.material,
        &args.interval,
        &args.longest,
    ]
    .iter()
    .all(|a| a.is_none())
        && args.major.is_none();
    if none {
        return Ok(Err(
            "This command needs a name, a cell size, a thickness, a material, an interval, a \
             major count or a longest side kept."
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
        match with_site(record.clone(), &next) {
            Ok(record) => {
                run.write(&record, Some(found.hash.clone()), &mut changes)
                    .await?;
            }
            Err(e) => return Ok(Err(words(&name, &e))),
        }
    } else if let Err(refusal) = remake(run, &found, settings, &name, &mut changes).await? {
        // Another name or cell size: every record of the site made again.
        return Ok(Err(refusal));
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
    let found = match run.site(args.element.clone()).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Err(refusal) = run.claim(&found.record.id).await? {
        return Ok(Err(refusal));
    }
    let ids = match every_id(run, &found).await? {
        Ok(ids) => ids,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut changes = Vec::new();
    for id in ids {
        run.remove(&id, &mut changes).await?;
    }
    let claim: ClaimChange =
        claims::release(run.txn, run.project, run.document, &found.record.id).await?;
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

/// The words for a sub-division, or a list of them, made another way.
const BY_SUBDIVISION: &str =
    "A sub-division is made with site.subdivision, which checks it against its site's others.";

/// The kinds of a site's records.
const SITE_KINDS: [&str; 6] = [
    SITE_KIND,
    OUTLINE_KIND,
    SUMMARY_KIND,
    BLOCK_KIND,
    POINTS_KIND,
    TILE_KIND,
];

/// The kinds of a site's sub-divisions' records, each also its operation.
const SUBDIVISION_KINDS: [&str; 3] = [SUBDIVISION_KIND, INDEX_KIND, LISTING_KIND];

/// Whether `recipe` is one of a site's records', its sub-divisions' aside.
fn a_site_recipe(recipe: &construct_model::geometry::Recipe) -> bool {
    recipe.owner == "construct"
        && [
            SITE_OP, OUTLINE_OP, SUMMARY_OP, BLOCK_OP, POINTS_OP, TILE_OP,
        ]
        .contains(&recipe.op.as_str())
}

/// Whether `recipe` is one of a site's sub-divisions' records'.
fn a_subdivision_recipe(recipe: &construct_model::geometry::Recipe) -> bool {
    recipe.owner == "construct"
        && [SUBDIVISION_OP, INDEX_OP, LISTING_OP].contains(&recipe.op.as_str())
}

/// The words refusing a record of `recipe` made or set by a generic command, if any.
fn made_only_by(recipe: &construct_model::geometry::Recipe) -> Option<&'static str> {
    if a_site_recipe(recipe) {
        Some(BY_SITE_CREATE)
    } else if a_subdivision_recipe(recipe) {
        Some(BY_SUBDIVISION)
    } else {
        None
    }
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
    } else if record.kind == SUBDIVISION_KIND {
        format!(
            "{} is a sub-division of a site: its outline, material and name are changed with \
             site.subdivision, and it is deleted with site.subdivision.delete, which keep its \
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
        let kind = args.kind.as_deref();
        let by_kind = if kind.is_some_and(|kind| SITE_KINDS.contains(&kind)) {
            Some(BY_SITE_CREATE)
        } else if kind.is_some_and(|kind| SUBDIVISION_KINDS.contains(&kind)) {
            Some(BY_SUBDIVISION)
        } else {
            None
        };
        return Ok(
            match by_kind.or_else(|| args.recipe.as_ref().and_then(made_only_by)) {
                Some(words) => Err(words.to_owned()),
                None => Ok(()),
            },
        );
    }
    let named: Vec<Id> = match cmd {
        "element.move" | "element.set" | "element.delete" | "level.tie" | "level.top" => {
            args.element.into_iter().collect()
        }
        modify::MOVE | modify::COPY | modify::ROTATE | modify::MIRROR | modify::ARRAY => args
            .elements
            .iter()
            .filter_map(|text| Id::parse(text).ok())
            .collect(),
        _ => Vec::new(),
    };
    for id in named {
        let Some((_, record)) = records::read_element(txn, project, &edit.target, &id).await?
        else {
            if cmd == "element.set"
                && let Some(words) = args.recipe.as_ref().and_then(made_only_by)
            {
                return Ok(Err(words.to_owned()));
            }
            continue;
        };
        if is_site_part(&record) || is_subdivision_part(&record) {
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
        if cmd == "element.set"
            && let Some(words) = args.recipe.as_ref().and_then(made_only_by)
        {
            return Ok(Err(words.to_owned()));
        }
    }
    Ok(Ok(()))
}
