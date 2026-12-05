//! Why a site, its points or its stored text were refused: every refusal a value the caller can
//! read, and words a person can act on ([`SiteError`]'s `Display`), which construct-api hands back
//! beside the tool that asked.

use std::fmt;

/// Why a site was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SiteError {
    /// Stored text or a recipe that is not in its one spelling; the words say what is wrong.
    Malformed(String),
    /// A record that is not a site's.
    NotASite(String),
    /// Two points stand at one place in plan.
    PointsMeet {
        /// The place, as [`crate::points::place`] writes it.
        at: String,
    },
    /// A point lies beyond the grid's reach in plan.
    PointFar {
        /// The place, as [`crate::points::place`] writes it.
        at: String,
    },
    /// A point's elevation is beyond [`crate::ELEVATION_LIMIT`] above or below the project's zero.
    ElevationFar {
        /// The point's place, as [`crate::points::place`] writes it.
        at: String,
    },
    /// No point of the site stands at a place a command names.
    NoPoint {
        /// The place, as [`crate::points::place`] writes it.
        at: String,
    },
    /// Fewer than three points: no ground.
    TooFew {
        /// How many there are.
        count: usize,
    },
    /// Every point lies on one line, so they enclose no ground.
    OnOneLine,
    /// A cell would hold more than [`crate::MOST_IN_CELL`] points.
    CellFull {
        /// The cell's least corner, as [`crate::points::place`] writes it.
        at: String,
    },
    /// A cell would meet more than [`crate::MOST_IN_CELL`] segments of breaklines.
    BreaksFull {
        /// The cell's least corner, as [`crate::points::place`] writes it.
        at: String,
    },
    /// A breakline's segment whose two ends stand at one place in plan.
    BreakShort {
        /// The place, as [`crate::points::place`] writes it.
        at: String,
    },
    /// A breakline's segment the site has already.
    BreakTwice {
        /// The segment, as [`crate::breaks::line`] writes it.
        line: String,
    },
    /// Two breaklines' segments meet other than at an end they share.
    BreaksCross {
        /// The segment refused, as [`crate::breaks::line`] writes it.
        line: String,
        /// The segment it meets.
        other: String,
    },
    /// A breakline's segment passes over a point of the site that is not one of its ends.
    BreakOverPoint {
        /// The segment, as [`crate::breaks::line`] writes it.
        line: String,
        /// The point's place, as [`crate::points::place`] writes it.
        at: String,
    },
    /// The site has no breakline's segment between two places a command names.
    NoBreak {
        /// The segment, as [`crate::breaks::line`] writes it.
        line: String,
    },
    /// The site's outline would reach more than [`crate::MOST_TILES`] cells.
    TooManyTiles {
        /// How many it would reach.
        count: u64,
    },
    /// A cell size below [`crate::LEAST_CELL`] or above [`crate::MOST_CELL`].
    CellSize,
    /// A site's ID longer than [`crate::MOST_SITE_ID`] characters.
    IdLong,
    /// A thickness that is not above zero, or more than [`crate::MOST_THICKNESS`].
    Thickness,
    /// A longest side kept below [`crate::LEAST_LONGEST`] or above [`crate::MOST_LONGEST`].
    Longest,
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
    /// A tile asked of a cell the site's outline does not reach into.
    NoGround,
    /// The triangulation library refused the points, or a tile could not be cut: neither
    /// happens for records a command wrote; kept so a refusal is a value, never a crash.
    Triangulation(String),
    /// A ring of a sub-division's outline with fewer than three corners, a corner twice, or all
    /// on one line, or an outline with no ring.
    RingShort,
    /// A sub-division's outline of more than [`crate::MOST_CORNERS`] corners.
    CornersFull,
    /// A corner of a sub-division's outline beyond the grid's reach in plan.
    CornerFar {
        /// The place, as [`crate::points::place`] writes it.
        at: String,
    },
    /// Two sides of a sub-division's outline meeting other than neighbours at their corner, or
    /// two of its rings meeting.
    RingsMeet {
        /// The start of one of the two sides, as [`crate::points::place`] writes it.
        at: String,
    },
    /// A sub-division reaching more than [`crate::MOST_BLOCKS`] blocks of its site's cells.
    TooManyBlocks,
    /// More than [`crate::MOST_IN_BLOCK`] sub-divisions reaching one block.
    BlockFull,
    /// A sub-division overlapping another of its site.
    Overlaps {
        /// The other's name.
        other: String,
    },
    /// A pad's elevation beyond [`crate::ELEVATION_LIMIT`] above or below the project's zero.
    PadFar,
    /// A pad's elevation less its site's thickness beyond the elevation limit.
    PadDeep,
}

impl fmt::Display for SiteError {
    #[allow(
        clippy::too_many_lines,
        reason = "one arm for each refusal, each in the words a person reads"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(why) => write!(f, "the site's stored form does not read: {why}"),
            Self::NotASite(what) => write!(f, "{what}, not a site"),
            Self::PointsMeet { at } => write!(f, "two points stand at {at}"),
            Self::PointFar { at } => write!(f, "the point at {at} is too far from the origin"),
            Self::ElevationFar { at } => write!(
                f,
                "the point at {at} is more than {} above or below the project's zero",
                crate::ELEVATION_LIMIT
            ),
            Self::NoPoint { at } => write!(f, "the site has no point at {at}"),
            Self::TooFew { count } => write!(
                f,
                "a site needs at least three points, and this one has {count}"
            ),
            Self::OnOneLine => write!(
                f,
                "the points all lie on one line, so they enclose no ground: add a point off it"
            ),
            Self::CellFull { at } => write!(
                f,
                "the cell from {at} would hold more than {} points: make the site with smaller \
                 cells",
                crate::MOST_IN_CELL
            ),
            Self::BreaksFull { at } => write!(
                f,
                "the cell from {at} would meet more than {} segments of breaklines: make the site \
                 with smaller cells",
                crate::MOST_IN_CELL
            ),
            Self::BreakShort { at } => write!(
                f,
                "a breakline's segment goes nowhere: both its ends stand at {at}"
            ),
            Self::BreakTwice { line } => write!(f, "the site has the breakline {line} already"),
            Self::BreaksCross { line, other } => write!(
                f,
                "the breakline {line} crosses the breakline {other}: breaklines meet only at \
                 their corners"
            ),
            Self::BreakOverPoint { line, at } => write!(
                f,
                "the breakline {line} passes over the point at {at}: make that point one of its \
                 corners"
            ),
            Self::NoBreak { line } => write!(f, "the site has no breakline {line}"),
            Self::TooManyTiles { count } => write!(
                f,
                "the site's outline reaches {count} cells, and the most is {}: make the site with \
                 larger cells",
                crate::MOST_TILES
            ),
            Self::CellSize => write!(
                f,
                "a site's cells are from {} to {} across",
                crate::LEAST_CELL,
                crate::MOST_CELL
            ),
            Self::IdLong => write!(
                f,
                "a site's ID is at most {} characters",
                crate::MOST_SITE_ID
            ),
            Self::Longest => write!(
                f,
                "a site's longest side kept is from {} to {}",
                crate::LEAST_LONGEST,
                crate::MOST_LONGEST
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
            Self::NoGround => write!(f, "the site's ground does not reach into that cell"),
            Self::Triangulation(why) => write!(f, "the points could not be joined up: {why}"),
            Self::RingShort => write!(
                f,
                "each ring of a sub-division's outline needs three corners or more, each once, \
                 not all on one line"
            ),
            Self::CornersFull => write!(
                f,
                "a sub-division's outline has at most {} corners",
                crate::MOST_CORNERS
            ),
            Self::CornerFar { at } => {
                write!(f, "the outline's corner at {at} is too far from the origin")
            }
            Self::RingsMeet { at } => write!(
                f,
                "the outline's side from {at} meets another side: each side meets only its two \
                 neighbours, at their corners, and rings do not meet"
            ),
            Self::TooManyBlocks => write!(
                f,
                "the outline reaches more than {} blocks of the site's cells: draw it in parts",
                crate::MOST_BLOCKS
            ),
            Self::BlockFull => write!(
                f,
                "more than {} sub-divisions reach one block of the site's cells",
                crate::MOST_IN_BLOCK
            ),
            Self::Overlaps { other } => write!(
                f,
                "it overlaps {other}: sub-divisions of one site may share sides but no ground"
            ),
            Self::PadFar => write!(
                f,
                "a pad's elevation is more than {} above or below the project's zero",
                crate::ELEVATION_LIMIT
            ),
            Self::PadDeep => write!(
                f,
                "the bottom under a pad, the site's thickness under its elevation, is more than \
                 {} below the project's zero",
                crate::ELEVATION_LIMIT
            ),
        }
    }
}

impl std::error::Error for SiteError {}
