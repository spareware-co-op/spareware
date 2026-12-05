//! Auto dimensions (CON-A9-F1-P3, job 14.13, piece A131): the string one step makes.
//!
//! A person picks walls or a grid and a place, and construct-api's `dimension.auto` reads the model
//! for the references the step takes: along walls that run one way, their openings (centres or
//! edges), their ends and the walls and grids that meet them; across walls side by side, their
//! faces, centres or reference lines (and the grids between); across a grid, every straight grid
//! line that runs with it. This module turns those references into one linear dimension:
//! [`string`] puts them in order along the offset line, exactly, and keeps one at each place;
//! [`layout_along`] gives the offset line through the place the person clicked. What is made is a
//! dimension like any other (FORMAT.md beside this crate): its references are the model's own, by
//! name, so its values are worked out from them every time and follow the model when it moves.
//! Nothing here is stored and nothing here reads the model.
//!
//! - [`What`], [`OpeningPart`], [`WallPart`], [`NONE_KEY`]: what a step measures, by the keys the
//!   command takes.
//! - [`Rank`], [`Candidate`]: a reference the step may take, where it is, and which one is kept
//!   where two fall at one place ([`SAME_PLACE`]): a grid line before a wall, a wall before a
//!   wall's own end, an end before an opening.
//! - [`string`]: the references in order along the line; [`layout_along`] and [`square_to`]: the
//!   line.
//! - [`parallel`], [`crosses`], [`covers`], [`between`]: the exact tests that choose what a step
//!   takes: walls and grids that run one way, a grid whose line crosses a wall's reference line, a
//!   wall that meets the run at one of its ends, a grid between the first and the last wall of a
//!   string across walls.
//!
//! Promises: exact (whole numbers of any size and fractions of them; nothing is rounded, and every
//! place is the one [`crate::measure`] reads); deterministic (the same candidates in any order give
//! the same string); nothing panics. Depends on this crate's references, loci, layouts and exact
//! places, construct-grids' points and construct-params' lengths.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "big integers and fractions cannot overflow; every conversion back is checked"
)]

use crate::dimension::MAX_REFERENCES;
use crate::error::DimensionError;
use crate::exact::{Axis, Frac};
use crate::layout::{Direction, Layout};
use crate::locate::Locus;
use crate::measure::steps;
use crate::reference::{Edge, Feature, Reference, Side};
use construct_grids::Point;
use construct_params::Length;
use num_bigint::BigInt;

/// Two references within this of each other along a string are one place, and the string keeps
/// one of them: the model's tolerance, 0.01 mm (main's ruling), within which two walls' lines meet.
pub const SAME_PLACE: Length = Length::from_steps(64);

/// The key that leaves a part out: `"none"`.
pub const NONE_KEY: &str = "none";

/// What one step measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum What {
    /// Along walls that run one way: their openings, their ends, and the walls and grids that meet
    /// them.
    Openings,
    /// Across walls side by side: their faces, centres or reference lines.
    Walls,
    /// Across a grid: every straight grid line that runs with the one picked.
    Grid,
}

impl What {
    /// All three, as the command lists them.
    pub const ALL: [Self; 3] = [Self::Openings, Self::Walls, Self::Grid];

    /// The key the command names it by.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Openings => "openings",
            Self::Walls => "walls",
            Self::Grid => "grid",
        }
    }

    /// What a key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|what| what.key() == key)
    }
}

/// Which places of a wall's doors, windows and openings a string takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpeningPart {
    /// Each one's centre.
    Centres,
    /// Each one's two edges.
    Edges,
}

impl OpeningPart {
    /// Both, as the command lists them.
    pub const ALL: [Self; 2] = [Self::Centres, Self::Edges];

    /// The key the command names it by.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Centres => "centres",
            Self::Edges => "edges",
        }
    }

    /// The part a key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.key() == key)
    }

    /// The features of an opening it takes, in order along the wall.
    #[must_use]
    pub const fn features(self) -> &'static [Feature] {
        match self {
            Self::Centres => &[Feature::Centre],
            Self::Edges => &[Feature::Edge(Edge::Start), Feature::Edge(Edge::End)],
        }
    }
}

/// Which lines of a wall a string takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WallPart {
    /// Its two finish faces.
    Faces,
    /// Its centre line, halfway between its finish faces.
    Centres,
    /// Its reference line, as drawn.
    Lines,
}

impl WallPart {
    /// All three, as the command lists them.
    pub const ALL: [Self; 3] = [Self::Faces, Self::Centres, Self::Lines];

    /// The key the command names it by.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Faces => "faces",
            Self::Centres => "centres",
            Self::Lines => "lines",
        }
    }

    /// The part a key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.key() == key)
    }

    /// The features of a wall it takes.
    #[must_use]
    pub const fn features(self) -> &'static [Feature] {
        match self {
            Self::Faces => &[
                Feature::WallFace(Side::Exterior),
                Feature::WallFace(Side::Interior),
            ],
            Self::Centres => &[Feature::WallCentre],
            Self::Lines => &[Feature::WallLine],
        }
    }
}

/// Which of two references at one place a string keeps: the first of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rank {
    /// A grid line: the datum the building is set out from.
    Grid,
    /// A wall's face, centre or reference line.
    Wall,
    /// The end of a wall's reference line.
    End,
    /// A door's, a window's or an opening's centre or edge.
    Opening,
}

/// A reference a step may take: what it is, where it is now (as the locator answers for it), and
/// its rank where another falls at the same place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// The reference.
    pub reference: Reference,
    /// Where it is.
    pub locus: Locus,
    /// Which is kept where two are at one place.
    pub rank: Rank,
}

fn big(value: i64) -> BigInt {
    BigInt::from(value)
}

/// `the exterior face of W-1` as the start of a sentence.
fn sentence(reference: &Reference) -> String {
    let words = reference.describe();
    match words.strip_prefix("the ") {
        Some(rest) => format!("The {rest}"),
        None => words,
    }
}

/// The square of [`SAME_PLACE`], to compare squared distances with.
fn tolerance() -> Frac {
    let steps = big(SAME_PLACE.steps());
    Frac::from_integer(&steps * &steps)
}

/// Where a locus meets the line `axis`, as a parameter along it; `None` for a line along it and a
/// curve.
fn place_on(axis: &Axis, locus: &Locus) -> Option<Frac> {
    match locus {
        Locus::Point(q) => Some(axis.of_point(steps(*q))),
        Locus::Line { through, direction } => axis.of_line(steps(*through), *direction),
        Locus::Arc(_) => None,
    }
}

/// The offset line of a string's layout.
fn axis_of(layout: &Layout) -> Option<Axis> {
    layout.is_line().then(|| {
        let (origin, d) = layout.line();
        Axis {
            origin: steps(origin),
            d,
        }
    })
}

/// The vector square to `direction`, turned a quarter clockwise; `None` past 64 bits.
#[must_use]
pub fn square_to(direction: [i64; 2]) -> Option<[i64; 2]> {
    let [dx, dy] = direction;
    Some([dy, dx.checked_neg()?])
}

/// The layout of a string that measures along `direction`, its line through `through`: horizontal
/// when the direction is along x, vertical when it is along y, aligned otherwise.
///
/// # Errors
/// [`DimensionError::ZeroDirection`] for a direction with no length; [`DimensionError::OutOfRange`]
/// past the kernel's grid.
pub fn layout_along(direction: [i64; 2], through: Point) -> Result<Layout, DimensionError> {
    match direction {
        [0, 0] => Err(DimensionError::ZeroDirection),
        [_, 0] => Layout::horizontal(through.y),
        [0, _] => Layout::vertical(through.x),
        [dx, dy] => Layout::aligned(
            through,
            Direction::new(Length::from_steps(dx), Length::from_steps(dy))?,
        ),
    }
}

/// The references of the string `candidates` make along `layout`'s offset line: in order along
/// it, each where it meets the line (exactly, as [`crate::measure`] reads it), and one at each
/// place. The best are taken first, by [`Rank`] and then by their references' order, and each is
/// kept only if it is more than [`SAME_PLACE`] from every one kept already: so a candidate left
/// out is within [`SAME_PLACE`] of the one kept that stands for it, two kept references are never
/// at one place and the string has no segment of no length, and a chain of near candidates does
/// not run on into one place. The same candidates in any order give the same string.
///
/// # Errors
/// [`DimensionError::WrongLayout`] for a layout with no offset line; [`DimensionError::References`],
/// in words naming it, for a candidate that is a curve or runs along the line, and for fewer than
/// two places; [`DimensionError::TooManyReferences`] for more places than a string holds.
pub fn string(layout: &Layout, candidates: &[Candidate]) -> Result<Vec<Reference>, DimensionError> {
    let axis = axis_of(layout).ok_or_else(|| {
        DimensionError::WrongLayout(
            "An auto dimension is a string along an offset line: horizontal, vertical or aligned."
                .to_owned(),
        )
    })?;
    let mut placed = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let place = match &candidate.locus {
            Locus::Arc(_) => {
                return Err(DimensionError::References(format!(
                    "{} is a curve: a string of linear dimensions has no straight line to measure \
                     to there.",
                    sentence(&candidate.reference)
                )));
            }
            locus => place_on(&axis, locus).ok_or_else(|| {
                DimensionError::References(format!(
                    "{} runs along the string's line, so it has no place along it.",
                    sentence(&candidate.reference)
                ))
            })?,
        };
        placed.push((place, candidate));
    }
    // The best first: by rank, then by the reference's order, then by place (so the order is
    // total). Each is kept unless it is within SAME_PLACE of one kept already, which stands for it.
    placed.sort_by(|(a, x), (b, y)| {
        x.rank
            .cmp(&y.rank)
            .then(x.reference.cmp(&y.reference))
            .then(a.cmp(b))
    });
    let tolerance = tolerance();
    let mut kept: Vec<(&Frac, &Candidate)> = Vec::new();
    for (place, candidate) in &placed {
        if kept
            .iter()
            .all(|(at, _)| axis.squared_between(at, place) > tolerance)
        {
            kept.push((place, *candidate));
        }
    }
    // In order along the line; no two kept are at one place, so no two compare equal.
    kept.sort_by_key(|&(place, _)| place);
    match kept.len() {
        0 => Err(DimensionError::References(
            "There is nothing there to measure to.".to_owned(),
        )),
        1 => Err(DimensionError::References(
            "There is only one place there to measure to, and a dimension measures between two \
             at least."
                .to_owned(),
        )),
        n if n > MAX_REFERENCES => Err(DimensionError::TooManyReferences(n)),
        _ => Ok(kept
            .into_iter()
            .map(|(_, candidate)| candidate.reference.clone())
            .collect()),
    }
}

/// Whether two directions run one way or opposite ways, exactly: walls a string runs along or
/// across, and grid lines that run with one picked. `true` when either has no length.
#[must_use]
pub fn parallel(a: [i64; 2], b: [i64; 2]) -> bool {
    let [ax, ay] = a.map(big);
    let [bx, by] = b.map(big);
    ax * by == ay * bx
}

/// Whether two directions are square to each other, exactly (their dot product is nought): the
/// walls that meet a run and the grid lines across it that a string along it measures to, since a
/// string of linear dimensions measures only to lines square to it. `false` when either has no
/// length.
#[must_use]
pub fn square(a: [i64; 2], b: [i64; 2]) -> bool {
    if a == [0, 0] || b == [0, 0] {
        return false;
    }
    let [ax, ay] = a.map(big);
    let [bx, by] = b.map(big);
    ax * bx + ay * by == big(0)
}

/// Whether the straight line through `through` running `direction` crosses the stretch from
/// `from` to `to`, its ends included, exactly. Never for a line that runs the stretch's way (it has
/// no one place on it), a direction with no length or a stretch with none: a grid is a plane, so a
/// grid whose line crosses a wall's reference line anywhere along the wall is one that meets it.
#[must_use]
pub fn crosses(through: Point, direction: [i64; 2], from: Point, to: Point) -> bool {
    let [dx, dy] = direction.map(big);
    let [tx, ty] = steps(through).map(big);
    let [fx, fy] = steps(from).map(big);
    let [ux, uy] = steps(to).map(big);
    let zero = big(0);
    let along = &dx * (&uy - &fy) - &dy * (&ux - &fx);
    if along == zero {
        return false;
    }
    let side_of_from = &dx * (&fy - &ty) - &dy * (&fx - &tx);
    let side_of_to = &dx * (&uy - &ty) - &dy * (&ux - &tx);
    side_of_from * side_of_to <= zero
}

/// Whether `end`, a point of a wall's reference line (through `start`, running `direction`), lies
/// between the places where the two lines `bounds` cross that line, or within [`SAME_PLACE`] of
/// either: whether a wall that meets the run there, whose finish faces are `bounds`, covers that end
/// of it, so that the string measures to that wall and not to the end. It is measured on the run's
/// own line, not the string's, so a wall that meets the run at an angle covers the end it meets
/// wherever the string is. `false` for a direction with no length and for a bound that does not
/// cross the line.
#[must_use]
pub fn covers(start: Point, direction: [i64; 2], end: Point, bounds: [&Locus; 2]) -> bool {
    if direction == [0, 0] {
        return false;
    }
    let axis = Axis {
        origin: steps(start),
        d: direction,
    };
    let at = axis.of_point(steps(end));
    let [Some(a), Some(b)] = bounds.map(|bound| place_on(&axis, bound)) else {
        return false;
    };
    let (low, high) = if a <= b { (a, b) } else { (b, a) };
    let tolerance = tolerance();
    (low <= at && at <= high)
        || axis.squared_between(&low, &at) <= tolerance
        || axis.squared_between(&high, &at) <= tolerance
}

/// Whether `locus` meets `layout`'s offset line between the first and the last place of `span`
/// there, those included, or within [`SAME_PLACE`] of one: which grids a string across walls
/// takes. `false` for a layout with no offset line, a locus with no one place on it, and a span
/// with no place on it.
#[must_use]
pub fn between(layout: &Layout, span: &[&Locus], locus: &Locus) -> bool {
    let Some(axis) = axis_of(layout) else {
        return false;
    };
    let Some(at) = place_on(&axis, locus) else {
        return false;
    };
    let places: Vec<Frac> = span
        .iter()
        .filter_map(|bound| place_on(&axis, bound))
        .collect();
    let (Some(low), Some(high)) = (places.iter().min(), places.iter().max()) else {
        return false;
    };
    let tolerance = tolerance();
    (*low <= at && at <= *high)
        || axis.squared_between(low, &at) <= tolerance
        || axis.squared_between(high, &at) <= tolerance
}
