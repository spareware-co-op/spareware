//! Why a snap's question cannot be answered, as values the caller reads.

use std::fmt;

/// Why an item, a tracking line, a question or a set of increments was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnapError {
    /// A coordinate, or a circle's centre plus or minus its radius, past the kernel's limit
    /// (construct-grids' `LIMIT`, 171.8 km from the origin); or a line's direction larger than
    /// [`crate::MOST_DIRECTION`].
    OutOfRange,
    /// A segment whose two points are one, or a tracking line with no direction.
    ZeroLength,
    /// A circle's or an arc's radius not above zero.
    NoRadius,
    /// An arc's end further than [`crate::TOLERANCE`] from its circle, or at its centre.
    OffCircle,
    /// An arc whose two ends lie in one direction from its centre: it would be empty or a whole
    /// turn.
    EmptyArc,
    /// A reach, or a length increment to step along curves by, not above zero or past the kernel's
    /// limit; a size of a screen pixel not above zero.
    NoReach,
    /// A kind of snap that is not one of those the question is put to, by the name given.
    UnknownKind(String),
    /// A kind of snap that cannot be added: its id, keys, name or glyph are not as
    /// [`crate::Kind`] says, or another kind has its id, keys or rank; the words say which.
    BadKind(String),
    /// An item paused on that is not in the scene, by the place given.
    NoItem(usize),
    /// JSON that is not a question, or a shape in it that is not one; the words say why.
    BadQuestion(String),
    /// Increments that are empty, not above zero, not in rising order, or an angle that is not a
    /// whole part of a turn; the words say which.
    Increments(&'static str),
}

impl SnapError {
    /// A short stable code for the page: the variant's name.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::OutOfRange => "OutOfRange",
            Self::ZeroLength => "ZeroLength",
            Self::NoRadius => "NoRadius",
            Self::OffCircle => "OffCircle",
            Self::EmptyArc => "EmptyArc",
            Self::NoReach => "NoReach",
            Self::UnknownKind(_) => "UnknownKind",
            Self::BadKind(_) => "BadKind",
            Self::NoItem(_) => "NoItem",
            Self::BadQuestion(_) => "BadQuestion",
            Self::Increments(_) => "Increments",
        }
    }
}

impl fmt::Display for SnapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfRange => f.write_str("a point is further from the origin than 171.8 km"),
            Self::ZeroLength => f.write_str("a line's two points are one point"),
            Self::NoRadius => f.write_str("a circle's radius is not above zero"),
            Self::OffCircle => f.write_str(
                "an arc's end is not on its circle (within 0.01 mm) or is at its centre",
            ),
            Self::EmptyArc => f.write_str("an arc's two ends lie in one direction from its centre"),
            Self::NoReach => {
                f.write_str("the reach or the size of a pixel is not above zero, or too far")
            }
            Self::UnknownKind(name) => write!(f, "there is no snap called {name:?}"),
            Self::BadKind(words) => write!(f, "the snap cannot be added: {words}"),
            Self::NoItem(place) => write!(f, "there is no item {place} in the view"),
            Self::BadQuestion(words) => write!(f, "the question cannot be read: {words}"),
            Self::Increments(words) => write!(f, "the increments are not usable: {words}"),
        }
    }
}

impl std::error::Error for SnapError {}
