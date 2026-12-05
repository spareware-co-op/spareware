//! What the tests share: IDs, lengths, points, and the sites the tests draw.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; each test file uses part of this fixture"
)]

use construct_materials::MaterialId;
use construct_params::{Length, Value as Param};
use construct_site::{ContourRule, DEFAULT_MATERIAL, DEFAULT_THICKNESS, Points, Site, SitePoint};
use construct_solver::Point;
use kit_core::Id;

/// Grid steps in one millimetre.
pub const MM: i64 = 6_400;

/// Text as an ID.
pub fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// Whole millimetres as a length.
pub fn mm(mm: i64) -> Length {
    Length::checked_from_mm(mm).unwrap()
}

/// A length in construct-params' stored spelling.
pub fn stored(length: Length) -> String {
    Param::Length(length).stored()
}

/// A point `name` at `x`, `y` millimetres in plan and `z` millimetres of elevation.
pub fn pt(name: &str, x: i64, y: i64, z: i64) -> SitePoint {
    SitePoint {
        id: id(name),
        at: Point {
            x: x * MM,
            y: y * MM,
        },
        elevation: mm(z),
    }
}

/// A point `name` at `x`, `y`, `z` grid steps.
pub fn steps(name: &str, x: i64, y: i64, z: i64) -> SitePoint {
    SitePoint {
        id: id(name),
        at: Point { x, y },
        elevation: Length::from_steps(z),
    }
}

/// Points of `[x, y, z]` millimetres, named `p0`, `p1`, ... in order.
pub fn points_mm(at: &[[i64; 3]]) -> Points {
    Points::new(
        at.iter()
            .enumerate()
            .map(|(n, [x, y, z])| pt(&format!("p{n}"), *x, *y, *z))
            .collect(),
    )
    .unwrap()
}

/// Points of `[x, y, z]` grid steps, named `p0`, `p1`, ... in order.
pub fn points_steps(at: &[[i64; 3]]) -> Points {
    Points::new(
        at.iter()
            .enumerate()
            .map(|(n, [x, y, z])| steps(&format!("p{n}"), *x, *y, *z))
            .collect(),
    )
    .unwrap()
}

/// `[x, y, z]` millimetres as grid steps.
pub fn s3(p: [i64; 3]) -> [i64; 3] {
    p.map(|v| v * MM)
}

/// `[x, y]` millimetres as grid steps.
pub fn s2(p: [i64; 2]) -> [i64; 2] {
    p.map(|v| v * MM)
}

/// A material's ID.
pub fn material(text: &str) -> MaterialId {
    MaterialId::parse(text).unwrap()
}

/// A site of these points with the defaults: 1 m thick, average earth, a contour every metre and
/// every fifth major.
pub fn site(points: Points) -> Site {
    Site::new(
        points,
        DEFAULT_THICKNESS,
        material(DEFAULT_MATERIAL),
        ContourRule::DEFAULT,
    )
    .unwrap()
}

/// A square grid of `n` by `n` points `spacing` millimetres apart, the point at column `i`, row
/// `j` at `z(i, j)` millimetres.
pub fn grid(n: i64, spacing: i64, z: impl Fn(i64, i64) -> i64) -> Vec<[i64; 3]> {
    let mut out = Vec::new();
    for i in 0..n {
        for j in 0..n {
            out.push([i * spacing, j * spacing, z(i, j)]);
        }
    }
    out
}

/// Twice the signed area of `a`, `b`, `c` in plan: above zero anticlockwise.
pub fn orient(a: [i64; 3], b: [i64; 3], c: [i64; 3]) -> i128 {
    let [ax, ay, bx, by, cx, cy] = [a[0], a[1], b[0], b[1], c[0], c[1]].map(i128::from);
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}
