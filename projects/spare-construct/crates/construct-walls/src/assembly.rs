//! A wall type's layers and its core, checked whole, and the pure edits that give a new one.
//!
//! The core is set by two boundaries. A boundary is a count of layers: the number that lie on
//! its exterior side. With `n` layers, `0 <= exterior < interior <= n`; layers `0..exterior` are
//! the exterior shell, `exterior..interior` the core, and `interior..n` the interior shell. So
//! there is always exactly one core and it is contiguous; it must hold a layer thicker than 0.
//!
//! Every edit returns a new [`Assembly`] that passes every check, or the refusal; the one it was
//! called on never changes. How each edit moves the boundaries:
//! - insert at `at`: the new layer goes before the layer now at `at` (at `n`, after the last). A
//!   layer inserted at a boundary goes into the shell beside it, never into the core; to put one
//!   in the core, insert it between two core layers or move a boundary after.
//! - remove at `at`: the boundaries close up round the gap.
//! - move from `from` to `to`: the layer is taken out and put back so it ends at index `to`; the
//!   boundaries stay where they are, so a layer's zone is the zone of the place it lands in.
//! - change at `at`: the layer is replaced; the boundaries stay.
//! - move a boundary: it is set to the count given.
//!
//! Depths are measured from the exterior finish face toward the interior. An offset from the
//! reference line is the depth of the location line on it less the depth of the face, so it is
//! positive toward the exterior side; a flipped wall negates every offset.

use crate::error::WallError;
use crate::layer::{Extends, Layer};
use crate::length::{ZERO, difference, half, negated, sum};
use crate::offsets::{LocationLine, Offsets};
use crate::vertical::{self, Piece, Region};
use crate::wrap::Wrapping;
use construct_materials::Materials;
use construct_params::Length;

/// The most a wall type's layers may add up to: 10 m. No real wall comes near it, and it keeps
/// every depth and offset well inside the range of a length.
pub const MOST_TOTAL: Length = Length::from_mm(10_000);

/// Refuses the first layer of one shell, read from the core out (`out`), whose own priority number
/// is lower than a layer's nearer the core: [`WallError::ShellOrder`]. Membranes have no number and
/// are passed over. With each layer at its function's priority, a finish 2 outside a finish 1 is in
/// order and a substrate outside a finish 1 is not; a substrate set to priority 1 may lie outside a
/// structure layer (the other program's own check, read 11 Dec 2026).
fn shell_order(layers: &[Layer], out: impl Iterator<Item = usize>) -> Result<(), WallError> {
    let mut highest: Option<(u8, usize)> = None;
    for at in out {
        let Some(priority) = layers.get(at).and_then(|layer| layer.priority) else {
            continue;
        };
        match highest {
            Some((number, inner)) if priority < number => {
                return Err(WallError::ShellOrder { layer: at, inner });
            }
            Some((number, _)) if priority == number => {}
            _ => highest = Some((priority, at)),
        }
    }
    Ok(())
}

/// One of the two core boundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// The boundary between the exterior shell and the core.
    Exterior,
    /// The boundary between the core and the interior shell.
    Interior,
}

impl Side {
    /// Its word in messages.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Exterior => "exterior",
            Self::Interior => "interior",
        }
    }
}

/// Which part of the wall a layer is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Zone {
    /// Between the exterior finish face and the core.
    ExteriorShell,
    /// The core.
    Core,
    /// Between the core and the interior finish face.
    InteriorShell,
}

/// A wall type's layers in order from the exterior face to the interior face, its core, and how
/// it wraps at its free ends and at its inserts ([`Wrapping`], none unless set). Every value of
/// this type has passed every check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assembly {
    layers: Vec<Layer>,
    exterior: usize,
    interior: usize,
    wrapping: Wrapping,
    /// The depth of every layer face from the exterior finish face: `n + 1` of them.
    depths: Vec<Length>,
    /// Its section's regions when its layers change up its height (job 28.35,
    /// [`crate::vertical`]); none for the plain type.
    regions: Vec<Region>,
    /// The height its Edit Assembly's section preview draws it at.
    sample: Length,
    /// Its cut-off height in the section preview ([`Assembly::cutoff`]).
    cutoff: Length,
}

impl Assembly {
    /// The layers from the exterior face to the interior face, with the core boundaries.
    ///
    /// # Errors
    /// Checked in this order, the first broken rule refused: [`WallError::NoLayers`]; then layer
    /// by layer from the exterior, [`WallError::NegativeThickness`],
    /// [`WallError::ZeroThickness`] (a layer other than a membrane at 0),
    /// [`WallError::MembraneThick`] (a membrane above 0) and
    /// [`WallError::TooThick`]; [`WallError::BoundaryOutOfRange`] (exterior first);
    /// [`WallError::EmptyCore`]; [`WallError::CoreWithoutThickness`];
    /// [`WallError::CoreLayerWraps`] for the first core layer that wraps; [`WallError::ShellOrder`]
    /// (the exterior shell, then the interior, each from the core out);
    /// [`WallError::StructuralInShell`], [`WallError::TwoStructural`], [`WallError::TwoVariable`]
    /// and [`WallError::VariableZero`], from the exterior.
    pub fn new(layers: Vec<Layer>, exterior: usize, interior: usize) -> Result<Self, WallError> {
        if layers.is_empty() {
            return Err(WallError::NoLayers);
        }
        let mut depths = Vec::with_capacity(layers.len().saturating_add(1));
        let mut depth = ZERO;
        depths.push(depth);
        for (at, layer) in layers.iter().enumerate() {
            if layer.thickness < ZERO {
                return Err(WallError::NegativeThickness { layer: at });
            }
            if layer.thickness == ZERO && !layer.function.may_be_zero() {
                return Err(WallError::ZeroThickness { layer: at });
            }
            if layer.thickness > ZERO && layer.function.may_be_zero() {
                return Err(WallError::MembraneThick { layer: at });
            }
            let membrane = layer.function == crate::layer::Function::Membrane;
            if membrane != layer.priority.is_none()
                || layer.priority.is_some_and(|p| !(1..=5).contains(&p))
            {
                return Err(WallError::BadPriority {
                    layer: at,
                    priority: layer.priority,
                });
            }
            depth = sum(depth, layer.thickness)
                .filter(|total| *total <= MOST_TOTAL)
                .ok_or(WallError::TooThick { layer: at })?;
            depths.push(depth);
        }
        let count = layers.len();
        for (side, at) in [(Side::Exterior, exterior), (Side::Interior, interior)] {
            if at > count {
                return Err(WallError::BoundaryOutOfRange {
                    side,
                    at,
                    layers: count,
                });
            }
        }
        if exterior >= interior {
            return Err(WallError::EmptyCore { exterior, interior });
        }
        let core = layers.get(exterior..interior).unwrap_or_default();
        if core.iter().all(|layer| layer.thickness == ZERO) {
            return Err(WallError::CoreWithoutThickness {
                first: exterior,
                last: interior.saturating_sub(1),
            });
        }
        if let Some(at) = core.iter().position(|layer| layer.wraps) {
            return Err(WallError::CoreLayerWraps {
                layer: exterior.saturating_add(at),
            });
        }
        shell_order(&layers, (0..exterior).rev())?;
        shell_order(&layers, interior..count)?;
        let mut structural = None;
        let mut variable = None;
        for (at, layer) in layers.iter().enumerate() {
            if layer.structural {
                if !(exterior..interior).contains(&at) {
                    return Err(WallError::StructuralInShell { layer: at });
                }
                if let Some(first) = structural.replace(at) {
                    return Err(WallError::TwoStructural { first, second: at });
                }
            }
            if !layer.extends.is_none() && layer.thickness == ZERO {
                return Err(WallError::ExtendsZero { layer: at });
            }
            if layer.variable {
                if layer.thickness == ZERO {
                    return Err(WallError::VariableZero { layer: at });
                }
                if let Some(first) = variable.replace(at) {
                    return Err(WallError::TwoVariable { first, second: at });
                }
            }
        }
        Ok(Self {
            layers,
            exterior,
            interior,
            wrapping: Wrapping::default(),
            depths,
            regions: Vec::new(),
            sample: vertical::SAMPLE,
            cutoff: vertical::CUTOFF,
        })
    }

    /// The same type with its section cut into `regions` (job 28.35, [`crate::vertical`]): none,
    /// or the plain type's (each layer's own thickness from base to top, which gives each layer
    /// its region's extension), is the plain type.
    ///
    /// # Errors
    /// [`WallError::BadRegions`] naming the layer and the rule broken, or
    /// [`WallError::NoSuchLayer`]; [`WallError::BadRegions`] too for a type with regions whose
    /// layers themselves extend (its regions say where it extends).
    pub fn with_regions(&self, regions: Vec<Region>) -> Result<Self, WallError> {
        if regions.is_empty() {
            return Ok(Self {
                regions,
                ..self.clone()
            });
        }
        vertical::check(&self.layers, &self.depths, &regions)?;
        if vertical::plain(&self.layers, &self.depths, &regions) {
            let mut layers = self.layers.clone();
            for region in &regions {
                if let Some(layer) = layers.get_mut(region.layer) {
                    layer.extends = region.extends;
                }
            }
            return Ok(Self {
                layers,
                regions: Vec::new(),
                ..self.clone()
            });
        }
        if let Some(at) = self.layers.iter().position(|l| !l.extends.is_none()) {
            return Err(WallError::BadRegions {
                layer: at,
                rule: "a type whose layers change up its height extends its regions, not its layers",
            });
        }
        let made = Self {
            regions: vertical::sorted(regions),
            ..self.clone()
        };
        let least = made.least_height();
        if made.sample <= least {
            return Err(WallError::SampleBelowType {
                sample: made.sample,
                least,
            });
        }
        made.check_cutoff()?;
        Ok(made)
    }

    /// Its section's regions (job 28.35): none for the plain type, whose layers each run from the
    /// wall's base to its top.
    #[must_use]
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    /// The height its section preview draws it at (the other program's Sample Height).
    #[must_use]
    pub fn sample(&self) -> Length {
        self.sample
    }

    /// The height in its section preview that sorts a boundary drawn across a region (the other
    /// program's cut-off height, read 12 Dec 2026 by its programming interface): one below it is
    /// kept at its distance from the wall's base, one at it or above at its distance from the top.
    /// Half the Sample Height on a new type and after its layers are set anew; after the Sample
    /// Height changes, the lowest boundary that moved with it ([`Assembly::with_sample`]).
    #[must_use]
    pub fn cutoff(&self) -> Length {
        self.cutoff
    }

    /// The same type drawn at `sample` in its section preview. Its boundaries kept from the top
    /// move with its top, and the cut-off height becomes the lowest boundary that moved: the
    /// lowest kept from the top, or the top itself (read 12 Dec 2026: 6000 to 8000 moved a
    /// boundary 1500 from the top to 6500 and the cut-off from 3000 to it; a type with none took
    /// the new top). The same Sample Height again changes nothing. (The other program's
    /// programming interface, given the same height again, made the cut-off 0, every boundary then
    /// kept from the top: not followed, as nothing moved.)
    ///
    /// # Errors
    /// [`WallError::BadSample`] for a height not above 0 or above [`crate::MOST_FIXED`];
    /// [`WallError::SampleBelowType`] for one no taller than [`Assembly::least_height`] (the
    /// other program refused 2000 and took 2001 for a boundary 2000 up; refused 1500 and took 1600
    /// for one 1500 down).
    pub fn with_sample(&self, sample: Length) -> Result<Self, WallError> {
        if sample <= ZERO || sample > crate::MOST_FIXED {
            return Err(WallError::BadSample { sample });
        }
        if sample == self.sample {
            return Ok(self.clone());
        }
        let least = self.least_height();
        if sample <= least {
            return Err(WallError::SampleBelowType { sample, least });
        }
        let farthest = vertical::farthest_from_top(&self.regions);
        let cutoff = sample
            .checked_sub(farthest)
            .ok_or(WallError::SampleBelowType { sample, least })?;
        Ok(Self {
            sample,
            cutoff,
            ..self.clone()
        })
    }

    /// The same type with its cut-off height `cutoff`: what a stored type or a person's Edit
    /// Assembly says it is.
    ///
    /// # Errors
    /// [`WallError::BadCutoff`] for one below 0 or above the Sample Height, or one its regions'
    /// boundaries do not keep.
    pub fn with_cutoff(&self, cutoff: Length) -> Result<Self, WallError> {
        let made = Self {
            cutoff,
            ..self.clone()
        };
        made.check_cutoff()?;
        Ok(made)
    }

    /// [`WallError::BadCutoff`] unless the cut-off height lies from 0 to the Sample Height and
    /// sorts the regions' boundaries as they are kept.
    fn check_cutoff(&self) -> Result<(), WallError> {
        let broken = WallError::BadCutoff {
            cutoff: self.cutoff,
            sample: self.sample,
        };
        if self.cutoff < ZERO || self.cutoff > self.sample {
            return Err(broken);
        }
        if vertical::sorted_by(&self.regions, self.sample, self.cutoff) {
            Ok(())
        } else {
            Err(broken)
        }
    }

    /// How tall a wall of this type must be, more than this: its regions' farthest rise from the
    /// base and farthest from the top, added (0 for the plain type).
    #[must_use]
    pub fn least_height(&self) -> Length {
        vertical::least(&self.regions).unwrap_or(ZERO)
    }

    /// Whether some layer or region runs past the wall's top (`top`) or below its base: what makes
    /// the wall's Top or Base Extension Distance editable (piece A252).
    #[must_use]
    pub fn extends_at(&self, top: bool) -> bool {
        let at = |extends: Extends| if top { extends.top() } else { extends.bottom() };
        self.layers.iter().any(|layer| at(layer.extends))
            || self.regions.iter().any(|region| at(region.extends))
    }

    /// The regions of a wall of this type `height` tall, from the exterior face and up: the plain
    /// type's one per layer with a thickness, its own thickness from 0 to `height`.
    ///
    /// # Errors
    /// [`WallError::ShorterThanType`] for a wall no taller than [`Assembly::least_height`].
    pub fn pieces(&self, height: Length) -> Result<Vec<Piece>, WallError> {
        if self.regions.is_empty() {
            return Ok(self
                .layers
                .iter()
                .enumerate()
                .filter(|(_, layer)| layer.thickness != ZERO)
                .map(|(at, layer)| Piece {
                    layer: at,
                    across: [self.face_depth(at), self.face_depth(at.saturating_add(1))],
                    up: [ZERO, height],
                    extends: layer.extends,
                })
                .collect());
        }
        let least = self.least_height();
        if height <= least {
            return Err(WallError::ShorterThanType { height, least });
        }
        self.regions
            .iter()
            .map(|region| {
                let [bottom, top] = region.up;
                match (bottom.at(height), top.at(height)) {
                    (Some(low), Some(high)) => Ok(Piece {
                        layer: region.layer,
                        across: region.across,
                        up: [low, high],
                        extends: region.extends,
                    }),
                    _ => Err(WallError::ShorterThanType { height, least }),
                }
            })
            .collect()
    }

    /// The same type wrapping as `wrapping` says at its free ends and its inserts. Every choice
    /// fits every type: a side with no wrapping layer turns nothing.
    #[must_use]
    pub fn with_wrapping(&self, wrapping: Wrapping) -> Self {
        Self {
            wrapping,
            ..self.clone()
        }
    }

    /// How it wraps at its free ends and at its inserts.
    #[must_use]
    pub fn wrap(&self) -> Wrapping {
        self.wrapping
    }

    /// [`Assembly::new`] keeping this type's wrapping, Sample Height and regions: what every
    /// edit of the layers gives. A type with regions keeps them through an edit that leaves every
    /// layer face where it was (a material, a flag, a core boundary).
    ///
    /// # Errors
    /// [`Assembly::new`]'s and [`Assembly::with_regions`]'s, and [`WallError::BadRegions`] for an
    /// edit that moves a layer face of a type with regions: its layers and regions are sent
    /// together.
    fn rebuilt(
        &self,
        layers: Vec<Layer>,
        exterior: usize,
        interior: usize,
    ) -> Result<Self, WallError> {
        let made = Self::new(layers, exterior, interior)?.with_wrapping(self.wrapping);
        // Layers set anew on a plain type put the cut-off at half the Sample Height, as the other
        // program's do (read 12 Dec 2026: a type at 6000 with its cut-off at 6000 took 3000);
        // a type with regions keeps its own, which its regions are sorted by.
        let made = Self {
            sample: self.sample,
            cutoff: if self.regions.is_empty() {
                vertical::half(self.sample)
            } else {
                self.cutoff
            },
            ..made
        };
        if self.regions.is_empty() {
            return Ok(made);
        }
        if made.depths != self.depths {
            return Err(WallError::BadRegions {
                layer: 0,
                rule: "a type whose layers change up its height takes a change of its layers' thicknesses with its regions",
            });
        }
        made.with_regions(self.regions.clone())
    }

    /// The layers, from the exterior face to the interior face.
    #[must_use]
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// The layer at index `at` from the exterior face.
    #[must_use]
    pub fn layer(&self, at: usize) -> Option<&Layer> {
        self.layers.get(at)
    }

    /// A core boundary: the count of layers on its exterior side.
    #[must_use]
    pub fn boundary(&self, side: Side) -> usize {
        match side {
            Side::Exterior => self.exterior,
            Side::Interior => self.interior,
        }
    }

    /// The zone of the layer at `at`, if there is one.
    #[must_use]
    pub fn zone(&self, at: usize) -> Option<Zone> {
        if at >= self.layers.len() {
            None
        } else if at < self.exterior {
            Some(Zone::ExteriorShell)
        } else if at < self.interior {
            Some(Zone::Core)
        } else {
            Some(Zone::InteriorShell)
        }
    }

    /// Whether the layer at `at` is in the core.
    #[must_use]
    pub fn in_core(&self, at: usize) -> bool {
        self.zone(at) == Some(Zone::Core)
    }

    /// The indices of the layers whose flag says they wrap, ascending: they turn where the type's
    /// [`Wrapping`] (or a wall's own choice over it) wraps their side.
    #[must_use]
    pub fn wrapping(&self) -> Vec<usize> {
        self.layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| layer.wraps)
            .map(|(at, _)| at)
            .collect()
    }

    /// The indices of the layers whose material `materials` does not hold, ascending.
    #[must_use]
    pub fn missing_materials(&self, materials: &Materials) -> Vec<usize> {
        self.layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| materials.get(&layer.material).is_none())
            .map(|(at, _)| at)
            .collect()
    }

    /// The whole wall's thickness.
    #[must_use]
    pub fn total(&self) -> Length {
        self.face_depth(self.layers.len())
    }

    /// The depth of every layer face from the exterior finish face: `n + 1` faces, the first 0
    /// and the last the total.
    #[must_use]
    pub fn face_depths(&self) -> &[Length] {
        &self.depths
    }

    /// The depth of face `face` (`0..=n`).
    fn face_depth(&self, face: usize) -> Length {
        self.depths.get(face).copied().unwrap_or(ZERO)
    }

    /// The depth of a location line from the exterior finish face. A centreline is half the sum
    /// of two depths; `None` if the length unit cannot hold that half.
    #[must_use]
    pub fn depth(&self, line: LocationLine) -> Option<Length> {
        let core_exterior = self.face_depth(self.exterior);
        let core_interior = self.face_depth(self.interior);
        match line {
            LocationLine::WallCentre => half(self.total()),
            LocationLine::CoreCentre => sum(core_exterior, core_interior).and_then(half),
            LocationLine::ExteriorFinishFace => Some(ZERO),
            LocationLine::InteriorFinishFace => Some(self.total()),
            LocationLine::ExteriorCoreFace => Some(core_exterior),
            LocationLine::InteriorCoreFace => Some(core_interior),
        }
    }

    /// Where every layer face and every location line lies from the wall's reference line, when
    /// location line `on` lies on it. An offset is positive toward the wall's exterior side;
    /// `flipped` puts the exterior on the other side and so negates every offset.
    ///
    /// # Errors
    /// [`WallError::HalfNotExact`] if `on` is a centreline whose half the length unit cannot hold.
    pub fn offsets(&self, on: LocationLine, flipped: bool) -> Result<Offsets, WallError> {
        let reference = self.depth(on).ok_or(WallError::HalfNotExact { line: on })?;
        let offset = |depth: Length| {
            let toward_exterior = difference(reference, depth)?;
            if flipped {
                negated(toward_exterior)
            } else {
                Some(toward_exterior)
            }
        };
        // Depths are at most MOST_TOTAL, so no difference or negation falls outside a length;
        // were one to, it would be refused as too thick at the layer before that face.
        let faces = self
            .depths
            .iter()
            .enumerate()
            .map(|(face, depth)| {
                offset(*depth).ok_or(WallError::TooThick {
                    layer: face.saturating_sub(1),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let lines = LocationLine::ALL.map(|line| self.depth(line).and_then(offset));
        Ok(Offsets::new(faces, lines))
    }

    /// The same type with `layer` inserted at `at` (`0..=n`).
    ///
    /// # Errors
    /// [`WallError::NoSuchLayer`] if `at` is past `n`, or any refusal of [`Assembly::new`].
    pub fn with_inserted(&self, at: usize, layer: Layer) -> Result<Self, WallError> {
        let count = self.layers.len();
        if at > count {
            return Err(WallError::NoSuchLayer {
                layer: at,
                layers: count,
            });
        }
        let mut layers = self.layers.clone();
        layers.insert(at, layer);
        let shift = |boundary: usize, moves: bool| {
            if moves {
                boundary.saturating_add(1)
            } else {
                boundary
            }
        };
        self.rebuilt(
            layers,
            shift(self.exterior, self.exterior >= at),
            shift(self.interior, self.interior > at),
        )
    }

    /// The same type without the layer at `at`.
    ///
    /// # Errors
    /// [`WallError::NoSuchLayer`], or any refusal of [`Assembly::new`] (removing the last core
    /// layer gives [`WallError::EmptyCore`]).
    pub fn without_layer(&self, at: usize) -> Result<Self, WallError> {
        self.require(at)?;
        let mut layers = self.layers.clone();
        layers.remove(at);
        let close = |boundary: usize| {
            if boundary > at {
                boundary.saturating_sub(1)
            } else {
                boundary
            }
        };
        self.rebuilt(layers, close(self.exterior), close(self.interior))
    }

    /// The same type with the layer at `from` moved so it lies at index `to`; the boundaries
    /// stay where they are.
    ///
    /// # Errors
    /// [`WallError::NoSuchLayer`] for either index, or any refusal of [`Assembly::new`].
    pub fn with_moved(&self, from: usize, to: usize) -> Result<Self, WallError> {
        self.require(from)?;
        self.require(to)?;
        let mut layers = self.layers.clone();
        let layer = layers.remove(from);
        layers.insert(to, layer);
        self.rebuilt(layers, self.exterior, self.interior)
    }

    /// The same type with the layer at `at` replaced by `layer`.
    ///
    /// # Errors
    /// [`WallError::NoSuchLayer`], or any refusal of [`Assembly::new`].
    pub fn with_changed(&self, at: usize, layer: Layer) -> Result<Self, WallError> {
        self.require(at)?;
        let mut layers = self.layers.clone();
        if let Some(slot) = layers.get_mut(at) {
            *slot = layer;
        }
        self.rebuilt(layers, self.exterior, self.interior)
    }

    /// The same type with one core boundary set to `at`, a count of layers on its exterior side.
    ///
    /// # Errors
    /// Any refusal of [`Assembly::new`].
    pub fn with_boundary(&self, side: Side, at: usize) -> Result<Self, WallError> {
        let (exterior, interior) = match side {
            Side::Exterior => (at, self.interior),
            Side::Interior => (self.exterior, at),
        };
        self.rebuilt(self.layers.clone(), exterior, interior)
    }

    /// Refuses an index with no layer.
    fn require(&self, at: usize) -> Result<(), WallError> {
        if at < self.layers.len() {
            Ok(())
        } else {
            Err(WallError::NoSuchLayer {
                layer: at,
                layers: self.layers.len(),
            })
        }
    }
}
