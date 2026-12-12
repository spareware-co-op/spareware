//! A site's records (job 14.16, CON-A17-F1-P1): the site itself, its outline, a summary, its
//! cells a block at a time, its points a cell to a record, and its ground a cell to a tile, each an
//! element record (construct-model's, unchanged), so a site of millions of points changes, builds
//! and draws a cell at a time, and no record that every tile reads changes when a point does.
//!
//! **The site** ([`site_record`]): kind [`SITE_KIND`], no shape, the ID the site is known by. Its
//! recipe (op [`SITE_OP`], version [`OP_VERSION`]) holds what every tile needs and nothing more:
//! its settings, [`CELL_ARG`] (its cells' size), [`THICKNESS_ARG`] (how far its solid reaches below
//! its lowest point), [`MATERIAL_ARG`] and [`CONTOURS_ARG`] (the contour rule,
//! `{"interval":<length>,"major":<count>}`), [`LONGEST_ARG`] when it is set (the longest side a
//! triangle of its ground may have: a longer one is not ground, so the ground's edge follows an
//! irregular survey instead of its points' convex hull; note CON-A17-F1-P4), and [`LOW_ARG`] (its
//! lowest elevation, which with the thickness sets the flat bottom under every tile) ([`Base`]),
//! and [`SUBDIVIDED_ARG`], `true`, while it has a sub-division ([`crate::subdivision`]: then each
//! tile reads the lists of the blocks under it; a mark, never a count, so a second sub-division
//! builds no tile again). A site is tied to no level: its
//! points' elevations are from the project's zero, so moving a level never moves it.
//!
//! **Its outline** ([`outline_record`]): kind [`OUTLINE_KIND`], ID `<site>.o`, op [`OUTLINE_OP`],
//! args [`SITE_ARG`] and [`OUTLINE_ARG`] (its points' convex hull, every point on its edges kept,
//! [`fn@crate::hull`]). Only a tile near the site's edge reads it, so a change to the outline builds
//! again the tiles along the edge, not the site.
//!
//! **Its summary** ([`summary_record`]): kind [`SUMMARY_KIND`], ID `<site>.s`, op [`SUMMARY_OP`],
//! args [`SITE_ARG`], [`HIGH_ARG`] (its highest elevation, which the commands check the contour
//! count against) and [`HELD_ARG`] (the blocks holding at least one point, each `[i, j]`, by `i`,
//! then `j`). Only a tile that must look over a wide stretch of ground for points reads it.
//!
//! **Its blocks** ([`crate::blocks`]): kind [`crate::BLOCK_KIND`], ID `<site>.b.<i>_<j>`: for each
//! block of 4 by 4 cells the outline reaches, which cells hold points and how the outline reaches
//! each. A tile reads those round it.
//!
//! **Its points** ([`points_record`]): kind [`POINTS_KIND`], no shape, ID `<site>.p.<i>_<j>`
//! ([`crate::cells::points_id`]): the points of one cell, at least one and at most
//! [`MOST_IN_CELL`] (op [`POINTS_OP`], args [`SITE_ARG`], [`CELL_ARG`] `[i, j]` and
//! [`POINTS_ARG`]), and [`BREAKS_ARG`] when the segments of the site's breaklines meet it
//! ([`crate::breaks`]: each segment is kept in every cell its line meets, so a tile reading the
//! cells under a triangle's circle reads every segment that could cross it) ([`cell_record`]). A
//! cell with breaklines and no point has a record with no points; one with neither has none.
//!
//! **Its tiles** ([`tile_record`]): kind [`TILE_KIND`], the site's shapes, ID `<site>.t.<i>_<j>`
//! ([`crate::cells::tile_id`]), one for each cell its outline reaches into ([`Site::tiles`], at
//! most [`MOST_TILES`]): placement at the origin, `level` 0, the site's name, and in `props` its
//! category ([`construct_categories::TOPOGRAPHY`]). Its recipe (op [`TILE_OP`]) names the site and
//! the cell and nothing else, so a tile's record changes only when the tile comes or goes.
//!
//! **Filled** ([`fill`]): what the builder takes for a tile is worked from the site's record and
//! the blocks, points, and where it needs them the outline, the summary and the sub-divisions
//! with the blocks' lists of them, near the tile
//! ([`mod@crate::tile`]), read as [`Fill::Need`] asks: [`FACES_ARG`] (each triangle as `[[x,y,z] x3]`
//! in grid steps, in the surface's order), [`OUTLINE_ARG`] (the tile's outline) when the tile is
//! one ring running anticlockwise, as every tile of a site with no longest side kept is, and
//! otherwise [`RINGS_ARG`] (the tile's rings, round each piece anticlockwise and each hole
//! clockwise, for the plan; none for a cell left with no ground) and [`SQUARE_ARG`] (the cell's
//! square `[x0,y0,x1,y1]`: the faces may be several pieces, with holes, or none, and the builder
//! works their edges out from them), [`BREAKS_ARG`] when breaklines cross the tile (each
//! segment's part in the cell, `[[x,y],[x,y]]`, for the plan; the faces already follow them),
//! [`REGIONS_ARG`] and [`GROUNDS_ARG`] when a sub-division holds a face (each face's place in the
//! list of sub-divisions or `null` for the site's own ground, and that list, each
//! `{"id":<ID>,"material":<ID>}`, a pad's also `"elevation":<steps>` and its `"cut"` and `"fill"`
//! over the tile's faces in it, exact fractions of cubic grid steps written `"<n>/<d>"` or `"<n>"`,
//! [`crate::volume`]), [`BOTTOM_ARG`]
//! (the site's flat bottom, its lowest point less its thickness, the same under every tile but
//! under a pad whose elevation less the thickness is lower, [`Base::under`]),
//! [`MATERIAL_ARG`], [`CONTOURS_ARG`] (the site's contours in the cell, each
//! `{"closed":<bool>,"elevation":<steps>,"major":<bool>,"points":[[x,y], ...]}`), and
//! [`READS_ARG`] (the records it was worked from, missing ones too, so a change to any of them
//! builds it again). Nothing filled is stored.
//!
//! Every argument is read strictly ([`base_of`], [`outline_of`], [`summary_of`], [`cell_of_record`],
//! [`tile_of`]): a value not in its one spelling is refused, never repaired.
//!
//! Depends on construct-model (records and recipes), construct-categories (the category),
//! construct-materials (the material's ID), construct-params (lengths), kit-core (IDs) and this
//! crate's points, cells, blocks, outline, tiles and contours.

use crate::blocks::{Marks, site_marks};
use crate::breaks::{Breaks, meets_square};
use crate::cells::{
    Block, Cell, LEAST_CELL, MOST_CELL, MOST_SITE_ID, block_id, cells_meeting, index_id,
    listing_id, outline_id, points_id, summary_id, tile_id,
};
use crate::contours::{ContourRule, checked_count};
use crate::error::SiteError;
use crate::hull::{self, area, plan};
use crate::points::{ELEVATION_LIMIT, Points, SitePoint, place, read_length, write_length};
use crate::subdivision::Subdivision;
use crate::tile::{Known, Step, Tile, tile};
use crate::volume::{Volumes, face_volumes};
use construct_categories::TOPOGRAPHY;
use construct_materials::MaterialId;
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_params::Length;
use construct_solver::Point;
use construct_types::CATEGORY_KEY;
use kit_core::Id;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// A site's element kind.
pub const SITE_KIND: &str = "site";
/// The element kind of the record holding one cell's points.
pub const POINTS_KIND: &str = "site.points";
/// A tile's element kind.
pub const TILE_KIND: &str = "site.tile";
/// A site's outline's element kind.
pub const OUTLINE_KIND: &str = "site.outline";
/// A site's summary's element kind.
pub const SUMMARY_KIND: &str = "site.summary";
/// A site's recipe operation.
pub const SITE_OP: &str = "site";
/// The recipe operation of the record holding one cell's points.
pub const POINTS_OP: &str = "site.points";
/// A tile's recipe operation.
pub const TILE_OP: &str = "site.tile";
/// A site's outline's recipe operation.
pub const OUTLINE_OP: &str = "site.outline";
/// A site's summary's recipe operation.
pub const SUMMARY_OP: &str = "site.summary";
/// The version of every recipe here this crate writes.
pub const OP_VERSION: u32 = 1;
/// The argument that holds a site's cells' size, or a cell `[i, j]`.
pub const CELL_ARG: &str = "cell";
/// The argument that holds the thickness under the lowest point.
pub const THICKNESS_ARG: &str = "thickness";
/// The argument that holds the material's ID.
pub const MATERIAL_ARG: &str = "material";
/// The argument that holds the contour rule, and, filled, the contour lines.
pub const CONTOURS_ARG: &str = "contours";
/// The argument that holds the longest side a triangle of the ground may have, when one is set.
pub const LONGEST_ARG: &str = "longest";
/// The argument that holds the site's outline, and, filled, the tile's.
pub const OUTLINE_ARG: &str = "outline";
/// The summary's argument that holds the blocks holding at least one of the site's points.
pub const HELD_ARG: &str = "held";
/// The argument of a cell's record that holds the segments of breaklines meeting it, and, filled,
/// their parts in the tile.
pub const BREAKS_ARG: &str = "breaks";
/// The argument that holds the site's lowest elevation.
pub const LOW_ARG: &str = "low";
/// The argument that holds the site's highest elevation.
pub const HIGH_ARG: &str = "high";
/// The argument that names the site a cell's record belongs to.
pub const SITE_ARG: &str = "site";
/// The argument that holds a cell's points.
pub const POINTS_ARG: &str = "points";
/// The filled recipe's argument that holds the ground's triangles.
pub const FACES_ARG: &str = "faces";
/// The filled recipe's argument that holds the bottom's elevation.
pub const BOTTOM_ARG: &str = "bottom";
/// The filled recipe's argument that holds the tile's rings, for the plan, when it is not one
/// ring.
pub const RINGS_ARG: &str = "rings";
/// The filled recipe's argument that holds the cell's square, when the tile is not one ring.
pub const SQUARE_ARG: &str = "square";
/// The filled recipe's argument that lists the records it was worked from.
pub const READS_ARG: &str = "reads";
/// The site's argument, `true`, while it has a sub-division; absent otherwise.
pub const SUBDIVIDED_ARG: &str = "subdivided";
/// The filled recipe's argument that holds each face's sub-division, by its place in
/// [`GROUNDS_ARG`], or `null` for the site's own ground, when a sub-division holds any.
pub const REGIONS_ARG: &str = "regions";
/// The filled recipe's argument that lists the sub-divisions the faces lie in, each
/// `{"id":<ID>,"material":<ID>}`, a pad's with its elevation, cut and fill, by ID.
pub const GROUNDS_ARG: &str = "grounds";

/// The thickness a new site takes: 1 m under its lowest point.
pub const DEFAULT_THICKNESS: Length = Length::from_mm(1000);
/// The most a site's thickness may be: 1 km.
pub const MOST_THICKNESS: Length = Length::from_mm(1_000_000);
/// The least longest side a site may keep: 10 mm.
pub const LEAST_LONGEST: Length = Length::from_mm(10);
/// The most longest side a site may keep: 100 km, the most a site reaches.
pub const MOST_LONGEST: Length = Length::from_mm(100_000_000);
/// The material a new site takes: the library's average earth.
pub const DEFAULT_MATERIAL: &str = "earth-average";
/// The most points one cell may hold: its record stays under half a megabyte, and a tile is worked
/// from at most nine such cells in the common case.
pub const MOST_IN_CELL: usize = 10_000;
/// The most tiles a site may have: a site 100 km square in cells 277 m across or more, or 18 km
/// square in cells 50 m across. No record holds anything for every tile, so the limit is what one
/// entry of the log that makes a site may list.
pub const MOST_TILES: u64 = 131_072;

/// A site: its settings, and its outline and lowest and highest elevations, which its commands
/// keep in step with its points. Which cells hold points is kept in its blocks ([`crate::blocks`]).
/// Every value of this type has passed the checks of [`Site::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    cell: Length,
    thickness: Length,
    material: MaterialId,
    contours: ContourRule,
    longest: Option<Length>,
    outline: Vec<[i64; 3]>,
    low: Length,
    high: Length,
}

/// A site's settings, as a command sets them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Its cells' size.
    pub cell: Length,
    /// Its thickness under its lowest point.
    pub thickness: Length,
    /// Its material.
    pub material: MaterialId,
    /// Its contour rule.
    pub contours: ContourRule,
    /// The longest side a triangle of its ground may have, `None` for any: a longer triangle is
    /// not ground, so the ground's edge follows an irregular survey (note CON-A17-F1-P4).
    pub longest: Option<Length>,
}

impl Site {
    /// A site of these settings, outline and elevations.
    ///
    /// # Errors
    /// [`SiteError::CellSize`] and [`SiteError::Thickness`] for settings out of their ranges;
    /// [`SiteError::TooFew`] for an outline of fewer than three points and
    /// [`SiteError::OnOneLine`] for one that encloses no ground; [`SiteError::Malformed`] for an
    /// outline that is not its own hull from its least point, or elevations past the limit, out of
    /// order or that do not hold its corners; [`SiteError::TooDeep`],
    /// [`SiteError::TooManyContours`] and [`SiteError::TooManyTiles`].
    pub fn new(
        settings: Settings,
        outline: Vec<[i64; 3]>,
        low: Length,
        high: Length,
    ) -> Result<Self, SiteError> {
        let base = Base::new(settings, low)?;
        checked_outline(&outline)?;
        let limit = ELEVATION_LIMIT.steps().unsigned_abs();
        if high.steps().unsigned_abs() > limit
            || low.steps() > high.steps()
            || outline
                .iter()
                .any(|p| p[2] < low.steps() || p[2] > high.steps())
        {
            return Err(SiteError::Malformed(
                "the lowest and highest elevations are not within the limit, in order, round the \
                 outline's"
                    .to_owned(),
            ));
        }
        let Settings {
            cell,
            thickness,
            material,
            contours,
            longest,
        } = base.settings;
        let site = Self {
            cell,
            thickness,
            material,
            contours,
            longest,
            outline,
            low,
            high,
        };
        checked_count(low.steps(), high.steps(), &site.contours)?;
        site.tiles()?;
        Ok(site)
    }

    /// The site of these settings over `points` (at least three, not all on one line): their
    /// outline and their lowest and highest elevations worked out.
    ///
    /// # Errors
    /// [`SiteError::TooFew`] with fewer than three points; any refusal of [`Site::new`].
    pub fn of_points(settings: Settings, points: &Points) -> Result<Self, SiteError> {
        let (low, high) = points.range().ok_or(SiteError::TooFew { count: 0 })?;
        if points.len() < 3 {
            return Err(SiteError::TooFew {
                count: points.len(),
            });
        }
        let corners: Vec<[i64; 3]> = points.points().iter().map(SitePoint::corner).collect();
        Self::new(settings, hull::hull(&corners), low, high)
    }

    /// Its settings.
    #[must_use]
    pub fn settings(&self) -> Settings {
        Settings {
            cell: self.cell,
            thickness: self.thickness,
            material: self.material.clone(),
            contours: self.contours,
            longest: self.longest,
        }
    }

    /// Its cells' size.
    #[must_use]
    pub fn cell(&self) -> Length {
        self.cell
    }

    /// Its thickness under its lowest point.
    #[must_use]
    pub fn thickness(&self) -> Length {
        self.thickness
    }

    /// Its material.
    #[must_use]
    pub fn material(&self) -> &MaterialId {
        &self.material
    }

    /// Its contour rule.
    #[must_use]
    pub fn contour_rule(&self) -> &ContourRule {
        &self.contours
    }

    /// Its outline: its points' convex hull, anticlockwise from the least, every point on its
    /// edges, each `[x, y, z]` in grid steps.
    #[must_use]
    pub fn outline(&self) -> &[[i64; 3]] {
        &self.outline
    }

    /// Its lowest and highest elevations.
    #[must_use]
    pub fn range(&self) -> (Length, Length) {
        (self.low, self.high)
    }

    /// What every tile reads of it: its settings and its lowest elevation, with no sub-divided
    /// mark (the site's own record keeps that, [`with_site`]).
    #[must_use]
    pub fn base(&self) -> Base {
        Base {
            settings: self.settings(),
            low: self.low,
            subdivided: false,
        }
    }

    /// The marks of its blocks, `held` being the cells that hold its points: each block its
    /// outline reaches ([`crate::blocks::site_marks`]).
    #[must_use]
    pub fn marks(&self, held: &BTreeSet<Cell>) -> BTreeMap<Block, Marks> {
        site_marks(&self.outline, self.cell.steps(), held)
    }

    /// The same site with other settings, its cells the same size: cells of another size hold
    /// other points, so such a site is made again from all its points ([`Site::of_points`]).
    ///
    /// # Errors
    /// [`SiteError::Malformed`] for cells of another size; any refusal of [`Site::new`].
    pub fn with_settings(&self, settings: Settings) -> Result<Self, SiteError> {
        if settings.cell != self.cell {
            return Err(SiteError::Malformed(
                "a site's cells change size only when it is made again from all its points"
                    .to_owned(),
            ));
        }
        Self::new(settings, self.outline.clone(), self.low, self.high)
    }

    /// The same site over other points: their outline and elevations.
    ///
    /// # Errors
    /// Any refusal of [`Site::new`].
    pub fn with_ground(
        &self,
        outline: Vec<[i64; 3]>,
        low: Length,
        high: Length,
    ) -> Result<Self, SiteError> {
        Self::new(self.settings(), outline, low, high)
    }

    /// The cells its outline reaches into, by row, then column: one tile each.
    ///
    /// # Errors
    /// [`SiteError::TooManyTiles`] past [`MOST_TILES`].
    pub fn tiles(&self) -> Result<Vec<Cell>, SiteError> {
        cells_meeting(&self.outline, self.cell.steps(), true, MOST_TILES)
            .map_err(|count| SiteError::TooManyTiles { count })
    }

    /// The cells its outline meets at a point at least, by row, then column: every cell that may
    /// hold one of its points.
    #[must_use]
    pub fn cells(&self) -> Vec<Cell> {
        // A site's outline reaches at most its tiles and a ring round them.
        cells_meeting(&self.outline, self.cell.steps(), false, u64::MAX).unwrap_or_default()
    }

    /// The cell holding `at`.
    #[must_use]
    pub fn cell_of(&self, at: Point) -> Cell {
        Cell::of(at, self.cell.steps())
    }

    /// The blocks its outline reaches: every block that may have a record.
    #[must_use]
    pub fn blocks(&self) -> BTreeSet<Block> {
        self.cells().into_iter().map(Block::of).collect()
    }
}

/// What every tile of a site reads: its settings and its lowest elevation, from the site's own
/// record. Every value of this type has passed the checks of [`Base::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Base {
    settings: Settings,
    low: Length,
    subdivided: bool,
}

impl Base {
    /// The settings and lowest elevation of a site.
    ///
    /// # Errors
    /// [`SiteError::CellSize`], [`SiteError::Thickness`] and [`SiteError::Longest`] for settings out
    /// of their ranges; [`SiteError::Malformed`] for a lowest elevation past the limit;
    /// [`SiteError::TooDeep`] for a bottom past it.
    pub fn new(settings: Settings, low: Length) -> Result<Self, SiteError> {
        let cell = settings.cell.steps();
        if cell < LEAST_CELL.steps() || cell > MOST_CELL.steps() {
            return Err(SiteError::CellSize);
        }
        let thickness = settings.thickness.steps();
        if thickness <= 0 || thickness > MOST_THICKNESS.steps() {
            return Err(SiteError::Thickness);
        }
        if settings.longest.is_some_and(|longest| {
            longest.steps() < LEAST_LONGEST.steps() || longest.steps() > MOST_LONGEST.steps()
        }) {
            return Err(SiteError::Longest);
        }
        if low.steps().unsigned_abs() > ELEVATION_LIMIT.steps().unsigned_abs() {
            return Err(SiteError::Malformed(
                "the lowest elevation is not within the limit".to_owned(),
            ));
        }
        let base = Self {
            settings,
            low,
            subdivided: false,
        };
        base.bottom()?;
        Ok(base)
    }

    /// Whether the site has a sub-division ([`SUBDIVIDED_ARG`]).
    #[must_use]
    pub fn subdivided(&self) -> bool {
        self.subdivided
    }

    /// Its settings.
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Its lowest elevation.
    #[must_use]
    pub fn low(&self) -> Length {
        self.low
    }

    /// Its bottom's elevation: its lowest point's less its thickness.
    ///
    /// # Errors
    /// [`SiteError::TooDeep`] for a bottom beyond the elevation limit.
    pub fn bottom(&self) -> Result<Length, SiteError> {
        self.under(self.low).map_err(|_| SiteError::TooDeep)
    }

    /// The bottom under a pad at `elevation`: the elevation less its thickness.
    ///
    /// # Errors
    /// [`SiteError::PadDeep`] for a bottom beyond the elevation limit.
    pub fn under(&self, elevation: Length) -> Result<Length, SiteError> {
        let bottom = elevation
            .checked_sub(self.settings.thickness)
            .ok_or(SiteError::PadDeep)?;
        if bottom.steps() < ELEVATION_LIMIT.steps().saturating_neg() {
            return Err(SiteError::PadDeep);
        }
        Ok(bottom)
    }
}

/// Refuses an outline that is not a site's: fewer than three corners, no ground inside, not its
/// own hull from its least corner, or a corner's elevation past the limit.
fn checked_outline(outline: &[[i64; 3]]) -> Result<(), SiteError> {
    if outline.len() < 3 {
        return Err(SiteError::TooFew {
            count: outline.len(),
        });
    }
    if area(outline) <= 0 {
        return Err(SiteError::OnOneLine);
    }
    if hull::hull(outline) != outline {
        return Err(SiteError::Malformed(
            "the outline is not the convex hull of its corners, from its least".to_owned(),
        ));
    }
    let limit = ELEVATION_LIMIT.steps().unsigned_abs();
    if outline.iter().any(|p| p[2].unsigned_abs() > limit) {
        return Err(SiteError::Malformed(
            "an outline corner's elevation is not within the limit".to_owned(),
        ));
    }
    Ok(())
}

/// A length argument in its stored spelling.
pub(crate) fn length_value(length: Length) -> Value {
    Value::String(write_length(length))
}

/// A cell as `[i, j]`.
fn cell_value(cell: Cell) -> Value {
    json!([cell.i, cell.j])
}

/// A recipe of construct's of `op` at this crate's version.
pub(crate) fn recipe_of(op: &str, args: BTreeMap<String, Value>) -> Recipe {
    let mut recipe = Recipe::construct(op, args);
    recipe.op_version = OP_VERSION;
    recipe
}

/// Whether `recipe` is construct's `op`, any version.
fn is_op(recipe: &Recipe, op: &str) -> bool {
    recipe.owner == "construct" && recipe.op == op
}

/// A recipe's argument, or why not.
pub(crate) fn arg<'a>(recipe: &'a Recipe, key: &str) -> Result<&'a Value, SiteError> {
    recipe
        .args
        .get(key)
        .ok_or_else(|| SiteError::Malformed(format!("the recipe has no {key}")))
}

/// Refuses a recipe of another op or version.
pub(crate) fn of_op(recipe: &Recipe, op: &str) -> Result<(), SiteError> {
    if !is_op(recipe, op) || recipe.op_version != OP_VERSION {
        return Err(SiteError::Malformed(format!(
            "a {} recipe of version {} is not a {op} recipe of version {OP_VERSION}",
            recipe.op, recipe.op_version
        )));
    }
    Ok(())
}

/// A stored length, or why not.
pub(crate) fn length_of(value: &Value, what: &str) -> Result<Length, SiteError> {
    value
        .as_str()
        .and_then(read_length)
        .ok_or_else(|| SiteError::Malformed(format!("its {what} is not a stored length")))
}

/// A cell `[i, j]`, or why not.
pub(crate) fn cell_of(value: &Value) -> Result<Cell, SiteError> {
    let bad = || SiteError::Malformed("its cell is not [i, j]".to_owned());
    let pair = value.as_array().filter(|l| l.len() == 2).ok_or_else(bad)?;
    match (
        pair.first().and_then(Value::as_i64),
        pair.get(1).and_then(Value::as_i64),
    ) {
        (Some(i), Some(j)) => Ok(Cell { i, j }),
        _ => Err(bad()),
    }
}

/// A site ID, or why not.
pub(crate) fn id_of(value: &Value) -> Result<Id, SiteError> {
    value
        .as_str()
        .and_then(|text| Id::parse(text).ok())
        .ok_or_else(|| SiteError::Malformed("its site is not an ID".to_owned()))
}

/// Refuses a recipe that is not in its one spelling: what it was read as, written again, is not
/// the recipe.
pub(crate) fn one_spelling(read: &Recipe, recipe: &Recipe, what: &str) -> Result<(), SiteError> {
    if read != recipe {
        return Err(SiteError::Malformed(format!(
            "the {what} recipe is not in its one spelling"
        )));
    }
    Ok(())
}

/// The recipe of a site's own record: its settings and lowest elevation.
#[must_use]
pub fn site_recipe(site: &Site) -> Recipe {
    base_recipe(&site.base())
}

/// The recipe of the record holding `base`.
fn base_recipe(base: &Base) -> Recipe {
    let settings = &base.settings;
    let mut args = BTreeMap::new();
    args.insert(CELL_ARG.to_owned(), length_value(settings.cell));
    args.insert(THICKNESS_ARG.to_owned(), length_value(settings.thickness));
    args.insert(
        MATERIAL_ARG.to_owned(),
        Value::String(settings.material.as_str().to_owned()),
    );
    let mut rule = Map::new();
    rule.insert(
        "interval".to_owned(),
        length_value(settings.contours.interval()),
    );
    rule.insert("major".to_owned(), json!(settings.contours.major_every()));
    args.insert(CONTOURS_ARG.to_owned(), Value::Object(rule));
    if let Some(longest) = settings.longest {
        args.insert(LONGEST_ARG.to_owned(), length_value(longest));
    }
    args.insert(LOW_ARG.to_owned(), length_value(base.low));
    if base.subdivided {
        args.insert(SUBDIVIDED_ARG.to_owned(), Value::Bool(true));
    }
    recipe_of(SITE_OP, args)
}

/// A site's own recipe read back: exactly [`site_recipe`]'s form, every argument in its one
/// spelling.
///
/// # Errors
/// [`SiteError::Malformed`] for a recipe that is not a site's of this version or not in its one
/// spelling; any refusal of [`ContourRule::new`] and [`Base::new`].
pub fn base_of(recipe: &Recipe) -> Result<Base, SiteError> {
    of_op(recipe, SITE_OP)?;
    let material = arg(recipe, MATERIAL_ARG)?
        .as_str()
        .and_then(|text| MaterialId::parse(text).ok())
        .ok_or_else(|| SiteError::Malformed("its material is not a material's ID".to_owned()))?;
    let rule = arg(recipe, CONTOURS_ARG)?;
    let interval = length_of(
        rule.get("interval").unwrap_or(&Value::Null),
        "contour interval",
    )?;
    let major = rule
        .get("major")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| SiteError::Malformed("its major contour count is not a count".to_owned()))?;
    let subdivided = match recipe.args.get(SUBDIVIDED_ARG) {
        None => false,
        Some(Value::Bool(true)) => true,
        Some(_) => {
            return Err(SiteError::Malformed(
                "its sub-divided mark is not `true`".to_owned(),
            ));
        }
    };
    let mut base = Base::new(
        Settings {
            cell: length_of(arg(recipe, CELL_ARG)?, "cell size")?,
            thickness: length_of(arg(recipe, THICKNESS_ARG)?, "thickness")?,
            material,
            contours: ContourRule::new(interval, major)?,
            longest: recipe
                .args
                .get(LONGEST_ARG)
                .map(|value| length_of(value, "longest side kept"))
                .transpose()?,
        },
        length_of(arg(recipe, LOW_ARG)?, "lowest elevation")?,
    )?;
    base.subdivided = subdivided;
    one_spelling(&base_recipe(&base), recipe, "site's")?;
    Ok(base)
}

/// The record of a site's outline, of site `site` (named `name`, the site's).
///
/// # Errors
/// [`SiteError::IdLong`] for a site ID longer than [`MOST_SITE_ID`].
pub fn outline_record(
    site: &Id,
    document: &Id,
    name: &str,
    of: &Site,
) -> Result<Element, SiteError> {
    outline_element(site, document, name, &of.outline)
}

/// The record of the outline `outline` of site `site`, named `name`.
fn outline_element(
    site: &Id,
    document: &Id,
    name: &str,
    outline: &[[i64; 3]],
) -> Result<Element, SiteError> {
    let id = part(outline_id(site))?;
    let mut args = BTreeMap::new();
    args.insert(SITE_ARG.to_owned(), Value::String(site.as_str().to_owned()));
    args.insert(OUTLINE_ARG.to_owned(), json!(outline));
    Ok(bare(
        &id,
        document,
        OUTLINE_KIND,
        name,
        recipe_of(OUTLINE_OP, args),
    ))
}

/// The outline a site's outline record holds, read strictly: of site `site`, exactly as
/// [`outline_record`] writes it, its own convex hull from its least corner with ground inside.
///
/// # Errors
/// [`SiteError::NotASite`] for a record of another kind; [`SiteError::Malformed`] for one of
/// another site or not in its one spelling; [`SiteError::TooFew`] and [`SiteError::OnOneLine`] for
/// an outline with no ground inside.
pub fn outline_of(record: &Element, site: &Id) -> Result<Vec<[i64; 3]>, SiteError> {
    kind_is(record, OUTLINE_KIND)?;
    let recipe = &record.recipe;
    of_op(recipe, OUTLINE_OP)?;
    if id_of(arg(recipe, SITE_ARG)?)? != *site {
        return Err(SiteError::Malformed(format!(
            "{} is another site's outline",
            record.id
        )));
    }
    let outline = arg(recipe, OUTLINE_ARG)?
        .as_array()
        .and_then(|list| list.iter().map(corner).collect::<Option<Vec<_>>>())
        .ok_or_else(|| SiteError::Malformed("its outline is not a list of [x, y, z]".to_owned()))?;
    checked_outline(&outline)?;
    let again = outline_element(site, &record.document, &record.name, &outline)?;
    if again != *record {
        return Err(SiteError::Malformed(format!(
            "{} is not in its one spelling",
            record.id
        )));
    }
    Ok(outline)
}

/// The record of a site's summary, of site `site` (named `name`, the site's): its highest
/// elevation `high` and the blocks `held` holding at least one point.
///
/// # Errors
/// [`SiteError::IdLong`] for a site ID longer than [`MOST_SITE_ID`].
pub fn summary_record(
    site: &Id,
    document: &Id,
    name: &str,
    high: Length,
    held: &BTreeSet<Block>,
) -> Result<Element, SiteError> {
    let id = part(summary_id(site))?;
    let mut args = BTreeMap::new();
    args.insert(SITE_ARG.to_owned(), Value::String(site.as_str().to_owned()));
    args.insert(HIGH_ARG.to_owned(), length_value(high));
    args.insert(
        HELD_ARG.to_owned(),
        Value::Array(held.iter().map(|b| json!([b.i, b.j])).collect()),
    );
    Ok(bare(
        &id,
        document,
        SUMMARY_KIND,
        name,
        recipe_of(SUMMARY_OP, args),
    ))
}

/// The highest elevation and the blocks holding points a site's summary holds, read strictly: of
/// site `site`, exactly as [`summary_record`] writes them.
///
/// # Errors
/// [`SiteError::NotASite`] for a record of another kind; [`SiteError::Malformed`] for one of
/// another site, an elevation past the limit, or one not in its one spelling.
pub fn summary_of(record: &Element, site: &Id) -> Result<(Length, BTreeSet<Block>), SiteError> {
    kind_is(record, SUMMARY_KIND)?;
    let recipe = &record.recipe;
    of_op(recipe, SUMMARY_OP)?;
    if id_of(arg(recipe, SITE_ARG)?)? != *site {
        return Err(SiteError::Malformed(format!(
            "{} is another site's summary",
            record.id
        )));
    }
    let high = length_of(arg(recipe, HIGH_ARG)?, "highest elevation")?;
    if high.steps().unsigned_abs() > ELEVATION_LIMIT.steps().unsigned_abs() {
        return Err(SiteError::Malformed(
            "the highest elevation is not within the limit".to_owned(),
        ));
    }
    let held = arg(recipe, HELD_ARG)?
        .as_array()
        .ok_or_else(|| SiteError::Malformed("its blocks holding points are not a list".to_owned()))?
        .iter()
        .map(|v| cell_of(v).map(|c| Block { i: c.i, j: c.j }))
        .collect::<Result<BTreeSet<Block>, SiteError>>()?;
    let again = summary_record(site, &record.document, &record.name, high, &held)?;
    if again != *record {
        return Err(SiteError::Malformed(format!(
            "{} is not in its one spelling",
            record.id
        )));
    }
    Ok((high, held))
}

/// The site its own record, its outline's and its summary's hold together, and the blocks holding
/// points, each read strictly.
///
/// # Errors
/// Any refusal of [`site_of_record`], [`outline_of`], [`summary_of`] and [`Site::new`].
pub fn site_of_records(
    record: &Element,
    outline: &Element,
    summary: &Element,
) -> Result<(Site, BTreeSet<Block>), SiteError> {
    let base = site_of_record(record)?;
    let ring = outline_of(outline, &record.id)?;
    let (high, held) = summary_of(summary, &record.id)?;
    let site = Site::new(base.settings, ring, base.low, high)?;
    Ok((site, held))
}

/// Refuses a record not of `kind`.
pub(crate) fn kind_is(record: &Element, kind: &str) -> Result<(), SiteError> {
    if record.kind != kind {
        return Err(SiteError::NotASite(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    Ok(())
}

/// `[x, y, z]` of whole numbers.
fn corner(value: &Value) -> Option<[i64; 3]> {
    let list = value.as_array().filter(|l| l.len() == 3)?;
    Some([
        list.first()?.as_i64()?,
        list.get(1)?.as_i64()?,
        list.get(2)?.as_i64()?,
    ])
}

/// Whether a record is a site.
#[must_use]
pub fn is_site(record: &Element) -> bool {
    record.kind == SITE_KIND
}

/// Whether a record is a site or one of its parts (its outline, summary, a block, one cell's
/// points, a tile): the records only the site's own commands write.
#[must_use]
pub fn is_site_part(record: &Element) -> bool {
    [
        SITE_KIND,
        OUTLINE_KIND,
        SUMMARY_KIND,
        crate::blocks::BLOCK_KIND,
        POINTS_KIND,
        TILE_KIND,
    ]
    .contains(&record.kind.as_str())
}

/// A record on the origin, on no level, with no references.
pub(crate) fn bare(id: &Id, document: &Id, kind: &str, name: &str, recipe: Recipe) -> Element {
    Element {
        id: id.clone(),
        document: document.clone(),
        kind: kind.to_owned(),
        name: name.to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe,
        props: BTreeMap::new(),
        references: Vec::new(),
    }
}

/// A new site's record.
///
/// # Errors
/// [`SiteError::IdLong`] for an ID longer than [`MOST_SITE_ID`].
pub fn site_record(id: &Id, document: &Id, name: &str, site: &Site) -> Result<Element, SiteError> {
    if id.as_str().len() > MOST_SITE_ID {
        return Err(SiteError::IdLong);
    }
    Ok(bare(id, document, SITE_KIND, name, site_recipe(site)))
}

/// A site's own record read: what every tile reads of it.
///
/// # Errors
/// [`SiteError::NotASite`] for a record of another kind; any refusal of [`base_of`].
pub fn site_of_record(record: &Element) -> Result<Base, SiteError> {
    if !is_site(record) {
        return Err(SiteError::NotASite(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    base_of(&record.recipe)
}

/// A site's own record with `site`'s settings and lowest elevation in place of its own, its
/// sub-divided mark kept: its recipe changes, nothing else.
///
/// # Errors
/// [`SiteError::NotASite`] for a record of another kind.
pub fn with_site(mut record: Element, site: &Site) -> Result<Element, SiteError> {
    if !is_site(&record) {
        return Err(SiteError::NotASite(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    let mark = record.recipe.args.get(SUBDIVIDED_ARG).cloned();
    record.recipe = site_recipe(site);
    if let Some(mark) = mark {
        record.recipe.args.insert(SUBDIVIDED_ARG.to_owned(), mark);
    }
    Ok(record)
}

/// A site's own record marked as having a sub-division, or not ([`SUBDIVIDED_ARG`]): its recipe
/// changes, nothing else.
///
/// # Errors
/// [`SiteError::NotASite`] for a record of another kind; any refusal of [`site_of_record`].
pub fn with_subdivided(mut record: Element, subdivided: bool) -> Result<Element, SiteError> {
    let mut base = site_of_record(&record)?;
    base.subdivided = subdivided;
    record.recipe = base_recipe(&base);
    Ok(record)
}

/// The ID of a record of `site`'s, or why not.
fn part(id: Option<Id>) -> Result<Id, SiteError> {
    id.ok_or(SiteError::IdLong)
}

/// The record holding the points of cell `cell` of the site `site` (`width` grid steps across),
/// with no breakline: [`cell_record`] with none.
///
/// # Errors
/// As [`cell_record`]'s.
pub fn points_record(
    site: &Id,
    document: &Id,
    name: &str,
    width: i64,
    cell: Cell,
    points: &Points,
) -> Result<Element, SiteError> {
    cell_record(
        site,
        document,
        name,
        width,
        cell,
        points,
        &Breaks::default(),
    )
}

/// The record of cell `cell` of the site `site` (`width` grid steps across): its points, and the
/// segments of the site's breaklines its square meets; named after the site's own record, `name`.
///
/// # Errors
/// [`SiteError::IdLong`] for a site ID longer than [`MOST_SITE_ID`]; [`SiteError::TooFew`] for no
/// point and no segment; [`SiteError::CellFull`] past [`MOST_IN_CELL`] points and
/// [`SiteError::BreaksFull`] past as many segments; [`SiteError::Malformed`] for a point outside
/// the cell or a segment that does not meet it.
pub fn cell_record(
    site: &Id,
    document: &Id,
    name: &str,
    width: i64,
    cell: Cell,
    points: &Points,
    breaks: &Breaks,
) -> Result<Element, SiteError> {
    let id = part(points_id(site, cell))?;
    check_cell(width, cell, points, breaks)?;
    let mut args = BTreeMap::new();
    args.insert(SITE_ARG.to_owned(), Value::String(site.as_str().to_owned()));
    args.insert(CELL_ARG.to_owned(), cell_value(cell));
    args.insert(POINTS_ARG.to_owned(), points.to_value());
    if !breaks.is_empty() {
        args.insert(BREAKS_ARG.to_owned(), breaks.to_value());
    }
    Ok(bare(
        &id,
        document,
        POINTS_KIND,
        name,
        recipe_of(POINTS_OP, args),
    ))
}

/// Refuses points and segments that do not belong in one record of cell `cell`: neither, too
/// many, a point outside the cell or a segment that does not meet it.
fn check_cell(width: i64, cell: Cell, points: &Points, breaks: &Breaks) -> Result<(), SiteError> {
    let corner_place = || {
        cell.square(width)
            .map_or_else(String::new, |[x, y, _, _]| place(Point { x, y }))
    };
    if points.is_empty() && breaks.is_empty() {
        return Err(SiteError::TooFew { count: 0 });
    }
    if points.len() > MOST_IN_CELL {
        return Err(SiteError::CellFull { at: corner_place() });
    }
    if breaks.len() > MOST_IN_CELL {
        return Err(SiteError::BreaksFull { at: corner_place() });
    }
    let square = cell.square(width);
    if breaks
        .segments()
        .iter()
        .any(|[p, q]| !square.is_some_and(|sq| meets_square(plan(*p), plan(*q), sq)))
    {
        return Err(SiteError::Malformed(format!(
            "a breakline of the cell from {} does not meet it",
            corner_place()
        )));
    }
    if points
        .points()
        .iter()
        .any(|p| Cell::of(p.at, width) != cell)
    {
        return Err(SiteError::Malformed(format!(
            "a point of the cell from {} is outside it",
            corner_place()
        )));
    }
    Ok(())
}

/// The points a cell's record holds, read strictly, its breaklines left out: [`cell_of_record`]
/// reads both.
///
/// # Errors
/// As [`cell_of_record`]'s.
pub fn points_of(record: &Element, site: &Id, width: i64, cell: Cell) -> Result<Points, SiteError> {
    cell_of_record(record, site, width, cell).map(|(points, _)| points)
}

/// The points and the breaklines' segments a cell's record holds, read strictly: of site `site`
/// and cell `cell`, `width` grid steps, exactly as [`cell_record`] writes them.
///
/// # Errors
/// [`SiteError::NotASite`] for a record of another kind; [`SiteError::Malformed`] for one of
/// another site or cell, or not in its one spelling; any refusal of [`Points::from_value`], of
/// [`Breaks::from_value`] and of [`cell_record`].
pub fn cell_of_record(
    record: &Element,
    site: &Id,
    width: i64,
    cell: Cell,
) -> Result<(Points, Breaks), SiteError> {
    if record.kind != POINTS_KIND {
        return Err(SiteError::NotASite(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    let recipe = &record.recipe;
    of_op(recipe, POINTS_OP)?;
    if id_of(arg(recipe, SITE_ARG)?)? != *site || cell_of(arg(recipe, CELL_ARG)?)? != cell {
        return Err(SiteError::Malformed(format!(
            "{} holds another site's or cell's points",
            record.id
        )));
    }
    let points = Points::from_value(arg(recipe, POINTS_ARG)?)?;
    let breaks = match recipe.args.get(BREAKS_ARG) {
        Some(value) => Breaks::from_value(value)?,
        None => Breaks::default(),
    };
    let again = cell_record(
        site,
        &record.document,
        &record.name,
        width,
        cell,
        &points,
        &breaks,
    )?;
    if again != *record {
        return Err(SiteError::Malformed(format!(
            "{} is not in its one spelling",
            record.id
        )));
    }
    Ok((points, breaks))
}

/// A tile's recipe: the site and the cell.
#[must_use]
pub fn tile_recipe(site: &Id, cell: Cell) -> Recipe {
    let mut args = BTreeMap::new();
    args.insert(SITE_ARG.to_owned(), Value::String(site.as_str().to_owned()));
    args.insert(CELL_ARG.to_owned(), cell_value(cell));
    recipe_of(TILE_OP, args)
}

/// Whether a recipe is a tile's (any version), filled or not: the regenerator fills it
/// ([`fill`]).
#[must_use]
pub fn is_tile_recipe(recipe: &Recipe) -> bool {
    is_op(recipe, TILE_OP)
}

/// A tile's recipe read back: its site and cell, exactly as [`tile_recipe`] writes them.
///
/// # Errors
/// [`SiteError::Malformed`] for a recipe that is not a tile's of this version, or not in its one
/// spelling.
pub fn tile_of(recipe: &Recipe) -> Result<(Id, Cell), SiteError> {
    of_op(recipe, TILE_OP)?;
    let site = id_of(arg(recipe, SITE_ARG)?)?;
    let cell = cell_of(arg(recipe, CELL_ARG)?)?;
    one_spelling(&tile_recipe(&site, cell), recipe, "tile's")?;
    Ok((site, cell))
}

/// The tile record of cell `cell` of site `site`, named `name` (the site's).
///
/// # Errors
/// [`SiteError::IdLong`] for a site ID longer than [`MOST_SITE_ID`].
pub fn tile_record(site: &Id, document: &Id, name: &str, cell: Cell) -> Result<Element, SiteError> {
    let id = part(tile_id(site, cell))?;
    let mut record = bare(&id, document, TILE_KIND, name, tile_recipe(site, cell));
    record
        .props
        .insert(CATEGORY_KEY.to_owned(), TOPOGRAPHY.0.to_string());
    Ok(record)
}

/// The records a tile's fill reads even before any is read, so a tile that could not be filled is
/// built again when they change: its site's record, the blocks of its cell and the eight round it,
/// and those cells' points.
#[must_use]
pub fn tile_reads(recipe: &Recipe) -> Vec<String> {
    let Ok((site, cell)) = tile_of(recipe) else {
        return Vec::new();
    };
    let mut out = vec![site.as_str().to_owned()];
    let mut blocks = BTreeSet::new();
    let mut points = Vec::new();
    for di in -1..=1 {
        for dj in -1..=1 {
            if let Some(near) = cell.beside(di, dj) {
                blocks.insert(Block::of(near));
                points.extend(points_id(&site, near));
            }
        }
    }
    out.extend(
        blocks
            .into_iter()
            .filter_map(|b| block_id(&site, b))
            .map(|id| id.as_str().to_owned()),
    );
    out.extend(points.into_iter().map(|id| id.as_str().to_owned()));
    out
}

/// The records a filled tile's recipe was worked from ([`READS_ARG`]).
#[must_use]
pub fn filled_reads(recipe: &Recipe) -> Vec<String> {
    recipe
        .args
        .get(READS_ARG)
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// What a tile has read so far: the points of cells, the marks of blocks (a block with no record
/// marked as one), and, once read, the site's outline and the blocks its summary says hold points.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    /// Each cell read, with its points (none for a cell with no record).
    pub points: BTreeMap<Cell, Points>,
    /// Each cell read that the segments of breaklines meet, with them.
    pub breaks: BTreeMap<Cell, Breaks>,
    /// Each block read, with its marks.
    pub blocks: BTreeMap<Block, Marks>,
    /// The site's outline, once read.
    pub outline: Option<Vec<[i64; 3]>>,
    /// The blocks holding points, from the site's summary, once read.
    pub held: Option<BTreeSet<Block>>,
    /// Each block read for its sub-divisions, with those it lists (none for a block with no
    /// record).
    pub index: BTreeMap<Block, BTreeSet<Id>>,
    /// The blocks that list sub-divisions, from the site's listing, once read.
    pub listed: Option<BTreeSet<Block>>,
    /// Each sub-division read, by ID.
    pub subdivisions: BTreeMap<Id, Subdivision>,
}

/// The records a tile asks for next, each by its ID.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wants {
    /// Cells' points records (a missing record is a cell with no points).
    pub points: BTreeMap<Cell, Id>,
    /// Blocks' records (a missing record is a block whose every cell is outside).
    pub blocks: BTreeMap<Block, Id>,
    /// The site's outline record.
    pub outline: Option<Id>,
    /// The site's summary record.
    pub summary: Option<Id>,
    /// Blocks' lists of sub-divisions (a missing record is a block that lists none).
    pub index: BTreeMap<Block, Id>,
    /// The site's listing of the blocks that list sub-divisions.
    pub listing: Option<Id>,
    /// Sub-divisions' records, by ID.
    pub subdivisions: BTreeSet<Id>,
}

/// What [`fill`] gives: the filled recipe, or the records it needs next.
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    /// The recipe the builder takes.
    Built(Recipe),
    /// The records to read next.
    Need(Wants),
}

/// The recipe the builder takes for the tile of `recipe`, of the site whose own record is
/// `site_id` and holds `base`, from what it has read so far, `loaded`, as the module header says;
/// or the records it needs first ([`mod@crate::tile`] says which). It never asks for nothing, nor for a
/// record read already, so reading what it asks for until it is built ends.
///
/// # Errors
/// Any refusal of [`tile_of`], of [`crate::tile::tile`] and of [`Base::bottom`];
/// [`SiteError::Malformed`] for a tile of another site; [`SiteError::IdLong`] for a site ID longer
/// than [`MOST_SITE_ID`].
pub fn fill(
    recipe: &Recipe,
    site_id: &Id,
    base: &Base,
    loaded: &Loaded,
) -> Result<Fill, SiteError> {
    let (of, cell) = tile_of(recipe)?;
    if of != *site_id {
        return Err(SiteError::Malformed(format!(
            "the tile is of {of}, not of {site_id}"
        )));
    }
    let settings = &base.settings;
    let known = Known {
        points: &loaded.points,
        breaks: &loaded.breaks,
        blocks: &loaded.blocks,
        outline: loaded.outline.as_deref(),
        held: loaded.held.as_ref(),
        subdivided: base.subdivided,
        index: &loaded.index,
        listed: loaded.listed.as_ref(),
        subdivisions: &loaded.subdivisions,
    };
    let built = match tile(
        &known,
        settings.cell.steps(),
        cell,
        &settings.contours,
        settings.longest,
    )? {
        Step::Need(need) => return Ok(Fill::Need(wants_of(site_id, need)?)),
        Step::Built(built) => built,
    };
    let faces: Vec<Value> = built.faces.iter().map(|f| json!(f.corners)).collect();
    let lines: Vec<Value> = built
        .contours
        .iter()
        .map(|line| {
            json!({
                "closed": line.closed,
                "elevation": line.elevation.steps(),
                "major": line.major,
                "points": line.points,
            })
        })
        .collect();
    let reads = reads_of(site_id, loaded)?;
    let mut out = recipe.clone();
    out.args = BTreeMap::new();
    out.args.insert(FACES_ARG.to_owned(), Value::Array(faces));
    if built.outline.is_empty() {
        out.args.insert(RINGS_ARG.to_owned(), json!(built.rings));
        out.args.insert(SQUARE_ARG.to_owned(), json!(built.square));
    } else {
        out.args
            .insert(OUTLINE_ARG.to_owned(), json!(built.outline));
    }
    if !built.breaks.is_empty() {
        out.args.insert(BREAKS_ARG.to_owned(), json!(built.breaks));
    }
    let mut bottom = base.bottom()?;
    if !built.subdivisions.is_empty() {
        out.args
            .insert(REGIONS_ARG.to_owned(), json!(built.regions));
        let mut grounds = Vec::with_capacity(built.subdivisions.len());
        for (place, sub) in built.subdivisions.iter().enumerate() {
            let held = loaded.subdivisions.get(sub).ok_or_else(|| {
                SiteError::Malformed(format!("the tile names {sub}, which it did not read"))
            })?;
            let material = held.material().as_str();
            let Some(level) = held.elevation() else {
                grounds.push(json!({ "id": sub.as_str(), "material": material }));
                continue;
            };
            let volumes = pad_volumes(&built, place, level)?;
            bottom = bottom.min(base.under(level)?);
            grounds.push(json!({
                "id": sub.as_str(),
                "material": material,
                "elevation": level.steps(),
                "cut": volumes.cut.to_string(),
                "fill": volumes.fill.to_string(),
            }));
        }
        out.args
            .insert(GROUNDS_ARG.to_owned(), Value::Array(grounds));
    }
    out.args
        .insert(BOTTOM_ARG.to_owned(), json!(bottom.steps()));
    out.args.insert(
        MATERIAL_ARG.to_owned(),
        Value::String(settings.material.as_str().to_owned()),
    );
    out.args
        .insert(CONTOURS_ARG.to_owned(), Value::Array(lines));
    out.args.insert(READS_ARG.to_owned(), Value::Array(reads));
    Ok(Fill::Built(out))
}

/// The IDs of the records `need` asks for, of the site `site_id`.
fn wants_of(site_id: &Id, need: crate::tile::Need) -> Result<Wants, SiteError> {
    let mut out = Wants::default();
    for cell in need.cells {
        out.points.insert(cell, part(points_id(site_id, cell))?);
    }
    for block in need.blocks {
        out.blocks.insert(block, part(block_id(site_id, block))?);
    }
    if need.outline {
        out.outline = Some(part(outline_id(site_id))?);
    }
    if need.summary {
        out.summary = Some(part(summary_id(site_id))?);
    }
    for block in need.index {
        out.index.insert(block, part(index_id(site_id, block))?);
    }
    if need.listing {
        out.listing = Some(part(listing_id(site_id))?);
    }
    out.subdivisions = need.subdivisions;
    Ok(out)
}

/// The IDs of every record a tile of the site `site_id` was filled from, `loaded`: its `reads`,
/// the site's own record first.
fn reads_of(site_id: &Id, loaded: &Loaded) -> Result<Vec<Value>, SiteError> {
    let id = |id: Option<Id>| -> Result<Value, SiteError> {
        Ok(Value::String(part(id)?.as_str().to_owned()))
    };
    let mut reads = vec![Value::String(site_id.as_str().to_owned())];
    if loaded.outline.is_some() {
        reads.push(id(outline_id(site_id))?);
    }
    if loaded.held.is_some() {
        reads.push(id(summary_id(site_id))?);
    }
    for block in loaded.blocks.keys() {
        reads.push(id(block_id(site_id, *block))?);
    }
    for near in loaded.points.keys() {
        reads.push(id(points_id(site_id, *near))?);
    }
    if loaded.listed.is_some() {
        reads.push(id(listing_id(site_id))?);
    }
    for block in loaded.index.keys() {
        reads.push(id(index_id(site_id, *block))?);
    }
    for sub in loaded.subdivisions.keys() {
        reads.push(Value::String(sub.as_str().to_owned()));
    }
    Ok(reads)
}

/// The cut and fill of a pad at `level` over the faces of the tile `built` in its sub-division
/// numbered `place` ([`crate::volume`]).
fn pad_volumes(built: &Tile, place: usize, level: Length) -> Result<Volumes, SiteError> {
    let mut each = Vec::new();
    for (face, region) in built.faces.iter().zip(&built.regions) {
        if *region == Some(place) {
            each.push(face_volumes(face.corners, level.steps())?);
        }
    }
    Ok(Volumes::total(&each))
}

/// The outline of a site's points once the point `p` is added at its place (or, where one stands
/// there, given its elevation): the hull of the outline and `p`. A point that comes outside
/// joins the outline, with every corner of the outline still on its new edges (no other point
/// can be on them: the part of a new edge outside the old outline holds no point, and the part on
/// it is the old outline's edges); one inside leaves it as it was.
#[must_use]
pub fn outline_with(outline: &[[i64; 3]], p: [i64; 3]) -> Vec<[i64; 3]> {
    if let Some(slot) = outline.iter().position(|q| plan(*q) == plan(p)) {
        let mut out = outline.to_vec();
        if let Some(corner) = out.get_mut(slot) {
            *corner = p;
        }
        return out;
    }
    let mut corners = outline.to_vec();
    corners.push(p);
    hull::hull(&corners)
}

/// Where the site's outline must be looked at again once the point at `at` is taken away: the
/// triangle of it and the corners either side, when it is a corner of the outline where it turns
/// (every point that may join the outline in its place is in that triangle); `None` for a point
/// inside the outline or on one of its straight edges (the outline simply loses it).
#[must_use]
pub fn outline_hole(outline: &[[i64; 3]], at: [i64; 2]) -> Option<[[i64; 3]; 3]> {
    let k = outline.iter().position(|q| plan(*q) == at)?;
    let n = outline.len();
    let prev = *outline.get(k.checked_add(n)?.checked_sub(1)?.checked_rem(n)?)?;
    let p = *outline.get(k)?;
    let next = *outline.get(k.checked_add(1)?.checked_rem(n)?)?;
    (hull::orient(plan(prev), plan(p), plan(next)) > 0).then_some([prev, p, next])
}

/// The outline once the point at `at` is taken away, from `found`, the site's other points in its
/// [`outline_hole`] (the hull of the outline's other corners and them); the outline without it
/// when it was on a straight edge, and as it was when it was inside.
#[must_use]
pub fn outline_without(outline: &[[i64; 3]], at: [i64; 2], found: &[[i64; 3]]) -> Vec<[i64; 3]> {
    let mut corners: Vec<[i64; 3]> = outline.iter().copied().filter(|q| plan(*q) != at).collect();
    corners.extend(found.iter().copied().filter(|q| plan(*q) != at));
    corners.sort_unstable();
    corners.dedup();
    hull::hull(&corners)
}

/// The cells the triangle `t` (anticlockwise) meets, for cells `size` grid steps across: where to
/// look for points in an [`outline_hole`].
#[must_use]
pub fn cells_of_triangle(t: [[i64; 3]; 3], size: i64) -> Vec<Cell> {
    cells_meeting(&t, size, false, u64::MAX).unwrap_or_default()
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::*;

    use crate::cells::{Block, summary_id};

    /// An outline corner at exactly the elevation limit, either way, is within it; a step past
    /// is not.
    #[test]
    fn an_outline_corner_at_the_limit_is_within_it() {
        let limit = ELEVATION_LIMIT.steps();
        for z in [limit, -limit] {
            assert_eq!(
                checked_outline(&[[0, 0, z], [6400, 0, 0], [0, 6400, 0]]),
                Ok(())
            );
        }
        assert_eq!(
            checked_outline(&[[0, 0, limit + 1], [6400, 0, 0], [0, 6400, 0]]),
            Err(SiteError::Malformed(
                "an outline corner's elevation is not within the limit".to_owned()
            ))
        );
    }

    /// A summary whose highest elevation is exactly the limit reads back.
    #[test]
    fn a_summary_at_the_limit_reads_back() {
        let site = Id::parse("s1").unwrap();
        let held: BTreeSet<Block> = [Block { i: 0, j: 0 }].into();
        let record = summary_record(
            &site,
            &Id::parse("doc").unwrap(),
            "Site 1",
            ELEVATION_LIMIT,
            &held,
        )
        .unwrap();
        assert!(summary_id(&site).is_some());
        assert_eq!(summary_of(&record, &site), Ok((ELEVATION_LIMIT, held)));
    }
}
