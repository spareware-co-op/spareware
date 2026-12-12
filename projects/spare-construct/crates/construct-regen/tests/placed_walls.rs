//! A wall's place in the model is its placement plus its line: the joins a level's walls are
//! given, and the line a wall is listed by, are the same however that place is split between the
//! two (piece A149: a placement in grid steps).

#![cfg(feature = "server")]
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_params::{Length, Value};
use construct_regen::joins::{self, OnLevel};
use construct_regen::wall_index;
use construct_regen::wall_plan::{Layered, OP};
use kit_core::Id;
use serde_json::json;
use std::collections::BTreeMap;

const MM: i64 = Length::STEPS_PER_MM;

fn q0(steps: i64) -> String {
    Value::Length(Length::from_steps(steps)).stored()
}

/// A one-layer wall 200 mm thick from `start` to `end`, in steps of its own frame.
fn wall(start: [i64; 2], end: [i64; 2]) -> Recipe {
    let mut args = BTreeMap::new();
    args.insert("start".to_owned(), json!([q0(start[0]), q0(start[1])]));
    args.insert("end".to_owned(), json!([q0(end[0]), q0(end[1])]));
    args.insert("height".to_owned(), json!(q0(3000 * MM)));
    args.insert(
        "layers".to_owned(),
        json!([{ "function": "structure", "material": "m", "exterior": q0(100 * MM), "interior": q0(-100 * MM) }]),
    );
    Recipe::construct(OP, args)
}

fn plus(p: [i64; 2], at: [i64; 2]) -> [i64; 2] {
    [p[0] + at[0], p[1] + at[1]]
}

/// A wall's joined outline, in its own frame moved by `at`.
fn outline(recipe: &Recipe, at: [i64; 2]) -> Vec<[i64; 2]> {
    let joined = Layered::of(recipe).unwrap().joined.unwrap();
    joined.outline.iter().map(|p| plus(*p, at)).collect()
}

#[test]
fn walls_placed_apart_are_joined_where_they_stand_in_the_model() {
    // An L: A runs 4000 mm along x from (10000, 5000) mm, B 3000 mm up y from A's end. Each is
    // drawn from its own frame's origin and placed where it starts.
    let (at_a, at_b) = ([10_000 * MM, 5_000 * MM], [14_000 * MM, 5_000 * MM]);
    let (a, b) = (wall([0, 0], [4_000 * MM, 0]), wall([0, 0], [0, 3_000 * MM]));
    let (place_a, place_b) = (
        Placement::from_steps(at_a[0], at_a[1], 0),
        Placement::from_steps(at_b[0], at_b[1], 0),
    );
    let placed = joins::on_level(&[
        OnLevel { id: "A", placement: &place_a, recipe: &a, elevation: None },
        OnLevel { id: "B", placement: &place_b, recipe: &b, elevation: None },
    ]);
    // The same two walls drawn in the model's frame, standing at its origin.
    let (a_m, b_m) = (
        wall(at_a, plus([4_000 * MM, 0], at_a)),
        wall(at_b, plus([0, 3_000 * MM], at_b)),
    );
    let drawn = joins::among(&[("A", &a_m), ("B", &b_m)]);
    assert_eq!(outline(&placed[0], at_a), outline(&drawn[0], [0, 0]));
    assert_eq!(outline(&placed[1], at_b), outline(&drawn[1], [0, 0]));
    // Read as if both stood at the origin they would meet at A's start: not where they are.
    let unplaced = joins::on_level(&[
        OnLevel { id: "A", placement: &Placement::ORIGIN, recipe: &a, elevation: None },
        OnLevel { id: "B", placement: &Placement::ORIGIN, recipe: &b, elevation: None },
    ]);
    assert_ne!(outline(&unplaced[0], at_a), outline(&drawn[0], [0, 0]));
}

#[test]
fn a_wall_is_listed_by_its_line_where_it_stands() {
    let element = Element {
        id: Id::parse("W-1").unwrap(),
        document: Id::parse("doc").unwrap(),
        kind: "wall".to_owned(),
        name: "W-1".to_owned(),
        level: 0,
        placement: Placement::from_mm(10_000, -5_000, 0),
        recipe: wall([0, 0], [4_000 * MM, 300 * MM]),
        props: BTreeMap::new(),
        references: Vec::new(),
    };
    let at = |x: i64, y: i64| [Length::from_steps(x * MM), Length::from_steps(y * MM)];
    assert_eq!(
        wall_index::line_in_model(&element),
        Some([at(10_000, -5_000), at(14_000, -4_700)])
    );
}
