//! A floor type's layers, from the top face down, what each layer's function means, and the rule
//! for where a floor sits on its level.
//!
//! A floor is read from the top down: the finish people walk on (a screed, a topping, a board),
//! sometimes a sheet under it (a damp-proof membrane), the part that carries the load (a concrete
//! slab, a timber or steel frame of joists), and sometimes insulation or a lining below. The five
//! functions are a wall layer's (construct-walls' `Function`), word for word and priority for
//! priority, so where a floor meets a wall each pair of layers is settled by one join rule; the
//! two lists are kept equal by a test until they share one crate (the decision note,
//! notes/CON-A4-F4-P1-floor-from-boundary.md).
//!
//! **Where a floor sits.** The floor's top face sits at its level's elevation plus its own offset
//! ([`Layers::face_heights`]), and its layers hang below in order, so a floor's shape has `z = 0`
//! at its top face and `z = -T` at its bottom, `T` its total thickness. A floor whose structure's
//! top, not its finish's, sits at the level is a later version of the type.

use crate::error::SlabError;
use construct_materials::{MaterialId, Materials};
use construct_params::Length;
use serde::{Deserialize, Serialize};

/// The most a floor type's layers may add up to: 10 m, as a wall's. No real floor comes near it,
/// and it keeps every depth well inside the range of a length.
pub const MOST_TOTAL: Length = Length::from_mm(10_000);

/// No length.
const ZERO: Length = Length::from_steps(0);

/// What a layer does in the floor: a wall layer's five functions. The stored names are the
/// variant names in snake case.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Function {
    /// What carries the load: a concrete slab, a frame of joists.
    Structure,
    /// A board or sheet a finish is laid on: sheet flooring, plywood.
    Substrate,
    /// Insulation, or an air space.
    Thermal,
    /// Finish 1: the face people see: a screed, a topping, a board, a ceiling lining below.
    /// Stored as `finish`.
    Finish,
    /// Finish 2: a second finish over the first, weaker at a join: a tile, a carpet, a paint.
    #[serde(rename = "finish_2")]
    Finish2,
    /// A sheet that keeps water, air or vapour out: a damp-proof membrane. It is always 0 thick.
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

    /// Its join priority: 1 is the strongest; a membrane has none. A wall layer's, the same.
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

/// One layer: what it does, how thick it is and what it is made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FloorLayer {
    /// What it does.
    pub function: Function,
    /// Its thickness: above 0, and 0 for a membrane, which is always 0 thick.
    pub thickness: Length,
    /// What it is made of: a material in the project's materials (construct-materials).
    pub material: MaterialId,
}

impl FloorLayer {
    /// A layer.
    #[must_use]
    pub fn new(function: Function, thickness: Length, material: MaterialId) -> Self {
        Self {
            function,
            thickness,
            material,
        }
    }
}

/// The core a floor type has unless it says otherwise: from its first structure layer to its
/// last, finishes and linings above and below outside it, as every default floor, ceiling and
/// roof type of the other program has it (read 12 Dec 2026 in its 2027 metric template: a wood
/// joist floor's oak finish above its core, a vinyl tile above a lightweight concrete core, a
/// ceiling's tile below its core); the whole stack when no layer is structure.
fn structural_core(layers: &[FloorLayer]) -> [usize; 2] {
    let structure = |layer: &&FloorLayer| layer.function == Function::Structure;
    let first = layers.iter().position(|layer| structure(&layer));
    let last = layers.iter().rposition(|layer| structure(&layer));
    match (first, last) {
        (Some(first), Some(last)) => [first, last.saturating_add(1)],
        _ => [0, layers.len()],
    }
}

/// A floor type's layers from the top face down, which of them, if any, is variable, and its
/// core. Every value of this type has passed every check.
///
/// **A variable layer** (job 14.15, [`Layers::with_variable`]): on a floor whose top face is
/// shape-edited ([`crate::top`]), every layer keeps its thickness and follows the top face, so
/// the bottom face follows it too, unless one layer is variable: then the layers above it follow
/// the top face, the layers below it stay flat where they are on a plain floor, and the variable
/// layer fills between them, thicker where the top is raised and thinner where it is lowered. So
/// the structure stays one thickness by default, and a screed laid to falls is the variable layer
/// over a flat slab. At most one layer is variable, and never a membrane (it keeps its thickness:
/// a sheet). A floor whose top is not edited builds the same with or without one.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(
    clippy::struct_field_names,
    reason = "the layers of a type's Layers are its layers; the name says it best"
)]
pub struct Layers {
    layers: Vec<FloorLayer>,
    /// The depth of every layer face below the top face: `n + 1` of them, 0 first.
    depths: Vec<Length>,
    /// The variable layer's index from the top, if one is.
    variable: Option<usize>,
    /// The core: the index of its first layer from the top and the index after its last
    /// ([`Layers::core`]).
    core: [usize; 2],
}

impl Layers {
    /// The layers from the top face down.
    ///
    /// # Errors
    /// Checked in this order, the first broken rule refused: [`SlabError::NoLayers`]; then layer
    /// by layer from the top, [`SlabError::NegativeThickness`], [`SlabError::ZeroThickness`] (a
    /// layer other than a membrane at 0), [`SlabError::MembraneThick`] (a membrane above 0) and
    /// [`SlabError::TooThick`]; then
    /// [`SlabError::NoThickness`] when every layer is 0 thick.
    pub fn new(layers: Vec<FloorLayer>) -> Result<Self, SlabError> {
        if layers.is_empty() {
            return Err(SlabError::NoLayers);
        }
        let mut depths = Vec::with_capacity(layers.len().saturating_add(1));
        let mut depth = ZERO;
        depths.push(depth);
        for (at, layer) in layers.iter().enumerate() {
            if layer.thickness < ZERO {
                return Err(SlabError::NegativeThickness { layer: at });
            }
            if layer.thickness == ZERO && !layer.function.may_be_zero() {
                return Err(SlabError::ZeroThickness { layer: at });
            }
            if layer.thickness > ZERO && layer.function.may_be_zero() {
                return Err(SlabError::MembraneThick { layer: at });
            }
            depth = depth
                .checked_add(layer.thickness)
                .filter(|total| *total <= MOST_TOTAL)
                .ok_or(SlabError::TooThick { layer: at })?;
            depths.push(depth);
        }
        if depth == ZERO {
            return Err(SlabError::NoThickness);
        }
        let core = structural_core(&layers);
        Ok(Self {
            layers,
            depths,
            variable: None,
            core,
        })
    }

    /// The same layers with the core from layer `top` (its index from the top) to the layer
    /// before `bottom`, as the type's two Core Boundary rows place it: `top` layers above the
    /// core ("Layers Above Wrap") and the layers from `bottom` down below it ("Layers Below Wrap").
    ///
    /// # Errors
    /// Checked in this order: [`SlabError::CoreBoundary`] for a boundary past the last layer;
    /// [`SlabError::EmptyCore`] when `top` is not before `bottom`;
    /// [`SlabError::CoreWithoutThickness`] when every core layer is 0 thick.
    pub fn with_core(mut self, top: usize, bottom: usize) -> Result<Self, SlabError> {
        let count = self.layers.len();
        for at in [top, bottom] {
            if at > count {
                return Err(SlabError::CoreBoundary { at, layers: count });
            }
        }
        if top >= bottom {
            return Err(SlabError::EmptyCore { top, bottom });
        }
        let thick = self
            .depths
            .get(bottom)
            .zip(self.depths.get(top))
            .is_some_and(|(low, high)| low > high);
        if !thick {
            return Err(SlabError::CoreWithoutThickness {
                first: top,
                last: bottom.saturating_sub(1),
            });
        }
        self.core = [top, bottom];
        Ok(self)
    }

    /// The core: the index of its first layer from the top and the index after its last, so the
    /// layers above it are `..core[0]` and those below it `core[1]..`. Unless a type says
    /// otherwise ([`Layers::with_core`]), from its first structure layer to its last, or the whole
    /// stack with none.
    #[must_use]
    pub fn core(&self) -> [usize; 2] {
        self.core
    }

    /// Whether the core is the one the layers have unless a type says otherwise.
    #[must_use]
    pub fn core_is_structural(&self) -> bool {
        self.core == structural_core(&self.layers)
    }

    /// The depths of the core's top and bottom faces below the top face.
    #[must_use]
    pub fn core_depths(&self) -> [Length; 2] {
        let at = |face: usize| self.depths.get(face).copied().unwrap_or(ZERO);
        [at(self.core[0]), at(self.core[1])]
    }

    /// The same layers with layer `variable` (its index from the top) the variable one, or none
    /// with `None`, as the type's header says.
    ///
    /// # Errors
    /// [`SlabError::VariableLayer`] for an index past the last layer or a membrane.
    pub fn with_variable(mut self, variable: Option<usize>) -> Result<Self, SlabError> {
        if let Some(at) = variable {
            match self.layers.get(at) {
                None => {
                    return Err(SlabError::VariableLayer {
                        layer: at,
                        why: "there is no such layer",
                    });
                }
                Some(layer) if layer.function == Function::Membrane => {
                    return Err(SlabError::VariableLayer {
                        layer: at,
                        why: "a membrane keeps its thickness",
                    });
                }
                Some(_) => {}
            }
        }
        self.variable = variable;
        Ok(self)
    }

    /// The variable layer's index from the top, if one is.
    #[must_use]
    pub fn variable(&self) -> Option<usize> {
        self.variable
    }

    /// The layers, from the top face down.
    #[must_use]
    pub fn layers(&self) -> &[FloorLayer] {
        &self.layers
    }

    /// The layer at `at` from the top, if there is one.
    #[must_use]
    pub fn layer(&self, at: usize) -> Option<&FloorLayer> {
        self.layers.get(at)
    }

    /// The total thickness.
    #[must_use]
    pub fn total(&self) -> Length {
        self.depths.last().copied().unwrap_or(ZERO)
    }

    /// The depth of every layer face below the top face, from the top face (0) to the bottom
    /// face (the total): face `k` is the top of layer `k` and the bottom of layer `k - 1`.
    #[must_use]
    pub fn depths(&self) -> &[Length] {
        &self.depths
    }

    /// The height of every layer face when the floor's top face stands at `top`: its level's
    /// elevation plus its offset (construct-levels' `height_of`). The level rule in one place.
    ///
    /// # Errors
    /// [`SlabError::OutOfRange`] when a height does not fit a length.
    pub fn face_heights(&self, top: Length) -> Result<Vec<Length>, SlabError> {
        self.depths
            .iter()
            .map(|depth| top.checked_sub(*depth).ok_or(SlabError::OutOfRange))
            .collect()
    }

    /// The layers whose material `library` does not hold, by index from the top.
    #[must_use]
    pub fn missing_materials(&self, library: &Materials) -> Vec<usize> {
        self.layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| library.get(&layer.material).is_none())
            .map(|(at, _)| at)
            .collect()
    }
}
