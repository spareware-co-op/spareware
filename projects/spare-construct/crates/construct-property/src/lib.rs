//! Spare Construct: property lines (job 28.31, piece A231): the legal boundary of a lot, drawn as a sketch of
//! straight sides and arcs, or entered as a surveyor's table of distances and bearings, with its
//! area when it closes and a setback distance for each side.
//!
//! **Two forms, one line.** A sketched line ([`Form::Sketch`]) holds its corners: each side runs
//! from the last corner to its own end, straight or along an arc of a radius, turning left or
//! right, the short way round or the long. A table ([`Form::Table`]) holds the rows a surveyor
//! writes: a distance and a bearing for each side, an arc's row its chord's distance and bearing
//! with a radius and the way it turns, and whether a last side closes the outline back to its
//! start. The rows are the truth, kept as given; the corners are worked out from them
//! ([`PropertyLine::sides`]) every time and never stored.
//!
//! **Bearings** ([`Bearing`]) are whole angle units (construct-params' [`Angle`], 1/2,500 of an
//! arc-second) clockwise from the project's north (the plan's `+y`), read from the quadrant form a
//! survey writes (`N 45°30'15" E`, `S12-30W`, `n45e`) or an azimuth (`123.5`, `123°30'`), and
//! written back in the quadrant form a deed's table shows (`N45° 30' 15"E`). A row's leg is the point at its distance along its bearing,
//! each coordinate the nearest grid step to the true one (construct-dimensions'
//! [`trig::point_at`], whose bound is proved in whole numbers: within half a step and 2^-70 of a
//! step), so the same rows give the same corners on every machine. Each leg is rounded once, from
//! the last corner, so legs along the axes add up exactly.
//!
//! **What it measures.** [`PropertyLine::area`]: for a closed line, the shoelace sum over its
//! corners (exact, in 128 bits), and for each arc the area between it and its chord, worked in
//! whole numbers (construct-dimensions' arctangent, within 2^-100 of a square step for a radius of
//! up to [`MOST_LENGTH`]) and the total rounded once to the half square step construct-params'
//! [`Area`] counts. So a line of straight sides has its exact area. [`PropertyLine::gap`]: where
//! the last corner falls short of the start, the misclosure a surveyor reads, with its distance,
//! its bearing and the line's length.
//!
//! **What it refuses** ([`PropertyError`], in words a person can act on): no side, or more than
//! [`MOST_SIDES`]; a distance or radius that is not above zero, or above [`MOST_LENGTH`]; a side
//! of no length; an arc whose radius is shorter than half its chord; a corner beyond the grid's
//! reach; two straight sides that cross or touch away from the corner they share, or a side that
//! folds back over the one before; a table that is told to close when it closes already; setbacks
//! on a line that does not close, or a count of them that is not one for each side. Arcs are not
//! yet checked against the other sides for crossing (exactly deciding where an arc meets a line
//! needs the geometry kernel's 2D arrangement, piece G192 and on).
//!
//! **The record** ([`property_record`], [`property_of`]): kind [`PROPERTY_KIND`], on the origin,
//! on no level, in the property lines category ([`construct_categories::PROPERTY_LINES`]), its
//! recipe (op [`PROPERTY_OP`], version [`OP_VERSION`]) holding [`START_ARG`] (`[x, y]` in grid
//! steps), [`SIDES_ARG`] or [`ROWS_ARG`] and [`CLOSE_ARG`], and [`SETBACKS_ARG`]. FORMAT.md beside
//! this crate has every spelling.
//!
//! Depends on construct-model (records and recipes), construct-params (lengths, angles, areas),
//! construct-dimensions (its whole-number trigonometry), construct-grids (the grid's reach),
//! construct-categories (the category), kit-core and num-bigint: light enough for the browser's
//! build, so the page works out a table's corners as the server does. The setback outline
//! ([`setback`]) is drawn with the geo crate's buffers and booleans. A recipe not in its one spelling is refused, never repaired.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "the arcs' areas and lengths are worked on whole numbers of any size (num-bigint, as               construct-dimensions' trigonometry is), which cannot overflow, every divisor above               zero; the fixed-width values here are angles within one turn (below 2^32 angle               units) and corners within the grid's reach (2^40 steps), whose sums and products               fit 64 and 128 bits"
)]

use construct_categories::PROPERTY_LINES;
use construct_dimensions::trig::{self, FULL_TURN, HALF_TURN, WORK};
use construct_grids::LIMIT;
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_params::{Angle, Area, Length, Value as Param};
use kit_core::Id;
use num_bigint::BigInt;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fmt;

pub mod setback;
pub use setback::Buildable;

/// The key of a record's category in its props.
const CATEGORY_KEY: &str = "@category";

/// A point in plan, in grid steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Point {
    /// Along x.
    pub x: i64,
    /// Along y.
    pub y: i64,
}

/// A length in construct-params' stored spelling.
fn write_length(length: Length) -> String {
    Param::Length(length).stored()
}

/// A length from construct-params' stored spelling; `None` for anything else.
fn read_length(text: &str) -> Option<Length> {
    match Param::from_stored(text)? {
        Param::Length(length) => Some(length),
        _ => None,
    }
}

/// A property line's element kind.
pub const PROPERTY_KIND: &str = "property.line";
/// Its recipe's op.
pub const PROPERTY_OP: &str = "property.line";
/// The op version this reader writes and reads.
pub const OP_VERSION: u32 = 1;
/// Its first corner, `[x, y]` in grid steps.
pub const START_ARG: &str = "start";
/// A sketched line's sides.
pub const SIDES_ARG: &str = "sides";
/// A table's rows.
pub const ROWS_ARG: &str = "rows";
/// Whether a table's last side closes back to its start.
pub const CLOSE_ARG: &str = "close";
/// Each side's setback distance; empty for none.
pub const SETBACKS_ARG: &str = "setbacks";
/// The most sides one property line has.
pub const MOST_SIDES: usize = 1_000;
/// The longest distance, radius or setback: 100 km.
pub const MOST_LENGTH: Length = Length::from_steps(640_000_000_000);

/// Angle units in a quarter turn.
const QUARTER_TURN: i64 = 810_000_000;
/// Angle units in a degree, a minute and a second.
const DEGREE: i64 = Angle::UNITS_PER_DEGREE;
const MINUTE: i64 = 150_000;
const SECOND: i64 = 2_500;

/// Why a property line was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropertyError {
    /// Stored text or a recipe that is not in its one spelling; the words say what is wrong.
    Malformed(String),
    /// A record that is not a property line.
    NotAProperty(String),
    /// A bearing that does not read; the words say why.
    Bearing {
        /// What was typed.
        text: String,
        /// Why it does not read.
        why: &'static str,
    },
    /// No side, or more than [`MOST_SIDES`].
    SideCount {
        /// How many there are.
        count: usize,
    },
    /// A side's distance, radius or setback not above zero, or above [`MOST_LENGTH`]. A setback
    /// may be zero.
    Length {
        /// Which side, from 1.
        side: usize,
        /// Which length.
        what: &'static str,
    },
    /// A side that ends where it starts.
    NoLength {
        /// Which side, from 1.
        side: usize,
    },
    /// An arc whose radius is shorter than half its chord.
    RadiusShort {
        /// Which side, from 1.
        side: usize,
    },
    /// A corner beyond the grid's reach.
    Far {
        /// Which corner, from 0 (the start).
        corner: usize,
    },
    /// Two straight sides that cross, or touch away from a corner they share.
    Cross {
        /// The first side, from 1.
        first: usize,
        /// The second side, from 1.
        second: usize,
    },
    /// A side that runs back along the one before it.
    FoldsBack {
        /// The side, from 1.
        side: usize,
    },
    /// A table told to close that ends at its start already.
    ClosedAlready,
    /// Setbacks on a line that does not close, or not one for each side.
    Setbacks {
        /// Why.
        why: &'static str,
    },
}

impl fmt::Display for PropertyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(why) => {
                write!(f, "the property line's stored form does not read: {why}")
            }
            Self::NotAProperty(what) => write!(f, "{what}, not a property line"),
            Self::Bearing { text, why } => write!(f, "the bearing \"{text}\" does not read: {why}"),
            Self::SideCount { count } => write!(
                f,
                "a property line has from 1 to {MOST_SIDES} sides, and this one has {count}"
            ),
            Self::Length { side, what } => write!(
                f,
                "side {side}'s {what} must be above zero and at most {MOST_LENGTH}"
            ),
            Self::NoLength { side } => write!(f, "side {side} ends where it starts"),
            Self::RadiusShort { side } => write!(
                f,
                "side {side}'s radius is shorter than half its chord, so no arc joins its ends"
            ),
            Self::Far { corner } => write!(
                f,
                "corner {corner} is too far from the origin for the model's grid"
            ),
            Self::Cross { first, second } => write!(f, "sides {first} and {second} cross"),
            Self::FoldsBack { side } => {
                write!(f, "side {side} runs back along the side before it")
            }
            Self::ClosedAlready => write!(
                f,
                "the rows end at the start already, so no side is needed to close them"
            ),
            Self::Setbacks { why } => write!(f, "the setbacks do not fit: {why}"),
        }
    }
}

impl std::error::Error for PropertyError {}

/// Which way an arc turns as it is run: left is anticlockwise, right clockwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Anticlockwise.
    Left,
    /// Clockwise.
    Right,
}

impl Turn {
    /// Its stored word.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// The turn a stored word names.
    #[must_use]
    pub fn of_word(word: &str) -> Option<Self> {
        match word {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
}

/// A bearing: whole angle units clockwise from the project's north, from 0 up to a full turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bearing(i64);

impl Bearing {
    /// The bearing of `units` angle units clockwise from north, taken within one turn.
    #[must_use]
    pub const fn from_units(units: i64) -> Self {
        Self(units.rem_euclid(FULL_TURN))
    }

    /// The bearing in angle units, from 0 up to a full turn.
    #[must_use]
    pub const fn units(self) -> i64 {
        self.0
    }

    /// The bearing of a vector of grid steps, the nearest angle unit to the true one; `None` for
    /// the zero vector.
    #[must_use]
    pub fn of_vector(v: [i64; 2]) -> Option<Self> {
        let from_x = trig::units_of(&trig::direction_of(v)?)?;
        Some(Self::from_units(QUARTER_TURN - from_x))
    }

    /// The angle anticlockwise from `+x`, as construct-dimensions' trigonometry takes it.
    const fn angle_from_x(self) -> i64 {
        (QUARTER_TURN - self.0).rem_euclid(FULL_TURN)
    }

    /// Reads a bearing a person typed: the quadrant form (`N 45°30'15" E`, `S12-30W`, `n45e`), an
    /// angle from north or south of at most 90°, or an azimuth from north, clockwise, below 360°.
    /// An angle is degrees, degrees and minutes, or degrees, minutes and seconds, split by `°`,
    /// `d`, `'`, `′`, `"`, `″`, `-` or spaces; its last part may have decimals, if they are whole
    /// angle units.
    ///
    /// # Errors
    /// [`PropertyError::Bearing`], saying why.
    pub fn parse(text: &str) -> Result<Self, PropertyError> {
        let bad = |why| PropertyError::Bearing {
            text: text.to_owned(),
            why,
        };
        let trimmed = text.trim();
        let upper = trimmed.to_ascii_uppercase();
        let first = upper.chars().next();
        let last = upper.chars().last();
        let quadrant = match (first, last) {
            (Some(ns @ ('N' | 'S')), Some(ew @ ('E' | 'W'))) => Some((ns, ew)),
            (Some('N' | 'S'), _) => return Err(bad("it starts N or S, so it ends E or W")),
            (_, Some('E' | 'W')) => return Err(bad("it ends E or W, so it starts N or S")),
            _ => None,
        };
        let angle_text = if quadrant.is_some() {
            upper.get(1..upper.len().saturating_sub(1)).unwrap_or("")
        } else {
            upper.as_str()
        };
        let units = angle(angle_text).map_err(bad)?;
        match quadrant {
            None if units >= FULL_TURN => Err(bad("an azimuth is below 360°")),
            None => Ok(Self(units)),
            Some(_) if units > QUARTER_TURN => {
                Err(bad("an angle from north or south is at most 90°"))
            }
            Some(('N', 'E')) => Ok(Self::from_units(units)),
            Some(('S', 'E')) => Ok(Self::from_units(HALF_TURN - units)),
            Some(('S', _)) => Ok(Self::from_units(HALF_TURN + units)),
            Some(_) => Ok(Self::from_units(FULL_TURN - units)),
        }
    }

    /// Its stored spelling, construct-params' angle.
    #[must_use]
    pub fn stored(self) -> String {
        Param::Angle(Angle::from_units(self.0)).stored()
    }

    /// The bearing a stored angle spells, if it is one within a turn.
    #[must_use]
    pub fn from_stored(text: &str) -> Option<Self> {
        match Param::from_stored(text)? {
            Param::Angle(a) if (0..FULL_TURN).contains(&a.units()) => Some(Self(a.units())),
            _ => None,
        }
    }
}

/// The quadrant form as a deed's table shows it: `N45° 30' 15"E`, the seconds with as many
/// decimals as they need (at most four).
impl fmt::Display for Bearing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (ns, from, ew) = if self.0 <= QUARTER_TURN {
            ('N', self.0, 'E')
        } else if self.0 <= HALF_TURN {
            ('S', HALF_TURN - self.0, 'E')
        } else if self.0 <= HALF_TURN + QUARTER_TURN {
            ('S', self.0 - HALF_TURN, 'W')
        } else {
            ('N', FULL_TURN - self.0, 'W')
        };
        let degrees = from / DEGREE;
        let minutes = from % DEGREE / MINUTE;
        let rest = from % MINUTE;
        let seconds = rest / SECOND;
        // A second is 2,500 units, 2^2 x 5^4, so its parts are at most four decimals.
        let mut fraction = format!("{:04}", rest % SECOND * 4);
        while fraction.ends_with('0') {
            fraction.pop();
        }
        let point = if fraction.is_empty() { "" } else { "." };
        write!(
            f,
            "{ns}{degrees}° {minutes:02}' {seconds:02}{point}{fraction}\"{ew}"
        )
    }
}

/// An angle typed as degrees, minutes and seconds, in angle units; why not, in words.
fn angle(text: &str) -> Result<i64, &'static str> {
    let parts: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || "°D'′\"″-".contains(c))
        .filter(|p| !p.is_empty())
        .collect();
    let scales = [DEGREE, MINUTE, SECOND];
    if parts.is_empty() {
        return Err("it has no angle");
    }
    if parts.len() > scales.len() {
        return Err("an angle is degrees, minutes and seconds at most");
    }
    let mut total: i64 = 0;
    for (k, (part, scale)) in parts.iter().zip(scales).enumerate() {
        let last = k.saturating_add(1) == parts.len();
        let units = number(part, scale, last)?;
        if k > 0 && units >= scale.saturating_mul(60) {
            return Err("minutes and seconds are below 60");
        }
        total = total.checked_add(units).ok_or("the angle is too large")?;
    }
    Ok(total)
}

/// A part of an angle, `whole[.decimals]`, times `scale` units; decimals only on the `last` part,
/// and only as many as make whole units.
fn number(text: &str, scale: i64, last: bool) -> Result<i64, &'static str> {
    let (whole, decimals) = text.split_once('.').unwrap_or((text, ""));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || (text.contains('.') && !digits(decimals)) {
        return Err("an angle is written in digits");
    }
    if !decimals.is_empty() && !last {
        return Err("only the last part of an angle has decimals");
    }
    if whole.len() > 6 || decimals.len() > 6 {
        return Err("the angle is too large or too fine");
    }
    let whole: i64 = whole.parse().map_err(|_| "an angle is written in digits")?;
    let mut units = whole.checked_mul(scale).ok_or("the angle is too large")?;
    if !decimals.is_empty() {
        let fraction: i64 = decimals
            .parse()
            .map_err(|_| "an angle is written in digits")?;
        let tens = 10_i64
            .checked_pow(u32::try_from(decimals.len()).map_err(|_| "the angle is too fine")?)
            .ok_or("the angle is too fine")?;
        let scaled = fraction
            .checked_mul(scale)
            .ok_or("the angle is too large")?;
        if scaled % tens != 0 {
            return Err("it is finer than the 1/2,500 of a second an angle is kept to");
        }
        units = units
            .checked_add(scaled / tens)
            .ok_or("the angle is too large")?;
    }
    Ok(units)
}

/// An arc side's circle: its radius, which way it turns, and whether it is the long way round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arc {
    /// Its radius.
    pub radius: Length,
    /// Which way it turns as it is run.
    pub turn: Turn,
    /// Whether it sweeps more than half a turn.
    pub large: bool,
}

/// A side of a sketched line: to its end, straight or along an arc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
    /// Where it ends.
    pub to: Point,
    /// Its arc, or `None` for a straight side.
    pub arc: Option<Arc>,
}

/// A row of a table: a side's distance and bearing, and for an arc, its radius and turn (the
/// distance and bearing then its chord's; a table's arcs are the short way round).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// The distance, the chord's for an arc.
    pub distance: Length,
    /// The bearing, the chord's for an arc.
    pub bearing: Bearing,
    /// An arc's radius and turn.
    pub arc: Option<(Length, Turn)>,
}

/// How a property line is held.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Form {
    /// Its sides, as sketched.
    Sketch(Vec<Side>),
    /// A surveyor's rows, and whether a last side closes them back to the start.
    Table {
        /// The rows, in order.
        rows: Vec<Row>,
        /// Whether a side from the last row's end back to the start closes it.
        close: bool,
    },
}

/// Where a line's last corner falls short of its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    /// From the last corner to the start, in grid steps.
    pub vector: [i64; 2],
    /// Its length, the nearest step.
    pub distance: Length,
    /// Its bearing; `None` when it closes.
    pub bearing: Option<Bearing>,
    /// The line's length along its sides, each the nearest step.
    pub perimeter: Length,
}

/// A property line: its start, its form and its setbacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropertyLine {
    start: Point,
    form: Form,
    setbacks: Vec<Length>,
    sides: Vec<Side>,
}

impl PropertyLine {
    /// A property line, checked.
    ///
    /// # Errors
    /// Each refusal in the module header, as a [`PropertyError`].
    pub fn new(start: Point, form: Form, setbacks: Vec<Length>) -> Result<Self, PropertyError> {
        far(start, 0)?;
        let sides = match &form {
            Form::Sketch(sides) => {
                count(sides.len())?;
                sides.clone()
            }
            Form::Table { rows, close } => worked(start, rows, *close)?,
        };
        let mut from = start;
        for (k, side) in sides.iter().enumerate() {
            let number = k.saturating_add(1);
            far(side.to, number)?;
            if side.to == from {
                return Err(PropertyError::NoLength { side: number });
            }
            if let Some(arc) = side.arc {
                positive(arc.radius, number, "radius")?;
                let c2 = chord2(from, side.to);
                let r = i128::from(arc.radius.steps());
                if r.saturating_mul(r).saturating_mul(4) < c2 {
                    return Err(PropertyError::RadiusShort { side: number });
                }
            }
            from = side.to;
        }
        crossings(start, &sides)?;
        let closed = from == start;
        if !setbacks.is_empty() {
            if !closed {
                return Err(PropertyError::Setbacks {
                    why: "only a line that closes has setbacks",
                });
            }
            if setbacks.len() != sides.len() {
                return Err(PropertyError::Setbacks {
                    why: "a closed line has one setback for each side",
                });
            }
            for (k, setback) in setbacks.iter().enumerate() {
                if setback.steps() < 0 || *setback > MOST_LENGTH {
                    return Err(PropertyError::Length {
                        side: k.saturating_add(1),
                        what: "setback",
                    });
                }
            }
        }
        Ok(Self {
            start,
            form,
            setbacks,
            sides,
        })
    }

    /// Its first corner.
    #[must_use]
    pub const fn start(&self) -> Point {
        self.start
    }

    /// How it is held.
    #[must_use]
    pub const fn form(&self) -> &Form {
        &self.form
    }

    /// Each side's setback; empty for none.
    #[must_use]
    pub fn setbacks(&self) -> &[Length] {
        &self.setbacks
    }

    /// Its sides, a table's worked out from its rows.
    #[must_use]
    pub fn sides(&self) -> &[Side] {
        &self.sides
    }

    /// Its corners, the start first; a closed line's start is not repeated.
    #[must_use]
    pub fn corners(&self) -> Vec<Point> {
        let mut out = vec![self.start];
        out.extend(self.sides.iter().map(|side| side.to));
        if self.closed() {
            out.pop();
        }
        out
    }

    /// Whether its last side ends at its start.
    #[must_use]
    pub fn closed(&self) -> bool {
        self.sides.last().is_some_and(|side| side.to == self.start)
    }

    /// Where its last corner falls short of its start, and its length.
    #[must_use]
    pub fn gap(&self) -> Gap {
        let last = self.sides.last().map_or(self.start, |side| side.to);
        let vector = [
            self.start.x.saturating_sub(last.x),
            self.start.y.saturating_sub(last.y),
        ];
        let mut perimeter: i64 = 0;
        let mut from = self.start;
        for side in &self.sides {
            perimeter = perimeter.saturating_add(side_length(from, *side));
            from = side.to;
        }
        Gap {
            vector,
            distance: Length::from_steps(root(
                i128::from(vector[0]).pow(2) + i128::from(vector[1]).pow(2),
            )),
            bearing: Bearing::of_vector(vector),
            perimeter: Length::from_steps(perimeter),
        }
    }

    /// The area it closes round, to the nearest half square step (exact for straight sides);
    /// `None` when it does not close.
    #[must_use]
    pub fn area(&self) -> Option<Area> {
        if !self.closed() {
            return None;
        }
        let one = BigInt::from(1) << WORK;
        let mut twice = BigInt::ZERO;
        let mut from = self.start;
        for side in &self.sides {
            let (x0, y0) = (BigInt::from(from.x), BigInt::from(from.y));
            let (x1, y1) = (BigInt::from(side.to.x), BigInt::from(side.to.y));
            twice += (x0 * &y1 - x1 * &y0) * &one;
            if let Some(arc) = side.arc {
                let segment = twice_segment(chord2(from, side.to), arc);
                match arc.turn {
                    Turn::Left => twice += segment,
                    Turn::Right => twice -= segment,
                }
            }
            from = side.to;
        }
        let halves =
            (twice.magnitude().clone() + (BigInt::from(1) << (WORK - 1)).magnitude()) >> WORK;
        i128::try_from(&halves)
            .ok()
            .map(Area::from_half_square_steps)
    }
}

/// How far a drawn chord may stray from its arc: a millimetre, 6,400 grid steps.
pub const CHORD: i64 = 6_400;

/// The most chords one arc is drawn with.
const MOST_CHORDS: u64 = 4_096;

impl PropertyLine {
    /// The line as it is drawn in plan: its corners, in grid steps, from the start along each
    /// side to its end (a closed line's start again at the end), each arc by chords that stray
    /// from it by at most [`CHORD`] (and at most 4,096 of them), every point between an arc's
    /// ends the nearest step to a point on it found in whole numbers.
    #[must_use]
    pub fn drawn(&self) -> Vec<Point> {
        let mut out = vec![self.start];
        let mut from = self.start;
        for side in &self.sides {
            if let Some(arc) = side.arc {
                out.extend(arc_points(from, side.to, arc));
            }
            out.push(side.to);
            from = side.to;
        }
        out
    }
}

/// The points strictly between an arc's ends, `from` to `to`, chords at most [`CHORD`] from it.
pub(crate) fn arc_points(from: Point, to: Point, arc: Arc) -> Vec<Point> {
    let c2 = chord2(from, to);
    let big = |v: i64| BigInt::from(v);
    let r = big(arc.radius.steps());
    let theta = sweep(c2, arc);
    // How many chords: a chord of angle φ strays r(1 - cos φ/2) <= r φ²/8, at most CHORD when
    // φ <= sqrt(8 CHORD / r); so n = θ sqrt(r / 8 CHORD) chords, rounded up.
    let q = ((&r << (2 * WORK)) / big(8 * CHORD)).sqrt();
    let n = ((&theta * q) >> (2 * WORK)) + 1;
    let n = u64::try_from(&n)
        .unwrap_or(MOST_CHORDS)
        .clamp(1, MOST_CHORDS);
    if n == 1 {
        return Vec::new();
    }
    // The centre: from the chord's middle along its left normal by h / c times the chord, where
    // h = sqrt(r² - c²/4); on the left for a short arc turning left or a long arc turning right.
    let (dx, dy) = (big(to.x) - big(from.x), big(to.y) - big(from.y));
    let rest = (&r * &r * BigInt::from(4) - BigInt::from(c2)).max(BigInt::ZERO);
    let ratio = ((rest << (2 * WORK)).sqrt() << WORK) / (BigInt::from(c2) << (2 * WORK)).sqrt();
    let left = matches!(
        (arc.turn, arc.large),
        (Turn::Left, false) | (Turn::Right, true)
    );
    let sign = if left {
        BigInt::from(1)
    } else {
        BigInt::from(-1)
    };
    // Twice the centre, in the working's fixed point, then halved and rounded down once: the
    // drawing is within a step of the true arc either way.
    let cx = ((big(from.x) + big(to.x)) << WORK) - &sign * &dy * &ratio;
    let cy = ((big(from.y) + big(to.y)) << WORK) + &sign * &dx * &ratio;
    let centre = [
        i64::try_from(&(cx >> (WORK + 1))).unwrap_or(from.x),
        i64::try_from(&(cy >> (WORK + 1))).unwrap_or(from.y),
    ];
    let start = trig::direction(
        &(big(from.x) - big(centre[0])),
        &(big(from.y) - big(centre[1])),
    )
    .unwrap_or_default();
    let turn = trig::radians_of(FULL_TURN).unwrap_or_default();
    let mut out = Vec::new();
    for k in 1..n {
        let step = &theta * BigInt::from(k) / BigInt::from(n);
        let angle = match arc.turn {
            Turn::Left => &start + step,
            Turn::Right => &start - step + &turn,
        };
        if let Some([x, y]) = trig::point_at_radians(centre, arc.radius.steps(), &angle) {
            out.push(Point { x, y });
        }
    }
    out
}

/// Refuses a corner (number `corner`) beyond the grid's reach.
fn far(p: Point, corner: usize) -> Result<(), PropertyError> {
    if p.x.unsigned_abs() > LIMIT.steps().unsigned_abs()
        || p.y.unsigned_abs() > LIMIT.steps().unsigned_abs()
    {
        return Err(PropertyError::Far { corner });
    }
    Ok(())
}

/// Refuses a count of sides outside 1 to [`MOST_SIDES`].
fn count(n: usize) -> Result<(), PropertyError> {
    if n == 0 || n > MOST_SIDES {
        return Err(PropertyError::SideCount { count: n });
    }
    Ok(())
}

/// Refuses a length of side `side` not above zero or above [`MOST_LENGTH`].
fn positive(length: Length, side: usize, what: &'static str) -> Result<(), PropertyError> {
    if length.steps() <= 0 || length > MOST_LENGTH {
        return Err(PropertyError::Length { side, what });
    }
    Ok(())
}

/// The square of the distance between two corners, in square steps.
fn chord2(a: Point, b: Point) -> i128 {
    let dx = i128::from(b.x) - i128::from(a.x);
    let dy = i128::from(b.y) - i128::from(a.y);
    dx * dx + dy * dy
}

/// The whole square root of `n`, the nearest whole number (`n` not below zero).
fn root(n: i128) -> i64 {
    let big = BigInt::from(n.max(0)) << 2u32;
    // sqrt(4n) rounded down, halved and rounded: the nearest whole number to sqrt(n).
    let twice = big.sqrt();
    i64::try_from(&((twice + 1) >> 1u32)).unwrap_or(i64::MAX)
}

/// The least whole radius `r` with `4 r² >= c2`: half the chord, rounded up.
fn least_radius(c2: i128) -> i64 {
    let c2 = BigInt::from(c2.max(0));
    let mut root = c2.sqrt();
    if &root * &root < c2 {
        root += 1;
    }
    i64::try_from(&((root + 1) >> 1u32)).unwrap_or(i64::MAX)
}

/// A side's length, the nearest step: its chord, or its arc's length.
fn side_length(from: Point, side: Side) -> i64 {
    let c2 = chord2(from, side.to);
    match side.arc {
        None => root(c2),
        Some(arc) => {
            let r = BigInt::from(arc.radius.steps());
            let sweep = sweep(c2, arc);
            let length = (r * sweep + (BigInt::from(1) << (WORK - 1))) >> WORK;
            i64::try_from(&length).unwrap_or(i64::MAX)
        }
    }
}

/// An arc's sweep in radians in the working's fixed point.
fn sweep(c2: i128, arc: Arc) -> BigInt {
    let r = BigInt::from(arc.radius.steps());
    let c2 = BigInt::from(c2);
    let rest = (&r * &r * BigInt::from(4) - &c2).max(BigInt::ZERO);
    // Half the short sweep: atan of the half chord over the distance from the centre, both
    // scaled by 2^WORK so the arctangent sees them to the working's bits.
    let half = trig::direction(&(rest << (2 * WORK)).sqrt(), &(c2 << (2 * WORK)).sqrt())
        .unwrap_or_default();
    let short = half * BigInt::from(2);
    if arc.large {
        trig::radians_of(FULL_TURN).unwrap_or_default() - short
    } else {
        short
    }
}

/// Twice the area between an arc and its chord, in square steps in the working's fixed point:
/// `r²θ - r² sin θ`, where `r² sin θ` is the chord times the centre's distance from it, `c h`,
/// for a short arc, and its negative for a long one.
fn twice_segment(c2: i128, arc: Arc) -> BigInt {
    let r = BigInt::from(arc.radius.steps());
    let big_c2 = BigInt::from(c2);
    let rest = (&r * &r * BigInt::from(4) - &big_c2).max(BigInt::ZERO);
    // c h = sqrt(c² (4r² - c²)) / 2.
    let ch = ((big_c2 * rest) << (2 * WORK)).sqrt() >> 1u32;
    let sector = &r * &r * sweep(c2, arc);
    if arc.large { sector + ch } else { sector - ch }
}

/// A table's sides, worked from its rows from `start`; with `close`, a last side back to it.
fn worked(start: Point, rows: &[Row], close: bool) -> Result<Vec<Side>, PropertyError> {
    count(rows.len().saturating_add(usize::from(close)))?;
    let mut sides = Vec::with_capacity(rows.len().saturating_add(1));
    let mut at = start;
    for (k, row) in rows.iter().enumerate() {
        let number = k.saturating_add(1);
        positive(row.distance, number, "distance")?;
        let leg = trig::point_at([0, 0], row.distance.steps(), row.bearing.angle_from_x())
            .ok_or(PropertyError::Far { corner: number })?;
        let to = Point {
            x: at
                .x
                .checked_add(leg[0])
                .ok_or(PropertyError::Far { corner: number })?,
            y: at
                .y
                .checked_add(leg[1])
                .ok_or(PropertyError::Far { corner: number })?,
        };
        let arc = match row.arc {
            None => None,
            Some((radius, turn)) => {
                positive(radius, number, "radius")?;
                if radius.steps().saturating_mul(2) < row.distance.steps() {
                    return Err(PropertyError::RadiusShort { side: number });
                }
                // The rounded ends may stand a hair further apart than the chord given; the
                // radius then grows to the least whole step that reaches half the chord between
                // them, the arc a half circle (to within a step).
                let radius = Length::from_steps(radius.steps().max(least_radius(chord2(at, to))));
                Some(Arc {
                    radius,
                    turn,
                    large: false,
                })
            }
        };
        sides.push(Side { to, arc });
        at = to;
    }
    if close {
        if at == start {
            return Err(PropertyError::ClosedAlready);
        }
        sides.push(Side {
            to: start,
            arc: None,
        });
    }
    Ok(sides)
}

/// The sign of the cross product of `b - a` and `c - a`.
fn orient(a: Point, b: Point, c: Point) -> i32 {
    let cross = (i128::from(b.x) - i128::from(a.x)) * (i128::from(c.y) - i128::from(a.y))
        - (i128::from(b.y) - i128::from(a.y)) * (i128::from(c.x) - i128::from(a.x));
    match cross.cmp(&0) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

/// Whether `c`, on the line through `a` and `b`, lies on the segment between them.
fn within(a: Point, b: Point, c: Point) -> bool {
    a.x.min(b.x) <= c.x && c.x <= a.x.max(b.x) && a.y.min(b.y) <= c.y && c.y <= a.y.max(b.y)
}

/// Whether the segments `a b` and `c d` meet at all, ends included.
fn meet(a: Point, b: Point, c: Point, d: Point) -> bool {
    let (o1, o2, o3, o4) = (
        orient(a, b, c),
        orient(a, b, d),
        orient(c, d, a),
        orient(c, d, b),
    );
    // Each sign is -1, 0 or 1: a product of -1 is two ends on either side, strictly.
    if o1 * o2 == -1 && o3 * o4 == -1 {
        return true;
    }
    (o1 == 0 && within(a, b, c))
        || (o2 == 0 && within(a, b, d))
        || (o3 == 0 && within(c, d, a))
        || (o4 == 0 && within(c, d, b))
}

/// Refuses straight sides that cross or touch away from a shared corner, and a side that folds
/// back over the one before it.
fn crossings(start: Point, sides: &[Side]) -> Result<(), PropertyError> {
    let mut from = start;
    let mut segments = Vec::with_capacity(sides.len());
    for side in sides {
        segments.push((from, side.to, side.arc.is_none()));
        from = side.to;
    }
    let closed = from == start;
    let n = segments.len();
    for (i, &(a, b, straight_i)) in segments.iter().enumerate() {
        for (j, &(c, d, straight_j)) in segments.iter().enumerate().skip(i.saturating_add(1)) {
            let next = j == i.saturating_add(1);
            let wraps = closed && i == 0 && j.saturating_add(1) == n;
            if !(straight_i && straight_j) {
                continue;
            }
            if next || wraps {
                // They share one corner; they overlap only when collinear and turning back.
                let (shared, far_i, far_j) = if next { (b, a, d) } else { (a, b, c) };
                if orient(shared, far_i, far_j) == 0 {
                    let dot = (i128::from(far_i.x) - i128::from(shared.x))
                        * (i128::from(far_j.x) - i128::from(shared.x))
                        + (i128::from(far_i.y) - i128::from(shared.y))
                            * (i128::from(far_j.y) - i128::from(shared.y));
                    if dot.signum() == 1 {
                        return Err(PropertyError::FoldsBack {
                            side: if next { j } else { i }.saturating_add(1),
                        });
                    }
                }
                continue;
            }
            if meet(a, b, c, d) {
                return Err(PropertyError::Cross {
                    first: i.saturating_add(1),
                    second: j.saturating_add(1),
                });
            }
        }
    }
    Ok(())
}

/// `[x, y]` of a point.
fn point_value(p: Point) -> Value {
    json!([p.x, p.y])
}

/// A point `[x, y]`, or why not.
fn point_of(value: &Value, what: &str) -> Result<Point, PropertyError> {
    let bad = || PropertyError::Malformed(format!("its {what} is not [x, y]"));
    let pair = value.as_array().filter(|l| l.len() == 2).ok_or_else(bad)?;
    match (
        pair.first().and_then(Value::as_i64),
        pair.get(1).and_then(Value::as_i64),
    ) {
        (Some(x), Some(y)) => Ok(Point { x, y }),
        _ => Err(bad()),
    }
}

/// A stored length, or why not.
fn length_of(value: Option<&Value>, what: &str) -> Result<Length, PropertyError> {
    value
        .and_then(Value::as_str)
        .and_then(read_length)
        .ok_or_else(|| PropertyError::Malformed(format!("its {what} is not a stored length")))
}

/// A stored turn, or why not.
fn turn_of(value: Option<&Value>) -> Result<Turn, PropertyError> {
    value
        .and_then(Value::as_str)
        .and_then(Turn::of_word)
        .ok_or_else(|| PropertyError::Malformed("a turn is left or right".to_owned()))
}

/// The recipe of a property line.
#[must_use]
pub fn property_recipe(line: &PropertyLine) -> Recipe {
    let mut args = BTreeMap::new();
    args.insert(START_ARG.to_owned(), point_value(line.start));
    match &line.form {
        Form::Sketch(sides) => {
            let sides = sides
                .iter()
                .map(|side| {
                    let mut o = Map::new();
                    o.insert("to".to_owned(), point_value(side.to));
                    if let Some(arc) = side.arc {
                        o.insert("radius".to_owned(), Value::String(write_length(arc.radius)));
                        o.insert("turn".to_owned(), json!(arc.turn.word()));
                        o.insert("large".to_owned(), json!(arc.large));
                    }
                    Value::Object(o)
                })
                .collect();
            args.insert(SIDES_ARG.to_owned(), Value::Array(sides));
        }
        Form::Table { rows, close } => {
            let rows = rows
                .iter()
                .map(|row| {
                    let mut o = Map::new();
                    o.insert(
                        "distance".to_owned(),
                        Value::String(write_length(row.distance)),
                    );
                    o.insert("bearing".to_owned(), Value::String(row.bearing.stored()));
                    if let Some((radius, turn)) = row.arc {
                        o.insert("radius".to_owned(), Value::String(write_length(radius)));
                        o.insert("turn".to_owned(), json!(turn.word()));
                    }
                    Value::Object(o)
                })
                .collect();
            args.insert(ROWS_ARG.to_owned(), Value::Array(rows));
            args.insert(CLOSE_ARG.to_owned(), json!(close));
        }
    }
    args.insert(
        SETBACKS_ARG.to_owned(),
        Value::Array(
            line.setbacks
                .iter()
                .map(|s| Value::String(write_length(*s)))
                .collect(),
        ),
    );
    let mut recipe = Recipe::construct(PROPERTY_OP, args);
    recipe.op_version = OP_VERSION;
    recipe
}

/// A property line's recipe read back: exactly [`property_recipe`]'s form, every argument in its
/// one spelling, and the line checked.
///
/// # Errors
/// [`PropertyError::Malformed`] for a recipe that is not a property line's of this version or not
/// in its one spelling; any refusal of [`PropertyLine::new`].
pub fn line_of(recipe: &Recipe) -> Result<PropertyLine, PropertyError> {
    if recipe.owner != "construct" || recipe.op != PROPERTY_OP || recipe.op_version != OP_VERSION {
        return Err(PropertyError::Malformed(format!(
            "a {} recipe of version {} is not a {PROPERTY_OP} recipe of version {OP_VERSION}",
            recipe.op, recipe.op_version
        )));
    }
    let start = point_of(recipe.args.get(START_ARG).unwrap_or(&Value::Null), "start")?;
    let list = |key: &str| {
        recipe
            .args
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| PropertyError::Malformed(format!("the recipe has no list of {key}")))
    };
    let form = if recipe.args.contains_key(SIDES_ARG) {
        let mut sides = Vec::new();
        for side in list(SIDES_ARG)? {
            let arc = match side.get("radius") {
                None => None,
                Some(radius) => Some(Arc {
                    radius: length_of(Some(radius), "radius")?,
                    turn: turn_of(side.get("turn"))?,
                    large: side.get("large").and_then(Value::as_bool).ok_or_else(|| {
                        PropertyError::Malformed("an arc's large is true or false".to_owned())
                    })?,
                }),
            };
            sides.push(Side {
                to: point_of(side.get("to").unwrap_or(&Value::Null), "side's end")?,
                arc,
            });
        }
        Form::Sketch(sides)
    } else {
        let mut rows = Vec::new();
        for row in list(ROWS_ARG)? {
            let bearing = row
                .get("bearing")
                .and_then(Value::as_str)
                .and_then(Bearing::from_stored)
                .ok_or_else(|| {
                    PropertyError::Malformed("a bearing is not a stored angle".to_owned())
                })?;
            let arc = match row.get("radius") {
                None => None,
                Some(radius) => Some((
                    length_of(Some(radius), "radius")?,
                    turn_of(row.get("turn"))?,
                )),
            };
            rows.push(Row {
                distance: length_of(row.get("distance"), "distance")?,
                bearing,
                arc,
            });
        }
        let close = recipe
            .args
            .get(CLOSE_ARG)
            .and_then(Value::as_bool)
            .ok_or_else(|| PropertyError::Malformed("its close is true or false".to_owned()))?;
        Form::Table { rows, close }
    };
    let mut setbacks = Vec::new();
    for setback in list(SETBACKS_ARG)? {
        setbacks.push(length_of(Some(setback), "setback")?);
    }
    let line = PropertyLine::new(start, form, setbacks)?;
    if property_recipe(&line) != *recipe {
        return Err(PropertyError::Malformed(
            "the property line's recipe is not in its one spelling".to_owned(),
        ));
    }
    Ok(line)
}

/// Whether a record is a property line.
#[must_use]
pub fn is_property(record: &Element) -> bool {
    record.kind == PROPERTY_KIND
}

/// A property line's record, named `name`.
#[must_use]
pub fn property_record(id: &Id, document: &Id, name: &str, line: &PropertyLine) -> Element {
    let mut props = BTreeMap::new();
    props.insert(CATEGORY_KEY.to_owned(), PROPERTY_LINES.0.to_string());
    Element {
        id: id.clone(),
        document: document.clone(),
        kind: PROPERTY_KIND.to_owned(),
        name: name.to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: property_recipe(line),
        props,
        references: Vec::new(),
    }
}

/// A property line's record read.
///
/// # Errors
/// [`PropertyError::NotAProperty`] for a record of another kind; any refusal of [`line_of`].
pub fn property_of(record: &Element) -> Result<PropertyLine, PropertyError> {
    if !is_property(record) {
        return Err(PropertyError::NotAProperty(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    line_of(&record.recipe)
}
