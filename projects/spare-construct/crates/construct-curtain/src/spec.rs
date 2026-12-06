//! What a curtain wall type says, as data: its grid in each direction ([`Layout`]), the panel each
//! cell holds unless a wall swaps it ([`Panel`]), the mullions on its interior grid lines and on
//! each of its four borders ([`Mullions`], each a [`Profile`]), and which mullion runs through
//! where two cross ([`Crossing`]). Every value here has passed its checks, so a type's layout can be made for any
//! wall it is drawn as.
//!
//! The frame every size is given in: along the wall from its start, across it (positive toward
//! its exterior, the right hand walking from its start to its end, as a wall's), and up from its
//! base. A mullion's `width` is its size along the face it stands on (along the wall for a
//! vertical mullion, up the wall for a horizontal one), its `depth` its size across the wall, and
//! its `offset` where its middle lies across, from the wall's line. A panel's `thickness` is
//! across, centred on its `offset`.

use crate::error::CurtainError;
use crate::grid::{Direction, Layout};
use crate::length::{self, ZERO};
use construct_families::{ContentId, Key};
use construct_materials::MaterialId;
use construct_params::{Angle, Length};
use construct_profiles::{Profile as Section, ProfileError};
use kit_core::Id;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

/// The largest a mullion's width or depth, a panel's thickness or an offset across may be: 2 m.
pub const MOST_SIZE: Length = Length::from_mm(2_000);

/// Checks a size that stands centred: above zero, at most [`MOST_SIZE`], halving on the grid.
fn centred(what: &str, value: Length) -> Result<(), CurtainError> {
    if value <= ZERO {
        return Err(CurtainError::NotPositive {
            what: what.to_owned(),
            value,
        });
    }
    if value > MOST_SIZE {
        return Err(CurtainError::TooLarge {
            what: what.to_owned(),
            value,
            most: MOST_SIZE,
        });
    }
    if length::half(value).is_none() {
        return Err(CurtainError::OddSteps {
            what: what.to_owned(),
            value,
        });
    }
    Ok(())
}

/// Checks an offset across: at most [`MOST_SIZE`] either way.
fn across(what: &str, value: Length) -> Result<(), CurtainError> {
    let size = if value < ZERO {
        length::negated(value).ok_or(CurtainError::OutOfRange)?
    } else {
        value
    };
    if size > MOST_SIZE {
        return Err(CurtainError::TooLarge {
            what: what.to_owned(),
            value,
            most: MOST_SIZE,
        });
    }
    Ok(())
}

/// From `offset - size / 2` to `offset + size / 2`: where a centred size lies across.
fn span(offset: Length, size: Length) -> Result<[Length; 2], CurtainError> {
    let half = length::half(size).ok_or(CurtainError::OutOfRange)?;
    Ok([
        length::difference(offset, half).ok_or(CurtainError::OutOfRange)?,
        length::sum(offset, half).ok_or(CurtainError::OutOfRange)?,
    ])
}

/// A mullion's cross-section: its width along the face it stands on and its depth across the
/// wall, its middle `offset` across from the wall's line, and its material. A rectangle, or made
/// from one of the document's profiles (construct-profiles, job 14.1c): then its width and depth
/// are that profile's box, known once the profile is read in ([`Profile::read_in`]), and its
/// solid is that profile's outline about the box's middle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    width: Length,
    depth: Length,
    offset: Length,
    material: MaterialId,
    made_from: Option<MadeFrom>,
}

/// The document's profile a mullion profile is made from, and the profile once it is read in.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MadeFrom {
    id: Id,
    section: Option<Section>,
}

impl Profile {
    /// A rectangular profile.
    ///
    /// # Errors
    /// [`CurtainError::NotPositive`], [`CurtainError::TooLarge`] or [`CurtainError::OddSteps`] for
    /// a width or a depth at or below 0, above [`MOST_SIZE`] or not halving on the grid;
    /// [`CurtainError::TooLarge`] for an offset beyond [`MOST_SIZE`] either way.
    pub fn rectangle(
        width: Length,
        depth: Length,
        offset: Length,
        material: MaterialId,
    ) -> Result<Profile, CurtainError> {
        centred("mullion width", width)?;
        centred("mullion depth", depth)?;
        across("mullion offset", offset)?;
        Ok(Profile {
            width,
            depth,
            offset,
            material,
            made_from: None,
        })
    }

    /// A profile made from the document's profile `id`, its box's middle `offset` across from the
    /// wall's line, of `material`. Its width and depth are known once the profile is read in
    /// ([`Profile::read_in`]); a curtain wall is not laid out before.
    ///
    /// # Errors
    /// [`CurtainError::TooLarge`] for an offset beyond [`MOST_SIZE`] either way.
    pub fn made_from(
        id: Id,
        offset: Length,
        material: MaterialId,
    ) -> Result<Profile, CurtainError> {
        across("mullion offset", offset)?;
        Ok(Profile {
            width: ZERO,
            depth: ZERO,
            offset,
            material,
            made_from: Some(MadeFrom { id, section: None }),
        })
    }

    /// The same profile with the document's profile it is made from read in as `section`: its
    /// width and depth that profile's box. A rectangle is returned as it is.
    ///
    /// # Errors
    /// [`CurtainError::NotPositive`], [`CurtainError::TooLarge`] or [`CurtainError::OddSteps`] for
    /// a box a rectangle's width or depth could not be (construct-profiles keeps every box within
    /// these).
    pub fn read_in(&self, section: Section) -> Result<Profile, CurtainError> {
        let Some(made_from) = &self.made_from else {
            return Ok(self.clone());
        };
        centred("mullion width", section.width())?;
        centred("mullion depth", section.depth())?;
        Ok(Profile {
            width: section.width(),
            depth: section.depth(),
            offset: self.offset,
            material: self.material.clone(),
            made_from: Some(MadeFrom {
                id: made_from.id.clone(),
                section: Some(section),
            }),
        })
    }

    /// The document's profile it is made from; none for a rectangle.
    #[must_use]
    pub fn profile_id(&self) -> Option<&Id> {
        self.made_from.as_ref().map(|m| &m.id)
    }

    /// The document's profile it is made from, once read in; none for a rectangle or before.
    #[must_use]
    pub fn section(&self) -> Option<&Section> {
        self.made_from.as_ref().and_then(|m| m.section.as_ref())
    }

    /// Its width, along the face it stands on.
    #[must_use]
    pub fn width(&self) -> Length {
        self.width
    }

    /// Its depth, across the wall.
    #[must_use]
    pub fn depth(&self) -> Length {
        self.depth
    }

    /// Where its middle lies across, from the wall's line toward its exterior.
    #[must_use]
    pub fn offset(&self) -> Length {
        self.offset
    }

    /// Its material.
    #[must_use]
    pub fn material(&self) -> &MaterialId {
        &self.material
    }

    /// Where it lies across: from its inner face to its outer face.
    ///
    /// # Errors
    /// [`CurtainError::OutOfRange`] never, for a checked profile.
    pub fn across(&self) -> Result<[Length; 2], CurtainError> {
        span(self.offset, self.depth)
    }
}

/// A panel that fills its cell: a glazed or solid slab, its thickness centred on its offset
/// across, of its material.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Infill {
    thickness: Length,
    offset: Length,
    material: MaterialId,
}

impl Infill {
    /// A slab of `thickness`, its middle `offset` across, of `material`.
    ///
    /// # Errors
    /// As [`Profile::rectangle`], for the thickness and the offset.
    pub fn new(
        thickness: Length,
        offset: Length,
        material: MaterialId,
    ) -> Result<Infill, CurtainError> {
        centred("panel thickness", thickness)?;
        across("panel offset", offset)?;
        Ok(Infill {
            thickness,
            offset,
            material,
        })
    }

    /// Its thickness, across the wall.
    #[must_use]
    pub fn thickness(&self) -> Length {
        self.thickness
    }

    /// Where its middle lies across.
    #[must_use]
    pub fn offset(&self) -> Length {
        self.offset
    }

    /// Its material.
    #[must_use]
    pub fn material(&self) -> &MaterialId {
        &self.material
    }

    /// Where it lies across: from its inner face to its outer face.
    ///
    /// # Errors
    /// [`CurtainError::OutOfRange`] never, for a checked slab.
    pub fn across(&self) -> Result<[Length; 2], CurtainError> {
        span(self.offset, self.thickness)
    }
}

/// A door from the family library standing in a cell: the family recipe version by its content
/// id and one of its types by its key. The door is sized to its panel (its family's `width` and
/// `height` parameters set to the panel's), stands on the panel's foot at its middle, and is
/// centred across on the wall's line, as a door hosted in a wall is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoorPanel {
    family: ContentId,
    ty: Key,
}

impl DoorPanel {
    /// A door panel of the family `family` (a content id, `sha256:...`) and its type `ty`.
    ///
    /// # Errors
    /// [`CurtainError::BadDoor`] for a family that is not a content id or a type that is not a
    /// key.
    pub fn new(family: &str, ty: &str) -> Result<DoorPanel, CurtainError> {
        let family = ContentId::parse(family).ok_or_else(|| {
            CurtainError::BadDoor(format!(
                "{family:?} is not a family recipe's content id (sha256:...)"
            ))
        })?;
        let ty = Key::parse(ty)
            .ok_or_else(|| CurtainError::BadDoor(format!("{ty:?} is not a type's key")))?;
        Ok(DoorPanel { family, ty })
    }

    /// The family recipe version.
    #[must_use]
    pub fn family(&self) -> &ContentId {
        &self.family
    }

    /// The type, by its key in the family recipe.
    #[must_use]
    pub fn ty(&self) -> &Key {
        &self.ty
    }
}

/// What a cell holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Panel {
    /// Glass.
    Glazed(Infill),
    /// An opaque slab.
    Solid(Infill),
    /// Nothing: an open cell between its mullions.
    Empty,
    /// A door of the family library.
    Door(DoorPanel),
}

/// A panel's kind, as a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelKind {
    /// Glass.
    Glazed,
    /// An opaque slab.
    Solid,
    /// Nothing.
    Empty,
    /// A door.
    Door,
}

impl PanelKind {
    /// Its stored and typed word.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            PanelKind::Glazed => "glazed",
            PanelKind::Solid => "solid",
            PanelKind::Empty => "empty",
            PanelKind::Door => "door",
        }
    }
}

impl Panel {
    /// Its kind.
    #[must_use]
    pub fn kind(&self) -> PanelKind {
        match self {
            Panel::Glazed(_) => PanelKind::Glazed,
            Panel::Solid(_) => PanelKind::Solid,
            Panel::Empty => PanelKind::Empty,
            Panel::Door(_) => PanelKind::Door,
        }
    }

    /// Its slab, a glazed or solid panel's.
    #[must_use]
    pub fn infill(&self) -> Option<&Infill> {
        match self {
            Panel::Glazed(infill) | Panel::Solid(infill) => Some(infill),
            Panel::Empty | Panel::Door(_) => None,
        }
    }
}

/// Which mullion runs through where a vertical and a horizontal mullion cross; the other stops at
/// its faces. Where the one that runs through has no mullion at a crossing, the other runs
/// through there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Crossing {
    /// The vertical mullions run through.
    Vertical,
    /// The horizontal mullions run through.
    Horizontal,
}

impl Crossing {
    /// The direction that runs through.
    #[must_use]
    pub fn direction(self) -> Direction {
        match self {
            Crossing::Vertical => Direction::Vertical,
            Crossing::Horizontal => Direction::Horizontal,
        }
    }
}

/// The mullions of a type: one profile, or none, on its interior lines each way and on each of its
/// four borders. Seen from outside, a curtain wall's start is its left end and its end its right
/// (its exterior is on the right walking from its start to its end); on a face, its start is its
/// low end along the line it rises from ([`crate::face`]).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Mullions {
    /// On the interior vertical grid lines.
    pub interior_vertical: Option<Profile>,
    /// On the interior horizontal grid lines.
    pub interior_horizontal: Option<Profile>,
    /// On the vertical border at the wall's start: its left end, seen from outside.
    pub border_start: Option<Profile>,
    /// On the vertical border at the wall's end: its right end, seen from outside.
    pub border_end: Option<Profile>,
    /// On the horizontal border at the wall's base: its foot.
    pub border_foot: Option<Profile>,
    /// On the horizontal border at the wall's top: its head.
    pub border_head: Option<Profile>,
}

/// Which of a type's mullion lines a mullion stands on: its interior lines each way, or one of its
/// four borders. A refusal names it, and the corner rule asks it ([`Slot::takes_corner`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// The interior vertical grid lines.
    InteriorVertical,
    /// The interior horizontal grid lines.
    InteriorHorizontal,
    /// The vertical border at the wall's start: its left end, seen from outside.
    BorderStart,
    /// The vertical border at the wall's end: its right end, seen from outside.
    BorderEnd,
    /// The horizontal border at the wall's base.
    BorderFoot,
    /// The horizontal border at the wall's top.
    BorderHead,
}

impl Slot {
    /// Every slot, in the order a type's text writes them.
    pub const ALL: [Slot; 6] = [
        Slot::InteriorVertical,
        Slot::InteriorHorizontal,
        Slot::BorderStart,
        Slot::BorderEnd,
        Slot::BorderFoot,
        Slot::BorderHead,
    ];

    /// The slot of the interior lines of `direction`.
    #[must_use]
    pub fn interior(direction: Direction) -> Slot {
        match direction {
            Direction::Vertical => Slot::InteriorVertical,
            Direction::Horizontal => Slot::InteriorHorizontal,
        }
    }

    /// The slot of the border of `direction` first along the other way (the wall's start, or its
    /// base) or, `last`, the one last along it (its end, or its top).
    #[must_use]
    pub fn border(direction: Direction, last: bool) -> Slot {
        match (direction, last) {
            (Direction::Vertical, false) => Slot::BorderStart,
            (Direction::Vertical, true) => Slot::BorderEnd,
            (Direction::Horizontal, false) => Slot::BorderFoot,
            (Direction::Horizontal, true) => Slot::BorderHead,
        }
    }

    /// The way its lines run.
    #[must_use]
    pub fn direction(self) -> Direction {
        match self {
            Slot::InteriorVertical | Slot::BorderStart | Slot::BorderEnd => Direction::Vertical,
            Slot::InteriorHorizontal | Slot::BorderFoot | Slot::BorderHead => Direction::Horizontal,
        }
    }

    /// Whether it is one of the four borders.
    #[must_use]
    pub fn is_border(self) -> bool {
        !matches!(self, Slot::InteriorVertical | Slot::InteriorHorizontal)
    }

    /// Whether a corner profile may stand on it: only on the vertical borders, at the wall's start
    /// or its end, where a curtain wall ends.
    #[must_use]
    pub fn takes_corner(self) -> bool {
        matches!(self, Slot::BorderStart | Slot::BorderEnd)
    }
}

impl fmt::Display for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Slot::InteriorVertical => "interior vertical",
            Slot::InteriorHorizontal => "interior horizontal",
            Slot::BorderStart => "start border",
            Slot::BorderEnd => "end border",
            Slot::BorderFoot => "foot border",
            Slot::BorderHead => "head border",
        })
    }
}

impl Mullions {
    /// Mullions with `ends` at both of its ends and `foot_and_head` at its foot and its head, as a
    /// type whose borders are alike each way has them.
    #[must_use]
    pub fn paired(
        interior_vertical: Option<Profile>,
        interior_horizontal: Option<Profile>,
        ends: Option<Profile>,
        foot_and_head: Option<Profile>,
    ) -> Mullions {
        Mullions {
            interior_vertical,
            interior_horizontal,
            ..Mullions::default()
        }
        .with_ends(ends)
        .with_foot_and_head(foot_and_head)
    }

    /// The same mullions with `profile` at both ends, its start and its end.
    #[must_use]
    pub fn with_ends(self, profile: Option<Profile>) -> Mullions {
        Mullions {
            border_start: profile.clone(),
            border_end: profile,
            ..self
        }
    }

    /// The same mullions with `profile` at its foot and its head.
    #[must_use]
    pub fn with_foot_and_head(self, profile: Option<Profile>) -> Mullions {
        Mullions {
            border_foot: profile.clone(),
            border_head: profile,
            ..self
        }
    }

    /// Mullions with each slot's profile as `each` gives it, in [`Slot::ALL`]'s order.
    ///
    /// # Errors
    /// The first refusal of `each`.
    pub fn try_from_slots<E>(
        mut each: impl FnMut(Slot) -> Result<Option<Profile>, E>,
    ) -> Result<Mullions, E> {
        Ok(Mullions {
            interior_vertical: each(Slot::InteriorVertical)?,
            interior_horizontal: each(Slot::InteriorHorizontal)?,
            border_start: each(Slot::BorderStart)?,
            border_end: each(Slot::BorderEnd)?,
            border_foot: each(Slot::BorderFoot)?,
            border_head: each(Slot::BorderHead)?,
        })
    }

    /// The profile on `slot`, or none.
    #[must_use]
    pub fn get(&self, slot: Slot) -> Option<&Profile> {
        match slot {
            Slot::InteriorVertical => self.interior_vertical.as_ref(),
            Slot::InteriorHorizontal => self.interior_horizontal.as_ref(),
            Slot::BorderStart => self.border_start.as_ref(),
            Slot::BorderEnd => self.border_end.as_ref(),
            Slot::BorderFoot => self.border_foot.as_ref(),
            Slot::BorderHead => self.border_head.as_ref(),
        }
    }

    /// Whether its two ends are alike and its foot and its head are: then a type's text names each
    /// pair once, as every type did before its borders could differ (`crate::stored`).
    #[must_use]
    pub fn is_paired(&self) -> bool {
        self.border_start == self.border_end && self.border_foot == self.border_head
    }

    /// Each slot's profile, in [`Slot::ALL`]'s order.
    fn each(&self) -> [Option<&Profile>; 6] {
        Slot::ALL.map(|slot| self.get(slot))
    }
}

/// `profile`, on `slot`, with the document's profile `id` it is made from read in as `section`: a
/// corner profile stands only where [`Slot::takes_corner`].
fn in_slot(
    profile: &Profile,
    slot: Slot,
    id: &Id,
    section: Section,
) -> Result<Profile, CurtainError> {
    if section.is_corner() && !slot.takes_corner() {
        return Err(CurtainError::CornerNotAtEnd {
            id: id.clone(),
            mullion: slot,
        });
    }
    profile.read_in(section)
}

/// The most a face's grid may be turned either way: under a right angle, 90 degrees in the
/// kernel's angle units (a grid turned a right angle is the same grid with its directions
/// swapped).
pub const MOST_TURN: Angle = Angle::from_units(90 * Angle::UNITS_PER_DEGREE);

/// A curtain wall type's grid and parts, every one checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurtainSpec {
    vertical: Layout,
    horizontal: Layout,
    panel: Panel,
    mullions: Mullions,
    crossing: Crossing,
    turn: Angle,
}

impl CurtainSpec {
    /// A type's grid and parts.
    ///
    /// # Errors
    /// [`Layout::check`]'s refusals for either layout.
    pub fn new(
        vertical: Layout,
        horizontal: Layout,
        panel: Panel,
        mullions: Mullions,
        crossing: Crossing,
    ) -> Result<CurtainSpec, CurtainError> {
        vertical.check(Direction::Vertical)?;
        horizontal.check(Direction::Horizontal)?;
        Ok(CurtainSpec {
            vertical,
            horizontal,
            panel,
            mullions,
            crossing,
            turn: Angle::from_units(0),
        })
    }

    /// The same grid and parts with the grid turned by `turn` in the face it is laid on,
    /// anticlockwise seen from the face's outer side (sloped glazing and curtain systems on faces,
    /// CON-A4-F6-P2): its vertical lines then run `turn` off the face's up, its horizontal lines
    /// `turn` off its along. A curtain wall's grid runs along and up it and is never turned
    /// ([`crate::Curtain::new`] refuses one).
    ///
    /// # Errors
    /// [`CurtainError::BadTurn`] for a turn of a right angle or more either way ([`MOST_TURN`]).
    pub fn with_turn(self, turn: Angle) -> Result<CurtainSpec, CurtainError> {
        let size = turn
            .units()
            .checked_abs()
            .ok_or(CurtainError::BadTurn(turn))?;
        if size >= MOST_TURN.units() {
            return Err(CurtainError::BadTurn(turn));
        }
        Ok(CurtainSpec { turn, ..self })
    }

    /// How far its grid is turned in a face; none for a type that is not turned.
    #[must_use]
    pub fn turn(&self) -> Angle {
        self.turn
    }

    /// Whether its grid is turned in a face.
    #[must_use]
    pub fn is_turned(&self) -> bool {
        self.turn.units() != 0
    }

    /// The same grid and parts with `mullions` in place of its own.
    #[must_use]
    pub fn with_mullions(self, mullions: Mullions) -> CurtainSpec {
        CurtainSpec { mullions, ..self }
    }

    /// The layout of its lines of `direction`.
    #[must_use]
    pub fn layout(&self, direction: Direction) -> Layout {
        match direction {
            Direction::Vertical => self.vertical,
            Direction::Horizontal => self.horizontal,
        }
    }

    /// The panel each cell holds unless a wall swaps it.
    #[must_use]
    pub fn panel(&self) -> &Panel {
        &self.panel
    }

    /// Its mullions.
    #[must_use]
    pub fn mullions(&self) -> &Mullions {
        &self.mullions
    }

    /// Which mullion runs through where two cross.
    #[must_use]
    pub fn crossing(&self) -> Crossing {
        self.crossing
    }

    /// The document's profiles its mullions are made from, each once, in order.
    #[must_use]
    pub fn profiles_named(&self) -> BTreeSet<Id> {
        self.mullions
            .each()
            .into_iter()
            .flatten()
            .filter_map(Profile::profile_id)
            .cloned()
            .collect()
    }

    /// The first of the document's profiles its mullions are made from that is not read in.
    #[must_use]
    pub fn unread(&self) -> Option<&Id> {
        self.mullions
            .each()
            .into_iter()
            .flatten()
            .find(|p| p.profile_id().is_some() && p.section().is_none())
            .and_then(Profile::profile_id)
    }

    /// The same grid and parts with each profile its mullions are made from read in, as `find`
    /// gives it ([`Profile::read_in`]). A corner profile stands only on a vertical border, at the
    /// wall's start or its end, where a curtain wall ends.
    ///
    /// # Errors
    /// [`CurtainError::Profile`] for a profile `find` refuses (one the document does not hold, or
    /// whose text does not read), naming it; [`CurtainError::CornerNotAtEnd`] for a corner profile
    /// on any other mullion; [`Profile::read_in`]'s refusals.
    pub fn read_in(
        &self,
        find: impl Fn(&Id) -> Result<Section, ProfileError>,
    ) -> Result<CurtainSpec, CurtainError> {
        let read = |slot: Slot| {
            self.mullions
                .get(slot)
                .map(|p| {
                    let Some(id) = p.profile_id() else {
                        return Ok(p.clone());
                    };
                    let section = find(id).map_err(|why| CurtainError::Profile {
                        id: id.clone(),
                        why,
                    })?;
                    in_slot(p, slot, id, section)
                })
                .transpose()
        };
        let mullions = Mullions::try_from_slots(read)?;
        Ok(self.clone().with_mullions(mullions))
    }

    /// Whether the document's profile `id` may become `section` where these mullions are made
    /// from it, as [`CurtainSpec::read_in`] would read it in there; the other profiles are not
    /// read. For a change to a profile, asked of every type made from it.
    ///
    /// # Errors
    /// [`CurtainError::CornerNotAtEnd`] for a corner profile on a mullion other than a vertical
    /// border; [`Profile::read_in`]'s refusals.
    pub fn takes(&self, id: &Id, section: &Section) -> Result<(), CurtainError> {
        for slot in Slot::ALL {
            if let Some(p) = self
                .mullions
                .get(slot)
                .filter(|p| p.profile_id() == Some(id))
            {
                in_slot(p, slot, id, section.clone())?;
            }
        }
        Ok(())
    }

    /// Whether a curtain wall of this type may stand on the line from `start` to `end`, its
    /// profiles read in: a horizontal mullion made from a profile that does not fill its box is
    /// swept along the line, and its outline stands on the kernel's grid only on a line along x or
    /// y. Asked by every command that puts a curtain wall on a line, or changes the type or the
    /// profiles of one, so the builders never meet it.
    ///
    /// # Errors
    /// [`CurtainError::ProfileAtAngle`] naming the profile, for a line along neither axis.
    pub fn stands_on(&self, start: [Length; 2], end: [Length; 2]) -> Result<(), CurtainError> {
        let ([x0, y0], [x1, y1]) = (start, end);
        if x0 == x1 || y0 == y1 {
            return Ok(());
        }
        for slot in Slot::ALL {
            let Some(p) = self.mullions.get(slot) else {
                continue;
            };
            let swept = slot.direction() == Direction::Horizontal
                && p.section().is_some_and(|section| !section.is_rectangle());
            if let (true, Some(id)) = (swept, p.profile_id()) {
                return Err(CurtainError::ProfileAtAngle(id.clone()));
            }
        }
        Ok(())
    }
}
