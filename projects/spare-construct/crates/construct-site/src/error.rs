//! Why a site, its points or its stored text were refused: every refusal a value the caller can
//! read, and words a person can act on ([`SiteError`]'s `Display`), which construct-api hands back
//! beside the tool that asked.

use kit_core::Id;
use std::fmt;

/// Why a site was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SiteError {
    /// Stored text or a recipe that is not in its one spelling; the words say what is wrong.
    Malformed(String),
    /// A record that is not a site's.
    NotASite(String),
    /// Two points share one ID.
    IdTwice {
        /// The ID.
        id: Id,
    },
    /// Two points stand at one place in plan.
    PointsMeet {
        /// The earlier point.
        first: Id,
        /// The later point.
        second: Id,
    },
    /// A point lies beyond the grid's reach in plan.
    PointFar {
        /// The point.
        point: Id,
    },
    /// A point's elevation is beyond [`crate::ELEVATION_LIMIT`] above or below the project's zero.
    ElevationFar {
        /// The point.
        point: Id,
    },
    /// Fewer than three points: no ground.
    TooFew {
        /// How many there are.
        count: usize,
    },
    /// More than [`crate::MOST`] points.
    TooMany {
        /// How many there are.
        count: usize,
    },
    /// Every point lies on one line, so they enclose no ground.
    OnOneLine,
    /// A thickness that is not above zero, or more than [`crate::MOST_THICKNESS`].
    Thickness,
    /// A contour interval below [`crate::LEAST_INTERVAL`] or above [`crate::MOST_INTERVAL`].
    Interval,
    /// A major contour count of zero or more than [`crate::MOST_MAJOR`].
    MajorEvery,
    /// The interval would draw more than [`crate::MOST_CONTOURS`] contour elevations over the
    /// site's rise.
    TooManyContours {
        /// How many elevations it would draw.
        count: u64,
    },
    /// The site's lowest point less its thickness is beyond the elevation limit.
    TooDeep,
    /// The triangulation library refused the points: it does not, for points that pass the
    /// checks above; kept so a refusal is a value, never a crash.
    Triangulation(String),
}

impl fmt::Display for SiteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(why) => write!(f, "the site's stored form does not read: {why}"),
            Self::NotASite(what) => write!(f, "{what}, not a site"),
            Self::IdTwice { id } => write!(f, "two points share the ID {id}"),
            Self::PointsMeet { first, second } => {
                write!(f, "points {first} and {second} stand at one place")
            }
            Self::PointFar { point } => write!(f, "point {point} is too far from the origin"),
            Self::ElevationFar { point } => write!(
                f,
                "point {point} is more than {} above or below the project's zero",
                crate::ELEVATION_LIMIT
            ),
            Self::TooFew { count } => write!(
                f,
                "a site needs at least three points, and this one has {count}"
            ),
            Self::TooMany { count } => write!(
                f,
                "a site holds at most {} points, and this one has {count}",
                crate::MOST
            ),
            Self::OnOneLine => write!(
                f,
                "the points all lie on one line, so they enclose no ground: add a point off it"
            ),
            Self::Thickness => write!(
                f,
                "a site's thickness is above zero and at most {}",
                crate::MOST_THICKNESS
            ),
            Self::Interval => write!(
                f,
                "a contour interval is from {} to {}",
                crate::LEAST_INTERVAL,
                crate::MOST_INTERVAL
            ),
            Self::MajorEvery => write!(
                f,
                "every major contour is one of 1 to {} contours",
                crate::MOST_MAJOR
            ),
            Self::TooManyContours { count } => write!(
                f,
                "that interval draws {count} contours over the site's rise, and the most is {}: \
                 choose a wider interval",
                crate::MOST_CONTOURS
            ),
            Self::TooDeep => write!(
                f,
                "the site's bottom, its thickness under its lowest point, is more than {} below \
                 the project's zero",
                crate::ELEVATION_LIMIT
            ),
            Self::Triangulation(why) => write!(f, "the points could not be joined up: {why}"),
        }
    }
}

impl std::error::Error for SiteError {}
