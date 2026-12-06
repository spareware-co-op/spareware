//! A site's tiles filled for building (job 14.16, CON-A17-F1-P1). A site is its own record
//! (settings and lowest elevation), its outline's, its summary's, a record for each block of 4 by
//! 4 cells it reaches, a record for the points of each cell that holds any, and one tile record
//! for each cell its ground reaches into; only the tiles have a shape. A tile is filled from its
//! site's record and the blocks and points round it, and where it needs them the outline and the
//! summary (construct-site's `fill`, which says what to read next until it has enough), read as
//! the document stands `at` that state, so a builder reads no document and a tile's work does not
//! grow with the site.
//!
//! What it promises:
//! - [`filled`]: the tile's recipe as the builder takes it, or `BadSite` in construct-site's
//!   words: a tile whose site, outline or summary is not in the document, a record that does not
//!   read strictly, or a tile its ground does not reach. A cell with no points record holds no
//!   point, a block with no record reaches no cell. Reading ends: construct-site never asks for
//!   nothing nor for a record read already.
//! - [`read`]: what a tile reads, so that a change to any of it builds the tile again: its site's
//!   record and the blocks and points of its own cell and the eight round it whether it was filled
//!   or not, and every record a filled tile was worked from, missing ones too; for a tile whose
//!   fill was refused, [`refused_reads`]: every record its fill asked for before the refusal,
//!   missing ones too, so it is built again once a missing outline or summary comes.
//! - [`filled_together`]: a run of tiles each filled as [`filled`] fills it alone, their reads one
//!   after another and their working out side by side on the machine's cores; [`refused`] what a
//!   refused one of them reads.
//! - [`pad_totals`]: what a pad cuts and fills over its whole site (piece A136): every tile of the
//!   cells in the blocks its outline reaches is filled as [`filled`] fills it, and the cut and fill
//!   each holds for the pad are added up exactly, then given in cubic metres too. A sub-division
//!   that is not a pad, or a record that is not a sub-division, has none; a tile that cannot be
//!   filled is the refusal.
//! - [`is_part`]: a site's records other than its tiles, whose tiles the regenerator builds again
//!   once the whole entry that changed them is in: its sub-divisions, the blocks' lists of them and
//!   its listing of those blocks among them. A block with no list lists none, a site with no
//!   listing has no block that lists any; a sub-division a list names that is not in the document
//!   is refused in words.
//!
//! Depends on construct-site, the parameters module's reads and the parallel module. Nothing here
//! is interim.

use crate::parameters::{At, read_at};
use construct_model::element::Element;
use construct_model::geometry::{GeometryError, Recipe};
use construct_site::{
    BLOCK, BLOCK_KIND, Base, Breaks, Cell, Fill, GROUNDS_ARG, INDEX_KIND, LISTING_KIND, Loaded,
    Marks, OUTLINE_KIND, POINTS_KIND, Points, SITE_KIND, SUBDIVISION_KIND, SUMMARY_KIND, SiteError,
    TILE_KIND, Volumes, Wants, cell_of_record, fill, filled_reads, index_of, listing_of, marks_of,
    outline_of, site_of_record, subdivision_of, summary_of, tile_id, tile_of, tile_reads,
};
use kit_core::Id;
use kit_store::{Reader, StoreError};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;

/// Whether `element` is one of a site's records its tiles read (its own, its outline's, its
/// summary's, a block's, a cell's points, a sub-division, a block's list of them or the site's
/// listing of those blocks): its tiles are built again once the entry that changed it is in.
#[must_use]
pub fn is_part(element: &Element) -> bool {
    [
        SITE_KIND,
        OUTLINE_KIND,
        SUMMARY_KIND,
        BLOCK_KIND,
        POINTS_KIND,
        SUBDIVISION_KIND,
        INDEX_KIND,
        LISTING_KIND,
    ]
    .contains(&element.kind.as_str())
}

/// Whether `recipe` is a site's tile (any version), filled or not.
#[must_use]
pub fn is_tile(recipe: &Recipe) -> bool {
    construct_site::is_tile_recipe(recipe)
}

/// A refusal, in construct-site's words, under `BadSite`.
fn bad(message: String) -> GeometryError {
    GeometryError {
        code: "BadSite".to_owned(),
        message,
    }
}

/// The tile `recipe` as the builder takes it, as the module header says.
///
/// # Errors
/// A [`StoreError`] when the store fails. The inner error is `BadSite`, as the module header says.
pub async fn filled<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    recipe: &Recipe,
    at: At,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    filled_asking(reader, project, document, recipe, at, &mut Vec::new()).await
}

/// What the tile of `recipe` reads when its fill was refused: what it reads unfilled
/// ([`tile_reads`]), and every record its fill asked for before the refusal, missing ones too.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn refused_reads<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    recipe: &Recipe,
    at: At,
) -> Result<Vec<String>, StoreError> {
    let mut asked = Vec::new();
    // Only what it asked for is wanted here, not how it ended.
    let _outcome = filled_asking(reader, project, document, recipe, at, &mut asked).await?;
    Ok(refused(recipe, asked))
}

/// What the tile of `recipe` reads when its fill was refused after asking for `asked`, as
/// [`refused_reads`] says.
#[must_use]
pub fn refused(recipe: &Recipe, asked: Vec<String>) -> Vec<String> {
    let mut out = tile_reads(recipe);
    out.extend(asked);
    out
}

/// A tile filled as [`filled`] fills it, and every record its fill asked for, in the order it
/// asked, missing ones too.
#[derive(Debug)]
pub struct Filled {
    /// The tile's recipe as the builder takes it, or the refusal.
    pub recipe: Result<Recipe, GeometryError>,
    /// Every record its fill asked for.
    pub asked: Vec<String>,
}

/// Each tile of `recipes` filled as [`filled`] fills it, in their order: round by round, every
/// tile still filling reads what it asks for, one after another, and then all of them work out
/// what they have read side by side on the machine's cores ([`crate::parallel::each`]). Each
/// gives what it gives alone.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn filled_together<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    recipes: &[Recipe],
    at: At,
) -> Result<Vec<Filled>, StoreError> {
    let mut out: Vec<Option<Filled>> = recipes.iter().map(|_| None).collect();
    let mut going: Vec<(usize, Filling)> = recipes.iter().map(Filling::new).enumerate().collect();
    while !going.is_empty() {
        for (_, tile) in &mut going {
            tile.read(reader, project, document, at).await?;
        }
        crate::parallel::each(&mut going, |(_, tile)| tile.work());
        let mut still = Vec::with_capacity(going.len());
        for (k, tile) in going {
            match tile.finished() {
                Ok(done) => {
                    if let Some(slot) = out.get_mut(k) {
                        *slot = Some(done);
                    }
                }
                Err(tile) => still.push((k, *tile)),
            }
        }
        going = still;
    }
    Ok(out.into_iter().flatten().collect())
}

/// [`filled`], listing in `asked` the ID of every record it reads, missing ones too.
async fn filled_asking<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    recipe: &Recipe,
    at: At,
    asked: &mut Vec<String>,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    let mut tile = Filling::new(recipe);
    loop {
        tile.read(reader, project, document, at).await?;
        tile.work();
        tile = match tile.finished() {
            Ok(Filled {
                recipe,
                asked: mut theirs,
            }) => {
                asked.append(&mut theirs);
                return Ok(recipe);
            }
            Err(going) => *going,
        };
    }
}

/// A refusal in construct-site's words.
fn refusal(why: &SiteError) -> GeometryError {
    bad(why.to_string())
}

/// A tile's fill once its site is read.
struct Going {
    /// Its site's ID.
    site: Id,
    /// Its site's settings and lowest elevation.
    base: Base,
    /// What it has read.
    loaded: Loaded,
    /// Once worked out, what it asks for next.
    wants: Option<Wants>,
}

/// One tile's fill as it goes: read, then worked out, then read again, until construct-site has
/// enough ([`filled_asking`], [`filled_together`]).
struct Filling {
    /// The tile's recipe.
    recipe: Recipe,
    /// Where it stands.
    now: Now,
    /// Every record it has asked for.
    asked: Vec<String>,
}

/// Where a tile's fill stands.
enum Now {
    /// Its site's record is to be read.
    Site(Id),
    /// Its site read, with what it has loaded and, once worked out, what it asks for next.
    Going(Box<Going>),
    /// Filled, or refused.
    Done(Result<Recipe, GeometryError>),
}

impl Filling {
    /// The fill of the tile `recipe`, its site's record to read first; refused at once for a
    /// recipe that does not read as a tile's.
    fn new(recipe: &Recipe) -> Self {
        let now = match tile_of(recipe) {
            Ok((site, _)) => Now::Site(site),
            Err(why) => Now::Done(Err(refusal(&why))),
        };
        Self {
            recipe: recipe.clone(),
            now,
            asked: Vec::new(),
        }
    }

    /// Reads what it asks for: its site's record first, then each record its working out asked
    /// for, listing each; nothing once it is done.
    async fn read<R: Reader>(
        &mut self,
        reader: &mut R,
        project: &Id,
        document: &Id,
        at: At,
    ) -> Result<(), StoreError> {
        match &mut self.now {
            Now::Site(site) => {
                let site = site.clone();
                self.asked.push(site.as_str().to_owned());
                self.now = match read_at(reader, project, document, SITE_KIND, &site, at).await? {
                    None => Now::Done(Err(bad(format!("site {site} is not in this document")))),
                    Some(record) => match site_of_record(&record) {
                        Ok(base) => Now::Going(Box::new(Going {
                            site,
                            base,
                            loaded: Loaded::default(),
                            wants: None,
                        })),
                        Err(why) => Now::Done(Err(refusal(&why))),
                    },
                };
            }
            Now::Going(going) => {
                let Going {
                    site,
                    base,
                    loaded,
                    wants,
                } = &mut **going;
                if let Some(wants) = wants.take() {
                    let width = base.settings().cell.steps();
                    let reading = Reading {
                        project,
                        document,
                        at,
                        site,
                        width,
                    };
                    if let Err(why) = load(reader, &reading, wants, loaded, &mut self.asked).await?
                    {
                        self.now = Now::Done(Err(why));
                    }
                }
            }
            Now::Done(_) => {}
        }
        Ok(())
    }

    /// Works out what it has read: filled, refused, or the records it asks for next.
    fn work(&mut self) {
        let Now::Going(going) = &mut self.now else {
            return;
        };
        let Going {
            site,
            base,
            loaded,
            wants,
        } = &mut **going;
        match fill(&self.recipe, site, base, loaded) {
            Ok(Fill::Need(next)) => *wants = Some(next),
            Ok(Fill::Built(full)) => self.now = Now::Done(Ok(full)),
            Err(why) => self.now = Now::Done(Err(refusal(&why))),
        }
    }

    /// The tile filled and what it asked for, once done; else the fill as it stands.
    fn finished(self) -> Result<Filled, Box<Self>> {
        let Self { recipe, now, asked } = self;
        match now {
            Now::Done(out) => Ok(Filled { recipe: out, asked }),
            now => Err(Box::new(Self { recipe, now, asked })),
        }
    }
}

/// Where a tile's records are read: its document as it stands `at` that state, its site and the
/// width of the site's cells.
struct Reading<'a> {
    project: &'a Id,
    document: &'a Id,
    at: At,
    site: &'a Id,
    width: i64,
}

/// The sub-division `id` of the site `site_id`, read as `record`: refused when it is not in the
/// document, does not read strictly, or is another site's.
fn subdivision_read(
    record: Option<&Element>,
    id: &Id,
    site_id: &Id,
) -> Result<construct_site::Subdivision, GeometryError> {
    let Some(record) = record else {
        return Err(bad(format!(
            "site {site_id}'s sub-division {id} is not in this document"
        )));
    };
    let sub = subdivision_of(record).map_err(|why| refusal(&why))?;
    if sub.site() != site_id {
        return Err(bad(format!(
            "{id} is a sub-division of {}, not of {site_id}",
            sub.site()
        )));
    }
    Ok(sub)
}

/// Reads the records `wants` names into `loaded`, listing each in `asked`. The inner error is the
/// refusal of an outline, summary or sub-division that is not in the document, of a sub-division
/// of another site, or of a record that does not read strictly; a missing block reaches no cell, a
/// missing cell holds no point, a missing block's list lists none and a missing listing names no
/// block.
async fn load<R: Reader>(
    reader: &mut R,
    reading: &Reading<'_>,
    wants: Wants,
    loaded: &mut Loaded,
    asked: &mut Vec<String>,
) -> Result<Result<(), GeometryError>, StoreError> {
    let Reading {
        project,
        document,
        at,
        site: site_id,
        width,
    } = *reading;
    if let Some(id) = wants.outline {
        asked.push(id.as_str().to_owned());
        match read_at(reader, project, document, OUTLINE_KIND, &id, at).await? {
            None => {
                return Ok(Err(bad(format!(
                    "site {site_id}'s outline is not in this document"
                ))));
            }
            Some(record) => match outline_of(&record, site_id) {
                Ok(outline) => loaded.outline = Some(outline),
                Err(why) => return Ok(Err(refusal(&why))),
            },
        }
    }
    if let Some(id) = wants.summary {
        asked.push(id.as_str().to_owned());
        match read_at(reader, project, document, SUMMARY_KIND, &id, at).await? {
            None => {
                return Ok(Err(bad(format!(
                    "site {site_id}'s summary is not in this document"
                ))));
            }
            Some(record) => match summary_of(&record, site_id) {
                Ok((_, held)) => loaded.held = Some(held),
                Err(why) => return Ok(Err(refusal(&why))),
            },
        }
    }
    for (block, id) in wants.blocks {
        asked.push(id.as_str().to_owned());
        let marks = match read_at(reader, project, document, BLOCK_KIND, &id, at).await? {
            None => Marks::outside(block),
            Some(record) => match marks_of(&record, site_id, block) {
                Ok(marks) => marks,
                Err(why) => return Ok(Err(refusal(&why))),
            },
        };
        loaded.blocks.insert(block, marks);
    }
    for (cell, id) in wants.points {
        asked.push(id.as_str().to_owned());
        let (points, breaks) =
            match read_at(reader, project, document, POINTS_KIND, &id, at).await? {
                None => (Points::default(), Breaks::default()),
                Some(record) => match cell_of_record(&record, site_id, width, cell) {
                    Ok(read) => read,
                    Err(why) => return Ok(Err(refusal(&why))),
                },
            };
        loaded.points.insert(cell, points);
        if !breaks.is_empty() {
            loaded.breaks.insert(cell, breaks);
        }
    }
    if let Some(id) = wants.listing {
        asked.push(id.as_str().to_owned());
        let listed = match read_at(reader, project, document, LISTING_KIND, &id, at).await? {
            None => BTreeSet::new(),
            Some(record) => match listing_of(&record, site_id) {
                Ok(listed) => listed,
                Err(why) => return Ok(Err(refusal(&why))),
            },
        };
        loaded.listed = Some(listed);
    }
    for (block, id) in wants.index {
        asked.push(id.as_str().to_owned());
        let listed = match read_at(reader, project, document, INDEX_KIND, &id, at).await? {
            None => BTreeSet::new(),
            Some(record) => match index_of(&record, site_id, block) {
                Ok(listed) => listed,
                Err(why) => return Ok(Err(refusal(&why))),
            },
        };
        loaded.index.insert(block, listed);
    }
    for id in wants.subdivisions {
        asked.push(id.as_str().to_owned());
        let record = read_at(reader, project, document, SUBDIVISION_KIND, &id, at).await?;
        let sub = match subdivision_read(record.as_ref(), &id, site_id) {
            Ok(sub) => sub,
            Err(why) => return Ok(Err(why)),
        };
        loaded.subdivisions.insert(id, sub);
    }
    Ok(Ok(()))
}

/// What a pad cuts and fills over its whole site ([`pad_totals`]): each an exact fraction of
/// cubic grid steps, `"<n>/<d>"` or `"<n>"`, and the same in cubic metres to the nearest
/// thousandth, a half to even.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PadTotals {
    /// The ground above the pad, cut away.
    pub cut: String,
    /// The space between the pad and the ground below it, filled.
    pub fill: String,
    /// The cut in cubic metres.
    pub cut_m3: String,
    /// The fill in cubic metres.
    pub fill_m3: String,
}

/// The cut and fill of the pad whose record is `record` over its whole site, as the module header
/// says; `None` for a sub-division that is not a pad or a record that is not a sub-division.
///
/// # Errors
/// A [`StoreError`] when the store fails. The inner error is `BadSite`, in construct-site's words:
/// the pad's record or its site's not read strictly, its site not in the document, or a tile of
/// its cells that cannot be filled.
pub async fn pad_totals<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    record: &Element,
    at: At,
) -> Result<Result<Option<PadTotals>, GeometryError>, StoreError> {
    if record.kind != SUBDIVISION_KIND {
        return Ok(Ok(None));
    }
    let sub = match subdivision_of(record) {
        Ok(sub) => sub,
        Err(why) => return Ok(Err(refusal(&why))),
    };
    if sub.elevation().is_none() {
        return Ok(Ok(None));
    }
    let site_id = sub.site();
    let Some(own) = read_at(reader, project, document, SITE_KIND, site_id, at).await? else {
        return Ok(Err(bad(format!("site {site_id} is not in this document"))));
    };
    let base = match site_of_record(&own) {
        Ok(base) => base,
        Err(why) => return Ok(Err(refusal(&why))),
    };
    let blocks = match sub.blocks(base.settings().cell.steps()) {
        Ok(blocks) => blocks,
        Err(why) => return Ok(Err(refusal(&why))),
    };
    let mut recipes = Vec::new();
    for block in blocks {
        for (di, dj) in (0..BLOCK).flat_map(|di| (0..BLOCK).map(move |dj| (di, dj))) {
            let cell = Cell {
                i: block.i.saturating_mul(BLOCK).saturating_add(di),
                j: block.j.saturating_mul(BLOCK).saturating_add(dj),
            };
            let Some(id) = tile_id(site_id, cell) else {
                continue;
            };
            if let Some(tile) = read_at(reader, project, document, TILE_KIND, &id, at).await? {
                recipes.push(tile.recipe);
            }
        }
    }
    let mut each = Vec::new();
    for done in filled_together(reader, project, document, &recipes, at).await? {
        let full = match done.recipe {
            Ok(full) => full,
            Err(failed) => return Ok(Err(failed)),
        };
        let grounds = full.args.get(GROUNDS_ARG).and_then(Value::as_array);
        for ground in grounds.into_iter().flatten() {
            if ground.get("id").and_then(Value::as_str) == Some(record.id.as_str()) {
                each.extend(Volumes::of_ground(ground));
            }
        }
    }
    let sum = Volumes::total(&each);
    Ok(Ok(Some(PadTotals {
        cut_m3: Volumes::cubic_metres(&sum.cut),
        fill_m3: Volumes::cubic_metres(&sum.fill),
        cut: sum.cut.to_string(),
        fill: sum.fill.to_string(),
    })))
}

/// What the tile of `recipe` reads, its filled recipe `filled` when it was filled, as the module
/// header says; nothing for a recipe that is not a tile's.
#[must_use]
pub fn read(recipe: &Recipe, filled: Option<&Recipe>) -> Vec<String> {
    let mut out = tile_reads(recipe);
    if let Some(full) = filled {
        out.extend(filled_reads(full));
    }
    out
}
