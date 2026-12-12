//! A slab's outline tied to walls (piece A173, plan jobs 28.12 and 28.6; construct-standard 04,
//! "Ceiling" and "Floor", read from the other program's 2027 on 12 Dec 2026): an edge of a floor's
//! or a ceiling's boundary may lie on a wall's face, and then it follows that wall, as a line
//! picked from a wall (Pick Walls) and an Automatic Ceiling's lines do there.
//!
//! A [`WallTie`] says which wall, which side of it (its exterior or its interior), which face on
//! that side (the core's, Extend into wall, or the finish face), and how far from that face the
//! edge runs (`offset`, positive into the slab, away from the wall, as Pick Walls' Offset). The
//! ties are held in the slab's recipe beside its boundary ([`TIES_ARG`], keyed by edge ID), so the
//! boundary keeps its one stored spelling and every reader of it reads it as before.
//!
//! [`reshaped`] is the outline once the tied edges' lines are found again (by the server, from the
//! walls as they now stand): each corner of a loop goes to where the line of the edge before it and
//! the line of the edge from it cross ([`crate::lines::crossing`], to the nearest grid step, rounded
//! once), an edge with no tie keeping the line through its own two corners; where the two lines run
//! side by side the corner stays where it was. So the edges along a moved wall go with it and the
//! edges meeting them lengthen or shorten to meet them, as in the other program. Every edge keeps
//! its ID, and the new outline is checked as any outline is.

use crate::boundary::{Boundary, Corner, Ring};
use crate::error::SlabError;
use crate::lines::crossing;
use crate::stored::{read_length, write_length};
use construct_model::geometry::Recipe;
use construct_params::Length;
use construct_solver::Point;
use kit_core::Id;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The recipe argument that holds a slab's ties, by edge ID.
pub const TIES_ARG: &str = "ties";

/// An edge's tie to a wall.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallTie {
    /// The wall.
    pub wall: Id,
    /// The wall's side the edge is on: its exterior (`true`) or its interior.
    pub exterior: bool,
    /// The core's face on that side (`true`, Extend into wall) or the finish face.
    pub core: bool,
    /// How far from that face the edge runs, into the slab (away from the wall).
    pub offset: Length,
}

impl WallTie {
    /// Its stored form: `{"wall":<ID>,"exterior":bool,"core":bool,"offset":<length>}`.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "wall": self.wall.to_string(),
            "exterior": self.exterior,
            "core": self.core,
            "offset": write_length(self.offset),
        })
    }

    /// Reads [`WallTie::to_value`]'s form; anything else is refused, never repaired.
    ///
    /// # Errors
    /// [`SlabError::Malformed`] for a value not in its one spelling.
    pub fn from_value(value: &Value) -> Result<Self, SlabError> {
        let bad = || {
            SlabError::Malformed(
                "a wall tie is its wall, side, face and offset, and nothing else".to_owned(),
            )
        };
        let object = value.as_object().filter(|o| o.len() == 4).ok_or_else(bad)?;
        let flag = |key: &str| object.get(key).and_then(Value::as_bool).ok_or_else(bad);
        Ok(Self {
            wall: object
                .get("wall")
                .and_then(Value::as_str)
                .and_then(|text| Id::parse(text).ok())
                .ok_or_else(bad)?,
            exterior: flag("exterior")?,
            core: flag("core")?,
            offset: object
                .get("offset")
                .and_then(Value::as_str)
                .and_then(read_length)
                .ok_or_else(bad)?,
        })
    }
}

/// A slab's ties, by the ID of the edge each ties.
pub type Ties = BTreeMap<Id, WallTie>;

/// The stored form of `ties`, or `None` for none (the argument is left out).
#[must_use]
pub fn ties_value(ties: &Ties) -> Option<Value> {
    if ties.is_empty() {
        return None;
    }
    let mut out = Map::new();
    for (edge, tie) in ties {
        out.insert(edge.to_string(), tie.to_value());
    }
    Some(Value::Object(out))
}

/// The ties a recipe's [`TIES_ARG`] holds (none when it holds none).
///
/// # Errors
/// [`SlabError::Malformed`] for a value not in its one spelling, or an edge ID that is not one.
pub fn ties_of(args: &BTreeMap<String, Value>) -> Result<Ties, SlabError> {
    let Some(value) = args.get(TIES_ARG) else {
        return Ok(Ties::new());
    };
    let object = value
        .as_object()
        .filter(|o| !o.is_empty())
        .ok_or_else(|| SlabError::Malformed("ties are one or more edges' ties".to_owned()))?;
    let mut ties = Ties::new();
    for (edge, tie) in object {
        let id = Id::parse(edge)
            .map_err(|_| SlabError::Malformed(format!("{edge:?} is not an edge's ID")))?;
        ties.insert(id, WallTie::from_value(tie)?);
    }
    Ok(ties)
}

/// The ties of `ties` whose edges `boundary` still has: an edge gone takes its tie with it.
#[must_use]
pub fn kept_on(ties: &Ties, boundary: &Boundary) -> Ties {
    let edges: Vec<Id> = boundary
        .profile()
        .into_iter()
        .flatten()
        .map(|(id, _)| id)
        .collect();
    ties.iter()
        .filter(|(edge, _)| edges.contains(edge))
        .map(|(edge, tie)| (edge.clone(), tie.clone()))
        .collect()
}

/// `boundary` with each edge named in `lines` run along its line (two points on it, in grid
/// steps), as the module header says. An edge not named keeps its own line.
///
/// # Errors
/// Any refusal of [`Boundary::from_corners`] of the new corners (a loop that crosses itself, two
/// corners on one point), and [`SlabError::OutOfRange`] where a crossing is beyond what a point
/// holds.
pub fn reshaped(
    boundary: &Boundary,
    lines: &BTreeMap<Id, (Point, Point)>,
) -> Result<Boundary, SlabError> {
    let mut rings = Vec::with_capacity(boundary.holes().len().saturating_add(1));
    let all = std::iter::once(Ring::Outer).chain((0..boundary.holes().len()).map(Ring::Hole));
    for ring in all {
        let corners = boundary.corners(ring).ok_or(SlabError::OutOfRange)?;
        let last = corners.len().checked_sub(1).ok_or(SlabError::OutOfRange)?;
        let previous = |k: usize| if k == 0 { last } else { k.saturating_sub(1) };
        let next = |k: usize| if k == last { 0 } else { k.saturating_add(1) };
        // The line each edge runs along now: its tie's, else through its own two corners.
        let line_of = |k: usize| -> Option<(Point, Point)> {
            let (id, from) = corners.get(k)?;
            if let Some(line) = lines.get(id) {
                return Some(*line);
            }
            let (_, to) = corners.get(next(k))?;
            Some((*from, *to))
        };
        let mut moved = Vec::with_capacity(corners.len());
        for (k, (id, at)) in corners.iter().enumerate() {
            // Only a corner of a tied edge moves; the others stay exactly where they are.
            let tied = lines.contains_key(id)
                || corners
                    .get(previous(k))
                    .is_some_and(|(before, _)| lines.contains_key(before));
            let corner = match (tied, line_of(previous(k)), line_of(k)) {
                (true, Some(before), Some(from)) => crossing(before, from).unwrap_or(*at),
                _ => *at,
            };
            moved.push(Corner {
                id: Some(id.clone()),
                at: corner,
            });
        }
        rings.push(moved);
    }
    let mut rings = rings.into_iter();
    let outer = rings.next().unwrap_or_default();
    let holes: Vec<Vec<Corner>> = rings.collect();
    Boundary::from_corners(&outer, &holes)
}

/// `recipe` with a slab's ties (their stored form, [`ties_value`]) put back, or none.
pub(crate) fn put_ties(recipe: &mut Recipe, ties: Option<Value>) {
    match ties {
        Some(value) => {
            recipe.args.insert(TIES_ARG.to_owned(), value);
        }
        None => {
            recipe.args.remove(TIES_ARG);
        }
    }
}
