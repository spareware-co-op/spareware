//! A beam (`beam`, job 18.1, CON-A5-F1-P2) as both builders read it: its filled recipe's line, the
//! section it is swept from and its material, with the section stood in space by construct-beams'
//! one rule, so the two builders and the regenerator's cut-backs see the same corners.
//!
//! What it reads: the recipe construct-beams' `finish` writes, which the regenerator builds from
//! ([`crate::beams`]): `line`, its start and end once cut back, each `[x, y, z]` in grid steps, z
//! above the beam's base (its level's elevation plus its offset, the height its built row holds);
//! `section` and construct-profiles' `profiles`, the section as its type holds it and the profile
//! it names, if any; `material`, a material's ID; and `grids` and `meets` (the regenerator's, not
//! the builders'). The beam is its section stood plumb and square to it in plan at the line's
//! start, the line along its box's top middle, swept along the line (construct-beams' `Sweep`).
//!
//! What it promises: a recipe it reads has a line construct-beams takes (some run in plan, at most
//! 100 m, at most 60 degrees steep), a section that reads, and every corner within the kernel's
//! grid (2^40 - 1 steps of the origin); a section at an angle in plan is flat (construct-beams
//! refuses one that would not be). The engine's checker judges every solid it returns.
//!
//! Depends on construct-beams (the line, the section and the sweep), construct-model (the recipe)
//! and construct-profiles through it. Nothing here is interim: construct-beams states its own
//! rounding.

use construct_beams::{BeamError, Line, MATERIAL_ARG, Sweep, filled_line, profile_of};
use construct_model::geometry::{GeometryError, Recipe};
use serde_json::Value;

/// A beam's recipe operation (construct-beams' `BEAM_OP`).
pub const OP: &str = "beam";
/// The version of a beam's recipe this module reads (construct-beams' `OP_VERSION`).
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

fn refused(error: &BeamError) -> GeometryError {
    fault(error.code(), error.to_string())
}

/// Whether `recipe` is a beam's.
#[must_use]
pub fn is_beam(recipe: &Recipe) -> bool {
    recipe.owner == OWN && recipe.op == OP
}

/// A beam read from its filled recipe ([`BeamPlan::of`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BeamPlan {
    /// Its line once cut back, in grid steps.
    pub line: Line,
    /// Its section stood at the line's start, and the run it is swept along.
    pub sweep: Sweep,
    /// What it is made of: a material's ID.
    pub material: String,
}

impl BeamPlan {
    /// Reads a beam's filled recipe.
    ///
    /// # Errors
    ///
    /// `NotABeam` for a recipe of another operation or version, or one whose line was not worked
    /// out before building; `MissingArgument` for a material that is not an ID; construct-beams'
    /// refusals under their codes (`NoRun`, `BadSize`, `NotFlat`, `BadProfile`, `TooBig`); `TooBig`
    /// for a corner beyond the kernel's grid.
    pub fn of(recipe: &Recipe) -> Result<BeamPlan, GeometryError> {
        if !is_beam(recipe) || recipe.op_version != OP_VERSION {
            return Err(fault(
                "NotABeam",
                format!(
                    "a recipe of {}/{} version {} is not a beam's",
                    recipe.owner, recipe.op, recipe.op_version
                ),
            ));
        }
        let line = filled_line(recipe).map_err(|e| refused(&e))?;
        let profile = profile_of(recipe).map_err(|e| refused(&e))?;
        let material = recipe
            .args
            .get(MATERIAL_ARG)
            .and_then(Value::as_str)
            .ok_or_else(|| fault("MissingArgument", "material must be a material's ID"))?
            .to_owned();
        let sweep = Sweep::of(&line, &profile).map_err(|e| refused(&e))?;
        let plan = BeamPlan {
            line,
            sweep,
            material,
        };
        let (lo, hi) = plan.extent();
        if lo
            .iter()
            .chain(&hi)
            .any(|c| c.unsigned_abs() > GRID_LIMIT.unsigned_abs())
        {
            return Err(fault("TooBig", "a corner is beyond the kernel's grid"));
        }
        Ok(plan)
    }

    /// Every corner it sweeps: the section's at the start and the same moved by the run.
    fn corners(&self) -> impl Iterator<Item = [i64; 3]> + '_ {
        let [bx, by, bz] = self.sweep.by;
        self.sweep.outer.iter().flat_map(move |&[x, y, z]| {
            [
                [x, y, z],
                [
                    x.saturating_add(bx),
                    y.saturating_add(by),
                    z.saturating_add(bz),
                ],
            ]
        })
    }

    /// The lowest and highest of its corners on each axis, in grid steps.
    #[must_use]
    pub fn extent(&self) -> ([i64; 3], [i64; 3]) {
        let mut lo = [i64::MAX; 3];
        let mut hi = [i64::MIN; 3];
        for corner in self.corners() {
            for ((l, h), c) in lo.iter_mut().zip(hi.iter_mut()).zip(corner) {
                *l = (*l).min(c);
                *h = (*h).max(c);
            }
        }
        (lo, hi)
    }

    /// The roles of its faces, in order: `base` where its sweep starts, `top` where it ends, and
    /// `side.<k>` for each edge of its section's outline and then of each hole, counting from 0.
    #[must_use]
    pub fn roles(&self) -> Vec<String> {
        let sides = self
            .sweep
            .holes
            .iter()
            .fold(self.sweep.outer.len(), |n, h| n.saturating_add(h.len()));
        let mut roles = vec!["base".to_owned(), "top".to_owned()];
        roles.extend((0..sides).map(|k| format!("side.{k}")));
        roles
    }
}
