//! One layer of a wall, what its function means, and the join rule that the function's priority
//! gives.
//!
//! A layered wall is read from the outside in: a finish that meets the weather or the room, often
//! a cavity or insulation, a sheet that keeps water or vapour out, the part that carries the load
//! (the core: a frame, blockwork, concrete), then the inner lining. Each layer's function says
//! how it behaves where two walls meet and how a cut through it is drawn.
//!
//! | Function | What it is | Priority | At a join | In a cut drawing |
//! | --- | --- | --- | --- | --- |
//! | [`Function::Structure`] | What carries the load: frame, block, concrete | 1 | Runs through and cuts every weaker layer | Its material's cut pattern; where it bounds the core, the core's (heavier) cut line |
//! | [`Function::Substrate`] | A board or sheathing that backs a finish | 2 | Cuts insulation, finishes and membranes | Its material's cut pattern, the finish cut line |
//! | [`Function::Thermal`] | Insulation, or an air space | 3 | Cuts finishes and membranes | Insulation: its material's pattern; an air space (material of class air gap): no fill |
//! | [`Function::Finish`] | Finish 1: the face people see, inside or out | 4 | Cuts the second finish and membranes | Its material's pattern, the finish cut line |
//! | [`Function::Finish2`] | Finish 2: a finish over the first (a paint or tile over plaster) | 5 | Cuts only membranes | Its material's pattern, the finish cut line |
//! | [`Function::Membrane`] | A sheet: a wrap, a vapour or damp barrier | none | Never cuts; stops at the first layer it meets | One line (it is always 0 thick) |
//!
//! The join rule ([`join`]), which the plan join solver (job 5.1) applies to each pair of layers
//! that meet: the layer with the stronger priority (the lower number) runs through the join and
//! cuts the weaker one. A tie is not broken by order or by side: neither layer cuts, the two meet
//! on the join line, and when their materials are the same they are drawn as one, with no line
//! between them. A membrane has no priority: it never cuts, and two membranes meet as a tie.
//!
//! The six functions are the other program's six, in its order: Structure \[1\], Substrate \[2\],
//! Thermal/Air Layer \[3\], Finish 1 \[4\], Finish 2 \[5\], Membrane Layer (read from it, 2027, 11 Dec
//! 2026). Finish 1 is stored as `finish`, the name it had before Finish 2 was added, so every
//! record written before reads as it did.
//!
//! A layer has its own priority (the other program's Priority column, 2027): 1 to 5, or none for a
//! membrane. It starts as its function's; a new function keeps it, but a membrane has none and a
//! layer that stops being a membrane takes its new function's (read from the other program's own
//! layers, 11 Dec 2026). The join rule and the shell order read the layer's priority, not its
//! function's. It is stored only where it is not its function's, so an older record reads unchanged.
//!
//! A layer also says whether its material is its type's structural material (one layer at most,
//! and only a core layer: the other program refuses a shell layer "The specified layer cannot
//! define the structural material properties of the type.") and whether it is the one layer whose
//! thickness may vary (one at most, of any function, never 0 thick); [`crate::Assembly`] checks
//! both. Both are left out of a stored layer while off, so an older record reads unchanged.
//!
//! A layer may extend past its wall's top, its base or both ([`Extends`]): the other program's
//! vertical structure, where a layer's region is unlocked at its top or bottom edge in Edit
//! Assembly's section preview and the wall's Top and Base Extension Distance move that edge (read
//! from its 2027, 12 Dec 2026: any layer with a thickness, in the core or not; a membrane has no
//! region and cannot). Left out of a stored layer while it extends nowhere.

use construct_materials::MaterialId;
use construct_params::Length;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// What a layer does in the wall. The stored names are the variant names in snake case.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Function {
    /// What carries the load: a timber or steel frame, blockwork, concrete.
    Structure,
    /// A board or sheathing that a finish is fixed to.
    Substrate,
    /// Insulation, or an air space.
    Thermal,
    /// Finish 1: the face people see, inside or out: cladding, a lining, plaster, brick veneer.
    /// Stored as `finish`.
    Finish,
    /// Finish 2: a second finish over the first, weaker at a join: a paint, a tile, a render coat.
    #[serde(rename = "finish_2")]
    Finish2,
    /// A sheet that keeps water, air or vapour out: a wrap or a barrier. It is always 0 thick.
    Membrane,
}

impl Function {
    /// Every function, strongest first.
    pub const ALL: [Self; 6] = [
        Self::Structure,
        Self::Substrate,
        Self::Thermal,
        Self::Finish,
        Self::Finish2,
        Self::Membrane,
    ];

    /// Its join priority: 1 is the strongest; a membrane has none.
    #[must_use]
    pub const fn priority(self) -> Option<u8> {
        match self {
            Self::Structure => Some(1),
            Self::Substrate => Some(2),
            Self::Thermal => Some(3),
            Self::Finish => Some(4),
            Self::Finish2 => Some(5),
            Self::Membrane => None,
        }
    }

    /// Whether a layer of this function may be 0 thick: only a membrane, which always is.
    #[must_use]
    pub const fn may_be_zero(self) -> bool {
        matches!(self, Self::Membrane)
    }
}

/// One layer: what it does, how thick it is, what it is made of, and whether it wraps at the
/// wall's free ends and at the sides of openings. Whether it is in the core is not the layer's
/// own: the type's core boundaries say it ([`crate::Assembly::zone`]).
///
/// Wrapping: a wrapping layer turns the corner at a free end or an opening side and runs across
/// the wall, at a free end as far as its priority takes it, at an insert to the wall's centre or
/// its closure plane ([`crate::turned`]); a layer that does not wrap stops flush with the end. Where it turns is the type's [`crate::Wrapping`] (or a wall's own over it): its free ends
/// and its inserts each wrap one side, the other, or (at inserts) both ([`crate::turned`]).
/// Only a shell layer may wrap; [`crate::Assembly`] refuses a core layer that wraps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    /// What it does.
    pub function: Function,
    /// Its thickness: above 0, and 0 for a membrane, which is always 0 thick.
    pub thickness: Length,
    /// What it is made of: a material in the project's materials (construct-materials).
    pub material: MaterialId,
    /// Whether it wraps where its wall wraps its side, at free ends and at the sides of openings.
    pub wraps: bool,
    /// Its priority at a join: 1 is the strongest, 5 the weakest; none for a membrane. Its
    /// function's unless set ([`Layer::with_priority`]); [`crate::Assembly`] checks it.
    pub priority: Option<u8>,
    /// Whether its material is the type's structural material ("Structural Material" in the
    /// layers editor): at most one layer, a core layer.
    pub structural: bool,
    /// Whether it is the layer whose thickness may vary along the wall ("Variable"): at most one
    /// layer, never 0 thick.
    pub variable: bool,
    /// Where it extends past its wall's top or base by the wall's Top and Base Extension Distance
    /// (its region unlocked at that edge); never for a layer 0 thick.
    pub extends: Extends,
}

/// Where a layer extends past its wall's top or base: the edges of its region the other program's
/// Edit Assembly unlocks. Stored as its snake-case name; `none` is never written.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Extends {
    /// Locked at both: it runs from the wall's base to its top.
    #[default]
    None,
    /// Its top moves with the wall's Top Extension Distance.
    Top,
    /// Its bottom moves with the wall's Base Extension Distance.
    Bottom,
    /// Both.
    Both,
}

impl Extends {
    /// It from whether the top and the bottom are unlocked.
    #[must_use]
    pub const fn of(top: bool, bottom: bool) -> Self {
        match (top, bottom) {
            (false, false) => Self::None,
            (true, false) => Self::Top,
            (false, true) => Self::Bottom,
            (true, true) => Self::Both,
        }
    }

    /// Whether its top is unlocked.
    #[must_use]
    pub const fn top(self) -> bool {
        matches!(self, Self::Top | Self::Both)
    }

    /// Whether its bottom is unlocked.
    #[must_use]
    pub const fn bottom(self) -> bool {
        matches!(self, Self::Bottom | Self::Both)
    }

    /// Whether it extends nowhere.
    #[must_use]
    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    /// Its stored name.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Both => "both",
        }
    }

    /// It from its stored name.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::None, Self::Top, Self::Bottom, Self::Both]
            .into_iter()
            .find(|extends| extends.key() == key)
    }
}

impl Layer {
    /// A layer.
    #[must_use]
    pub fn new(function: Function, thickness: Length, material: MaterialId, wraps: bool) -> Self {
        Self {
            function,
            thickness,
            material,
            wraps,
            priority: function.priority(),
            structural: false,
            variable: false,
            extends: Extends::None,
        }
    }

    /// The same layer, extending past its wall's top, its base, both or neither.
    #[must_use]
    pub fn with_extends(self, extends: Extends) -> Self {
        Self { extends, ..self }
    }

    /// The same layer with its own priority: 1 to 5 for any layer but a membrane, which has none.
    #[must_use]
    pub fn with_priority(self, priority: Option<u8>) -> Self {
        Self { priority, ..self }
    }

    /// The same layer of another function, its priority kept as the other program keeps it: a
    /// membrane has none, and a layer that was a membrane takes its new function's. A membrane
    /// has no region, so it extends nowhere.
    #[must_use]
    pub fn with_function(self, function: Function) -> Self {
        let priority = if function == Function::Membrane || self.function == Function::Membrane {
            function.priority()
        } else {
            self.priority
        };
        let extends = if function == Function::Membrane {
            Extends::None
        } else {
            self.extends
        };
        Self {
            function,
            priority,
            extends,
            ..self
        }
    }

    /// The same layer, its material the type's structural material or not.
    #[must_use]
    pub fn with_structural(self, structural: bool) -> Self {
        Self { structural, ..self }
    }

    /// The same layer, the one whose thickness may vary or not.
    #[must_use]
    pub fn with_variable(self, variable: bool) -> Self {
        Self { variable, ..self }
    }
}

/// What happens where two layers of two joined walls meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// The first runs through the join and cuts the second.
    FirstCuts,
    /// The second runs through the join and cuts the first.
    SecondCuts,
    /// A tie: neither cuts; they meet on the join line.
    Meet {
        /// Whether they are of one material, and so drawn as one with no line between.
        drawn_as_one: bool,
    },
}

/// The join rule for two layers of two walls that meet: the stronger priority (the layer's own)
/// cuts the weaker; on a tie neither cuts, and layers of one material are drawn as one.
#[must_use]
pub fn join(first: &Layer, second: &Layer) -> Join {
    let rank = |layer: &Layer| layer.priority.unwrap_or(u8::MAX);
    match rank(first).cmp(&rank(second)) {
        Ordering::Less => Join::FirstCuts,
        Ordering::Greater => Join::SecondCuts,
        Ordering::Equal => Join::Meet {
            drawn_as_one: first.material == second.material,
        },
    }
}
