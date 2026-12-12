//! Every refusal this crate makes, as a value the caller reads. A refusal changes nothing. One
//! about a wall names it by its element's permanent ID. [`RoomError::code`] is the word a build
//! failure is filed under (construct-model's `GeometryError` code), so a page, a script or an AI
//! can tell refusals apart without reading the words.
//!
//! A room that is not enclosed, or that shares its loop with an earlier room, is not refused: it
//! is an outcome ([`crate::Outcome`]), and the record stays.

use kit_core::Id;
use std::fmt;

/// How a ceiling over a room slopes, for the words of [`RoomError::SlopedCeiling`] and
/// [`RoomError::UnreadableCeiling`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sloping {
    /// Its top's shape is edited by points and split lines (piece A121).
    Edited,
    /// It slopes by a slope arrow (piece A172).
    Arrow,
}

impl Sloping {
    /// What the ceiling has, in the words of a refusal.
    #[must_use]
    pub const fn has(self) -> &'static str {
        match self {
            Self::Edited => "has its shape edited",
            Self::Arrow => "slopes by a slope arrow",
        }
    }

    /// What makes it flat again, in the words of a refusal.
    #[must_use]
    pub const fn undo(self) -> &'static str {
        match self {
            Self::Edited => "reset the ceiling's shape",
            Self::Arrow => "take the ceiling's slope arrow off",
        }
    }
}

/// Why a room could not be found, measured or written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomError {
    /// The room's point is inside a wall's outline, or on it.
    PointInWall {
        /// The wall.
        wall: Id,
    },
    /// The room's point is on a separation line or an area boundary line.
    PointOnLine {
        /// The line.
        line: Id,
    },
    /// A line whose two ends are one point.
    ZeroLine,
    /// A thing that is not what it was taken for in a slab's surface: a plane through points on
    /// one straight line, or no points at all.
    NoPlane,
    /// A curved wall is on the room's level. Until the kernel's exact arcs reach the walls, a
    /// room is never found from a chord standing in for an arc.
    CurvedWall {
        /// The wall.
        wall: Id,
    },
    /// A sloped upper limit (a roof, a sloped ceiling): refused until the kernel can bound a
    /// room's volume by a sloped plane.
    SlopedLimit,
    /// A ceiling that bounds the room has its shape edited (piece A121) or a slope arrow (piece
    /// A172), so its underside is not flat: a room is capped by a flat ceiling only, so it is
    /// refused by name until the kernel can bound a room's volume by it.
    SlopedCeiling {
        /// The ceiling's name.
        ceiling: String,
        /// How it slopes.
        by: Sloping,
    },
    /// A ceiling that bounds the room has its shape edited (piece A121) or a slope arrow (piece
    /// A172) and something it needs to say how far down it reaches did not read (its place, its
    /// type's layers), so the room is refused rather than built uncapped under a ceiling that
    /// could not be read.
    UnreadableCeiling {
        /// The ceiling's name.
        ceiling: String,
        /// How it slopes.
        by: Sloping,
        /// What did not read, in words.
        what: String,
    },
    /// A wall's outline has fewer than three corners, or no area.
    NoOutline {
        /// The wall.
        wall: Id,
    },
    /// The room's upper limit is at or below its base.
    NoHeight,
    /// A coordinate, a sum or a product is beyond the kernel's grid or the length type.
    TooBig,
    /// A record or recipe that is not a room's.
    NotARoom(String),
    /// A room's recipe or record that is not as the format says, in words.
    Malformed(String),
    /// The search's own loops did not close. It does not happen; it is a value, not a crash.
    Inconsistent,
}

impl RoomError {
    /// The word a build failure is filed under.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::PointInWall { .. } => "PointInWall",
            Self::PointOnLine { .. } => "PointOnLine",
            Self::ZeroLine => "ZeroLine",
            Self::NoPlane => "NoPlane",
            Self::CurvedWall { .. } => "CurvedWall",
            Self::SlopedLimit => "SlopedLimit",
            Self::SlopedCeiling { .. } => "SlopedCeiling",
            Self::UnreadableCeiling { .. } => "UnreadableCeiling",
            Self::NoOutline { .. } => "NoOutline",
            Self::NoHeight => "NoHeight",
            Self::TooBig => "TooBig",
            Self::NotARoom(_) => "NotARoom",
            Self::Malformed(_) => "BadRoom",
            Self::Inconsistent => "Inconsistent",
        }
    }
}

impl fmt::Display for RoomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PointInWall { wall } => write!(
                f,
                "The room's point is in wall {wall}: place it in the open space the room is."
            ),
            Self::PointOnLine { line } => write!(
                f,
                "The point is on line {line}: place it on one side of the line, in the space it is."
            ),
            Self::ZeroLine => f.write_str("A line needs two different ends."),
            Self::NoPlane => f.write_str("A floor's top is not a plane the room can be cut by."),
            Self::CurvedWall { wall } => write!(
                f,
                "Wall {wall} is curved, and a room is not found from curved walls yet: the kernel's exact arcs come first."
            ),
            Self::SlopedLimit => f.write_str(
                "A sloped upper limit is not taken yet: give the room a level above or a height.",
            ),
            Self::SlopedCeiling { ceiling, by } => write!(
                f,
                "Ceiling {ceiling} over the room {}, so its underside is not flat, and a room is not capped by a sloped ceiling yet: {}, or set the ceiling not to bound rooms.",
                by.has(),
                by.undo()
            ),
            Self::UnreadableCeiling { ceiling, by, what } => write!(
                f,
                "Ceiling {ceiling} over the room {}, and {what} could not be read, so how far down it reaches is not known and the room is not built under it: put right what did not read, or set the ceiling not to bound rooms.",
                by.has()
            ),
            Self::NoOutline { wall } => {
                write!(f, "Wall {wall} has no outline in plan with an area.")
            }
            Self::NoHeight => f.write_str("The room's upper limit is at or below its base."),
            Self::TooBig => f.write_str("A length is beyond the kernel's grid."),
            Self::NotARoom(why) => write!(f, "Not a room: {why}."),
            Self::Malformed(why) => write!(f, "The room's record is not as written: {why}."),
            Self::Inconsistent => {
                f.write_str("The room's loops did not close; this is a fault in the search.")
            }
        }
    }
}

impl std::error::Error for RoomError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ceiling_sloped_by_an_arrow_is_named_as_one_and_how_to_flatten_it() {
        let arrow = RoomError::SlopedCeiling {
            ceiling: "C-1".to_owned(),
            by: Sloping::Arrow,
        };
        assert_eq!(arrow.code(), "SlopedCeiling");
        assert_eq!(
            arrow.to_string(),
            "Ceiling C-1 over the room slopes by a slope arrow, so its underside is not flat, and a room is not capped by a sloped ceiling yet: take the ceiling's slope arrow off, or set the ceiling not to bound rooms."
        );
        let edited = RoomError::SlopedCeiling {
            ceiling: "C-1".to_owned(),
            by: Sloping::Edited,
        };
        assert_eq!(
            edited.to_string(),
            "Ceiling C-1 over the room has its shape edited, so its underside is not flat, and a room is not capped by a sloped ceiling yet: reset the ceiling's shape, or set the ceiling not to bound rooms."
        );
        let unread = RoomError::UnreadableCeiling {
            ceiling: "C-1".to_owned(),
            by: Sloping::Arrow,
            what: "its height".to_owned(),
        };
        assert_eq!(unread.code(), "UnreadableCeiling");
        assert!(unread.to_string().starts_with(
            "Ceiling C-1 over the room slopes by a slope arrow, and its height could not be read"
        ));
    }
}
