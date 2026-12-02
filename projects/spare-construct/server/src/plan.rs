//! A floor plan drawn from the stored model: what the page shows when a person opens a view.
//!
//! What it does: [`Drawer::draw`] takes the elements a plan cuts (each its category, placement and
//! filled recipe, as [`Service::plan`](crate::service::Service::plan) reads them from the model at
//! the log's head) and the height of the cut plane, and gives one SVG document, in model
//! millimetres with the view's y up the sheet, as construct-drawing prints a plan: the cut edges
//! of each layer of each wall at the pen of its category for the view's scale, and each region of
//! one material merged and hatched. It never writes anything: the drawing is a pure function of
//! the stored model, the view and the project's styles, so every browser asks and gets the same
//! bytes, and the page draws no geometry of its own.
//!
//! A view's graphics rules reach the drawing through [`ViewLooks`]: for each line and fill the
//! drawing asks it how its category looks on its edge, and it answers with construct-views'
//! `resolve` (through construct-api's `look_in`) and nothing of its own: weight, pattern, colour,
//! a cut's fill, halftone, transparency, and a hidden category left out. A view with no rules
//! resolves to the project's object styles, so its drawing is the bytes it was before rules.
//!
//! The engine behind it is whatever [`Kernel`] was made over: the geometry kernel's seam, whose
//! `section` only a server built with the `kernel` feature answers today (solidcore, behind the
//! seam), so a server without it has no drawer and says so (`crate::geometry::drawer`).
//!
//! One element at a time: an element whose solid the builder cannot make, or whose cut the engine
//! does not answer, or whose lines the styles cannot pen, is left out and named in
//! [`Drawn::skipped`] with the reason, so one element never blanks the plan.
//!
//! A view's crop reaches the drawing through [`PlanCrop`]: while the crop is on, every line and
//! hatch line is cut exactly to its outline (construct-drawing's `crop::clip`, exact to a fraction
//! of the grid step, nothing drawn along the cut); while it is shown, its outline is drawn as
//! strokes with the role `crop` and the view's id as their element, so the page can tell them
//! apart. A crop that is off but shown draws only its outline; one that is on but hidden clips
//! and draws no outline. A view with no crop is drawn as it was, byte for byte.
//!
//! Not drawn yet, each a known fault of the plan rather than of this file: edges seen below the cut
//! (job 7.2's next step), a door's opening in its wall (the wall is cut whole until doors are
//! families, job 6.4), floors and datums (they are not cut by a plan's plane), and the styles are
//! the default metric set, not a project's own, until construct-styles holds them as project data.
//!
//! Depends on construct-drawing and construct-regen's kernel builder. Interim: the drawing
//! (construct-drawing's note) and the cut (the interim register) are both stand-ins for the
//! kernel's own, behind the same types.

use construct_api::cloud::detailing::Prepared;
use construct_api::cloud::views::ElementStyle;
use construct_api::cloud::views::{World, look_for as resolve_for, look_in};
use construct_categories::{CategoryId, CategoryTable};
use construct_detailing::{Settings, render};
use construct_drawing::crop::clip;
use construct_drawing::drawing::{Drawing, LineKind, Shape, ViewPoint};
use construct_drawing::hatch::FillPatterns;
use construct_drawing::look::{FillLook, Look, Looks};
use construct_drawing::pens::{Styles, widths};
use construct_drawing::picture::{Output, Stroke, picture};
use construct_drawing::plan::{PlanElement, plan};
use construct_drawing::svg::Svg;
use construct_drawing::view::View;
use construct_materials::{MaterialId, Materials};
use construct_model::element::{Element, Placement};
use construct_model::geometry::{Geometry, Recipe};
use construct_params::Length;
use construct_regen::hosting::{self, Hosting};
use construct_regen::kernel::Kernel;
use construct_regen::seating;
use construct_styles::patterns::SOLID;
use construct_styles::{Colour, Edge, EdgeStyle, LineStyles, ObjectStyles, Scale};
use construct_views::Crop;
use engine_geometry::value::engine::Engine;
use kit_core::Id;
use serde::Serialize;
use std::collections::BTreeMap;

pub use crate::section::SectionAsk;

/// One element a plan cuts, as the model holds it.
#[derive(Clone, Debug)]
pub struct ToDraw {
    /// Its permanent ID.
    pub id: Id,
    /// Its category, which its lines are penned by.
    pub category: CategoryId,
    /// Where its shape sits, in whole millimetres, base height included.
    pub placement: Placement,
    /// Its recipe as the regenerator fills it.
    pub recipe: Recipe,
    /// The wall it is hosted on, if it is hosted on a face of one: a plan draws it seated there
    /// (piece A83), as the regenerator builds it.
    pub hosted_on: Option<HostedOn>,
    /// For a wall, what is hosted in it that cuts it; a section cuts those openings in its layers
    /// (job 8.1). `None` for anything else, and a plan does not read it.
    pub opened: Option<Opened>,
}

/// A wall and the elements hosted in it, as the regenerator builds the wall with them.
#[derive(Clone, Debug)]
pub struct Opened {
    /// The wall's record.
    pub host: Element,
    /// What is hosted in it, by the hosted element's ID.
    pub held: Vec<Held>,
}

/// One element hosted in a wall: a door or a placed family.
#[derive(Clone, Debug)]
pub struct Held {
    /// The hosted element's record.
    pub record: Element,
    /// Its recipe as the regenerator fills it.
    pub recipe: Recipe,
    /// How its record says it is hosted.
    pub hosting: Hosting,
}

/// An element hosted on a face of its host, with what seats it there ([`hosting::seat`]).
#[derive(Clone, Debug)]
pub struct HostedOn {
    /// The hosted element's record.
    pub record: Element,
    /// The host's record.
    pub host: Element,
    /// The host's recipe as the regenerator fills it.
    pub host_recipe: Recipe,
    /// How the hosted element's record says it is hosted.
    pub hosting: Hosting,
}

/// The pen a crop's outline is drawn with when it is shown: model pen 2.
const CROP_PEN: u16 = 2;

/// The colour of a crop's outline.
const CROP_COLOUR: Colour = Colour(90, 90, 90);

/// The role a crop outline's strokes carry, which the page tells them apart by.
pub const CROP_ROLE: &str = "crop";

/// A view's crop, for the drawer: which view it is of (the element its outline strokes carry) and
/// the crop itself.
#[derive(Clone, Copy, Debug)]
pub struct PlanCrop<'a> {
    /// The view.
    pub view: &'a Id,
    /// Its crop.
    pub crop: &'a Crop,
}

/// What kind of thing a [`Skipped`] entry names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SkippedKind {
    /// An element that is not drawn at all.
    Element,
    /// A fill whose hatch is left out (too dense at this scale); its regions are drawn outlined.
    Hatch,
}

/// Something left out of the drawing, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Skipped {
    /// What `element` names: an element not drawn, or a material whose hatch is left out.
    pub kind: SkippedKind,
    /// The element's ID, or for a hatch the ID of the material whose fill it is.
    pub element: String,
    /// The reason, in words.
    pub why: String,
    /// How many regions this entry stands for: one for an element, and for a hatch every region of
    /// that material and pattern left unhatched (the page says it once).
    pub regions: usize,
}

impl Skipped {
    /// An element that is not drawn.
    pub(crate) fn element(element: String, why: String) -> Self {
        Self {
            kind: SkippedKind::Element,
            element,
            why,
            regions: 1,
        }
    }
}

/// The regions a picture left unhatched (a hatch past its budget): one entry for each material and
/// pattern, counting its regions, so the page says it once and plainly.
pub(crate) fn unhatched(pic: &construct_drawing::picture::Picture) -> Vec<Skipped> {
    let mut out: Vec<(&str, Skipped)> = Vec::new();
    for left in &pic.unhatched {
        let material = left.material.as_str();
        if let Some((_, seen)) = out
            .iter_mut()
            .find(|(pattern, seen)| *pattern == left.pattern && seen.element == material)
        {
            seen.regions = seen.regions.saturating_add(1);
        } else {
            out.push((
                left.pattern.as_str(),
                Skipped {
                    kind: SkippedKind::Hatch,
                    element: material.to_owned(),
                    why: left.words(),
                    regions: 1,
                },
            ));
        }
    }
    out.into_iter().map(|(_, skipped)| skipped).collect()
}

/// A drawn plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// The SVG document.
    pub svg: String,
    /// What was left out, in the order of the elements given.
    pub skipped: Vec<Skipped>,
}

/// Draws plans. One per server, chosen with its builder ([`crate::geometry::drawer`]).
pub trait Drawer: Send + Sync {
    /// The plan cut at the height `cut` above the project's zero, of `elements`, printed at
    /// `scale`, each category looking as `looks` says (`None`: as the project's object styles
    /// say), over it the view's own detail items (`None`: none), cropped as `crop` says (`None`:
    /// not cropped).
    ///
    /// # Errors
    ///
    /// In words, when the drawing as a whole cannot be made or printed; an element that cannot be
    /// drawn is in [`Drawn::skipped`] instead.
    fn draw(
        &self,
        cut: Length,
        scale: Scale,
        elements: &[ToDraw],
        looks: Option<&dyn Looks>,
        detail: Option<&Prepared>,
        crop: Option<PlanCrop<'_>>,
    ) -> Result<Drawn, String>;

    /// The section or elevation `ask` describes ([`crate::section`]).
    ///
    /// # Errors
    ///
    /// In words, when the drawing as a whole cannot be made or printed (a line not along a grid
    /// axis among them); an element that cannot be drawn is in [`Drawn::skipped`] instead.
    fn section(&self, ask: &SectionAsk<'_>) -> Result<Drawn, String>;
}

/// How a view's rules make each category look: every answer is `resolve`'s, through the document
/// as it is at the log's head.
pub struct ViewLooks<'a> {
    world: &'a World,
    view: &'a Id,
    own: &'a BTreeMap<Id, ElementStyle>,
}

impl<'a> ViewLooks<'a> {
    /// The looks of `view` in `world`, each element in `own` looking as its filters and its
    /// overrides in the view say over what its category does.
    #[must_use]
    pub const fn new(world: &'a World, view: &'a Id, own: &'a BTreeMap<Id, ElementStyle>) -> Self {
        Self { world, view, own }
    }

    fn answer(
        &self,
        own: Option<&ElementStyle>,
        category: CategoryId,
        kind: LineKind,
    ) -> Result<Look, String> {
        let edge = match kind {
            LineKind::Cut => Edge::Cut,
            LineKind::Projected => Edge::Projected,
        };
        let found = if own.is_some() {
            resolve_for(self.world, self.view, category, edge, own)?
        } else {
            look_in(self.world, self.view, category, edge)?
        };
        let rule = found.style;
        Ok(Look {
            shown: rule.shown,
            edge: EdgeStyle {
                width: found.width,
                colour: rule.colour,
                pattern: rule.pattern,
            },
            fill: rule.fill.map(|fill| FillLook {
                pattern: fill.pattern,
                colour: fill.colour,
            }),
            halftone: rule.halftone,
            transparency: rule.transparency,
        })
    }
}

impl std::fmt::Debug for ViewLooks<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewLooks")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

impl Looks for ViewLooks<'_> {
    fn look(&self, category: CategoryId, kind: LineKind) -> Result<Look, String> {
        self.answer(None, category, kind)
    }

    fn look_for(&self, element: &Id, category: CategoryId, kind: LineKind) -> Result<Look, String> {
        self.answer(self.own.get(element), category, kind)
    }

    fn per_element(&self) -> bool {
        !self.own.is_empty()
    }
}

/// The default metric styles a plan is penned with, until a project keeps its own.
pub(crate) struct Defaults {
    categories: CategoryTable,
    lines: LineStyles,
    objects: ObjectStyles,
    pub(crate) materials: Materials,
    fills: FillPatterns,
}

impl Defaults {
    pub(crate) fn new() -> Self {
        Self {
            categories: CategoryTable::new(),
            lines: LineStyles::default_metric(),
            objects: ObjectStyles::default_metric(),
            materials: Materials::default_metric(),
            fills: FillPatterns::default_metric(),
        }
    }

    pub(crate) fn styles<'a>(&'a self, looks: Option<&'a dyn Looks>) -> Styles<'a> {
        Styles {
            looks,
            categories: &self.categories,
            lines: &self.lines,
            objects: &self.objects,
            materials: &self.materials,
            fills: &self.fills,
        }
    }
}

/// The recipe `element` is drawn from: as the regenerator builds it. An element hosted on a wall
/// at an angle carries the seat its wall gives it (piece A83), so its drawing stands in the wall
/// as its shape does; anything else is drawn from its recipe as it is.
fn seated<E: Engine + Send + 'static>(
    kernel: &Kernel<E>,
    element: &ToDraw,
) -> Result<Recipe, String> {
    let Some(on) = &element.hosted_on else {
        return Ok(element.recipe.clone());
    };
    let (_, seated) = hosting::seat(
        &kernel.edition(),
        &on.host,
        &on.host_recipe,
        &on.record,
        &element.recipe,
        &on.hosting,
    )
    .map_err(|e| e.message)?;
    let at_an_angle = seating::seat_of(&seated).map_err(|e| e.message)?.is_some();
    Ok(if at_an_angle {
        seated
    } else {
        element.recipe.clone()
    })
}

/// The drawing of what `view`'s plane cuts of one element: each layer of it is its own solid, with
/// its material, and the element is checked to pen at `scale`.
fn one<E: Engine + Send + 'static>(
    kernel: &Kernel<E>,
    view: View,
    defaults: &Defaults,
    scale: Scale,
    looks: Option<&dyn Looks>,
    element: &ToDraw,
) -> Result<Drawing, String> {
    let recipe = seated(kernel, element)?;
    let layers = kernel.layers(&recipe).map_err(|e| e.message)?;
    let parts: Vec<PlanElement<'_, E::Solid>> = layers
        .iter()
        .map(|layer| PlanElement {
            id: element.id.clone(),
            category: element.category,
            // A material the project's library does not hold draws no fill, not an error.
            material: layer
                .material
                .as_deref()
                .and_then(|m| MaterialId::parse(m).ok())
                .filter(|m| defaults.materials.get(m).is_some()),
            placement: element.placement,
            shape: &layer.solid,
        })
        .collect();
    let drawing = plan(kernel, view, &parts).map_err(|e| e.to_string())?;
    widths(&drawing, defaults.styles(looks), scale).map_err(|e| e.to_string())?;
    Ok(drawing)
}

impl<E: Engine + Send + 'static> Drawer for Kernel<E> {
    fn draw(
        &self,
        cut: Length,
        scale: Scale,
        elements: &[ToDraw],
        looks: Option<&dyn Looks>,
        detail: Option<&Prepared>,
        crop: Option<PlanCrop<'_>>,
    ) -> Result<Drawn, String> {
        let defaults = Defaults::new();
        let view = View::plan(cut);
        let (mut lines, mut regions, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
        for element in elements {
            match one(self, view, &defaults, scale, looks, element) {
                Ok(drawing) => {
                    lines.extend(drawing.lines().iter().cloned());
                    regions.extend(drawing.regions().iter().cloned());
                }
                Err(why) => skipped.push(Skipped::element(element.id.to_string(), why)),
            }
        }
        let drawing = Drawing::new(view, lines, regions).map_err(|e| e.to_string())?;
        let styles = defaults.styles(looks);
        let mut pic = picture(&drawing, styles, scale).map_err(|e| e.to_string())?;
        skipped.extend(unhatched(&pic));
        if let Some(PlanCrop { view, crop }) = crop {
            let outline = corners(crop);
            if crop.is_on() {
                pic = clip(&pic, &outline).map_err(|e| e.to_string())?;
            }
            if crop.is_shown() {
                pic.strokes
                    .extend(crop_strokes(&defaults, scale, view, &outline)?);
            }
        }
        if let Some(detail) = detail {
            let shown = |category: CategoryId| {
                looks.is_none_or(|l| {
                    l.look(category, LineKind::Projected)
                        .is_ok_and(|look| look.shown)
                })
            };
            let settings = Settings {
                scale,
                lines: &defaults.lines,
                fills: &defaults.fills,
                own: detail.own_styles(),
                library: detail.library(),
                shown: &shown,
            };
            let drawn = render(&detail.items(), &settings, detail.faces());
            pic.over = drawn.over;
            skipped.extend(
                drawn
                    .skipped
                    .into_iter()
                    .map(|s| Skipped::element(s.item.to_string(), s.why)),
            );
        }
        let bytes = Svg.write(&pic).map_err(|e| e.to_string())?;
        let svg = String::from_utf8(bytes).map_err(|e| e.to_string())?;
        Ok(Drawn { svg, skipped })
    }

    fn section(&self, ask: &SectionAsk<'_>) -> Result<Drawn, String> {
        crate::section::draw(self, ask)
    }
}

/// The strokes of a shown crop's `outline` (the drawing's points, in order) at `scale`: model pen
/// 2 in grey, with the role `crop` and the view's ID as their element.
pub(crate) fn crop_strokes(
    defaults: &Defaults,
    scale: Scale,
    view: &Id,
    outline: &[ViewPoint],
) -> Result<Vec<Stroke>, String> {
    let width = defaults
        .lines
        .model_pens
        .width(CROP_PEN, scale)
        .map_err(|e| format!("{e:?}"))?;
    let mut strokes = Vec::with_capacity(outline.len());
    for (i, start) in outline.iter().enumerate() {
        let end = outline
            .get(i.saturating_add(1))
            .or_else(|| outline.first())
            .copied()
            .unwrap_or(*start);
        strokes.push(Stroke {
            shape: Shape::Segment { start: *start, end },
            kind: LineKind::Projected,
            width,
            colour: CROP_COLOUR,
            pattern: SOLID,
            opacity: 100,
            element: view.clone(),
            role: CROP_ROLE.to_owned(),
        });
    }
    Ok(strokes)
}

/// A crop's corners as the drawing's points: the project's x and y in grid steps, y up the sheet.
fn corners(crop: &Crop) -> Vec<ViewPoint> {
    crop.region()
        .corners()
        .iter()
        .map(|p| ViewPoint::grid(i128::from(p.x.steps()), i128::from(p.y.steps())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Skipped, SkippedKind, unhatched};
    use construct_drawing::over::Over;
    use construct_drawing::picture::{Picture, Unhatched};
    use construct_materials::MaterialId;
    use construct_styles::Scale;
    use serde_json::json;

    fn left(material: &str, pattern: &str) -> Unhatched {
        Unhatched {
            material: MaterialId::parse(material).unwrap(),
            pattern: pattern.to_owned(),
            lines: 250_000,
            most: 100_000,
        }
    }

    /// A hatch left out is its own kind in the list, once for each material and pattern with its
    /// count of regions (not once per region), and an element not drawn stays what it was.
    #[test]
    fn a_hatch_left_out_is_listed_once_per_material_with_its_regions() {
        let pic = Picture {
            scale: Scale::new(100).unwrap(),
            solids: Vec::new(),
            hatches: Vec::new(),
            unhatched: vec![
                left("concrete-regular", "diagonal fine"),
                left("brick-common", "diagonal fine"),
                left("concrete-regular", "diagonal fine"),
                left("concrete-regular", "diagonal fine"),
            ],
            strokes: Vec::new(),
            over: Over::none(),
        };
        let listed = unhatched(&pic);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].kind, SkippedKind::Hatch);
        assert_eq!(
            (listed[0].element.as_str(), listed[0].regions),
            ("concrete-regular", 3)
        );
        assert_eq!(
            (listed[1].element.as_str(), listed[1].regions),
            ("brick-common", 1)
        );
        let sent = serde_json::to_value(&listed[0]).unwrap();
        assert_eq!(sent["kind"], json!("hatch"));
        assert_eq!(sent["element"], json!("concrete-regular"));
        assert_eq!(sent["regions"], json!(3));
        assert!(sent["why"].as_str().unwrap().contains("too dense"));
        let element =
            serde_json::to_value(Skipped::element("W-1".to_owned(), "no".to_owned())).unwrap();
        assert_eq!(
            element,
            json!({ "kind": "element", "element": "W-1", "why": "no", "regions": 1 })
        );
    }
}
