//! Every refusal this crate makes, as a value the caller reads. A refusal changes nothing.

use construct_params::Length;
use kit_core::Id;
use std::fmt;

/// Why a profile, its stored text, its record or a recipe's profiles were refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileError {
    /// A stored text, a record or a recipe argument is not in its one spelling.
    Malformed(String),
    /// A size that must be above the model's tolerance is not.
    TooSmall {
        /// What it is, in words.
        what: String,
        /// Its value.
        value: Length,
        /// The least it may be.
        least: Length,
    },
    /// A size or a coordinate larger than this crate takes.
    TooLarge {
        /// What it is, in words.
        what: String,
        /// Its value.
        value: Length,
        /// The most it may be.
        most: Length,
    },
    /// A size the profile halves whose half falls between two grid steps.
    OddSteps {
        /// What it is, in words.
        what: String,
        /// Its value.
        value: Length,
    },
    /// A part of a profile that does not fit inside another (a flange as deep as its section, a
    /// wall as thick as half its box), in words.
    DoesNotFit(String),
    /// A person's own outline that is not a closed outline this crate takes, in words.
    BadOutline(String),
    /// A shape's word no kind of profile has.
    UnknownShape(String),
    /// Sizes that are not a shape's own (one missing, added or out of order, or holding the wrong
    /// thing), in words.
    WrongSizes(String),
    /// A profile a document does not hold.
    Missing(Id),
    /// A sum or a product beyond what a length holds.
    OutOfRange,
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(why) => write!(f, "not a profile in its one spelling: {why}"),
            Self::TooSmall { what, value, least } => {
                write!(f, "the {what} is {value}: it must be at least {least}")
            }
            Self::TooLarge { what, value, most } => {
                write!(f, "the {what} is {value}: it may be at most {most}")
            }
            Self::OddSteps { what, value } => write!(
                f,
                "the {what} is {value}, whose half falls between two steps of the length grid, \
                 so the profile cannot be centred on it"
            ),
            Self::DoesNotFit(why) => write!(f, "the profile's parts do not fit: {why}"),
            Self::BadOutline(why) => write!(f, "the outline is not one closed outline: {why}"),
            Self::UnknownShape(word) => write!(
                f,
                "{word:?} is not a profile shape; the shapes are {}",
                crate::kinds::words().collect::<Vec<_>>().join(", ")
            ),
            Self::WrongSizes(why) => write!(f, "the sizes are not the shape's: {why}"),
            Self::Missing(id) => write!(f, "the profile {id} is not in this document"),
            Self::OutOfRange => write!(f, "a length is beyond what a profile holds"),
        }
    }
}

impl std::error::Error for ProfileError {}
