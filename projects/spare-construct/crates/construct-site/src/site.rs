//! A site's records (job 14.16, CON-A17-F1-P1): the site itself, its points a cell to a record,
//! and its ground a cell to a tile, each an element record (construct-model's, unchanged), so a
//! site of millions of points changes, builds and draws a cell at a time.
//!
//! **The site** ([`site_record`]): kind [`SITE_KIND`], no shape. Its recipe (op [`SITE_OP`],
//! version [`OP_VERSION`]) holds its settings, [`CELL_ARG`] (its cells' size), [`THICKNESS_ARG`]
//! (how far its solid reaches below its lowest point), [`MATERIAL_ARG`] and [`CONTOURS_ARG`] (the
//! contour rule, `{"interval":<length>,"major":<count>}`), and what its tiles need to know of all
//! its points: [`OUTLINE_ARG`] (their convex hull, every point on its edges kept, [`crate::hull`]),
//! [`LOW_ARG`] and [`HIGH_ARG`] (the lowest and highest elevations), and [`HELD_ARG`] (the cells
//! that hold at least one point, each `[i, j]`, by `i`, then `j`, so a tile never reads a cell
//! that holds none). A site is tied to no level: its points' elevations are from the project's
//! zero, so moving a level never moves it.
//!
//! **Its points** ([`points_record`]): kind [`POINTS_KIND`], no shape, ID `<site>.p.<i>_<j>`
//! ([`crate::cells::points_id`]): the points of one cell, at least one and at most
//! [`MOST_IN_CELL`] (op [`POINTS_OP`], args [`SITE_ARG`], [`CELL_ARG`] `[i, j]` and
//! [`POINTS_ARG`]). A cell with no points has no record.
//!
//! **Its tiles** ([`tile_record`]): kind [`TILE_KIND`], the site's shapes, ID `<site>.t.<i>_<j>`
//! ([`crate::cells::tile_id`]), one for each cell its outline reaches into ([`Site::tiles`], at
//! most [`MOST_TILES`]): placement at the origin, `level` 0, the site's name, and in `props` its
//! category ([`construct_categories::TOPOGRAPHY`]). Its recipe (op [`TILE_OP`]) names the site and
//! the cell and nothing else, so a tile's record changes only when the tile comes or goes.
//!
//! **Filled** ([`fill`]): what the builder takes for a tile is worked from the site's record and
//! the points of the cells near the tile ([`crate::tile`]), read as [`Fill::Need`] asks:
//! [`FACES_ARG`] (each triangle as `[[x,y,z] x3]` in grid steps, in the surface's order),
//! [`OUTLINE_ARG`] (the tile's outline), [`BOTTOM_ARG`] (the site's flat bottom, its lowest point
//! less its thickness, the same under every tile), [`MATERIAL_ARG`], [`CONTOURS_ARG`] (the site's
//! contours in the cell, each `{"closed":<bool>,"elevation":<steps>,"major":<bool>,"points":
//! [[x,y], ...]}`), and [`READS_ARG`] (the records it was worked from: the site's and every cell's
//! points record it read, missing ones too, so a change to any of them builds it again; a cell
//! that comes to hold points, or holds none any more, changes the site's record). Nothing filled
//! is stored.
//!
//! Every argument is read strictly ([`site_of`], [`points_of`], [`tile_of`]): a value not in its one
//! spelling is refused, never repaired.
//!
//! Depends on construct-model (records and recipes), construct-categories (the category),
//! construct-materials (the material's ID), construct-params (lengths), kit-core (IDs) and this
//! crate's points, cells, outline, tiles and contours.

use crate::cells::{Cell, LEAST_CELL, MOST_CELL, MOST_SITE_ID, cells_meeting, points_id, tile_id};
use crate::contours::{ContourRule, checked_count};
use crate::error::SiteError;
use crate::hull::{self, area, plan};
use crate::points::{ELEVATION_LIMIT, Points, SitePoint, place, read_length, write_length};
use crate::tile::{Step, first_cells, tile};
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
/// A site's recipe operation.
pub const SITE_OP: &str = "site";
/// The recipe operation of the record holding one cell's points.
pub const POINTS_OP: &str = "site.points";
/// A tile's recipe operation.
pub const TILE_OP: &str = "site.tile";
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
/// The argument that holds the site's outline, and, filled, the tile's.
pub const OUTLINE_ARG: &str = "outline";
/// The argument that holds the cells that hold at least one of the site's points.
pub const HELD_ARG: &str = "held";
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
/// The filled recipe's argument that lists the records it was worked from.
pub const READS_ARG: &str = "reads";

/// The thickness a new site takes: 1 m under its lowest point.
pub const DEFAULT_THICKNESS: Length = Length::from_mm(1000);
/// The most a site's thickness may be: 1 km.
pub const MOST_THICKNESS: Length = Length::from_mm(1_000_000);
/// The material a new site takes: the library's average earth.
pub const DEFAULT_MATERIAL: &str = "earth-average";
/// The most points one cell may hold: its record stays under half a megabyte, and a tile is worked
/// from at most nine such cells in the common case.
pub const MOST_IN_CELL: usize = 10_000;
/// The most tiles a site may have: 41 km^2 of ground in cells 50 m across, 1,474 km^2 in cells
/// 300 m across.
pub const MOST_TILES: u64 = 16_384;

/// A site: its settings, and its outline, lowest and highest elevations and the cells that hold
/// points, which its commands keep in step with its points. Every value of this type has passed
/// the checks of [`Site::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    cell: Length,
    thickness: Length,
    material: MaterialId,
    contours: ContourRule,
    outline: Vec<[i64; 3]>,
    low: Length,
    high: Length,
    held: BTreeSet<Cell>,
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
}

impl Site {
    /// A site of these settings, outline, elevations and cells holding points.
    ///
    /// # Errors
    /// [`SiteError::CellSize`] and [`SiteError::Thickness`] for settings out of their ranges;
    /// [`SiteError::TooFew`] for an outline of fewer than three points and
    /// [`SiteError::OnOneLine`] for one that encloses no ground; [`SiteError::Malformed`] for an
    /// outline that is not its own hull from its least point, elevations past the limit, out of
    /// order or that do not hold its corners, or cells holding points that leave out a corner's
    /// cell or lie where the outline does not reach; [`SiteError::TooDeep`],
    /// [`SiteError::TooManyContours`] and [`SiteError::TooManyTiles`].
    pub fn new(
        settings: Settings,
        outline: Vec<[i64; 3]>,
        low: Length,
        high: Length,
        held: BTreeSet<Cell>,
    ) -> Result<Self, SiteError> {
        let Settings {
            cell,
            thickness,
            material,
            contours,
        } = settings;
        if cell.steps() < LEAST_CELL.steps() || cell.steps() > MOST_CELL.steps() {
            return Err(SiteError::CellSize);
        }
        if thickness.steps() <= 0 || thickness.steps() > MOST_THICKNESS.steps() {
            return Err(SiteError::Thickness);
        }
        if outline.len() < 3 {
            return Err(SiteError::TooFew {
                count: outline.len(),
            });
        }
        if area(&outline) <= 0 {
            return Err(SiteError::OnOneLine);
        }
        if hull::hull(&outline) != outline {
            return Err(SiteError::Malformed(
                "the outline is not the convex hull of its corners, from its least".to_owned(),
            ));
        }
        let limit = ELEVATION_LIMIT.steps().unsigned_abs();
        if low.steps().unsigned_abs() > limit
            || high.steps().unsigned_abs() > limit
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
        let site = Self {
            cell,
            thickness,
            material,
            contours,
            outline,
            low,
            high,
            held,
        };
        site.bottom()?;
        checked_count(low.steps(), high.steps(), &site.contours)?;
        site.tiles()?;
        let width = site.cell.steps();
        let reached: BTreeSet<Cell> = site.cells().into_iter().collect();
        if site.outline.iter().any(|p| {
            !site
                .held
                .contains(&Cell::of(Point { x: p[0], y: p[1] }, width))
        }) || !site.held.is_subset(&reached)
        {
            return Err(SiteError::Malformed(
                "the cells holding points leave out a corner of the outline's, or lie where the \
                 outline does not reach"
                    .to_owned(),
            ));
        }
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
        let width = settings.cell.steps();
        let held = points
            .points()
            .iter()
            .map(|p| Cell::of(p.at, width))
            .collect();
        Self::new(settings, hull::hull(&corners), low, high, held)
    }

    /// Its settings.
    #[must_use]
    pub fn settings(&self) -> Settings {
        Settings {
            cell: self.cell,
            thickness: self.thickness,
            material: self.material.clone(),
            contours: self.contours,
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

    /// The cells that hold at least one of its points.
    #[must_use]
    pub fn held(&self) -> &BTreeSet<Cell> {
        &self.held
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
        Self::new(
            settings,
            self.outline.clone(),
            self.low,
            self.high,
            self.held.clone(),
        )
    }

    /// The same site over other points: their outline, elevations and the cells holding them.
    ///
    /// # Errors
    /// Any refusal of [`Site::new`].
    pub fn with_ground(
        &self,
        outline: Vec<[i64; 3]>,
        low: Length,
        high: Length,
        held: BTreeSet<Cell>,
    ) -> Result<Self, SiteError> {
        Self::new(self.settings(), outline, low, high, held)
    }

    /// Its bottom's elevation: its lowest point's less its thickness.
    ///
    /// # Errors
    /// [`SiteError::TooDeep`] for a bottom beyond the elevation limit.
    pub fn bottom(&self) -> Result<Length, SiteError> {
        let bottom = self
            .low
            .checked_sub(self.thickness)
            .ok_or(SiteError::TooDeep)?;
        if bottom.steps() < ELEVATION_LIMIT.steps().saturating_neg() {
            return Err(SiteError::TooDeep);
        }
        Ok(bottom)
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
}

/// A length argument in its stored spelling.
fn length_value(length: Length) -> Value {
    Value::String(write_length(length))
}

/// A cell as `[i, j]`.
fn cell_value(cell: Cell) -> Value {
    json!([cell.i, cell.j])
}

/// A recipe of construct's of `op` at this crate's version.
fn recipe_of(op: &str, args: BTreeMap<String, Value>) -> Recipe {
    let mut recipe = Recipe::construct(op, args);
    recipe.op_version = OP_VERSION;
    recipe
}

/// Whether `recipe` is construct's `op`, any version.
fn is_op(recipe: &Recipe, op: &str) -> bool {
    recipe.owner == "construct" && recipe.op == op
}

/// A recipe's argument, or why not.
fn arg<'a>(recipe: &'a Recipe, key: &str) -> Result<&'a Value, SiteError> {
    recipe
        .args
        .get(key)
        .ok_or_else(|| SiteError::Malformed(format!("the recipe has no {key}")))
}

/// Refuses a recipe of another op or version.
fn of_op(recipe: &Recipe, op: &str) -> Result<(), SiteError> {
    if !is_op(recipe, op) || recipe.op_version != OP_VERSION {
        return Err(SiteError::Malformed(format!(
            "a {} recipe of version {} is not a {op} recipe of version {OP_VERSION}",
            recipe.op, recipe.op_version
        )));
    }
    Ok(())
}

/// A stored length, or why not.
fn length_of(value: &Value, what: &str) -> Result<Length, SiteError> {
    value
        .as_str()
        .and_then(read_length)
        .ok_or_else(|| SiteError::Malformed(format!("its {what} is not a stored length")))
}

/// A cell `[i, j]`, or why not.
fn cell_of(value: &Value) -> Result<Cell, SiteError> {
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
fn id_of(value: &Value) -> Result<Id, SiteError> {
    value
        .as_str()
        .and_then(|text| Id::parse(text).ok())
        .ok_or_else(|| SiteError::Malformed("its site is not an ID".to_owned()))
}

/// Refuses a recipe that is not in its one spelling: what it was read as, written again, is not
/// the recipe.
fn one_spelling(read: &Recipe, recipe: &Recipe, what: &str) -> Result<(), SiteError> {
    if read != recipe {
        return Err(SiteError::Malformed(format!(
            "the {what} recipe is not in its one spelling"
        )));
    }
    Ok(())
}

/// A site's recipe.
#[must_use]
pub fn site_recipe(site: &Site) -> Recipe {
    let mut args = BTreeMap::new();
    args.insert(CELL_ARG.to_owned(), length_value(site.cell));
    args.insert(THICKNESS_ARG.to_owned(), length_value(site.thickness));
    args.insert(
        MATERIAL_ARG.to_owned(),
        Value::String(site.material.as_str().to_owned()),
    );
    let mut rule = Map::new();
    rule.insert(
        "interval".to_owned(),
        length_value(site.contours.interval()),
    );
    rule.insert("major".to_owned(), json!(site.contours.major_every()));
    args.insert(CONTOURS_ARG.to_owned(), Value::Object(rule));
    args.insert(OUTLINE_ARG.to_owned(), json!(site.outline));
    args.insert(LOW_ARG.to_owned(), length_value(site.low));
    args.insert(HIGH_ARG.to_owned(), length_value(site.high));
    args.insert(
        HELD_ARG.to_owned(),
        Value::Array(site.held.iter().map(|c| cell_value(*c)).collect()),
    );
    recipe_of(SITE_OP, args)
}

/// A site's recipe read back: exactly [`site_recipe`]'s form, every argument in its one spelling.
///
/// # Errors
/// [`SiteError::Malformed`] for a recipe that is not a site's of this version or not in its one
/// spelling; any refusal of [`ContourRule::new`] and [`Site::new`].
pub fn site_of(recipe: &Recipe) -> Result<Site, SiteError> {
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
    let outline = arg(recipe, OUTLINE_ARG)?
        .as_array()
        .and_then(|list| list.iter().map(corner).collect::<Option<Vec<_>>>())
        .ok_or_else(|| SiteError::Malformed("its outline is not a list of [x, y, z]".to_owned()))?;
    let held = arg(recipe, HELD_ARG)?
        .as_array()
        .ok_or_else(|| SiteError::Malformed("its cells holding points are not a list".to_owned()))?
        .iter()
        .map(cell_of)
        .collect::<Result<BTreeSet<Cell>, SiteError>>()?;
    let site = Site::new(
        Settings {
            cell: length_of(arg(recipe, CELL_ARG)?, "cell size")?,
            thickness: length_of(arg(recipe, THICKNESS_ARG)?, "thickness")?,
            material,
            contours: ContourRule::new(interval, major)?,
        },
        outline,
        length_of(arg(recipe, LOW_ARG)?, "lowest elevation")?,
        length_of(arg(recipe, HIGH_ARG)?, "highest elevation")?,
        held,
    )?;
    one_spelling(&site_recipe(&site), recipe, "site's")?;
    Ok(site)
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

/// Whether a record is a site, one cell's points of a site, or a tile of one: the records only
/// the site's own commands write.
#[must_use]
pub fn is_site_part(record: &Element) -> bool {
    record.kind == SITE_KIND || record.kind == POINTS_KIND || record.kind == TILE_KIND
}

/// A record on the origin, on no level, with no references.
fn bare(id: &Id, document: &Id, kind: &str, name: &str, recipe: Recipe) -> Element {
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

/// A site's record read: its site.
///
/// # Errors
/// [`SiteError::NotASite`] for a record of another kind; any refusal of [`site_of`].
pub fn site_of_record(record: &Element) -> Result<Site, SiteError> {
    if !is_site(record) {
        return Err(SiteError::NotASite(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    site_of(&record.recipe)
}

/// A site's record with `site` in place of its own: its recipe changes, nothing else.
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
    record.recipe = site_recipe(site);
    Ok(record)
}

/// The ID of a record of `site`'s, or why not.
fn part(id: Option<Id>) -> Result<Id, SiteError> {
    id.ok_or(SiteError::IdLong)
}

/// The record holding the points of cell `cell` of the site `site` (`width` grid steps across):
/// named after the site's own record, `name`.
///
/// # Errors
/// [`SiteError::IdLong`] for a site ID longer than [`MOST_SITE_ID`]; [`SiteError::TooFew`] for no
/// point; [`SiteError::CellFull`] past [`MOST_IN_CELL`]; [`SiteError::Malformed`] for a point
/// outside the cell.
pub fn points_record(
    site: &Id,
    document: &Id,
    name: &str,
    width: i64,
    cell: Cell,
    points: &Points,
) -> Result<Element, SiteError> {
    let id = part(points_id(site, cell))?;
    check_cell(width, cell, points)?;
    let mut args = BTreeMap::new();
    args.insert(SITE_ARG.to_owned(), Value::String(site.as_str().to_owned()));
    args.insert(CELL_ARG.to_owned(), cell_value(cell));
    args.insert(POINTS_ARG.to_owned(), points.to_value());
    Ok(bare(
        &id,
        document,
        POINTS_KIND,
        name,
        recipe_of(POINTS_OP, args),
    ))
}

/// Refuses points that do not belong in one record of cell `cell`: none, too many, or one
/// outside the cell.
fn check_cell(width: i64, cell: Cell, points: &Points) -> Result<(), SiteError> {
    let corner_place = || {
        cell.square(width)
            .map_or_else(String::new, |[x, y, _, _]| place(Point { x, y }))
    };
    if points.is_empty() {
        return Err(SiteError::TooFew { count: 0 });
    }
    if points.len() > MOST_IN_CELL {
        return Err(SiteError::CellFull { at: corner_place() });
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

/// The points a cell's record holds, read strictly: of site `site` and cell `cell`, `width`
/// grid steps, exactly as [`points_record`] writes them.
///
/// # Errors
/// [`SiteError::NotASite`] for a record of another kind; [`SiteError::Malformed`] for one of
/// another site or cell, or not in its one spelling; any refusal of [`Points::from_value`] and of
/// [`points_record`].
pub fn points_of(record: &Element, site: &Id, width: i64, cell: Cell) -> Result<Points, SiteError> {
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
    let again = points_record(site, &record.document, &record.name, width, cell, &points)?;
    if again != *record {
        return Err(SiteError::Malformed(format!(
            "{} is not in its one spelling",
            record.id
        )));
    }
    Ok(points)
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
/// built again when they change: its site's record and the points of its cell and the eight round
/// it.
#[must_use]
pub fn tile_reads(recipe: &Recipe) -> Vec<String> {
    let Ok((site, cell)) = tile_of(recipe) else {
        return Vec::new();
    };
    let mut out = vec![site.as_str().to_owned()];
    for di in -1..=1 {
        for dj in -1..=1 {
            if let Some(id) = cell.beside(di, dj).and_then(|near| points_id(&site, near)) {
                out.push(id.as_str().to_owned());
            }
        }
    }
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

/// What [`fill`] gives: the filled recipe, or the cells whose points it needs next.
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    /// The recipe the builder takes.
    Built(Recipe),
    /// The cells to read next, each by its points record's ID (a missing record is a cell with
    /// no points).
    Need(BTreeMap<Cell, Id>),
}

/// The recipe the builder takes for the tile of `recipe`, of site `site` (its record's ID
/// `site_id`), from the points of the cells `loaded`, as the module header says; or the cells it
/// needs first (none loaded: those of the tile's own and the eight round it that hold points). It
/// asks only for cells that hold points, never for none, nor for one loaded already, so reading
/// what it asks for until it is built ends.
///
/// # Errors
/// [`SiteError::NoGround`] for a tile whose cell and the eight round it the outline does not
/// reach; any refusal of [`tile_of`], of [`crate::tile::tile`] and of [`Site::bottom`];
/// [`SiteError::Malformed`] for a tile of another site; [`SiteError::IdLong`] for a site ID longer
/// than [`MOST_SITE_ID`].
pub fn fill(
    recipe: &Recipe,
    site_id: &Id,
    site: &Site,
    loaded: &BTreeMap<Cell, Points>,
) -> Result<Fill, SiteError> {
    let (of, cell) = tile_of(recipe)?;
    if of != *site_id {
        return Err(SiteError::Malformed(format!(
            "the tile is of {of}, not of {site_id}"
        )));
    }
    let width = site.cell.steps();
    let need = |cells: BTreeSet<Cell>| -> Result<Fill, SiteError> {
        let mut out = BTreeMap::new();
        for cell in cells {
            out.insert(cell, part(points_id(site_id, cell))?);
        }
        Ok(Fill::Need(out))
    };
    if loaded.is_empty() {
        // A tile whose cell and the eight round it the outline does not reach has no ground.
        let first = first_cells(&site.outline, width, cell);
        if first.is_empty() {
            return Err(SiteError::NoGround);
        }
        let held: BTreeSet<Cell> = first.intersection(&site.held).copied().collect();
        if !held.is_empty() {
            return need(held);
        }
        // None of them holds a point: the tile works out which cells to read from none.
    }
    let built = match tile(
        &site.outline,
        width,
        cell,
        loaded,
        &site.held,
        &site.contours,
    )? {
        Step::Need(cells) => return need(cells),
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
    let mut reads = vec![Value::String(site_id.as_str().to_owned())];
    for near in loaded.keys() {
        reads.push(Value::String(
            part(points_id(site_id, *near))?.as_str().to_owned(),
        ));
    }
    let mut out = recipe.clone();
    out.args = BTreeMap::new();
    out.args.insert(FACES_ARG.to_owned(), Value::Array(faces));
    out.args
        .insert(OUTLINE_ARG.to_owned(), json!(built.outline));
    out.args
        .insert(BOTTOM_ARG.to_owned(), json!(site.bottom()?.steps()));
    out.args.insert(
        MATERIAL_ARG.to_owned(),
        Value::String(site.material.as_str().to_owned()),
    );
    out.args
        .insert(CONTOURS_ARG.to_owned(), Value::Array(lines));
    out.args.insert(READS_ARG.to_owned(), Value::Array(reads));
    Ok(Fill::Built(out))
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
