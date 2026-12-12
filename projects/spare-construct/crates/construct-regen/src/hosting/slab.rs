//! A floor and a ceiling as hosts of a family at a point ([`super::point`], piece A146, job
//! 14.17): one kind, since a ceiling is built as a floor is ([`crate::floor_plan`]). A family
//! hosted on a floor sits on a floor's top face, `z = 0`, which its layers hang from; one hosted
//! on a ceiling sits on the underside of a floor or a ceiling, its whole thickness down, any whole
//! number of grid steps (a 12.5 mm board takes a downlight). Its voids cut the layers they reach
//! (the kernel's floor builder), each layer a [`Band`].
//!
//! Interim: a sloped floor and a shape-edited one are not hosts yet
//! ([`crate::kernel::SHAPED_FLOOR_CUT`], the interim register's floor row): the point under a
//! family on a slope is not on the slope's grid, and their layers are not cut by a family yet.

use super::point::{Band, Face, PointHost};
use crate::floor_plan::{self, FloorPlan};
use crate::kernel::SHAPED_FLOOR_CUT;
use construct_families::Hosting;
use construct_model::geometry::{Edition, GeometryError, Hosted, Recipe};

/// The roles of the faces of a floor or a ceiling a family sits on: the top for one hosted on a
/// floor, the underside for one hosted on a ceiling.
pub const FACES: [&str; 2] = ["top", "bottom"];

/// Floors and ceilings, as hosts of a family at a point.
pub struct Slab;

impl PointHost for Slab {
    fn holds(&self, recipe: &Recipe) -> bool {
        floor_plan::is_floor(recipe)
    }

    fn noun(&self) -> &'static str {
        "a floor or a ceiling"
    }

    fn kinds(&self) -> &'static [&'static str] {
        &[construct_slabs::FLOOR_KIND, construct_slabs::CEILING_KIND]
    }

    fn face(&self, name: &str, recipe: &Recipe, wants: Hosting) -> Result<Face, String> {
        let ceiling = recipe.op == floor_plan::CEILING_OP;
        match wants {
            Hosting::Floor if !ceiling => Ok(Face {
                role: FACES[0],
                rule: "a family hosted on a floor sits on its host's top",
            }),
            Hosting::Ceiling => Ok(Face {
                role: FACES[1],
                rule: "a family hosted on a ceiling sits on its host's underside",
            }),
            Hosting::Floor => Err(format!(
                "{name} is a ceiling: a family hosted on a floor sits on the top of a floor"
            )),
            _ => Err(
                "its family is hosted on neither a floor nor a ceiling, so it is not put at a \
                 point on one"
                    .to_owned(),
            ),
        }
    }

    fn height(&self, name: &str, recipe: &Recipe, role: &str) -> Result<i64, GeometryError> {
        let plan = FloorPlan::of(recipe)?;
        if !plan.tops.is_empty() || !plan.faces.is_empty() {
            return Err(GeometryError {
                code: SHAPED_FLOOR_CUT.to_owned(),
                message: format!(
                    "{name} is sloped or its shape is edited, and a family is not put on such a \
                     floor yet: put it on a flat one"
                ),
            });
        }
        if role == FACES[0] {
            return Ok(0);
        }
        plan.total()
            .and_then(i64::checked_neg)
            .ok_or_else(|| GeometryError {
                code: "TooBig".to_owned(),
                message: "its host is too thick".to_owned(),
            })
    }

    fn layers(&self, recipe: &Recipe) -> Result<Vec<Band>, GeometryError> {
        Ok(FloorPlan::of(recipe)?
            .slabs()
            .into_iter()
            .map(|(_, layer, bottom, top)| Band {
                function: layer.function.clone(),
                material: layer.material.clone(),
                bottom,
                top,
            })
            .collect())
    }

    fn fits(
        &self,
        edition: &Edition,
        recipe: &Recipe,
        hosted: &[Hosted<'_>],
    ) -> Result<(), GeometryError> {
        crate::kernel::fits(edition, recipe, hosted)
    }
}
