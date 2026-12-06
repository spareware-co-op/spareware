//! Every refusal this crate makes, as a value the caller reads. A refusal changes nothing. A
//! refusal about a grid line names its direction and where it stands (a vertical line by its
//! distance along the wall from its start, a horizontal one by its height above the wall's base);
//! one about a panel names the corner its cell starts at.

use crate::corner::End;
use crate::grid::Direction;
use crate::layout::Piece;
use crate::spec::Slot;
use construct_categories::CategoryId;
use construct_params::{Angle, Length};
use construct_profiles::ProfileError;
use construct_types::TypeError;
use kit_core::Id;
use std::fmt;

/// Why a curtain wall type, a curtain wall, an edit or a stored text was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CurtainError {
    /// A stored text or a recipe argument is not in its one spelling, or an ID does not read.
    Malformed(String),
    /// construct-types refused the type.
    Type(TypeError),
    /// The type is not of the curtain walls category.
    NotACurtainType {
        /// Its category.
        category: CategoryId,
    },
    /// The type has no curtain wall block.
    NoCurtainBlock {
        /// The type.
        ty: Id,
    },
    /// The element is not a curtain wall.
    NotACurtainWall(String),
    /// A size that must be above zero is not.
    NotPositive {
        /// What it is, in words.
        what: String,
        /// Its value.
        value: Length,
    },
    /// A size is larger than this crate takes.
    TooLarge {
        /// What it is, in words.
        what: String,
        /// Its value.
        value: Length,
        /// The most it may be.
        most: Length,
    },
    /// A size whose half the grid cannot hold, so it cannot stand centred on its line.
    OddSteps {
        /// What it is, in words.
        what: String,
        /// Its value.
        value: Length,
    },
    /// A fixed count of panels of none, or of more than [`crate::MOST_COUNT`].
    BadCount {
        /// The direction its lines run.
        direction: Direction,
        /// The count.
        count: u32,
    },
    /// A layout gives more lines than [`crate::MOST_LINES`] in one direction, or a curtain wall
    /// more cells than [`crate::MOST_CELLS`].
    TooMany {
        /// What there would be too many of, in words.
        what: String,
        /// How many there would be.
        count: u64,
        /// The most there may be.
        most: u64,
    },
    /// Equal divisions narrower than the model's tolerance.
    TooFine {
        /// The direction its lines run.
        direction: Direction,
        /// How many divisions.
        count: i64,
    },
    /// A grid line at or past a border, or nearer one than the model's tolerance.
    LineOutside {
        /// The direction it runs.
        direction: Direction,
        /// Where it was asked for.
        at: Length,
    },
    /// A grid line where one already is, or nearer one than the model's tolerance.
    LineTaken {
        /// The direction it runs.
        direction: Direction,
        /// Where it was asked for.
        at: Length,
        /// The line already there.
        near: Length,
    },
    /// No grid line of that direction stands there.
    NoSuchLine {
        /// The direction.
        direction: Direction,
        /// Where it was looked for.
        at: Length,
    },
    /// The line has no segment that starts at that crossing.
    NoSuchSegment {
        /// The line's direction.
        direction: Direction,
        /// The line.
        at: Length,
        /// The crossing the segment was to start at.
        from: Length,
    },
    /// The segment is already left out.
    AlreadyOmitted {
        /// The line's direction.
        direction: Direction,
        /// The line.
        at: Length,
        /// The crossing it starts at.
        from: Length,
    },
    /// The segment is not left out, so it cannot be put back.
    NotOmitted {
        /// The line's direction.
        direction: Direction,
        /// The line.
        at: Length,
        /// The crossing it starts at.
        from: Length,
    },
    /// No panel's cell starts at that corner.
    NoSuchPanel {
        /// The corner: along, then up.
        at: [Length; 2],
    },
    /// Leaving segments out would make a panel that is not a rectangle of cells.
    PanelNotRectangle {
        /// The corner its first cell starts at.
        at: [Length; 2],
    },
    /// A panel between its mullions has no width or no height.
    NoRoomForPanel {
        /// The corner its cell starts at.
        at: [Length; 2],
    },
    /// A mullion between the mullions that cross it has no length.
    NoRoomForMullion {
        /// Its line's direction.
        direction: Direction,
        /// Its line.
        at: Length,
        /// The crossing its segment starts at.
        from: Length,
    },
    /// Two mullions side by side whose material overlaps (job 14.1c): their profiles' outlines,
    /// not only their boxes, reach into each other.
    MullionsOverlap {
        /// Their lines' direction.
        direction: Direction,
        /// Their lines, the one nearer the wall's start or base first.
        at: [Length; 2],
    },
    /// A corner member whose material overlaps a mullion beside it ([`crate::corner`]).
    CornerOverlaps {
        /// The other curtain wall at the corner.
        with: Id,
        /// This wall's end at the corner.
        end: End,
        /// The vertical grid line of the mullion it overlaps.
        at: Length,
    },
    /// A corner member that does not close its corner ([`crate::corner`]): narrower along the
    /// owner than the other wall's band is deep, so it leaves the corner open at the sill and head.
    CornerOpen {
        /// The other curtain wall at the corner.
        with: Id,
        /// This wall's end at the corner.
        end: End,
        /// Whether this wall owns the corner (its type's border mullion is the member).
        owner: bool,
        /// The member's width.
        width: Length,
        /// The member's depth: how deep each wall's band is at the corner.
        depth: Length,
    },
    /// A panel or a mullion between a corner member and the vertical grid line nearest it that
    /// has no room there ([`crate::corner`]): the refusal, said at the corner.
    AtCorner {
        /// The other curtain wall at the corner.
        with: Id,
        /// This wall's end at the corner.
        end: End,
        /// The vertical grid line on the part's other side.
        line: Length,
        /// The refusal.
        why: Box<CurtainError>,
    },
    /// A part of this wall and a part of the other curtain wall at a corner that share some room
    /// ([`crate::corner`]): one reaching across the corner into the other wall's parts, as a sill
    /// or head deeper than the corner member can.
    MeetsAtCorner {
        /// The other curtain wall at the corner.
        with: Id,
        /// This wall's end at the corner.
        end: End,
        /// This wall's part.
        part: Piece,
        /// The other wall's part.
        other: Piece,
    },
    /// A door panel's middle falls between two grid steps.
    DoorOffGrid {
        /// The corner its cell starts at.
        at: [Length; 2],
    },
    /// A door panel's family or type text does not read.
    BadDoor(String),
    /// A grid turned a right angle or more either way.
    BadTurn(Angle),
    /// A curtain wall of a type whose grid is turned: a curtain wall's grid runs along and up it.
    TurnedOnWall(Angle),
    /// A sloped glazing type or a curtain system type of a category it cannot be.
    NotAFaceType {
        /// Its category.
        category: CategoryId,
    },
    /// A face that is not one this crate lays a grid on, in words.
    BadFace(String),
    /// A face whose frame runs off the plan's axes: not laid out yet.
    FaceOffAxis,
    /// A door panel on a face: a door stands upright in a curtain wall only.
    DoorOnFace,
    /// The border mullions of a face leave no room inside it.
    NoRoomOnFace {
        /// The face, by name.
        face: String,
    },
    /// A sum or a product beyond what a length holds.
    OutOfRange,
    /// A mullion profile made from one of the document's profiles that construct-profiles refuses
    /// (job 14.1c): the profile, and why.
    Profile {
        /// The profile, by id.
        id: Id,
        /// construct-profiles' refusal.
        why: ProfileError,
    },
    /// A curtain wall laid out before the profiles its mullions are made from were read in.
    ProfileNotRead(Id),
    /// A corner profile on a mullion that does not end a curtain wall: only the vertical border
    /// mullions take one.
    CornerNotAtEnd {
        /// The profile, by id.
        id: Id,
        /// The mullion slot it is on.
        mullion: Slot,
    },
    /// A mullion profile made from one of the document's profiles on a face's grid (sloped glazing
    /// or a face's curtain system): a face's mullions are rectangles for now.
    ProfileOnFace(Id),
    /// A horizontal mullion of a profile other than a rectangle in a curtain wall that runs off
    /// the plan's x and y axes: its outline would not be one rounding from exact there.
    ProfileAtAngle(Id),
}

impl From<TypeError> for CurtainError {
    fn from(error: TypeError) -> Self {
        Self::Type(error)
    }
}

/// An angle in degrees for a sentence, to six decimal places (a turn is typed in whole degrees or
/// their decimals, so these are its own figures).
fn degrees(turn: Angle) -> String {
    let units = i128::from(turn.units());
    let per = i128::from(Angle::UNITS_PER_DEGREE);
    let sign = if units < 0 { "-" } else { "" };
    let size = units.unsigned_abs();
    let per = per.unsigned_abs();
    let whole = size.checked_div(per).unwrap_or(0);
    let millionths = size
        .checked_rem(per)
        .and_then(|rest| rest.checked_mul(1_000_000))
        .and_then(|rest| rest.checked_div(per))
        .unwrap_or(0);
    if millionths == 0 {
        format!("{sign}{whole}")
    } else {
        let digits = format!("{millionths:06}");
        format!("{sign}{whole}.{}", digits.trim_end_matches('0'))
    }
}

/// The words for a corner.
fn corner([along, up]: &[Length; 2]) -> String {
    format!("{along} along and {up} up")
}

impl fmt::Display for CurtainError {
    #[allow(
        clippy::too_many_lines,
        reason = "one sentence for each refusal, in the order they are declared"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(why) => write!(f, "not a curtain wall in its one spelling: {why}"),
            Self::Type(error) => write!(f, "{error}"),
            Self::NotACurtainType { category } => write!(
                f,
                "a curtain wall type is of the curtain walls category, not category {}",
                category.0
            ),
            Self::NoCurtainBlock { ty } => {
                write!(f, "type {ty} holds no curtain wall grid and parts")
            }
            Self::NotACurtainWall(what) => write!(f, "{what} is not a curtain wall"),
            Self::NotPositive { what, value } => {
                write!(f, "the {what} is {value}: it must be above 0")
            }
            Self::TooLarge { what, value, most } => {
                write!(f, "the {what} is {value}: it may be at most {most}")
            }
            Self::OddSteps { what, value } => write!(
                f,
                "the {what} is {value}, whose half falls between two steps of the length grid, \
                 so it cannot stand centred"
            ),
            Self::BadCount { direction, count } => write!(
                f,
                "a {direction} grid of {count} panels: a fixed count is from 1 to {}",
                crate::MOST_COUNT
            ),
            Self::TooMany { what, count, most } => {
                write!(f, "{count} {what}: a curtain wall holds at most {most}")
            }
            Self::TooFine { direction, count } => write!(
                f,
                "{count} equal {direction} divisions would be narrower than the model's tolerance"
            ),
            Self::LineOutside { direction, at } => write!(
                f,
                "a {direction} grid line at {at} is not inside the curtain wall: it stands more \
                 than 0.01 mm inside its borders"
            ),
            Self::LineTaken {
                direction,
                at,
                near,
            } => write!(
                f,
                "a {direction} grid line at {at} would be within 0.01 mm of the one at {near}"
            ),
            Self::NoSuchLine { direction, at } => {
                write!(f, "there is no {direction} grid line at {at}")
            }
            Self::NoSuchSegment {
                direction,
                at,
                from,
            } => write!(
                f,
                "the {direction} grid line at {at} has no segment starting at {from}"
            ),
            Self::AlreadyOmitted {
                direction,
                at,
                from,
            } => write!(
                f,
                "the segment of the {direction} grid line at {at} from {from} is already left out"
            ),
            Self::NotOmitted {
                direction,
                at,
                from,
            } => write!(
                f,
                "the segment of the {direction} grid line at {at} from {from} is not left out"
            ),
            Self::NoSuchPanel { at } => {
                write!(f, "no panel's cell starts at {}", corner(at))
            }
            Self::PanelNotRectangle { at } => write!(
                f,
                "the panel at {} would not be a rectangle of cells: every panel is one; leave \
                 out the segments that make it one, or keep this one",
                corner(at)
            ),
            Self::NoRoomForPanel { at } => write!(
                f,
                "the panel at {} has no room between its mullions",
                corner(at)
            ),
            Self::NoRoomForMullion {
                direction,
                at,
                from,
            } => write!(
                f,
                "the mullion on the {direction} grid line at {at} from {from} has no room \
                 between the mullions that cross it"
            ),
            Self::MullionsOverlap {
                direction,
                at: [first, second],
            } => write!(
                f,
                "the mullions on the {direction} grid lines at {first} and {second} overlap: \
                 their profiles leave no room between them"
            ),
            Self::CornerOverlaps { with, end, at } => write!(
                f,
                "at its {end}, where it meets {with} at a corner, the corner member overlaps the \
                 mullion on the vertical grid line at {at}: their profiles leave no room between \
                 them"
            ),
            Self::CornerOpen {
                with,
                end,
                owner,
                width,
                depth,
            } => {
                let ty = if *owner {
                    "its type".to_owned()
                } else {
                    format!("the type of {with}, which owns the corner,")
                };
                write!(
                    f,
                    "at its {end}, where it meets {with} at a corner, the corner member is {width} \
                     wide and {depth} deep: it does not reach both walls' outer faces and leaves \
                     the corner open at the sill and head, so {ty} needs a corner mullion at \
                     least as deep as both bands ({depth} each way)"
                )
            }
            Self::AtCorner {
                with,
                end,
                line,
                why,
            } => write!(
                f,
                "at its {end}, where it meets {with} at a corner, between the corner member and \
                 the vertical grid line at {line}: {why}"
            ),
            Self::MeetsAtCorner {
                with,
                end,
                part,
                other,
            } => write!(
                f,
                "at its {end}, where it meets {with} at a corner, its {part} overlaps {with}'s \
                 {other}: the two walls' parts reach into each other across the corner"
            ),
            Self::DoorOffGrid { at } => write!(
                f,
                "the door panel at {} has its middle between two steps of the length grid",
                corner(at)
            ),
            Self::BadDoor(why) => write!(f, "a door panel: {why}"),
            Self::BadTurn(turn) => write!(
                f,
                "a grid turned {} degrees: a face's grid turns less than a right angle either way",
                degrees(*turn)
            ),
            Self::TurnedOnWall(turn) => write!(
                f,
                "its type's grid is turned {} degrees: a curtain wall's grid runs along and up \
                 it, and a turned grid is for sloped glazing and curtain systems on faces",
                degrees(*turn)
            ),
            Self::NotAFaceType { category } => write!(
                f,
                "a sloped glazing type is of the roofs category, not category {}",
                category.0
            ),
            Self::BadFace(why) => write!(f, "a face a curtain grid is laid on: {why}"),
            Self::FaceOffAxis => write!(
                f,
                "a sloped face whose eaves run off the plan's x and y axes takes no curtain grid \
                 yet: its points are not each one rounding from exact values there"
            ),
            Self::DoorOnFace => write!(
                f,
                "a door panel stands upright in a curtain wall: sloped glazing and a face's \
                 curtain system take glazed, solid and empty panels"
            ),
            Self::NoRoomOnFace { face } => write!(
                f,
                "the border mullions of face {face} leave no room inside it"
            ),
            Self::OutOfRange => write!(f, "a length is beyond what a curtain wall holds"),
            Self::Profile { id, why } => write!(f, "the mullion profile {id}: {why}"),
            Self::ProfileNotRead(id) => write!(
                f,
                "the mullion profile {id} is not read in: a curtain wall is laid out with the \
                 document's profiles its type names"
            ),
            Self::CornerNotAtEnd { id, mullion } => write!(
                f,
                "the profile {id} is a corner profile: it stands where a curtain wall ends, on its \
                 start border or its end border mullions, not on its {mullion} mullions"
            ),
            Self::ProfileOnFace(id) => write!(
                f,
                "the mullion profile {id}: sloped glazing and a face's curtain system take \
                 rectangular mullions for now, not one of the document's profiles"
            ),
            Self::ProfileAtAngle(id) => write!(
                f,
                "the horizontal mullions of profile {id} run along a curtain wall that runs off \
                 the plan's x and y axes: there only a rectangle is laid out for now"
            ),
        }
    }
}

impl std::error::Error for CurtainError {}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, reason = "test code")]
mod tests {
    use super::*;

    /// A turn reads in degrees: whole, to six decimals without trailing zeros, either way.
    #[test]
    fn a_turn_reads_in_degrees() {
        let units = |u: i64| Angle::from_units(u);
        let per = Angle::UNITS_PER_DEGREE;
        assert_eq!(degrees(units(30 * per)), "30");
        assert_eq!(degrees(units(-30 * per)), "-30");
        assert_eq!(degrees(units(0)), "0");
        assert_eq!(degrees(units(30 * per + per / 2)), "30.5");
        assert_eq!(degrees(units(-(per / 4))), "-0.25");
        assert_eq!(degrees(units(12 * per + 9)), "12.000001");
        assert_eq!(
            CurtainError::BadTurn(units(90 * per)).to_string(),
            "a grid turned 90 degrees: a face's grid turns less than a right angle either way"
        );
        assert_eq!(
            CurtainError::TurnedOnWall(units(-15 * per)).to_string(),
            "its type's grid is turned -15 degrees: a curtain wall's grid runs along and up it, \
             and a turned grid is for sloped glazing and curtain systems on faces"
        );
        assert_eq!(
            CurtainError::NoRoomOnFace {
                face: "o1".to_owned()
            }
            .to_string(),
            "the border mullions of face o1 leave no room inside it"
        );
        assert_eq!(
            CurtainError::DoorOnFace.to_string(),
            "a door panel stands upright in a curtain wall: sloped glazing and a face's curtain \
             system take glazed, solid and empty panels"
        );
        assert_eq!(
            CurtainError::NotAFaceType {
                category: construct_categories::CURTAIN_WALLS
            }
            .to_string(),
            "a sloped glazing type is of the roofs category, not category 200"
        );
        assert_eq!(
            CurtainError::BadFace("x".to_owned()).to_string(),
            "a face a curtain grid is laid on: x"
        );
    }
}
