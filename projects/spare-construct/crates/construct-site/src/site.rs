//! A site as an element record (construct-model's, unchanged), its recipe, and the recipe the
//! builder takes once it is filled (job 14.16, CON-A17-F1-P1).
//!
//! **The record:** kind [`SITE_KIND`], placement at the origin (the points are where the ground
//! is), `level` 0, no references, and in `props` its category
//! ([`construct_categories::TOPOGRAPHY`]). A site is tied to no level: its points' elevations are
//! from the project's zero, so moving or renaming a level never moves the ground.
//!
//! **Its recipe:** op [`SITE_OP`] version [`OP_VERSION`], args [`POINTS_ARG`] (the stored points,
//! [`Points::to_value`]), [`THICKNESS_ARG`] (how far the solid reaches below its lowest point, a
//! stored length), [`MATERIAL_ARG`] (its material's ID) and [`CONTOURS_ARG`] (the contour rule,
//! `{"interval":<stored length>,"major":<count>}`). Every argument is read strictly
//! ([`site_of`]): a value not in its one spelling is refused, never repaired.
//!
//! **Filled** ([`filled`]), the recipe the builder takes holds [`FACES_ARG`] (each triangle of the
//! ground as `[[x,y,z] x3]`, in [`Surface::faces`]' order, in grid steps), [`OUTLINE_ARG`] (the
//! outline's corners `[x,y,z]`, anticlockwise from the least), [`BOTTOM_ARG`] (the flat bottom's
//! elevation, grid steps), [`MATERIAL_ARG`] and, under [`CONTOURS_ARG`], the contour lines
//! (`{"closed":<bool>,"elevation":<steps>,"major":<bool>,"points":[[x,y], ...]}` each, in
//! [`contours`]' order). Nothing else of a site reaches the builder, and nothing filled is stored.
//!
//! **The solid:** the ground's faces over the outline, its sides upright, and its bottom flat at
//! the lowest point's elevation less the thickness.
//!
//! Depends on construct-model (the record and recipe), construct-categories (the category),
//! construct-materials (the material's ID) and this crate's points, surface and contours.

use crate::contours::{Contour, ContourRule, contours};
use crate::error::SiteError;
use crate::points::{ELEVATION_LIMIT, Points, read_length, write_length};
use crate::surface::Surface;
use construct_categories::TOPOGRAPHY;
use construct_materials::MaterialId;
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_params::Length;
use construct_types::CATEGORY_KEY;
use kit_core::Id;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// A site's element kind.
pub const SITE_KIND: &str = "site";
/// A site's recipe operation.
pub const SITE_OP: &str = "site";
/// The version of a site's recipe this crate writes.
pub const OP_VERSION: u32 = 1;
/// The recipe argument that holds the stored points.
pub const POINTS_ARG: &str = "points";
/// The recipe argument that holds the thickness under the lowest point.
pub const THICKNESS_ARG: &str = "thickness";
/// The recipe argument that holds the material's ID.
pub const MATERIAL_ARG: &str = "material";
/// The recipe argument that holds the contour rule, and, filled, the contour lines.
pub const CONTOURS_ARG: &str = "contours";
/// The filled recipe's argument that holds the ground's triangles.
pub const FACES_ARG: &str = "faces";
/// The filled recipe's argument that holds the outline.
pub const OUTLINE_ARG: &str = "outline";
/// The filled recipe's argument that holds the bottom's elevation.
pub const BOTTOM_ARG: &str = "bottom";

/// The thickness a new site takes: 1 m under its lowest point.
pub const DEFAULT_THICKNESS: Length = Length::from_mm(1000);
/// The most a site's thickness may be: 1 km.
pub const MOST_THICKNESS: Length = Length::from_mm(1_000_000);
/// The material a new site takes: the library's average earth.
pub const DEFAULT_MATERIAL: &str = "earth-average";

/// A site: its points, its thickness under its lowest point, its material and its contour rule.
/// Every value of this type has passed the checks of [`Site::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    points: Points,
    thickness: Length,
    material: MaterialId,
    contours: ContourRule,
}

impl Site {
    /// A site of these parts.
    ///
    /// # Errors
    /// [`SiteError::Thickness`] for a thickness not above zero or above [`MOST_THICKNESS`].
    pub fn new(
        points: Points,
        thickness: Length,
        material: MaterialId,
        contours: ContourRule,
    ) -> Result<Self, SiteError> {
        if thickness.steps() <= 0 || thickness.steps() > MOST_THICKNESS.steps() {
            return Err(SiteError::Thickness);
        }
        Ok(Self {
            points,
            thickness,
            material,
            contours,
        })
    }

    /// Its points.
    #[must_use]
    pub fn points(&self) -> &Points {
        &self.points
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

    /// The same site with other points.
    #[must_use]
    pub fn with_points(&self, points: Points) -> Self {
        Self {
            points,
            ..self.clone()
        }
    }

    /// Its ground ([`Surface::of`]).
    ///
    /// # Errors
    /// Any refusal of [`Surface::of`].
    pub fn surface(&self) -> Result<Surface, SiteError> {
        Surface::of(&self.points)
    }

    /// Its bottom's elevation: its lowest point's less its thickness.
    ///
    /// # Errors
    /// [`SiteError::TooFew`] with no point; [`SiteError::TooDeep`] for a bottom beyond the
    /// elevation limit.
    pub fn bottom(&self) -> Result<Length, SiteError> {
        let (low, _) = self.points.range().ok_or(SiteError::TooFew { count: 0 })?;
        let bottom = low.checked_sub(self.thickness).ok_or(SiteError::TooDeep)?;
        if bottom.steps() < ELEVATION_LIMIT.steps().saturating_neg() {
            return Err(SiteError::TooDeep);
        }
        Ok(bottom)
    }

    /// Its contour lines ([`contours`]).
    ///
    /// # Errors
    /// Any refusal of [`Surface::of`] and of [`contours`].
    pub fn contours(&self) -> Result<Vec<Contour>, SiteError> {
        contours(&self.surface()?, &self.contours)
    }

    /// Whether it can be built: everything [`filled`] works out, worked out, so a command refuses
    /// a site the builder would.
    ///
    /// # Errors
    /// Any refusal of [`filled`].
    pub fn buildable(&self) -> Result<(), SiteError> {
        filled(&site_recipe(self)).map(|_| ())
    }
}

/// A site's recipe.
#[must_use]
pub fn site_recipe(site: &Site) -> Recipe {
    let mut args = BTreeMap::new();
    args.insert(POINTS_ARG.to_owned(), site.points.to_value());
    args.insert(
        THICKNESS_ARG.to_owned(),
        Value::String(write_length(site.thickness)),
    );
    args.insert(
        MATERIAL_ARG.to_owned(),
        Value::String(site.material.as_str().to_owned()),
    );
    let mut rule = Map::new();
    rule.insert(
        "interval".to_owned(),
        Value::String(write_length(site.contours.interval())),
    );
    rule.insert("major".to_owned(), json!(site.contours.major_every()));
    args.insert(CONTOURS_ARG.to_owned(), Value::Object(rule));
    let mut recipe = Recipe::construct(SITE_OP, args);
    recipe.op_version = OP_VERSION;
    recipe
}

/// Whether a recipe is a site's (any version): the regenerator fills it ([`filled`]).
#[must_use]
pub fn is_site_recipe(recipe: &Recipe) -> bool {
    recipe.owner == "construct" && recipe.op == SITE_OP
}

/// A site's recipe read back: exactly [`site_recipe`]'s form, every argument in its one spelling.
///
/// # Errors
/// [`SiteError::Malformed`] for a recipe that is not a site's of this version or not in its one
/// spelling; any refusal of [`Points::from_value`], [`ContourRule::new`] and [`Site::new`].
pub fn site_of(recipe: &Recipe) -> Result<Site, SiteError> {
    if !is_site_recipe(recipe) || recipe.op_version != OP_VERSION {
        return Err(SiteError::Malformed(format!(
            "a {} recipe of version {} is not a site's of version {OP_VERSION}",
            recipe.op, recipe.op_version
        )));
    }
    let arg = |key: &str| {
        recipe
            .args
            .get(key)
            .ok_or_else(|| SiteError::Malformed(format!("the recipe has no {key}")))
    };
    let length = |value: &Value, what: &str| {
        value
            .as_str()
            .and_then(read_length)
            .ok_or_else(|| SiteError::Malformed(format!("its {what} is not a stored length")))
    };
    let points = Points::from_value(arg(POINTS_ARG)?)?;
    let thickness = length(arg(THICKNESS_ARG)?, "thickness")?;
    let material = arg(MATERIAL_ARG)?
        .as_str()
        .and_then(|text| MaterialId::parse(text).ok())
        .ok_or_else(|| SiteError::Malformed("its material is not a material's ID".to_owned()))?;
    let rule = arg(CONTOURS_ARG)?;
    let interval = length(
        rule.get("interval").unwrap_or(&Value::Null),
        "contour interval",
    )?;
    let major = rule
        .get("major")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| SiteError::Malformed("its major contour count is not a count".to_owned()))?;
    let site = Site::new(
        points,
        thickness,
        material,
        ContourRule::new(interval, major)?,
    )?;
    if site_recipe(&site) != *recipe {
        return Err(SiteError::Malformed(
            "the site's recipe is not in its one spelling".to_owned(),
        ));
    }
    Ok(site)
}

/// The recipe the builder takes, as the module header says.
///
/// # Errors
/// Any refusal of [`site_of`], [`Surface::of`], [`Site::bottom`] and [`contours`].
pub fn filled(recipe: &Recipe) -> Result<Recipe, SiteError> {
    let site = site_of(recipe)?;
    let surface = site.surface()?;
    let bottom = site.bottom()?;
    let lines = contours(&surface, &site.contours)?;
    let faces: Vec<Value> = surface.faces().iter().map(|f| json!(f.corners)).collect();
    let lines: Vec<Value> = lines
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
    let mut out = recipe.clone();
    out.args = BTreeMap::new();
    out.args.insert(FACES_ARG.to_owned(), Value::Array(faces));
    out.args
        .insert(OUTLINE_ARG.to_owned(), json!(surface.outline()));
    out.args
        .insert(BOTTOM_ARG.to_owned(), json!(bottom.steps()));
    out.args.insert(
        MATERIAL_ARG.to_owned(),
        Value::String(site.material.as_str().to_owned()),
    );
    out.args
        .insert(CONTOURS_ARG.to_owned(), Value::Array(lines));
    Ok(out)
}

/// Whether a record is a site.
#[must_use]
pub fn is_site(record: &Element) -> bool {
    record.kind == SITE_KIND
}

/// A new site's element record.
#[must_use]
pub fn site_record(id: &Id, document: &Id, name: &str, site: &Site) -> Element {
    let mut props = BTreeMap::new();
    props.insert(CATEGORY_KEY.to_owned(), TOPOGRAPHY.0.to_string());
    Element {
        id: id.clone(),
        document: document.clone(),
        kind: SITE_KIND.to_owned(),
        name: name.to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: site_recipe(site),
        props,
        references: Vec::new(),
    }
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
