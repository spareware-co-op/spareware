//! Every refusal this crate makes, as a value the caller reads. A refusal changes nothing, and
//! every refusal about one layer names it by its index, counted from the exterior face (the
//! exterior finish layer is index 0).

use crate::assembly::Side;
use crate::offsets::LocationLine;
use construct_categories::CategoryId;
use construct_materials::MaterialError;
use construct_params::Length;
use construct_types::TypeError;
use std::fmt;

/// Why a wall type, an edit, a stored text or a wall instance's reading was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WallError {
    /// A wall type needs at least one layer.
    NoLayers,
    /// Only a membrane may be 0 thick.
    ZeroThickness {
        /// The layer's index from the exterior face.
        layer: usize,
    },
    /// A membrane is always 0 thick, as in the other program ("'Membrane Layer' Function
    /// requires zero Thickness", read from its 2027 on 12 Dec 2026).
    MembraneThick {
        /// The layer's index from the exterior face.
        layer: usize,
    },
    /// A layer's thickness is below 0.
    NegativeThickness {
        /// The layer's index from the exterior face.
        layer: usize,
    },
    /// The layers up to and including this one add up to more than [`crate::MOST_TOTAL`].
    TooThick {
        /// The layer's index from the exterior face.
        layer: usize,
    },
    /// A core boundary lies past the last layer.
    BoundaryOutOfRange {
        /// Which boundary.
        side: Side,
        /// Where it was asked to lie: the count of layers on its exterior side.
        at: usize,
        /// How many layers the type has.
        layers: usize,
    },
    /// The exterior core boundary is not before the interior one, so the core holds no layer.
    EmptyCore {
        /// The exterior boundary.
        exterior: usize,
        /// The interior boundary.
        interior: usize,
    },
    /// Every layer in the core is 0 thick.
    CoreWithoutThickness {
        /// The index of the first core layer.
        first: usize,
        /// The index of the last core layer.
        last: usize,
    },
    /// A core layer is set to wrap; only a shell layer wraps (round the core).
    CoreLayerWraps {
        /// The layer's index from the exterior face.
        layer: usize,
    },
    /// A shell layer is outside a layer nearer the core whose priority number is higher: going out
    /// from the core on either side, the numbers must never fall (membranes have none and are
    /// passed over). The other program's own check (its shell order, read 11 Dec 2026).
    ShellOrder {
        /// The shell layer out of order, its index from the exterior face.
        layer: usize,
        /// The layer nearer the core with the higher number.
        inner: usize,
    },
    /// A layer's priority is not one it may have: 1 to 5, and none only for a membrane.
    BadPriority {
        /// The layer's index from the exterior face.
        layer: usize,
        /// The priority it was given.
        priority: Option<u8>,
    },
    /// The structural material is set on a shell layer; only a core layer may give it.
    StructuralInShell {
        /// The layer's index from the exterior face.
        layer: usize,
    },
    /// Two layers each give the structural material; one at most may.
    TwoStructural {
        /// The first's index from the exterior face.
        first: usize,
        /// The second's.
        second: usize,
    },
    /// Two layers each vary in thickness; one at most may.
    TwoVariable {
        /// The first's index from the exterior face.
        first: usize,
        /// The second's.
        second: usize,
    },
    /// The layer that varies in thickness is 0 thick.
    VariableZero {
        /// The layer's index from the exterior face.
        layer: usize,
    },
    /// A layer 0 thick (a membrane) extends past the wall's top or base: it has no region to
    /// unlock.
    ExtendsZero {
        /// The layer's index from the exterior face.
        layer: usize,
    },
    /// A type's regions break one of the rules of its vertical structure ([`crate::vertical`]).
    BadRegions {
        /// The layer the broken rule is about, by its index from the exterior face.
        layer: usize,
        /// The rule, in words.
        rule: &'static str,
    },
    /// A Sample Height not above 0, or above [`crate::MOST_FIXED`].
    BadSample {
        /// The height asked for.
        sample: Length,
    },
    /// A Sample Height no taller than a wall of the type may be ([`crate::Assembly::least_height`]):
    /// the other program refuses it, equal too (read 12 Dec 2026 by its programming interface).
    SampleBelowType {
        /// The height asked for.
        sample: Length,
        /// The height it must be more than.
        least: Length,
    },
    /// A cut-off height ([`crate::Assembly::cutoff`]) below 0 or above the Sample Height, or one
    /// its regions' boundaries do not keep: each kept from the base below it, each kept from the
    /// top at or above it in the section preview.
    BadCutoff {
        /// The cut-off height.
        cutoff: Length,
        /// The Sample Height.
        sample: Length,
    },
    /// A wall no taller than its type's regions allow ([`crate::Assembly::least_height`]).
    ShorterThanType {
        /// The wall's height.
        height: Length,
        /// The height it must be more than.
        least: Length,
    },
    /// A centreline falls between two steps of the length unit, so it has no exact offset.
    HalfNotExact {
        /// The line.
        line: LocationLine,
    },
    /// An edit named a layer index the type does not have.
    NoSuchLayer {
        /// The index asked for.
        layer: usize,
        /// How many layers the type has.
        layers: usize,
    },
    /// A stacked wall type needs at least two parts.
    TooFewParts {
        /// How many it was given.
        parts: usize,
    },
    /// A stacked wall type holds at most [`crate::MOST_PARTS`] parts.
    TooManyParts {
        /// How many it was given.
        parts: usize,
    },
    /// No part of a stack takes the rest of the wall's height.
    NoRestPart,
    /// Two parts of a stack each take the rest; one does.
    TwoRestParts {
        /// The first, from the base up.
        first: usize,
        /// The second.
        second: usize,
    },
    /// A part's fixed height is not above 0.
    PartNotAboveZero {
        /// The part's index from the base.
        part: usize,
    },
    /// The fixed parts up to and including this one add up to more than [`crate::MOST_FIXED`].
    StackTooTall {
        /// The part's index from the base.
        part: usize,
    },
    /// A part stands more than [`crate::MOST_TOTAL`] from the wall's reference line.
    PartOffsetTooFar {
        /// The part's index from the base.
        part: usize,
    },
    /// A part index the stack does not have.
    NoSuchPart {
        /// The index asked for.
        part: usize,
        /// How many parts the stack has.
        parts: usize,
    },
    /// A wall of a stacked type is no taller than its fixed parts, so its rest part has no height.
    StackTooLow {
        /// The wall's height.
        height: Length,
        /// The fixed parts' heights, added.
        fixed: Length,
    },
    /// A part of a stack is itself a stacked type, or no wall type at all.
    StackedPart {
        /// The part's index from the base.
        part: usize,
    },
    /// A material ID that is not a kit ID.
    Material(MaterialError),
    /// The type is not of the walls category.
    NotAWallType {
        /// Its category.
        category: CategoryId,
    },
    /// Refused by construct-types.
    Type(TypeError),
    /// A stored text or value is not one this crate writes; the text says why.
    Malformed(String),
    /// A wall's stored attachments ([`crate::Attached`]) are not as this crate writes them; the
    /// text says why.
    BadAttached(String),
    /// An attached top would be at or below the base, or an attached base at or above the top
    /// ([`crate::attach::parts`]).
    AttachedThrough,
}

impl From<TypeError> for WallError {
    fn from(error: TypeError) -> Self {
        Self::Type(error)
    }
}

impl From<MaterialError> for WallError {
    fn from(error: MaterialError) -> Self {
        Self::Material(error)
    }
}

impl WallError {
    /// The words of a refusal of a stacked wall type (piece A127).
    fn stack_words(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFewParts { parts } => write!(
                f,
                "a stacked wall type needs at least two parts, and it has {parts}"
            ),
            Self::TooManyParts { parts } => write!(
                f,
                "a stacked wall type holds at most {} parts, and it has {parts}",
                crate::MOST_PARTS
            ),
            Self::NoRestPart => write!(
                f,
                "no part takes the rest of the wall's height: one part must"
            ),
            Self::TwoRestParts { first, second } => write!(
                f,
                "parts {first} and {second} both take the rest of the wall's height: one part may"
            ),
            Self::PartNotAboveZero { part } => write!(f, "part {part}'s height is not above 0"),
            Self::StackTooTall { part } => write!(
                f,
                "the fixed parts up to part {part} add up to more than {}",
                crate::MOST_FIXED
            ),
            Self::PartOffsetTooFar { part } => write!(
                f,
                "part {part} stands more than {} from the wall's line",
                crate::MOST_TOTAL
            ),
            Self::NoSuchPart { part, parts } => {
                write!(f, "there is no part {part}: the stack has {parts} parts")
            }
            Self::StackTooLow { height, fixed } => write!(
                f,
                "the wall is {height} tall and its fixed parts add up to {fixed}: it must be \
                 taller, so that the part that takes the rest has a height"
            ),
            Self::StackedPart { part } => write!(
                f,
                "part {part} is not a wall type of layers: a stack is made of wall types, never \
                 of another stack"
            ),
            _ => Ok(()),
        }
    }

    /// The words of a refusal of a type's vertical structure (job 28.35).
    fn region_words(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadRegions { layer, rule } => write!(
                f,
                "the type's regions break a rule at layer {layer}: {rule}"
            ),
            Self::BadSample { sample } => write!(
                f,
                "a Sample Height of {sample} is not above 0 and at most {}",
                crate::MOST_FIXED
            ),
            Self::SampleBelowType { sample, least } => write!(
                f,
                "a Sample Height of {sample} is not above {least}, the least a wall of this type may be"
            ),
            Self::BadCutoff { cutoff, sample } => write!(
                f,
                "a cut-off height of {cutoff} is not between 0 and the Sample Height {sample}, above every boundary kept from the wall's base and at or below every boundary kept from its top"
            ),
            // The other program's words (read 12 Dec 2026), with its numbers in millimetres.
            Self::ShorterThanType { height, least } => write!(
                f,
                "Wall is shorter than minimum height allowed by its type. It is {} and must be at least {}.",
                bare(*height),
                bare(*least)
            ),
            _ => Ok(()),
        }
    }

    /// The words of a broken rule of the shell order or of a layer's two flags.
    fn layer_rule_words(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShellOrder { layer, inner } => write!(
                f,
                "layer {layer} is outside layer {inner} but has a higher priority (a lower number): \
                 going out from the core the numbers must not fall"
            ),
            Self::BadPriority {
                layer,
                priority: None,
            } => {
                write!(f, "layer {layer} has no priority; only a membrane has none")
            }
            Self::BadPriority {
                layer,
                priority: Some(priority),
            } => write!(
                f,
                "layer {layer} has priority {priority}; a membrane has none, any other layer 1 to 5"
            ),
            Self::StructuralInShell { layer } => write!(
                f,
                "layer {layer} is outside the core and so cannot give the structural material"
            ),
            Self::TwoStructural { first, second } => write!(
                f,
                "layers {first} and {second} both give the structural material; one at most may"
            ),
            Self::TwoVariable { first, second } => write!(
                f,
                "layers {first} and {second} both vary in thickness; one at most may"
            ),
            Self::VariableZero { layer } => {
                write!(
                    f,
                    "layer {layer} varies in thickness and so cannot be 0 thick"
                )
            }
            Self::ExtendsZero { layer } => write!(
                f,
                "layer {layer} is 0 thick and so has no region to extend past the wall's top or base"
            ),
            _ => Ok(()),
        }
    }
}

impl fmt::Display for WallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoLayers => write!(f, "a wall type needs at least one layer"),
            Self::ZeroThickness { layer } => {
                write!(f, "layer {layer} is 0 thick; only a membrane may be 0")
            }
            Self::MembraneThick { layer } => {
                write!(f, "layer {layer} is a membrane, which is always 0 thick")
            }
            Self::NegativeThickness { layer } => {
                write!(f, "layer {layer} is less than 0 thick")
            }
            Self::TooThick { layer } => {
                write!(f, "the layers up to layer {layer} add up to more than 10 m")
            }
            Self::BoundaryOutOfRange { side, at, layers } => write!(
                f,
                "the {} core boundary at {at} lies past the last of {layers} layers",
                side.word()
            ),
            Self::EmptyCore { exterior, interior } => write!(
                f,
                "the core holds no layer: its exterior boundary {exterior} is not before its \
                 interior boundary {interior}"
            ),
            Self::CoreWithoutThickness { first, last } => write!(
                f,
                "the core, layers {first} to {last}, has no layer thicker than 0"
            ),
            Self::CoreLayerWraps { layer } => write!(
                f,
                "layer {layer} is in the core and so cannot wrap; only a shell layer wraps"
            ),
            Self::ShellOrder { .. }
            | Self::BadPriority { .. }
            | Self::StructuralInShell { .. }
            | Self::TwoStructural { .. }
            | Self::TwoVariable { .. }
            | Self::VariableZero { .. }
            | Self::ExtendsZero { .. } => self.layer_rule_words(f),
            Self::HalfNotExact { line } => write!(
                f,
                "the {} falls between two steps of the length unit",
                line.label().to_lowercase()
            ),
            Self::NoSuchLayer { layer, layers } => {
                write!(f, "there is no layer {layer}: the type has {layers} layers")
            }
            Self::TooFewParts { .. }
            | Self::TooManyParts { .. }
            | Self::NoRestPart
            | Self::TwoRestParts { .. }
            | Self::PartNotAboveZero { .. }
            | Self::StackTooTall { .. }
            | Self::PartOffsetTooFar { .. }
            | Self::NoSuchPart { .. }
            | Self::StackTooLow { .. }
            | Self::StackedPart { .. } => self.stack_words(f),
            Self::Material(error) => error.fmt(f),
            Self::NotAWallType { category } => {
                write!(f, "a type of category {} is not a wall type", category.0)
            }
            Self::Type(error) => error.fmt(f),
            Self::Malformed(why) => write!(f, "not a stored wall type: {why}"),
            Self::BadAttached(why) => write!(f, "not a wall's stored attachments: {why}"),
            // The other program's words (read 12 Dec 2026).
            Self::BadRegions { .. }
            | Self::BadSample { .. }
            | Self::SampleBelowType { .. }
            | Self::BadCutoff { .. }
            | Self::ShorterThanType { .. } => self.region_words(f),
            Self::AttachedThrough => f.write_str(
                "Joining the highlighted wall to the highlighted element moves the wall's top below its bottom or its bottom above its top, or interferes with wall joins or holes in the wall.",
            ),
        }
    }
}

impl std::error::Error for WallError {}

/// A length in millimetres with no unit, as the other program's message gives it.
fn bare(length: Length) -> String {
    let shown = length.to_string();
    shown.strip_suffix(" mm").unwrap_or(&shown).to_owned()
}
