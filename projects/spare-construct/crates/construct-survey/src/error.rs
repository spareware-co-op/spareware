//! Every refusal of a survey file, in words a person can act on.
//!
//! A refusal is about the whole file; a line that cannot be read is not a refusal but a
//! [`crate::Skipped`] line, kept with its number and why.

use std::fmt;

/// Why a survey file, or the choices made for it, cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SurveyError {
    /// The file holds nothing.
    Empty,
    /// The file is not columns of values.
    NotColumns,
    /// The file is marked UTF-16 and is not whole UTF-16.
    Utf16,
    /// Two of east, north and elevation are one column.
    SameColumn,
    /// The file is not well-formed XML at a line.
    Xml {
        /// The line, from 1.
        line: usize,
        /// Why, in the XML reader's words.
        why: String,
    },
    /// The file's first element is not `LandXML`.
    NotLandXml {
        /// The element it starts with.
        first: String,
    },
    /// A `LandXML` file with points before any unit.
    NoUnits {
        /// The line of the first point.
        line: usize,
    },
    /// A `LandXML` unit this does not read.
    Unit {
        /// The line naming it.
        line: usize,
        /// The unit as written.
        name: String,
    },
    /// A group the person kept that the survey does not have.
    NoGroup {
        /// The group's name.
        name: String,
    },
    /// No point to make ground from.
    NoPoints,
    /// The points are not a site's, in construct-site's words.
    Site {
        /// Why, in construct-site's words.
        why: String,
    },
}

impl fmt::Display for SurveyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "the file is empty"),
            Self::NotColumns => write!(
                f,
                "the file is not columns of values separated by commas, tabs, semicolons or spaces, \
                 three or more to a line"
            ),
            Self::Utf16 => write!(
                f,
                "the file starts as UTF-16 text but is not whole UTF-16 text"
            ),
            Self::SameColumn => write!(
                f,
                "east, north and elevation must be three different columns"
            ),
            Self::Xml { line, why } => {
                write!(f, "the file is not well-formed XML at line {line}: {why}")
            }
            Self::NotLandXml { first } => {
                write!(
                    f,
                    "the file is not LandXML: it starts with the element {first}"
                )
            }
            Self::NoUnits { line } => write!(
                f,
                "the LandXML file has a point at line {line} before it names its units"
            ),
            Self::Unit { line, name } => write!(
                f,
                "the LandXML unit \"{name}\" at line {line} is not one this reads: millimeter, \
                 centimeter, meter, kilometer, inch, foot or USSurveyFoot"
            ),
            Self::NoGroup { name } => write!(f, "the survey has no group \"{name}\""),
            Self::NoPoints => write!(
                f,
                "the file holds no point with an east, a north and an elevation"
            ),
            Self::Site { why } => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for SurveyError {}
