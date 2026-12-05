//! Every refusal this crate makes, as a value the caller reads. A refusal changes nothing. Each
//! has a short code (what a failed build calls it) and its words (what a person is told).

use construct_categories::CategoryId;
use construct_grids::GridError;
use construct_levels::LevelError;
use construct_materials::MaterialError;
use construct_params::Length;
use construct_profiles::ProfileError;
use construct_types::TypeError;
use kit_core::Id;
use std::fmt;

/// Why a beam type, a beam, a stored text or a reading was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BeamError {
    /// A beam's ends are at one point in plan: it would run nowhere across.
    NoRun,
    /// A beam is longer than the longest a beam is.
    TooLong {
        /// Its length, rounded to the step.
        length: Length,
    },
    /// A beam rises or falls more steeply than the steepest a beam is.
    TooSteep,
    /// A beam at an angle to the grid's axes in plan, of a section with more than two places
    /// across: its section would not be flat once each corner is rounded to the grid step.
    NotFlat {
        /// The section's kind, as construct-profiles words it.
        shape: String,
    },
    /// A beam cut back at its ends, where they meet columns or other beams, until nothing is left.
    CutToNothing {
        /// What its start meets, by ID.
        start: Vec<Id>,
        /// What its end meets, by ID.
        end: Vec<Id>,
    },
    /// The type is not of the beams category.
    NotABeamType {
        /// Its category.
        category: CategoryId,
    },
    /// A beam type of the beams category with no beam block.
    NoBeamSection {
        /// The type's ID.
        ty: Id,
    },
    /// A record or recipe that is not a beam's; the text says why.
    NotABeam(String),
    /// The two grid lines an end stands on do not cross.
    NoCrossing {
        /// The first grid's ID.
        first: Id,
        /// The second grid's ID.
        second: Id,
    },
    /// The two grid lines cross fewer times than the end's crossing number asks for.
    NoSuchCrossing {
        /// The first grid's ID.
        first: Id,
        /// The second grid's ID.
        second: Id,
        /// The crossing the end stands on, counted from 0.
        wanted: usize,
        /// How many crossings there are.
        found: usize,
    },
    /// A sum or a product does not fit a length, an area or a volume.
    OutOfRange,
    /// The section, refused by construct-profiles (a size, or a profile the document lacks).
    Profile(ProfileError),
    /// A material ID that is not a kit ID, or the library's refusal.
    Material(MaterialError),
    /// Refused by construct-types.
    Type(TypeError),
    /// Refused by construct-levels.
    Level(LevelError),
    /// Refused by construct-grids.
    Grid(GridError),
    /// A stored text or value is not one this crate writes; the text says why.
    Malformed(String),
}

impl BeamError {
    /// The short code a failed build is called by.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoRun => "NoRun",
            Self::TooLong { .. } | Self::TooSteep => "BadSize",
            Self::NotFlat { .. } => "NotFlat",
            Self::CutToNothing { .. } => "CutToNothing",
            Self::NotABeamType { .. } | Self::NoBeamSection { .. } | Self::Type(_) => "BadBeamType",
            Self::NotABeam(_) | Self::Malformed(_) => "NotABeam",
            Self::NoCrossing { .. } | Self::NoSuchCrossing { .. } | Self::Grid(_) => "BadGrid",
            Self::OutOfRange => "TooBig",
            Self::Profile(_) => "BadProfile",
            Self::Material(_) => "BadMaterial",
            Self::Level(_) => "BadLevel",
        }
    }
}

impl From<ProfileError> for BeamError {
    fn from(error: ProfileError) -> Self {
        Self::Profile(error)
    }
}

impl From<TypeError> for BeamError {
    fn from(error: TypeError) -> Self {
        Self::Type(error)
    }
}

impl From<MaterialError> for BeamError {
    fn from(error: MaterialError) -> Self {
        Self::Material(error)
    }
}

impl From<LevelError> for BeamError {
    fn from(error: LevelError) -> Self {
        Self::Level(error)
    }
}

impl From<GridError> for BeamError {
    fn from(error: GridError) -> Self {
        Self::Grid(error)
    }
}

/// IDs as a person reads a list of them: `C-1 and C-2`, `nothing` for none.
fn listed(ids: &[Id]) -> String {
    match ids {
        [] => "nothing".to_owned(),
        [one] => one.to_string(),
        [rest @ .., last] => format!(
            "{} and {last}",
            rest.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

impl fmt::Display for BeamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRun => write!(
                f,
                "the beam's ends are at one point in plan: a beam runs across, and an upright \
                 member is a column"
            ),
            Self::TooLong { length } => write!(
                f,
                "the beam is {length} long, and a beam is at most {}",
                crate::MOST_LENGTH
            ),
            Self::TooSteep => write!(
                f,
                "the beam is steeper than 60 degrees: a member that steep is a brace, not a beam"
            ),
            Self::NotFlat { shape } => write!(
                f,
                "a beam made from a {shape} profile runs along the grid's x or y axis in plan for \
                 now: at another angle its section would not be flat once each corner is rounded \
                 to the grid step (a rectangle runs at any angle)"
            ),
            Self::CutToNothing { start, end } => write!(
                f,
                "the beam is cut back where its start meets {} and where its end meets {} until \
                 nothing is left of it",
                listed(start),
                listed(end)
            ),
            Self::NotABeamType { category } => write!(
                f,
                "a beam type is of the beams category, and this one is of category {}",
                category.0
            ),
            Self::NoBeamSection { ty } => write!(f, "the type {ty} has no beam section"),
            Self::NotABeam(why) => write!(f, "not a beam: {why}"),
            Self::NoCrossing { first, second } => write!(
                f,
                "grids {first} and {second} do not cross, so a beam cannot end where they do"
            ),
            Self::NoSuchCrossing {
                first,
                second,
                wanted,
                found,
            } => write!(
                f,
                "grids {first} and {second} cross {found} times, and the beam ends on crossing {wanted}"
            ),
            Self::OutOfRange => write!(f, "a size, length or sum is past what a length holds"),
            Self::Profile(e) => write!(f, "{e}"),
            Self::Material(e) => write!(f, "{e}"),
            Self::Type(e) => write!(f, "{e}"),
            Self::Level(e) => write!(f, "{e}"),
            Self::Grid(e) => write!(f, "{e}"),
            Self::Malformed(why) => {
                write!(f, "a stored value is not as this crate writes it: {why}")
            }
        }
    }
}

impl std::error::Error for BeamError {}
