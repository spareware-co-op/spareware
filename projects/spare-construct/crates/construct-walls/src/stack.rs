//! Stacked wall types (job 14.5, the stacked part of CON-A4-F2-P3, piece A127): wall types laid
//! one above another in one wall, each part with its own layers and height, the one part named the
//! rest taking whatever height the others leave. The decisions are note
//! CON-A4-F2-P3-stacked-walls; the stored form is FORMAT.md beside this crate, "Stacked wall
//! types".
//!
//! What a stacked type is, as data ([`Stack`]): its parts from the base up, each a wall type by
//! its permanent ID (a type whose system block holds layers, never another stacked type: the
//! reader of a document checks that, [`WallError::StackedPart`]), its height (a length, or
//! [`PartHeight::Rest`] for the one part that takes the rest) and its offset across the wall
//! (positive toward the exterior); and its alignment, the location line that every part lays on
//! the wall's reference line. So a brick base and a framed wall above it, aligned on their
//! exterior finish faces, stand flush outside whatever their thicknesses.
//!
//! - [`Stack::new`] checks a stack: at least two parts and at most [`MOST_PARTS`], exactly one
//!   rest part, every fixed height above 0 and all of them together at most [`MOST_FIXED`], every
//!   offset within [`crate::MOST_TOTAL`] of the line.
//! - [`Stack::bands`]: where each part stands in a wall of a given height, from its base up, each
//!   band exact; a wall no taller than its fixed parts is refused ([`WallError::StackTooLow`]),
//!   never squeezed.
//! - [`Stack::part_offsets`]: where a part's layer faces and location lines lie from the wall's
//!   reference line: its own type's layers laid out with the stack's alignment line on the line,
//!   on the wall's side ([`crate::Assembly::offsets`]), then moved across by its offset.
//! - [`Stack::to_text`] and [`Stack::from_text`]: the one spelling, kept in a type's system block
//!   under [`STACK_OWNER`]; [`new_stacked_type`], [`with_stack`], [`stack_of`] and
//!   [`is_stacked_type`] as a wall type's are in [`crate::wall_type`].
//!
//! Promises: as the rest of the crate, every length exact in construct-params' unit, nothing
//! rounded, no float; the same stack gives the same bytes; reading refuses anything writing would
//! not give; nothing panics. Nothing here builds a shape: construct-regen builds each part as a
//! layered wall standing in its band. Nothing here is interim.

use crate::assembly::Assembly;
use crate::error::WallError;
use crate::length;
use crate::offsets::{LocationLine, Offsets};
use crate::wall_type::{FLIPPED, LOCATION_LINE, fixed_id};
use construct_categories::{CategoryTable, WALLS};
use construct_params::Length;
use construct_types::{ElementType, Parameters, SystemData};
use kit_core::Id;
use serde::{Deserialize, Serialize};

/// The owner tag of a stacked wall type's system block.
pub const STACK_OWNER: &str = "stack";

/// The version of the stacked type's text this crate writes. We may stop writing an old version;
/// we never stop reading it.
pub const STACK_VERSION: u32 = 1;

/// The most parts a stack holds.
pub const MOST_PARTS: usize = 16;

/// The most the fixed parts of a stack may add up to: 1 km.
pub const MOST_FIXED: Length = Length::from_mm(1_000_000);

/// The word a part's height is stored as when it takes the rest.
const REST: &str = "rest";

/// How tall a part of a stack is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartHeight {
    /// This high, whatever the wall's height.
    Fixed(Length),
    /// What the wall's height leaves once the fixed parts have theirs: one part of every stack.
    Rest,
}

/// One part of a stack: which wall type it is, how tall, and how far across it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackPart {
    /// The wall type whose layers it has, by its permanent ID.
    pub wall_type: Id,
    /// Its height.
    pub height: PartHeight,
    /// How far its alignment line stands from the wall's reference line, positive toward the
    /// exterior.
    pub offset: Length,
}

/// Where a part stands in a wall: its base above the wall's base, and its height. The bands of a
/// wall ([`Stack::bands`]) add up to its height exactly, each standing on the one below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    /// From the wall's base to the part's.
    pub base: Length,
    /// The part's height.
    pub height: Length,
}

/// A checked stack: every [`Stack`] passes every check [`Stack::new`] makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    parts: Vec<StackPart>,
    align: LocationLine,
    /// The index of the rest part.
    rest: usize,
    /// The fixed parts' heights, added.
    fixed: Length,
}

impl Stack {
    /// A stack of `parts` from the base up, every part laid with its `align` line on the wall's
    /// reference line.
    ///
    /// # Errors
    /// [`WallError::TooFewParts`], [`WallError::TooManyParts`], [`WallError::NoRestPart`],
    /// [`WallError::TwoRestParts`], [`WallError::PartNotAboveZero`], [`WallError::StackTooTall`]
    /// and [`WallError::PartOffsetTooFar`], as the module header says.
    pub fn new(parts: Vec<StackPart>, align: LocationLine) -> Result<Self, WallError> {
        let count = parts.len();
        if count < 2 {
            return Err(WallError::TooFewParts { parts: count });
        }
        if count > MOST_PARTS {
            return Err(WallError::TooManyParts { parts: count });
        }
        let mut rest = None;
        let mut fixed = length::ZERO;
        // MOST_TOTAL is 10 m, so its negation is a length.
        let far = length::negated(crate::MOST_TOTAL).unwrap_or(length::ZERO);
        for (at, part) in parts.iter().enumerate() {
            match part.height {
                PartHeight::Rest => match rest {
                    Some(first) => return Err(WallError::TwoRestParts { first, second: at }),
                    None => rest = Some(at),
                },
                PartHeight::Fixed(height) => {
                    if height <= length::ZERO {
                        return Err(WallError::PartNotAboveZero { part: at });
                    }
                    fixed = length::sum(fixed, height)
                        .filter(|sum| *sum <= MOST_FIXED)
                        .ok_or(WallError::StackTooTall { part: at })?;
                }
            }
            if part.offset > crate::MOST_TOTAL || part.offset < far {
                return Err(WallError::PartOffsetTooFar { part: at });
            }
        }
        let rest = rest.ok_or(WallError::NoRestPart)?;
        Ok(Self {
            parts,
            align,
            rest,
            fixed,
        })
    }

    /// Its parts, from the base up.
    #[must_use]
    pub fn parts(&self) -> &[StackPart] {
        &self.parts
    }

    /// The location line every part lays on the wall's reference line.
    #[must_use]
    pub fn align(&self) -> LocationLine {
        self.align
    }

    /// The index of the part that takes the rest, from the base up.
    #[must_use]
    pub fn rest(&self) -> usize {
        self.rest
    }

    /// The fixed parts' heights, added: a wall of this stack must be taller.
    #[must_use]
    pub fn fixed(&self) -> Length {
        self.fixed
    }

    /// Where each part stands in a wall `height` tall, from the base up: the fixed parts their
    /// heights, the rest part what they leave, each standing on the one below.
    ///
    /// # Errors
    /// [`WallError::StackTooLow`] for a wall no taller than the fixed parts, whose rest part would
    /// have no height.
    pub fn bands(&self, height: Length) -> Result<Vec<Band>, WallError> {
        let too_low = || WallError::StackTooLow {
            height,
            fixed: self.fixed,
        };
        let rest = length::difference(height, self.fixed)
            .filter(|rest| *rest > length::ZERO)
            .ok_or_else(too_low)?;
        let mut base = length::ZERO;
        let mut bands = Vec::with_capacity(self.parts.len());
        for part in &self.parts {
            let height = match part.height {
                PartHeight::Fixed(height) => height,
                PartHeight::Rest => rest,
            };
            bands.push(Band { base, height });
            // Never refused: every base is at most the wall's height, a length.
            base = length::sum(base, height).ok_or_else(too_low)?;
        }
        Ok(bands)
    }

    /// Where the layer faces and location lines of part `part`, of layers `assembly` (its wall
    /// type's), lie from the wall's reference line: the assembly laid out with the stack's
    /// alignment line on the line, on the wall's side (`flipped` puts the exterior on the other
    /// side and so negates every offset), then moved across by the part's offset.
    ///
    /// # Errors
    /// [`WallError::NoSuchPart`] for a part the stack does not have; [`WallError::HalfNotExact`]
    /// for an alignment on a centreline the unit cannot hold for this assembly.
    pub fn part_offsets(
        &self,
        part: usize,
        assembly: &Assembly,
        flipped: bool,
    ) -> Result<Offsets, WallError> {
        let count = self.parts.len();
        let offset = self
            .parts
            .get(part)
            .ok_or(WallError::NoSuchPart { part, parts: count })?
            .offset;
        let laid = assembly.offsets(self.align, flipped)?;
        let by = if flipped {
            length::negated(offset)
        } else {
            Some(offset)
        }
        .ok_or(WallError::PartOffsetTooFar { part })?;
        laid.moved(by).ok_or(WallError::PartOffsetTooFar { part })
    }

    /// Its text: compact JSON with the fields in a fixed order, so the same stack always gives the
    /// same bytes.
    ///
    /// # Errors
    /// [`WallError::Malformed`] only if the JSON writer fails, which it does not for this data.
    pub fn to_text(&self) -> Result<String, WallError> {
        let stored = Stored {
            version: STACK_VERSION,
            align: self.align.key().to_owned(),
            parts: self
                .parts
                .iter()
                .map(|part| StoredPart {
                    wall_type: part.wall_type.as_str().to_owned(),
                    height: match part.height {
                        PartHeight::Fixed(height) => length::write(height),
                        PartHeight::Rest => REST.to_owned(),
                    },
                    offset: length::write(part.offset),
                })
                .collect(),
        };
        serde_json::to_string(&stored).map_err(|error| WallError::Malformed(error.to_string()))
    }

    /// Reads the text [`Stack::to_text`] writes. Anything else is refused, never repaired: other
    /// spacing or field order, a field missing or added, a version this crate does not know, an
    /// alignment that is no location line, a type that is no ID, a height or offset that is not a
    /// stored length (or `rest`), or parts [`Stack::new`] refuses.
    ///
    /// # Errors
    /// [`WallError::Malformed`] for text that is not this form in its one spelling; any refusal
    /// of [`Stack::new`] for a form that is well spelt but not a valid stack.
    pub fn from_text(text: &str) -> Result<Self, WallError> {
        let bad = |why: String| WallError::Malformed(why);
        let stored: Stored = serde_json::from_str(text).map_err(|e| bad(e.to_string()))?;
        if stored.version != STACK_VERSION {
            return Err(bad(format!(
                "stack version {} is not one this crate reads",
                stored.version
            )));
        }
        let align = LocationLine::from_key(&stored.align)
            .ok_or_else(|| bad(format!("{:?} is not a location line", stored.align)))?;
        let mut parts = Vec::with_capacity(stored.parts.len());
        for (at, part) in stored.parts.into_iter().enumerate() {
            let wall_type = Id::parse(&part.wall_type).map_err(|_| {
                bad(format!(
                    "part {at}'s type {:?} is not an id",
                    part.wall_type
                ))
            })?;
            let height = if part.height == REST {
                PartHeight::Rest
            } else {
                PartHeight::Fixed(length::read(&part.height).ok_or_else(|| {
                    bad(format!(
                        "part {at}'s height {:?} is neither a stored length nor {REST:?}",
                        part.height
                    ))
                })?)
            };
            let offset = length::read(&part.offset).ok_or_else(|| {
                bad(format!(
                    "part {at}'s offset {:?} is not a stored length",
                    part.offset
                ))
            })?;
            parts.push(StackPart {
                wall_type,
                height,
                offset,
            });
        }
        let stack = Self::new(parts, align)?;
        if stack.to_text()? != text {
            return Err(bad("the text is not in its one spelling".to_owned()));
        }
        Ok(stack)
    }
}

/// The text, field for field, in the order it is written.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    version: u32,
    align: String,
    parts: Vec<StoredPart>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredPart {
    #[serde(rename = "type")]
    wall_type: String,
    /// construct-params' stored spelling of a length, or `rest`.
    height: String,
    offset: String,
}

/// A new stacked wall type: of the walls category, with the two wall instance parameters (its
/// walls hold them as every wall does; a stacked wall reads only [`FLIPPED`], its type's
/// alignment being the line it is drawn on) and `stack` in its system block. `params` must hold
/// the wall parameters ([`crate::add_parameters`]).
///
/// # Errors
/// [`WallError::Type`] for a name or parameter construct-types refuses.
pub fn new_stacked_type(
    id: Id,
    name: &str,
    stack: &Stack,
    params: &Parameters,
    categories: &CategoryTable,
) -> Result<ElementType, WallError> {
    let mut ty = ElementType::new(id, name, WALLS, categories)?;
    ty.add_parameter(params, &fixed_id(LOCATION_LINE)?)?;
    ty.add_parameter(params, &fixed_id(FLIPPED)?)?;
    with_stack(ty, stack)
}

/// The same wall type with `stack` as its parts: how an edit's result is kept.
///
/// # Errors
/// [`WallError::NotAWallType`] if `ty` is not of the walls category.
pub fn with_stack(ty: ElementType, stack: &Stack) -> Result<ElementType, WallError> {
    if ty.category() != WALLS {
        return Err(WallError::NotAWallType {
            category: ty.category(),
        });
    }
    let block = SystemData::new(STACK_OWNER, &stack.to_text()?)?;
    Ok(ty.with_system(block))
}

/// Whether `ty` is a stacked wall type: of the walls category, its system block owned by
/// [`STACK_OWNER`].
#[must_use]
pub fn is_stacked_type(ty: &ElementType) -> bool {
    ty.category() == WALLS
        && ty
            .system()
            .is_some_and(|block| block.owner() == STACK_OWNER)
}

/// A stacked wall type's parts, read from its system block.
///
/// # Errors
/// [`WallError::NotAWallType`] if `ty` is not of the walls category; [`WallError::Malformed`] if
/// it has no stack block or its text is not in its one spelling; any refusal of [`Stack::new`].
pub fn stack_of(ty: &ElementType) -> Result<Stack, WallError> {
    if ty.category() != WALLS {
        return Err(WallError::NotAWallType {
            category: ty.category(),
        });
    }
    match ty.system() {
        Some(block) if block.owner() == STACK_OWNER => Stack::from_text(block.data()),
        _ => Err(WallError::Malformed(format!(
            "a stacked wall type carries a {STACK_OWNER:?} system block"
        ))),
    }
}
