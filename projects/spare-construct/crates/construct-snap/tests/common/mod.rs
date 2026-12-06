//! What the snap tests share: items and questions in millimetres or steps, an oracle in floating
//! point that a rounded point is checked against, a kind as the page reads it, and the strokes a
//! glyph is described with.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_grids::Point;
use construct_params::Length;
use construct_snap::shapes::{Arc, Circle, Dot, Line, Segment};
use construct_snap::{Ask, Item, Of, Scene, Snap, Sweep, Track, kinds_json};
use serde_json::{Value, json};

/// Grid steps in a millimetre.
pub const MM: i64 = 6_400;

/// No snaps, to compare an answer with so that a failure shows what was found.
pub const NO_SNAPS: [Snap; 0] = [];

/// No points, likewise.
pub const NO_POINTS: [[i64; 2]; 0] = [];

/// A point of whole steps.
pub fn st(x: i64, y: i64) -> Point {
    Point::new(Length::from_steps(x), Length::from_steps(y))
}

/// A point of whole millimetres.
pub fn mm(x: i64, y: i64) -> Point {
    st(x * MM, y * MM)
}

/// A point's steps.
pub fn xy(point: Point) -> [i64; 2] {
    [point.x.steps(), point.y.steps()]
}

pub fn segment(of: Of, from: Point, to: Point) -> Item {
    Item::new(of, Segment::new(from, to).unwrap())
}

pub fn wall(from: Point, to: Point) -> Item {
    segment(Of::ELEMENT, from, to)
}

pub fn circle(of: Of, centre: Point, radius: i64) -> Item {
    Item::new(of, Circle::new(centre, Length::from_steps(radius)).unwrap())
}

pub fn arc(of: Of, centre: Point, radius: i64, start: Point, end: Point) -> Item {
    Item::new(
        of,
        Arc::new(
            centre,
            Length::from_steps(radius),
            start,
            end,
            Sweep::Anticlockwise,
        )
        .unwrap(),
    )
}

pub fn clockwise(of: Of, centre: Point, radius: i64, start: Point, end: Point) -> Item {
    Item::new(
        of,
        Arc::new(
            centre,
            Length::from_steps(radius),
            start,
            end,
            Sweep::Clockwise,
        )
        .unwrap(),
    )
}

pub fn point(of: Of, at: Point) -> Item {
    Item::new(of, Dot::new(at).unwrap())
}

/// A whole line, with no ends, through a point along a direction.
pub fn whole_line(of: Of, through: Point, direction: [i64; 2]) -> Item {
    Item::new(of, Line::new(through, direction).unwrap())
}

/// A kind as the page reads it ([`kinds_json`]): found by its id, not by its place in the list;
/// null when there is none.
pub fn kind_json(id: &str) -> Value {
    let all: Value = serde_json::from_str(&kinds_json()).unwrap();
    all.get("kinds")
        .and_then(Value::as_array)
        .and_then(|kinds| kinds.iter().find(|kind| kind.get("id") == Some(&json!(id))))
        .cloned()
        .unwrap_or(Value::Null)
}

/// A glyph's stroke through these points, in order.
pub fn stroke_line(points: &[[i64; 2]]) -> Value {
    json!({ "line": points })
}

/// A glyph's closed outline through these points.
pub fn stroke_loop(points: &[[i64; 2]]) -> Value {
    json!({ "loop": points })
}

/// A glyph's circle.
pub fn stroke_ring(centre: [i64; 2], radius: i64) -> Value {
    json!({ "ring": { "centre": centre, "radius": radius } })
}

/// The first value two of `values` share, if any: how the tests see that ids, keys, ranks and
/// shapes' names are each unique.
pub fn first_shared<T: Ord + Copy>(values: impl IntoIterator<Item = T>) -> Option<T> {
    let mut seen = std::collections::BTreeSet::new();
    values.into_iter().find(|&value| !seen.insert(value))
}

/// A question at `pointer` within `reach` steps with only `kinds` on.
pub fn ask(pointer: Point, reach: i64, kinds: &[&str]) -> Ask {
    let mut ask = Ask::new(pointer, Length::from_steps(reach));
    ask.kinds = kinds.iter().map(|k| (*k).to_owned()).collect();
    ask
}

pub fn with_from(mut ask: Ask, from: Point) -> Ask {
    ask.from = Some(from);
    ask
}

pub fn with_tracks(mut ask: Ask, tracks: Vec<Track>) -> Ask {
    ask.tracks = tracks;
    ask
}

pub fn find(items: Vec<Item>, ask: &Ask) -> Vec<Snap> {
    Scene::new(items).find(ask).unwrap()
}

/// Each snap's kind and point in steps, in the order found.
pub fn found(snaps: &[Snap]) -> Vec<(&'static str, [i64; 2])> {
    snaps.iter().map(|s| (s.kind, xy(s.point))).collect()
}

/// The points found, in steps, sorted, whatever their kind.
pub fn points(snaps: &[Snap]) -> Vec<[i64; 2]> {
    let mut all: Vec<[i64; 2]> = snaps.iter().map(|s| xy(s.point)).collect();
    all.sort_unstable();
    all
}

/// Whether a rounded point is the nearest step to a true point worked out in floating point: each
/// coordinate within half a step and the float's error (taken as 1/10,000 of a step), and the
/// float's own rounding when the true value is further than that from a half.
pub fn rounds_to(got: [i64; 2], truth: [f64; 2]) -> bool {
    got.iter().zip(truth).all(|(&g, t)| {
        let off = (g as f64 - t).abs();
        let frac = t - t.floor();
        let near_half = (frac - 0.5).abs() < 1e-4;
        off <= 0.5 + 1e-4 && (near_half || g == (t + 0.5).floor() as i64)
    })
}
