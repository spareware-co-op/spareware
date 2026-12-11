//! Every refusal, as a value the caller can read. Its words are what a person sees.

use kit_core::Id;
use std::fmt;

/// Why a saved selection or its stored record was refused. A refusal changes nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionError {
    /// A saved selection needs a name with something in it besides spaces.
    EmptyName,
    /// A new saved selection holds at least one element.
    NoMembers,
    /// The document already has a saved selection of this name (names are compared exactly).
    NameTaken(String),
    /// A saved selection already has this ID.
    DuplicateSet(Id),
    /// No saved selection has this ID.
    UnknownSet(Id),
    /// A record that is not a saved selection as written.
    Malformed(String),
}

impl fmt::Display for SelectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => write!(f, "A saved selection needs a name."),
            Self::NoMembers => write!(f, "A saved selection needs at least one element."),
            Self::NameTaken(name) => {
                write!(
                    f,
                    "There is already a saved selection named {name:?} in this model."
                )
            }
            Self::DuplicateSet(id) => write!(f, "There is already a saved selection {id}."),
            Self::UnknownSet(id) => write!(f, "There is no saved selection {id} in this model."),
            Self::Malformed(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for SelectionError {}
