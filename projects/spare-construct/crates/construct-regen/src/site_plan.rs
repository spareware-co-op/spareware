//! A site's tile (`site.tile`, job 14.16, CON-A17-F1-P1), the part of a site's ground in one cell
//! of its grid, as both builders read it: its filled recipe's ground, outline, bottom and
//! material, in the steps of construct-params' length grid, checked for what a builder needs and
//! nothing more.
//!
//! What it reads: the recipe construct-site's `fill` writes, which the regenerator builds from
//! ([`crate::sites`]): `faces`, each triangle of the tile's ground as `[[x,y,z] x3]`,
//! anticlockwise seen from above, each after the first sharing an edge with one before it;
//! `outline`, the tile's ground edge, each corner `[x,y,z]`, anticlockwise; `bottom`, the flat
//! bottom's elevation; and `material`, its material's ID. Every length is in grid steps, and every
//! elevation is from the project's zero, the height its built row holds being 0. The contour
//! lines it also holds (under `contours`) are for the plan, and what it was worked from (under
//! `reads`) is the regenerator's; no builder reads them. The tile's solid is bounded by its
//! triangles, its bottom (the outline flat at the bottom's elevation) and an upright side under
//! each edge of the outline; tiles side by side meet along the cells' edges.
//!
//! What it promises: a recipe it reads has at least one face and an outline of at least three
//! corners, every corner on the kernel's grid (within 2^40 - 1 steps of the origin), every face
//! anticlockwise seen from above, and the bottom below every corner. A site whose ground was not
//! worked out yet is `Unfilled`. That the faces are the Delaunay triangles of the points and cover
//! the outline exactly is construct-site's, made when the regenerator fills the recipe, and the
//! engine's checker judges every solid it returns.
//!
//! Depends on construct-model (the recipe). Nothing here is interim: every length is exact in
//! construct-params' unit.

use construct_model::geometry::{GeometryError, Recipe};
use serde_json::Value;

/// A site's tile's recipe operation (construct-site's `TILE_OP`).
pub const OP: &str = "site.tile";
/// The version of a site's recipe this module reads (construct-site's `OP_VERSION`).
pub const OP_VERSION: u32 = 1;
/// The owner of Spare Construct's own operations.
const OWN: &str = "construct";
/// The farthest a corner may be from the origin along an axis: the kernel's grid, 2^40 - 1 steps.
const GRID_LIMIT: i64 = 1_099_511_627_775;

fn fault(code: &str, message: impl Into<String>) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message: message.into(),
    }
}

/// Whether `recipe` is a site's tile.
#[must_use]
pub fn is_site(recipe: &Recipe) -> bool {
    recipe.owner == OWN && recipe.op == OP
}

/// A site read from its filled recipe ([`SitePlan::of`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SitePlan {
    /// The ground's triangles, in order, each anticlockwise seen from above.
    pub faces: Vec<[[i64; 3]; 3]>,
    /// The ground's edge, anticlockwise.
    pub outline: Vec<[i64; 3]>,
    /// The flat bottom's elevation, below every corner.
    pub bottom: i64,
    /// Its material's ID.
    pub material: String,
}

/// A grid point `[x, y, z]` on the kernel's grid; `None` for anything else.
fn point(value: &Value) -> Option<[i64; 3]> {
    let list = value.as_array().filter(|l| l.len() == 3)?;
    let mut out = [0_i64; 3];
    for (slot, v) in out.iter_mut().zip(list) {
        *slot = v
            .as_i64()
            .filter(|c| c.unsigned_abs() <= GRID_LIMIT.unsigned_abs())?;
    }
    Some(out)
}

/// Twice the signed area of `a`, `b`, `c` in plan: above zero anticlockwise. Corners within
/// 2^40, so each product is within 2^82.
fn orient(a: [i64; 3], b: [i64; 3], c: [i64; 3]) -> i128 {
    let [ax, ay, _] = a.map(i128::from);
    let [bx, by, _] = b.map(i128::from);
    let [cx, cy, _] = c.map(i128::from);
    let (ux, uy) = (bx.saturating_sub(ax), by.saturating_sub(ay));
    let (vx, vy) = (cx.saturating_sub(ax), cy.saturating_sub(ay));
    ux.saturating_mul(vy).saturating_sub(uy.saturating_mul(vx))
}

impl SitePlan {
    /// Reads a site's filled recipe.
    ///
    /// # Errors
    ///
    /// `NotASite` for a recipe of another operation or version; `Unfilled` for one whose ground is
    /// not worked out yet; `MissingArgument` for faces, an outline, a bottom or a material not as
    /// the module header says; `EmptyShape` for no face or an outline of fewer than three
    /// corners; `NotAnticlockwise` for a face that does not run anticlockwise seen from above;
    /// `NoDepth` for a bottom not below every corner.
    pub fn of(recipe: &Recipe) -> Result<SitePlan, GeometryError> {
        if !is_site(recipe) || recipe.op_version != OP_VERSION {
            return Err(fault(
                "NotASite",
                format!(
                    "a recipe of {}/{} version {} is not a site's",
                    recipe.owner, recipe.op, recipe.op_version
                ),
            ));
        }
        let args = &recipe.args;
        let faces = args.get("faces").ok_or_else(|| {
            fault(
                "Unfilled",
                "its ground is worked out from its points, and was not before building",
            )
        })?;
        let bad_faces = || {
            fault(
                "MissingArgument",
                "faces must be triangles of three grid points [x,y,z]",
            )
        };
        let faces = faces
            .as_array()
            .ok_or_else(bad_faces)?
            .iter()
            .map(|face| {
                let list = face.as_array().filter(|l| l.len() == 3)?;
                let corners: Vec<[i64; 3]> = list.iter().map(point).collect::<Option<_>>()?;
                <[[i64; 3]; 3]>::try_from(corners).ok()
            })
            .collect::<Option<Vec<_>>>()
            .ok_or_else(bad_faces)?;
        let outline = args
            .get("outline")
            .and_then(Value::as_array)
            .and_then(|list| list.iter().map(point).collect::<Option<Vec<_>>>())
            .ok_or_else(|| fault("MissingArgument", "outline must be grid points [x,y,z]"))?;
        let bottom = args
            .get("bottom")
            .and_then(Value::as_i64)
            .filter(|z| z.unsigned_abs() <= GRID_LIMIT.unsigned_abs())
            .ok_or_else(|| fault("MissingArgument", "bottom must be a height in grid steps"))?;
        let material = args
            .get("material")
            .and_then(Value::as_str)
            .filter(|m| !m.is_empty())
            .ok_or_else(|| fault("MissingArgument", "material must be a material's ID"))?
            .to_owned();
        if faces.is_empty() {
            return Err(fault("EmptyShape", "a site has at least one face"));
        }
        if outline.len() < 3 {
            return Err(fault(
                "EmptyShape",
                "a site's outline has at least three corners",
            ));
        }
        if faces.iter().any(|[a, b, c]| orient(*a, *b, *c) <= 0) {
            return Err(fault(
                "NotAnticlockwise",
                "each face of a site runs anticlockwise seen from above",
            ));
        }
        let lowest = faces
            .iter()
            .flatten()
            .chain(&outline)
            .map(|p| p[2])
            .min()
            .unwrap_or(bottom);
        if bottom >= lowest {
            return Err(fault(
                "NoDepth",
                "a site's bottom is below every point of its ground",
            ));
        }
        Ok(SitePlan {
            faces,
            outline,
            bottom,
            material,
        })
    }

    /// The names of the faces a site's solid is built with: `top`, `bottom`, and `side.<k>` for
    /// each edge of the outline in its order, from corner `k` to the next.
    #[must_use]
    pub fn roles(&self) -> Vec<String> {
        let mut roles = vec!["bottom".to_owned(), "top".to_owned()];
        roles.extend((0..self.outline.len()).map(|k| format!("side.{k}")));
        roles
    }
}
