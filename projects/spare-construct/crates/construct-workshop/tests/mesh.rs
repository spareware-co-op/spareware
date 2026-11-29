//! The triangles the page draws for a body (`src/mesh.rs`): closed, facing outwards, the body's own
//! volume, inside the kernel's box of it. Written against the answer's own fields, so the same
//! tests judge the mesh when the kernel's display mesh (G288) replaces the interim one.

use std::collections::BTreeMap;

use construct_workshop::build_part;
use serde_json::{Value, json};

fn bracket() -> Value {
    serde_json::from_str(include_str!("bracket.json")).unwrap()
}

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}

fn point(flat: &[f64], i: usize) -> [f64; 3] {
    [flat[i * 3], flat[i * 3 + 1], flat[i * 3 + 2]]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The bodies of a part, as the answer gives them.
fn bodies(part: &Value) -> Vec<Value> {
    let a = serde_json::to_value(build_part(part)).unwrap();
    a["bodies"].as_array().unwrap().clone()
}

/// A part of one cylinder, off the origin.
fn cylinder_part() -> Value {
    json!({
        "params": [],
        "features": [
            { "id": "s1", "type": "sketch", "name": "Circle", "z": 0, "shape": "circle", "r": 12.5, "cx": 10, "cy": -5 },
            { "id": "e1", "type": "extrude", "name": "Boss", "sketch": "s1", "depth": 20, "op": "new" }
        ],
        "end": 2
    })
}

fn check_body(b: &Value, round: bool) {
    let m = &b["mesh"];
    let positions = numbers(&m["positions"]);
    let normals = numbers(&m["normals"]);
    let triangles: Vec<usize> = m["triangles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| usize::try_from(x.as_u64().unwrap()).unwrap())
        .collect();
    let id = &b["id"];
    assert!(!positions.is_empty(), "{id} has triangles");
    assert_eq!(
        positions.len(),
        normals.len(),
        "{id}: one normal a position"
    );
    assert_eq!(triangles.len() % 3, 0, "{id}");
    let count = positions.len() / 3;
    assert!(
        triangles.iter().all(|&i| i < count),
        "{id}: indices in range"
    );

    // The body's own volume, from the triangles (the divergence theorem): positive means outwards.
    let mut six_volume = 0.0;
    // Each edge, by its end points, is used once each way: the surface is closed and consistent.
    let mut edges: BTreeMap<([i64; 3], [i64; 3]), i32> = BTreeMap::new();
    let key = |p: [f64; 3]| p.map(|c| (c * 1e4).round() as i64);
    for t in triangles.chunks(3) {
        let (a, b2, c) = (
            point(&positions, t[0]),
            point(&positions, t[1]),
            point(&positions, t[2]),
        );
        six_volume += dot(a, cross(b2, c));
        let face = cross(sub(b2, a), sub(c, a));
        // the normals the page lights by agree with the triangle's own side
        for &i in t {
            assert!(
                dot(face, point(&normals, i)) > 0.0,
                "{id}: a triangle faces its normals"
            );
        }
        for (p, q) in [(a, b2), (b2, c), (c, a)] {
            *edges.entry((key(p), key(q))).or_default() += 1;
        }
    }
    let volume = b["volume"].as_f64().unwrap();
    let from_triangles = six_volume / 6.0;
    let tolerance = if round { 3e-3 } else { 1e-9 };
    assert!(
        (from_triangles - volume).abs() <= tolerance * volume.abs().max(1.0),
        "{id}: triangles hold {from_triangles}, the kernel {volume}"
    );
    // A cylinder's side and ends meet at shared rim points, so every directed edge has its reverse.
    for ((p, q), n) in &edges {
        assert_eq!(*n, 1, "{id}: an edge is used once in its direction");
        assert_eq!(
            edges.get(&(*q, *p)),
            Some(&1),
            "{id}: and once the other way"
        );
        let _ = p;
    }

    // Inside the kernel's box of the body.
    let (lo, hi) = (numbers(&b["bbox"][0]), numbers(&b["bbox"][1]));
    for i in 0..count {
        let p = point(&positions, i);
        for k in 0..3 {
            assert!(
                p[k] >= lo[k] - 1e-6 && p[k] <= hi[k] + 1e-6,
                "{id}: corner {i} inside the kernel's box on axis {k}"
            );
        }
    }
    // The edges are pairs of points on the body.
    let lines = numbers(&m["edges"]);
    assert!(
        !lines.is_empty() && lines.len().is_multiple_of(6),
        "{id}: edges come in pairs of points"
    );
}

#[test]
fn every_body_of_the_sample_bracket_has_closed_outward_triangles() {
    let all = bodies(&bracket());
    assert_eq!(all.len(), 6);
    for b in &all {
        check_body(b, b["kind"] == "cylinder");
    }
}

#[test]
fn a_cylinder_is_a_closed_ring_of_sides_with_the_circles_box() {
    let all = bodies(&cylinder_part());
    assert_eq!(all.len(), 1);
    assert_eq!(all[0]["kind"], "cylinder");
    check_body(&all[0], true);
}
