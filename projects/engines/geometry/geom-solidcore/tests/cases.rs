//! The 120 stored cases, run through geom-solidcore (decision 32.70): one test per case, each
//! holding solidcore's answer to the expected answer in `tests/cases.json`, with no case left out
//! and no check loosened.
//!
//! A case solidcore answers wrongly, or one the kernel's checker or this crate's interface cannot
//! yet judge (an entry marked ours), is a named fault in `tests/named-faults.json`: its test still
//! expects the kernel's answer and so fails, by design, and `kernel.yml`'s job `solidcore` passes
//! only when the tests that fail are exactly the named faults. A named fault that starts to pass,
//! or a case that fails without being named, turns the job red.

use std::str::FromStr;
use std::sync::OnceLock;

use bigdecimal::{BigDecimal, Signed, ToPrimitive};
use geom_check::{Level, check};
use geom_make::{RoundInput, cylinder};
use geom_num::{GridStep, P3, Steps};
use geom_op::{OpContext, OpId, OpPath};
use geom_run::{Budget, WorkMeter};
use geom_solidcore::convert::metres;
use geom_solidcore::{Corner, Error, Hole, Modeller, Piece, Profile, Solid};
use serde_json::Value;

/// The case table.
fn table() -> &'static Value {
    static TABLE: OnceLock<Value> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("cases.json")).expect("tests/cases.json is JSON")
    })
}

fn tolerance(key: &str) -> f64 {
    table()["tolerances"][key]
        .as_f64()
        .unwrap_or_else(|| panic!("tolerance {key}"))
}

fn case(id: &str) -> &'static Value {
    table()["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no case {id} in tests/cases.json"))
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

fn p3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}

/// The grid step the table was written for, and of the tests that are not cases: 6.25 nm, on
/// which every length of the table but those of seven cases is a whole number of steps.
const STEP: GridStep = GridStep::Q1;

/// The grids, coarsest first, for a case whose lengths are not all whole numbers of [`STEP`].
const GRIDS: [GridStep; 3] = [GridStep::Q0, GridStep::Q1, GridStep::Q2];

/// The length written `x` metres, read as the exact decimal the table writes (serde_json keeps
/// each number's text, and bigdecimal reads it), as a whole number of steps of `step` if it is
/// exactly one on the grid's range: never a length any part of a step away, and never through an
/// f64.
fn whole(x: &str, step: GridStep) -> Option<i64> {
    let metres = BigDecimal::from_str(x).unwrap_or_else(|e| panic!("{x} is not a decimal: {e}"));
    // A step is `quarter_nm` quarter-nanometres, so a metre is 4e9 / quarter_nm steps: 6.4e6,
    // 1.6e8 or 4e9, each a whole number.
    let per_metre = 4_000_000_000_u64
        .checked_div(u64::from(step.quarter_nm()))
        .expect("a step of at least a quarter-nanometre");
    let n = metres * BigDecimal::from(per_metre);
    let k = n.is_integer().then(|| n.to_i64()).flatten()?;
    P3::new(k, 0, 0).is_ok().then_some(k)
}

/// The length written `x` metres as a whole number of steps of `step`; a length that is not one is
/// refused by name, never rounded.
fn steps(x: &str, step: GridStep) -> i64 {
    whole(x, step).unwrap_or_else(|| panic!("{x} m is not a whole number of steps of {step:?}"))
}

/// The decimal text of the table's number `v`.
fn text(v: &Value) -> String {
    match v {
        Value::Number(x) => x.to_string(),
        _ => panic!("not a number: {v}"),
    }
}

/// Every length of `v`: each number under it, but a plane's normal and a wall's turn, which are
/// directions, and a mitred wall's index.
fn lengths(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Number(_) => out.push(text(v)),
        Value::Array(xs) => xs.iter().for_each(|x| lengths(x, out)),
        Value::Object(o) => o
            .iter()
            .filter(|(k, _)| !["normal", "turn", "wall"].contains(&k.as_str()))
            .for_each(|(_, x)| lengths(x, out)),
        _ => {}
    }
}

/// The profile of one wall of a mitred corner, by what the building program means (decision
/// 32.97), each corner the exact fraction of steps of `step` it is, `(numerators, denominator)`,
/// nothing rounded: two walls of `length` and `thickness` from the shared inner corner at the
/// origin, wall 0 along x with its thickness below it, wall 1 turned by the rational turn whose
/// half-angle has the tangent `n / m` (`turn.tan_half`), its thickness on its outer side, both
/// mitred on the bisector. So with `h = m^2 + n^2`, `c = (m^2 - n^2) / h` and `s = 2 m n / h` the
/// turn's cosine and sine, the mitre's outer corner is `(-t m / n, -t)` and wall 1's far corners
/// are `L (c, s) + t (-s, c)` and `L (c, s)`, each a fraction of whole numbers.
fn mitred_wall(v: &Value, step: GridStep) -> Vec<([i128; 3], i128)> {
    let len = |k: &str| i128::from(steps(&text(&v[k]), step));
    let (l, t) = (len("length"), len("thickness"));
    let tan = &v["turn"]["tan_half"];
    let whole = |x: &Value| i128::from(x.as_i64().expect("a whole number"));
    let (n, m) = (whole(&tan[0]), whole(&tan[1]));
    let (h, c, s) = (m * m + n * n, m * m - n * n, 2 * m * n);
    let inner = ([0, 0, 0], 1);
    let mitre = ([-t * m, -t * n, 0], n);
    match v["wall"].as_i64() {
        Some(0) => vec![inner, mitre, ([l, -t, 0], 1), ([l, 0, 0], 1)],
        Some(1) => vec![
            inner,
            mitre,
            ([l * c - t * s, l * s + t * c, 0], h),
            ([l * c, l * s, 0], h),
        ],
        w => panic!("no mitred wall {w:?}"),
    }
}

/// The grid of the case `c` (the grid is the modeller's parameter): [`STEP`], if every length of
/// the case, its operands' and its plane's point, is a whole number of its steps on its range;
/// otherwise the coarsest grid on which every one is. bool-19, a metre from 1e5 m, is past the
/// range of [`STEP`] and runs on Q0. A case with no such grid is run on the finest, where `steps`
/// refuses by name the length that is not whole: nothing is rounded. Those are isect-15 to
/// isect-20, whose plane holds no point of any grid (`diagonal_planes_hold_no_point_of_any_grid`),
/// and bldg-10, whose wall the table puts at 0.20000010000000001 m.
fn grid_of(c: &Value) -> GridStep {
    let mut all = Vec::new();
    lengths(&c["operands"], &mut all);
    if let Some(at) = c.get("plane").map(|p| &p["at"]) {
        lengths(at, &mut all);
    }
    let fits = |g: GridStep| all.iter().all(|x| whole(x, g).is_some());
    if fits(STEP) {
        return STEP;
    }
    GRIDS.into_iter().find(|&g| fits(g)).unwrap_or(GridStep::Q2)
}

fn grid(v: &Value, step: GridStep) -> P3 {
    let [x, y, z] = [&v[0], &v[1], &v[2]].map(|c| steps(&text(c), step));
    P3::new(x, y, z).expect("a point of the grid")
}

fn length(v: &Value, step: GridStep) -> Steps {
    Steps(u64::try_from(steps(&text(v), step)).expect("a length not below zero"))
}

/// A point in grid steps of `step`, in metres.
fn in_metres(q: [f64; 3], step: GridStep) -> [f64; 3] {
    q.map(|c| c * metres(step))
}

fn from_bits(v: &Value) -> Option<f64> {
    v.as_str()
        .map(|s| f64::from_bits(u64::from_str_radix(s, 16).expect("hex bits")))
}

/// Builds an operand: a primitive, an extrusion, or a boolean of two operands.
fn solid(m: &mut Modeller, v: &Value) -> Result<Solid, Error> {
    for op in ["union", "difference", "intersection"] {
        if let Some(pair) = v.get(op) {
            let a = solid(m, &pair[0])?;
            let b = solid(m, &pair[1])?;
            return boolean(m, op, &a, &b);
        }
    }
    let g = m.step();
    let grid = |v: &Value| grid(v, g);
    let length = |v: &Value| length(v, g);
    match v["shape"].as_str().expect("shape") {
        "cuboid" => {
            let size = &v["size"];
            m.cuboid(
                grid(&v["corner"]),
                [length(&size[0]), length(&size[1]), length(&size[2])],
            )
        }
        "sphere" => m.sphere(grid(&v["centre"]), length(&v["radius"])),
        "cylinder" => m.cylinder(grid(&v["base"]), length(&v["radius"]), length(&v["height"])),
        "cone" => m.cone(
            grid(&v["base"]),
            length(&v["base_radius"]),
            length(&v["top_radius"]),
            length(&v["height"]),
        ),
        "extrusion" => {
            let corners = |v: &Value| -> Vec<Corner> {
                let cs = v.as_array().expect("corners").iter();
                cs.map(|p| Corner::from(grid(p))).collect()
            };
            let holes = v["holes"]
                .as_array()
                .expect("holes")
                .iter()
                .map(|h| match h.get("circle") {
                    Some(c) => Hole::Circle {
                        centre: grid(&c["centre"]),
                        radius: length(&c["radius"]),
                    },
                    None => Hole::Polygon(corners(&h["polygon"])),
                })
                .collect();
            let by = &v["by"];
            let profile = Profile {
                outer: corners(&v["outer"]),
                holes,
            };
            m.extrude(&profile, [0, 1, 2].map(|i| steps(&text(&by[i]), g)))
        }
        "mitred_wall" => {
            let exact = |(num, den): ([i128; 3], i128)| {
                Corner::new(num, den).expect("a corner within the grid's range")
            };
            let profile = Profile {
                outer: mitred_wall(v, g).into_iter().map(exact).collect(),
                holes: Vec::new(),
            };
            m.extrude(&profile, [0, 0, steps(&text(&v["height"]), g)])
        }
        s => panic!("unknown shape {s}"),
    }
}

fn boolean(m: &mut Modeller, op: &str, a: &Solid, b: &Solid) -> Result<Solid, Error> {
    match op {
        "union" => m.union(a, b),
        "difference" => m.difference(a, b),
        "intersection" => m.intersection(a, b),
        _ => panic!("unknown boolean {op}"),
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// The distance of `q` from an exactly known surface (for a solid, from its nearest boundary
/// piece), the expected answer's own surfaces.
fn residual(s: &Value, q: [f64; 3]) -> f64 {
    if let Some(p) = s.get("plane") {
        let n = p3(&p["normal"]);
        return (dot(sub(q, p3(&p["at"])), n) / norm(n)).abs();
    }
    if let Some(p) = s.get("sphere") {
        return (norm(sub(q, p3(&p["centre"]))) - num(&p["radius"])).abs();
    }
    if let Some(p) = s.get("solid_cylinder") {
        let b = p3(&p["base"]);
        let (r, h) = (num(&p["radius"]), num(&p["height"]));
        let rad = ((q[0] - b[0]).powi(2) + (q[1] - b[1]).powi(2)).sqrt();
        let (z0, z1) = (b[2], b[2] + h);
        let side = (rad - r).abs().max((z0 - q[2]).max(q[2] - z1).max(0.0));
        let cap = |z: f64| (q[2] - z).abs().max((rad - r).max(0.0));
        return side.min(cap(z0)).min(cap(z1));
    }
    if let Some(p) = s.get("solid_cone") {
        let b = p3(&p["base"]);
        let (rb, rt, h) = (
            num(&p["base_radius"]),
            num(&p["top_radius"]),
            num(&p["height"]),
        );
        let rad = ((q[0] - b[0]).powi(2) + (q[1] - b[1]).powi(2)).sqrt();
        let t = (q[2] - b[2]) / h;
        let rz = rb + (rt - rb) * t;
        let slope = (rt - rb) / h;
        let side = ((rad - rz) / (1.0 + slope * slope).sqrt())
            .abs()
            .max((-t).max(t - 1.0).max(0.0) * h);
        let cap = |z: f64, rr: f64| (q[2] - z).abs().max((rad - rr).max(0.0));
        return side.min(cap(b[2], rb)).min(cap(b[2] + h, rt));
    }
    panic!("unknown surface {s}")
}

/// The worst residual against both surfaces, and the polyline length, of every piece.
fn sample(m: &Modeller, pieces: &[Piece], surfaces: &Value) -> (f64, f64) {
    let n = tolerance("samples_per_piece") as usize;
    let (mut worst, mut len) = (0.0f64, 0.0);
    for piece in pieces {
        let (t0, t1) = piece.span();
        let mut prev: Option<[f64; 3]> = None;
        for i in 0..=n {
            let t = t0 + (t1 - t0) * (i as f64) / (n as f64);
            let q = in_metres(
                piece.point_at(m, t).expect("a point on the piece"),
                m.step(),
            );
            worst = worst
                .max(residual(&surfaces[0], q))
                .max(residual(&surfaces[1], q));
            if let Some(p) = prev {
                len += norm(sub(q, p));
            }
            prev = Some(q);
        }
    }
    (worst, len)
}

fn run_intersection(c: &Value) {
    let step = grid_of(c);
    let mut m = Modeller::new(step);
    let operands: Vec<Solid> = c["operands"]
        .as_array()
        .expect("operands")
        .iter()
        .map(|o| solid(&mut m, o).expect("operand"))
        .collect();
    let pieces = match c["operation"].as_str() {
        Some("plane_section") => m
            .plane_section(
                &operands[0],
                grid(&c["plane"]["at"], step),
                p3(&c["plane"]["normal"]),
            )
            .expect("plane_section"),
        Some("meet") => {
            m.meet(
                &operands[0],
                &operands[1],
                c["with_points"].as_bool().expect("with_points"),
            )
            .expect("meet")
            .pieces
        }
        o => panic!("unknown operation {o:?}"),
    };
    let (worst, len) = sample(&m, &pieces, &c["surfaces"]);
    assert!(
        worst <= tolerance("max_residual"),
        "{}: a point {worst:e} off a surface",
        c["name"]
    );
    if let Some(exact) = from_bits(&c["length_bits"]) {
        let err = if exact == 0.0 {
            len
        } else {
            (len - exact).abs() / exact
        };
        assert!(
            err <= tolerance("length_relerr"),
            "{}: length {len:?}, expected {exact:?} (relative error {err:e})",
            c["name"]
        );
    }
}

/// A solid's case: a boolean of two operands, or an operation that makes its one operand
/// (`extrude`), judged by the solid's volume and, where given, its face count.
fn run_boolean(c: &Value) {
    let step = grid_of(c);
    let mut m = Modeller::new(step);
    let r = match c["operation"].as_str().expect("operation") {
        "extrude" => solid(&mut m, &c["operands"][0]).expect("the extrusion"),
        op => {
            let a = solid(&mut m, &c["operands"][0]).expect("first operand");
            let b = solid(&mut m, &c["operands"][1]).expect("second operand");
            boolean(&mut m, op, &a, &b).expect("the boolean")
        }
    };
    let faces = m.face_count(&r);
    if let Some(want) = c.get("faces").and_then(Value::as_u64) {
        assert_eq!(faces as u64, want, "{}: faces", c["name"]);
    }
    let exact = from_bits(&c["volume_bits"]).expect("volume_bits");
    if exact == 0.0 && faces == 0 {
        return;
    }
    let v = m.volume(&r).expect("the volume") * metres(step).powi(3);
    let rel = if exact == 0.0 {
        v.abs()
    } else {
        (v - exact).abs() / exact
    };
    let bound = if c["curved"].as_bool().expect("curved") {
        tolerance("volume_relerr_curved")
    } else {
        tolerance("volume_relerr_flat")
    };
    assert!(
        rel <= bound,
        "{}: volume {v:?}, expected {exact:?} (relative error {rel:e})",
        c["name"]
    );
}

fn run(id: &str) {
    let c = case(id);
    match c["operation"].as_str() {
        Some("plane_section" | "meet") => run_intersection(c),
        _ => run_boolean(c),
    }
}

/// The operands are not changed by an operation: a boolean of the same two solids twice gives
/// the same volume, and each operand's own volume is the same after it.
#[test]
fn operands_are_not_consumed() {
    let mut m = Modeller::new(STEP);
    let (zero, half, one) = (
        steps("0", STEP),
        steps("0.5", STEP),
        Steps(steps("1", STEP) as u64),
    );
    let corner = |c: i64| P3::new(c, c, c).expect("a grid point");
    let a = m.cuboid(corner(zero), [one; 3]).expect("a");
    let b = m.cuboid(corner(half), [one; 3]).expect("b");
    let (va, vb) = (
        m.volume(&a).expect("a's volume"),
        m.volume(&b).expect("b's"),
    );
    // One cubic metre, in cubic steps: solidcore's 1.0 over the step cubed.
    assert_eq!(va, 1.0 / metres(STEP) / metres(STEP) / metres(STEP));
    let first = m.union(&a, &b).expect("union");
    let second = m.union(&a, &b).expect("union again");
    assert_eq!(m.volume(&first), m.volume(&second));
    assert_eq!(m.volume(&a), Ok(va));
    assert_eq!(m.volume(&b), Ok(vb));
    assert_eq!(a.body().arenas().faces.len(), 6);
}

/// What solidcore returns is the kernel's body, passed by the kernel's checker: a sphere's is one
/// face, a cylinder's three.
#[test]
fn results_are_the_kernels_bodies() {
    let mut m = Modeller::new(STEP);
    let o = P3::new(0, 0, 0).expect("the origin");
    let r = Steps(steps("0.5", STEP) as u64);
    let ball = m.sphere(o, r).expect("a sphere");
    assert_eq!(ball.body().arenas().faces.len(), 1);
    let can = m.cylinder(o, r, r).expect("a cylinder");
    assert_eq!(can.body().arenas().faces.len(), 3);
}

/// The extrusion takes its loops either way round, the way decided exactly from their corners'
/// whole steps: the square with a square hole of bldg-49, its loops given the other way round, or
/// extruded downwards, is the same solid (volume 9 and 10 faces); and before solidcore is reached
/// it refuses an outer polygon of two corners, a vector in the profile's plane and a hole off it.
#[test]
fn extrude_takes_its_loops_either_way_round() {
    let mut m = Modeller::new(STEP);
    let s = |x: &str| steps(x, STEP);
    let p = |x: &str, y: &str, z: &str| P3::new(s(x), s(y), s(z)).expect("a grid point");
    let square = |a: &str, b: &str, z: &str| {
        let ps = [p(a, a, z), p(b, a, z), p(b, b, z), p(a, b, z)];
        ps.map(Corner::from).to_vec()
    };
    let up = [0, 0, s("3")];
    let given = Profile {
        outer: square("-1", "1", "0"),
        holes: vec![Hole::Polygon(square("-0.5", "0.5", "0"))],
    };
    let mut reversed = given.clone();
    reversed.outer.reverse();
    for hole in &mut reversed.holes {
        if let Hole::Polygon(q) = hole {
            q.reverse();
        }
    }
    let nine = 9.0 / metres(STEP).powi(3);
    for (profile, by) in [(&given, up), (&reversed, up), (&given, up.map(|c| -c))] {
        let r = m.extrude(profile, by).expect("the extrusion");
        assert_eq!(m.face_count(&r), 10);
        let v = m.volume(&r).expect("the volume");
        assert!(
            (v - nine).abs() / nine <= tolerance("volume_relerr_flat"),
            "{v} for {by:?}"
        );
    }
    let invalid = |r: Result<Solid, Error>| matches!(r, Err(Error::Invalid { .. }));
    let two = Profile {
        outer: square("-1", "1", "0")[..2].to_vec(),
        holes: Vec::new(),
    };
    assert!(invalid(m.extrude(&two, up)));
    assert!(invalid(m.extrude(&given, [s("1"), 0, 0])));
    let off = Profile {
        outer: square("-1", "1", "0"),
        holes: vec![Hole::Polygon(square("-0.5", "0.5", "1"))],
    };
    assert!(invalid(m.extrude(&off, up)));
}

/// A profile's corner is an exact fraction of steps within the grid's range (decision 32.97): a
/// denominator that is not positive, or a coordinate past 2^40 - 1 steps, is no corner, and a
/// grid point is the corner of denominator 1. The extrusion takes the fraction as it is: the
/// square with a square hole given in quarter-steps is the solid it is in steps, and a triangle
/// whose corner lies a third of a step off the grid has the volume of that corner, not of a grid
/// point; a hole's corner a third of a step off the profile's plane is refused.
#[test]
fn a_profile_s_corners_are_exact_fractions_of_steps() {
    let max = i128::from(geom_num::grid::COORD_MAX);
    assert_eq!(Corner::new([0; 3], 0), None);
    assert_eq!(Corner::new([0; 3], -1), None);
    assert_eq!(Corner::new([2 * max + 1, 0, 0], 2), None);
    assert_eq!(Corner::new([0, -2 * max - 1, 0], 2), None);
    assert!(Corner::new([2 * max, -2 * max, 0], 2).is_some());
    let p = P3::new(1, -2, 3).expect("a grid point");
    assert_eq!(Corner::new([1, -2, 3], 1), Some(Corner::from(p)));
    let mut m = Modeller::new(STEP);
    let s = |x: &str| i128::from(steps(x, STEP));
    let quarter = |x: &str, y: &str, z: &str| {
        Corner::new([4 * s(x), 4 * s(y), 4 * s(z)], 4).expect("a corner")
    };
    let square = |a: &str, b: &str, z: &str| {
        vec![
            quarter(a, a, z),
            quarter(b, a, z),
            quarter(b, b, z),
            quarter(a, b, z),
        ]
    };
    let up = [0, 0, steps("3", STEP)];
    let given = Profile {
        outer: square("-1", "1", "0"),
        holes: vec![Hole::Polygon(square("-0.5", "0.5", "0"))],
    };
    let r = m.extrude(&given, up).expect("the extrusion");
    assert_eq!(m.face_count(&r), 10);
    let flat = tolerance("volume_relerr_flat");
    let nine = 9.0 / metres(STEP).powi(3);
    let v = m.volume(&r).expect("the volume");
    assert!((v - nine).abs() / nine <= flat, "{v}");
    let third = |x: &str| Corner::new([3 * s(x) + 1, 0, 0], 3).expect("a corner");
    let at = |x: &str, y: &str| {
        Corner::from(P3::new(steps(x, STEP), steps(y, STEP), 0).expect("a point"))
    };
    let triangle = Profile {
        outer: vec![at("0", "0"), third("1"), at("0", "1")],
        holes: Vec::new(),
    };
    let r = m.extrude(&triangle, up).expect("the extrusion");
    let one = 1.0 / metres(STEP);
    let expected = 0.5 * (one + 1.0 / 3.0) * one * (3.0 * one);
    let v = m.volume(&r).expect("the volume");
    assert!((v - expected).abs() / expected <= flat, "{v}, {expected}");
    let off = Profile {
        outer: square("-1", "1", "0"),
        holes: vec![Hole::Polygon(vec![
            quarter("-0.5", "-0.5", "0"),
            quarter("0.5", "-0.5", "0"),
            Corner::new([2 * s("0.5"), 2 * s("0.5"), 1], 2).expect("a corner"),
            quarter("-0.5", "0.5", "0"),
        ])],
    };
    assert!(matches!(m.extrude(&off, up), Err(Error::Invalid { .. })));
}

/// The extrusion decides each component of a profile's normal exactly, on a plane square to each
/// axis in turn and off the origin: the triangle of corners (0, 0), (1, 1) and (-1, 1) m in the
/// two other axes' coordinates (in turn), on the plane 1 m along the third, swept 1 m along the
/// third axis or 1 m against it, is a prism of volume 1 m^3 and 5 faces; the square (0, 0),
/// (1, 1), (0, 2), (-1, 1) with its third corner a third of a step off the plane, and three
/// corners on one line (no area), are refused. Each prism's first three vertices turn positively
/// about its vector: solidcore was handed the triangle counter-clockwise about it.
#[test]
fn a_triangle_on_each_axis_plane_is_decided_exactly() {
    let mut m = Modeller::new(STEP);
    let one = i128::from(steps("1", STEP));
    let flat = tolerance("volume_relerr_flat");
    let cubic = 1.0 / metres(STEP).powi(3);
    for axis in 0..3 {
        // The corner (u, v) m on the plane `w` thirds of a step past 1 m along `axis`.
        let at = |u: i128, v: i128, w: i128| {
            let mut num = [0; 3];
            num[axis] = 3 * one + w;
            num[(axis + 1) % 3] = 3 * u * one;
            num[(axis + 2) % 3] = 3 * v * one;
            Corner::new(num, 3).expect("a corner")
        };
        let triangle = Profile {
            outer: vec![at(0, 0, 0), at(1, 1, 0), at(-1, 1, 0)],
            holes: Vec::new(),
        };
        for sign in [1, -1] {
            let mut by = [0; 3];
            by[axis] = sign * steps("1", STEP);
            let r = m.extrude(&triangle, by).expect("the prism");
            assert_eq!(m.face_count(&r), 5, "axis {axis}, {by:?}");
            let v = m.volume(&r).expect("the volume");
            assert!((v - cubic).abs() / cubic <= flat, "{v} for {by:?}");
            assert!(handed_turn(&r, 3, by) > 0, "axis {axis}, {by:?}");
        }
        let mut up = [0; 3];
        up[axis] = steps("1", STEP);
        let invalid = |r: Result<Solid, Error>| matches!(r, Err(Error::Invalid { .. }));
        let off = Profile {
            outer: vec![at(0, 0, 0), at(1, 1, 0), at(0, 2, 1), at(-1, 1, 0)],
            holes: Vec::new(),
        };
        assert!(invalid(m.extrude(&off, up)), "axis {axis}");
        let line = Profile {
            outer: vec![at(0, 0, 0), at(1, 1, 0), at(2, 2, 0)],
            holes: Vec::new(),
        };
        assert!(invalid(m.extrude(&line, up)), "axis {axis}");
    }
}

/// Twice the vector area of the first `k` vertices of `s`'s body, in the body's order, dotted
/// with `by`, in whole steps: positive when they turn positively about `by`. solidcore writes the
/// cap at the sweep's end first, its corners in the order it was handed the outer polygon, so this
/// is the turn of the polygon the modeller handed it.
fn handed_turn(s: &Solid, k: u32, by: [i64; 3]) -> i128 {
    let at = |i: u32| {
        let v = geom_topo::ix::Ix::new(i).expect("a vertex row");
        let q = geom_topo::query::point(s.body(), v).expect("a grid vertex");
        [q.x, q.y, q.z].map(|c| i128::from(c.get()))
    };
    let ps: Vec<[i128; 3]> = (0..k).map(at).collect();
    let mut n = [0_i128; 3];
    for i in 0..ps.len() {
        let (a, b) = (ps[i], ps[(i + 1) % ps.len()]);
        n[0] += a[1] * b[2] - a[2] * b[1];
        n[1] += a[2] * b[0] - a[0] * b[2];
        n[2] += a[0] * b[1] - a[1] * b[0];
    }
    (0..3).map(|i| n[i] * i128::from(by[i])).sum()
}

/// The named list, `tests/named-faults.json`.
fn named() -> Value {
    serde_json::from_str(include_str!("named-faults.json")).expect("named-faults.json")
}

/// The cylinder of radius 0.5 and height 1 on the origin passes as solidcore makes it: the
/// modeller's (solidcore's, its caps exact at the pin) and the kernel's own (geom-make's
/// `cylinder`) both pass the kernel's checker at its full level, each three faces. What is left of
/// SC-5 is a cap on a circle at another height, which the circle's rational evaluation puts a unit
/// in the last place off it: every SC-5 entry of the named list names that cause (`crv_eval`), and
/// none is marked as staying the kernel's.
#[test]
fn a_cylinder_passes_as_solidcore_makes_it() {
    let o = P3::new(0, 0, 0).expect("the origin");
    let r = Steps(steps("0.5", STEP) as u64);
    let h = Steps(steps("1", STEP) as u64);
    let ctx = OpContext::new(OpPath::new(OpId::from_bytes([5; 16])), Budget::UNLIMITED);
    let input = RoundInput {
        base: o,
        radius: r,
        height: h,
        step: STEP,
    };
    let made = cylinder(&ctx, &input).expect("the kernel's cylinder");
    let mut meter = WorkMeter::new(Budget::UNLIMITED);
    let report = check(&made.result.body, made.exactness, Level::Full, &mut meter)
        .expect("the checker's report");
    assert!(report.passed(), "{:?}", report.faults());
    assert_eq!(made.result.body.arenas().faces.len(), 3);
    let theirs = Modeller::new(STEP)
        .cylinder(o, r, h)
        .expect("solidcore's cylinder, checked");
    assert_eq!(theirs.body().arenas().faces.len(), 3);
    for f in named()["faults"].as_array().expect("faults") {
        assert!(f.get("stays_ours").is_none(), "{}", f["test"]);
        let fault = f["fault"].as_str().expect("a fault");
        if fault.starts_with("SC-5,") {
            assert!(fault.contains("crv_eval"), "{}: {fault}", f["test"]);
        }
    }
}

/// SC-7: the tests and stored-answer units of solidcore's own suite that need upstream test files
/// the public repository does not hold are named one by one and counted, and stay named until
/// they run: the list's counts are its lengths, every name is listed once, in order.
#[test]
fn what_needs_upstream_files_is_named_and_counted() {
    let n = named();
    let sc7 = &n["upstream"];
    assert!(
        sc7["fault"]
            .as_str()
            .is_some_and(|s| s.starts_with("SC-7,")),
        "{sc7}"
    );
    for key in ["tests", "units"] {
        let names: Vec<&str> = sc7[key]
            .as_array()
            .unwrap_or_else(|| panic!("SC-7 {key}"))
            .iter()
            .map(|x| x.as_str().expect("a name"))
            .collect();
        assert_eq!(
            names.len() as u64,
            sc7["count"][key].as_u64().expect("a count"),
            "{key}"
        );
        assert!(
            names.windows(2).all(|w| w[0] < w[1]),
            "{key} in order, once"
        );
    }
    assert_eq!(sc7["count"]["units"].as_u64(), Some(132));
    for key in ["blocks", "until"] {
        assert!(sc7[key].as_str().is_some_and(|s| !s.is_empty()), "{key}");
    }
}

/// Why isect-15 to isect-20 run on no grid, by exact arithmetic on the table's decimals: each
/// plane is `x + y + z = 3a`, with `a` the decimal the table writes for every coordinate of its
/// point (the plane's distance `d` along the diagonal, `d / sqrt(3)`, cut at 16 or 17 digits).
/// The plane passes through `(a, a, a)`, but a point of any grid is a point of Q2's (each step a
/// whole number of quarter-nanometres), whose coordinates' sum is `k / 4e9` m for a whole `k`, so
/// the plane holds a point of a grid only if `3a * 4e9` is whole, and it is not. Neither the point
/// the table gives nor any other point of its plane is on a grid, and these cases are WR-1 of
/// tests/named-faults.json.
#[test]
fn diagonal_planes_hold_no_point_of_any_grid() {
    for id in [
        "isect-15", "isect-16", "isect-17", "isect-18", "isect-19", "isect-20",
    ] {
        let c = case(id);
        let at = &c["plane"]["at"];
        assert_eq!(p3(&c["plane"]["normal"]), [1.0; 3], "{id}");
        let a = text(&at[0]);
        assert!(text(&at[1]) == a && text(&at[2]) == a, "{id}");
        let sum =
            BigDecimal::from_str(&a).expect("a decimal") * BigDecimal::from(12_000_000_000_u64);
        assert!(
            sum.is_positive() && !sum.is_integer(),
            "{id}: 3a * 4e9 = {sum}"
        );
        assert!(GRIDS.iter().all(|&g| whole(&a, g).is_none()), "{id}");
    }
}

/// The turn each mitred wall is given is within its stated angle of the angle it names, by exact
/// arithmetic on the table's whole numbers and decimals (decision 32.97). `tan(phi / 2)` is the one
/// root in (0, 1) of the quadratic `a x^2 + b x + c` the table gives (`2 - sqrt 3`, `sqrt 2 - 1` and
/// `1 / sqrt 3` for 30, 45 and 60 degrees: the quadratic has opposite signs at 0 and 1), and the
/// quadratic has opposite signs at `n / m - w / 2` and `n / m + w / 2`, both in (0, 1): so the
/// turn's half-angle tangent `n / m` is within `w / 2` of `tan(phi / 2)` and, atan being
/// 1-Lipschitz, the turn within `w` radians of `phi`. That the root is the tangent of the angle
/// named is tied in f64 alone. Both walls of a case have the one turn.
#[test]
fn mitre_turns_are_within_their_angle() {
    let dec = |v: &Value| BigDecimal::from_str(&text(v)).expect("a decimal");
    let mut walls = 0;
    for c in table()["cases"].as_array().expect("cases") {
        let ops = c["operands"].as_array().expect("operands");
        if ops[0]["shape"] != "mitred_wall" {
            continue;
        }
        let turn = &ops[0]["turn"];
        let id = &c["id"];
        let [n, m] = [0, 1].map(|i| dec(&turn["tan_half"][i]));
        let [a, b, k] = [0, 1, 2].map(|i| dec(&turn["tan_half_root_of"][i]));
        let w = dec(&turn["radians_within"]);
        // m^2 times the quadratic at x / m.
        let at = |x: &BigDecimal| &a * x * x + &b * x * &m + &k * &m * &m;
        let half = &w * &m / BigDecimal::from(2);
        let (lo, hi) = (&n - &half, &n + &half);
        assert!(lo.is_positive() && hi < m, "{id}");
        assert!((at(&lo) * at(&hi)).is_negative(), "{id}");
        assert!((&k * (&a + &b + &k)).is_negative(), "{id}");
        let degrees = turn["degrees"].as_f64().expect("degrees");
        let ratio = n.to_f64().expect("n") / m.to_f64().expect("m");
        assert!(
            (ratio - (degrees.to_radians() / 2.0).tan()).abs() < 1e-15,
            "{id}"
        );
        for op in ops {
            assert_eq!(&op["turn"], turn, "{id}");
            walls += 1;
        }
    }
    assert_eq!(walls, 6);
}

/// Every case of the table has its test below, under its own name, and no test names a case the
/// table does not have.
#[test]
fn every_case_has_its_test() {
    let names = include_str!("case_names.txt");
    let ids: Vec<&str> = table()["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .map(|c| c["id"].as_str().expect("id"))
        .collect();
    let listed: Vec<&str> = names
        .lines()
        .map(|l| l.split(' ').next().expect("id"))
        .collect();
    assert_eq!(ids, listed);
    assert_eq!(ids.len(), 120);
    let source = include_str!("cases.rs");
    for line in names.lines() {
        let mut parts = line.split(' ');
        let (id, name) = (parts.next().expect("id"), parts.next().expect("name"));
        assert!(
            source.contains(&format!("    {name} => \"{id}\",")),
            "case {id} has no test {name}"
        );
    }
}

/// Every named fault names a case of the table and its test, or, with no case, a test of this
/// file that is not a case's, with a fault name and what it blocks. A fault of solidcore is
/// named SC; one marked ours, a test the kernel's checker lacks (CK) or a limit of this crate's
/// interface (WR), says so in its name, and no test is named twice.
#[test]
fn named_faults_name_their_cases() {
    let faults: Value =
        serde_json::from_str(include_str!("named-faults.json")).expect("named-faults.json");
    let names = include_str!("case_names.txt");
    let source = include_str!("cases.rs");
    let mut tests = Vec::new();
    for f in faults["faults"].as_array().expect("faults") {
        let test = f["test"].as_str().expect("test");
        let id = f["case"].as_str().unwrap_or("none");
        if f["case"].is_null() {
            assert!(source.contains(&format!("\nfn {test}() {{")), "{test}");
            assert!(
                !names.lines().any(|l| l.ends_with(&format!(" {test}"))),
                "{test}"
            );
        } else {
            assert!(
                names.lines().any(|l| l == format!("{id} {test}")),
                "{id} {test}"
            );
        }
        let fault = f["fault"].as_str().unwrap_or("");
        if f["ours"].as_bool() == Some(true) {
            assert!(
                ["CK-", "WR-"].iter().any(|p| fault.starts_with(p)) && fault.contains("(ours: "),
                "{id}: {fault}"
            );
        } else {
            assert!(f.get("ours").is_none() && fault.starts_with("SC-"), "{id}");
        }
        assert!(!tests.contains(&test), "{test} is named twice");
        tests.push(test);
        for key in ["fault", "solidcore_gives", "expected", "blocks"] {
            assert!(
                f[key].as_str().is_some_and(|s| !s.is_empty()),
                "{id}: {key}"
            );
        }
    }
}

/// The seam cut of solidcore's own test `a_cut_whose_seam_edge_ends_within_tolerance_across_the_seam_is_valid`
/// (solidcore-ops, `tests/boolean.rs`, the original's #13295), through solidcore-ops as that test
/// runs it, with every one of solidcore's fixes on: a bar of L section, 100 long, less the circle
/// of radius 4.717 on the plane at 45 degrees through the step's top edge, its centre `d` off the
/// edge, swept 60 against its normal into the bar. The boolean's refusal in words otherwise.
fn seam_cut(d: f64) -> Result<solidcore_ops::Body, String> {
    use solidcore_ops::sweep::{Curve, DraftCorner, extrude};
    solidcore_ops::session::set_thread_fixes(
        solidcore::kernel::UpstreamFixes::NAMES.iter().copied(),
    )
    .map_err(|e| format!("{e:?}"))?;
    let (y0, z1, yc, z2) = (
        16.423877938511588,
        13.06859205815335,
        12.527075811882755,
        19.566787029154483,
    );
    let p = [
        [0.0, 0.0, 0.0],
        [0.0, y0, 0.0],
        [0.0, y0, z1],
        [0.0, yc, z1],
        [0.0, yc, z2],
        [0.0, 0.0, z2],
    ];
    let profile: Vec<Curve> = (0..6)
        .map(|i| Curve::Line {
            start: p[i],
            end: p[(i + 1) % 6],
        })
        .collect();
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let bar = extrude(
        &profile,
        [1.0, 0.0, 0.0],
        100.0,
        0.0,
        DraftCorner::Curvature,
        true,
    )
    .map_err(|e| format!("bar: {e:?}"))?;
    let circle = [Curve::Arc {
        center: [20.4216146277246, yc + d * s, z2 - d * s],
        axis: [0.0, s, s],
        reference: [1.0, 0.0, 0.0],
        radius: SEAM_CUT_RADIUS,
        start: 0.0,
        end: std::f64::consts::TAU,
    }];
    let tool = extrude(
        &circle,
        [0.0, -s, -s],
        60.0,
        0.0,
        DraftCorner::Curvature,
        true,
    )
    .map_err(|e| format!("tool: {e:?}"))?;
    match solidcore_ops::boolean::boolean(bar, tool, solidcore_ops::BooleanOp::Subtract) {
        Ok(Some(b)) => Ok(b),
        Ok(None) => Err("no body".to_string()),
        Err(e) => Err(format!("{e:?}")),
    }
}

/// The radius of [`seam_cut`]'s circle.
const SEAM_CUT_RADIUS: f64 = 4.716_990_566_008_734;

/// SC-9's window: the distances of [`seam_cut`] at which the seam's end vertex lies past both
/// tolerances but within their sum.
const SEAM_WINDOW: [f64; 10] = [
    2.05e-5, 2.1e-5, 2.15e-5, 2.2e-5, 2.25e-5, 2.3e-5, 2.35e-5, 2.4e-5, 2.45e-5, 2.5e-5,
];

/// Whether [`seam_cut`] `d` off is one valid solid whose volume is within what the wall's move
/// allows of the cut's at 0, `exact` (as solidcore's own test holds it); what fails in words.
fn seam_cut_holds(
    d: f64,
    cut: Result<solidcore_ops::Body, String>,
    exact: f64,
) -> Result<(), String> {
    let r = cut.map_err(|e| format!("d {d}: {e}"))?;
    let report = r
        .check(solidcore_ops::CheckLevel::All)
        .map_err(|e| format!("d {d}: {e:?}"))?;
    if !report.is_valid() {
        return Err(format!("d {d}: {}", report.text));
    }
    let solids = r.solid_count().map_err(|e| format!("d {d}: {e:?}"))?;
    if solids != 1 {
        return Err(format!("d {d}: {solids} solids"));
    }
    let v = r.volume(1e-8).map_err(|e| format!("d {d}: {e:?}"))?;
    let bound = std::f64::consts::TAU * SEAM_CUT_RADIUS * 60.0 * d + 1e-7 * exact;
    if (v - exact).abs() > bound {
        return Err(format!("d {d}: volume {v} against {exact}"));
    }
    Ok(())
}

/// The volume of [`seam_cut`] at 0.
fn seam_cut_exact() -> f64 {
    seam_cut(0.0)
        .and_then(|b| b.volume(1e-8).map_err(|e| format!("{e:?}")))
        .expect("the cut on the edge")
}

/// SC-9, a named fault: the cut of [`seam_cut`] is one valid solid at every distance of its
/// window, as at every distance either side of it that solidcore's own test holds; the boolean
/// refuses it at the distances the named list gives (`refused_at`), every region of the result
/// void, so this test fails by design.
#[test]
fn seam_cut_past_both_tolerances_is_one_valid_solid() {
    let exact = seam_cut_exact();
    let failed: Vec<String> = SEAM_WINDOW
        .iter()
        .filter_map(|&d| seam_cut_holds(d, seam_cut(d), exact).err())
        .collect();
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// SC-9 stays exactly as named: across the window, the boolean refuses [`seam_cut`]
/// (`Status(1001)`) at exactly the distances of SC-9's `refused_at` (the same natively and under
/// WebAssembly), and at every other one the cut is one valid solid of the volume its move allows.
/// A distance that starts to pass, or another that starts to be refused or to give anything else,
/// fails this test, so the named fault cannot move unseen.
#[test]
fn seam_cut_past_both_tolerances_is_refused_where_named() {
    let named = named();
    let entry = named["faults"]
        .as_array()
        .expect("faults")
        .iter()
        .find(|f| f["test"] == "seam_cut_past_both_tolerances_is_one_valid_solid")
        .expect("SC-9 is named");
    let key = "refused_at";
    let listed: Vec<f64> = entry[key]
        .as_array()
        .unwrap_or_else(|| panic!("SC-9 {key}"))
        .iter()
        .map(num)
        .collect();
    let exact = seam_cut_exact();
    let mut refused = Vec::new();
    let mut wrong = Vec::new();
    for d in SEAM_WINDOW {
        match seam_cut(d) {
            Err(e) if e == "Status(1001)" => refused.push(d),
            cut => {
                if let Err(e) = seam_cut_holds(d, cut, exact) {
                    wrong.push(e);
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(refused, listed, "the distances SC-9 refuses ({key})");
}

macro_rules! cases {
    ($($name:ident => $id:literal,)*) => {
        $(
            #[test]
            fn $name() {
                run($id);
            }
        )*
    };
}

cases! {
    isect_00_plane_sphere_n_z_d_0 => "isect-00",
    isect_01_plane_sphere_n_z_d_0_3 => "isect-01",
    isect_02_plane_sphere_n_z_d_0_6 => "isect-02",
    isect_03_plane_sphere_n_z_d_0_9 => "isect-03",
    isect_04_plane_sphere_n_z_d_0_999 => "isect-04",
    isect_05_plane_sphere_n_z_d_1 => "isect-05",
    isect_06_plane_sphere_n_z_d_1_2 => "isect-06",
    isect_07_plane_sphere_n_x_d_0 => "isect-07",
    isect_08_plane_sphere_n_x_d_0_3 => "isect-08",
    isect_09_plane_sphere_n_x_d_0_6 => "isect-09",
    isect_10_plane_sphere_n_x_d_0_9 => "isect-10",
    isect_11_plane_sphere_n_x_d_0_999 => "isect-11",
    isect_12_plane_sphere_n_x_d_1 => "isect-12",
    isect_13_plane_sphere_n_x_d_1_2 => "isect-13",
    isect_14_plane_sphere_n_diag_d_0 => "isect-14",
    isect_15_plane_sphere_n_diag_d_0_3 => "isect-15",
    isect_16_plane_sphere_n_diag_d_0_6 => "isect-16",
    isect_17_plane_sphere_n_diag_d_0_9 => "isect-17",
    isect_18_plane_sphere_n_diag_d_0_999 => "isect-18",
    isect_19_plane_sphere_n_diag_d_1 => "isect-19",
    isect_20_plane_sphere_n_diag_d_1_2 => "isect-20",
    isect_21_plane_cylinder_perp_z_2 => "isect-21",
    isect_22_plane_cylinder_tilt_30 => "isect-22",
    isect_23_plane_cylinder_tilt_60 => "isect-23",
    isect_24_plane_cylinder_axial_x_0 => "isect-24",
    isect_25_plane_cylinder_axial_x_0_5 => "isect-25",
    isect_26_plane_cylinder_tangent_x_1 => "isect-26",
    isect_27_plane_cylinder_miss_x_1_5 => "isect-27",
    isect_28_plane_cone_perp_z_1 => "isect-28",
    isect_29_plane_cone_perp_z_0_4 => "isect-29",
    isect_30_plane_cone_tilt_10_ellipse => "isect-30",
    isect_31_plane_cone_axial_x_0_lines_and_chords => "isect-31",
    isect_32_sphere_sphere_r2_1_d_1 => "isect-32",
    isect_33_sphere_sphere_r2_1_d_1_5 => "isect-33",
    isect_34_sphere_sphere_r2_1_d_0_5 => "isect-34",
    isect_35_sphere_sphere_r2_1_d_2 => "isect-35",
    isect_36_sphere_sphere_r2_1_d_2_5 => "isect-36",
    isect_37_sphere_sphere_r2_0_5_d_0_5 => "isect-37",
    isect_38_sphere_sphere_r2_0_5_d_0_25 => "isect-38",
    isect_39_sphere_sphere_r2_0_5_d_0 => "isect-39",
    isect_40_cylinder_sphere_coaxial_r_1_5 => "isect-40",
    isect_41_cylinder_sphere_coaxial_r_1 => "isect-41",
    bool_00_union_offset_cubes => "bool-00",
    bool_01_intersection_offset_cubes => "bool-01",
    bool_02_difference_offset_cubes => "bool-02",
    bool_03_union_sharing_a_whole_face => "bool-03",
    bool_04_union_sharing_part_of_a_face => "bool-04",
    bool_05_union_sharing_an_edge => "bool-05",
    bool_06_union_sharing_a_vertex => "bool-06",
    bool_07_union_of_identical_cubes => "bool-07",
    bool_08_difference_of_identical_cubes_empty => "bool-08",
    bool_09_intersection_of_disjoint_cubes_empty => "bool-09",
    bool_10_union_of_disjoint_cubes_two_lumps => "bool-10",
    bool_11_l_by_union_coplanar_top_and_bottom => "bool-11",
    bool_12_wall_with_window_cutter_thicker => "bool-12",
    bool_13_wall_with_window_cutter_flush => "bool-13",
    bool_14_cavity => "bool-14",
    bool_15_lump_floating_in_a_cavity => "bool-15",
    bool_16_pocket_flush_with_the_top => "bool-16",
    bool_17_intersection_with_coplanar_faces => "bool-17",
    bool_18_tiny_boxes_ub_175 => "bool-18",
    bool_19_far_from_the_origin_1e5 => "bool-19",
    bool_20_gap_of_1e_7_two_lumps => "bool-20",
    bool_21_overlap_of_1e_7 => "bool-21",
    bool_22_box_minus_through_cylinder => "bool-22",
    bool_23_box_minus_cylinder_whose_axis_lies_in_a_face => "bool-23",
    bool_24_box_minus_cylinder_tangent_to_a_face => "bool-24",
    bool_25_sphere_intersect_box_octant => "bool-25",
    bool_26_sphere_minus_concentric_sphere => "bool-26",
    bool_27_column_minus_internally_tangent_cylinder_fail_3665 => "bool-27",
    bool_28_box_union_cylinder_with_coplanar_caps => "bool-28",
    bldg_00_l_corner_butt_and_overlap => "bldg-00",
    bldg_01_t_overlapping => "bldg-01",
    bldg_02_t_wall_ending_flush_on_the_other_s_face => "bldg-02",
    bldg_03_cross => "bldg-03",
    bldg_04_mitred_corner_at_30_degrees => "bldg-04",
    bldg_05_mitred_corner_at_45_degrees => "bldg-05",
    bldg_06_mitred_corner_at_60_degrees => "bldg-06",
    bldg_07_mitred_corner_at_90_degrees => "bldg-07",
    bldg_08_walls_of_different_thickness_and_height => "bldg-08",
    bldg_09_two_walls_in_line_end_to_end => "bldg-09",
    bldg_10_wall_1e_7_away_from_another_two_solids => "bldg-10",
    bldg_11_wall_1e_4_away_from_another_two_solids => "bldg-11",
    bldg_12_curved_wall_alone_cylindrical_box => "bldg-12",
    bldg_14_curved_wall_meeting_a_straight_wall_flush_at_its_end => "bldg-14",
    bldg_15_curved_wall_overlapping_a_straight_wall => "bldg-15",
    bldg_16_window_through_a_straight_wall => "bldg-16",
    bldg_17_door_void_running_below_the_floor => "bldg-17",
    bldg_18_door_void_flush_with_the_wall_bottom => "bldg-18",
    bldg_19_window_and_door_in_one_wall => "bldg-19",
    bldg_20_niche_void_flush_with_one_face_only => "bldg-20",
    bldg_21_window_leaving_a_1e_3_sliver_of_head => "bldg-21",
    bldg_22_window_leaving_a_1e_6_sliver_of_head => "bldg-22",
    bldg_24_rectangular_opening_through_a_curved_wall => "bldg-24",
    bldg_25_round_opening_through_a_wall => "bldg-25",
    bldg_26_round_opening_flush_with_both_wall_faces => "bldg-26",
    bldg_27_slab_with_a_rectangular_opening => "bldg-27",
    bldg_28_slab_with_a_round_opening => "bldg-28",
    bldg_29_slab_with_a_rectangular_and_a_round_opening => "bldg-29",
    bldg_30_slab_cut_right_through_by_a_wall_two_pieces => "bldg-30",
    bldg_31_slab_notched_by_a_wall_along_its_edge => "bldg-31",
    bldg_32_sloped_slab => "bldg-32",
    bldg_33_sloped_slab_with_a_vertical_round_opening => "bldg-33",
    bldg_34_slab_edge_shared_with_a_wall_face => "bldg-34",
    bldg_35_slab_sitting_on_a_wall_top => "bldg-35",
    bldg_36_two_roof_planes_meeting_at_a_ridge_solid_halves => "bldg-36",
    bldg_37_two_thick_roof_planes_meeting_at_a_ridge => "bldg-37",
    bldg_38_hip_roof => "bldg-38",
    bldg_39_valley_two_gables_meeting_in_a_t => "bldg-39",
    bldg_40_gable_end_wall_cut_by_two_roof_planes => "bldg-40",
    bldg_41_eave_wall_cut_by_a_shed_roof_plane => "bldg-41",
    bldg_42_dormer_through_a_roof_plane => "bldg-42",
    bldg_43_extrusion_of_a_rectangle => "bldg-43",
    bldg_44_extrusion_of_a_rectangle_as_a_void_cutting_a_box => "bldg-44",
    bldg_45_extrusion_of_an_l => "bldg-45",
    bldg_46_extrusion_of_an_l_as_a_void_cutting_a_box => "bldg-46",
    bldg_47_extrusion_of_a_square_with_a_round_hole => "bldg-47",
    bldg_48_extrusion_of_a_square_with_a_round_hole_as_a_void_cutting_a_box => "bldg-48",
    bldg_49_extrusion_of_a_square_with_a_square_hole => "bldg-49",
    bldg_50_extrusion_of_a_square_with_a_square_hole_as_a_void_cutting_a_box => "bldg-50",
}
