//! The triangles of a built body, for the page to draw.
//!
//! What it is: [`mesh_of`] turns a [`BodyOut`], a body the geometry kernel built and measured, into
//! triangles, normals and feature edges, in millimetres, where the body is (its map applied). The
//! page's 3D view only draws them: it makes no shape of its own.
//!
//! What it promises: the triangles close the body (every edge is shared by two), face outwards, and
//! their volume is the body's own (a prism's exactly, up to rounding; a cylinder's within the
//! polygon's difference from the circle), and they lie inside the kernel's box of the body
//! (`query.bounding_box`); `tests/mesh.rs` holds every body of the sample bracket to that. A mirrored
//! body (a map that turns the space inside out) has its triangles turned back, so they face outwards.
//!
//! What it depends on: only the answer's own fields, which the kernel's operations filled.
//!
//! Interim: the kernel's facade has no display meshes yet (tessellation is kernel piece G288), so
//! the triangles are made here from the body's profile, height and map, which the kernel has
//! already built, measured and (for a prism) checked as convex: a convex outline is a fan, a circle
//! is [`SIDES`] straight sides. The seam is this one function: when the facade offers a display
//! mesh, `mesh_of` takes it from the kernel and nothing else changes (the page asks for `mesh`).
//! Replaced by: G288 through the engine seam's `Engine::mesh`.

use serde::Serialize;

use crate::build::BodyOut;

/// How many straight sides stand for a circle.
pub const SIDES: usize = 64;

/// Triangles to draw: three numbers to a point, as a flat list, the way the page's drawing library
/// takes them.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Mesh {
    /// Corner positions, millimetres, `x y z` each.
    pub positions: Vec<f64>,
    /// One unit normal per position, pointing out of the body.
    pub normals: Vec<f64>,
    /// Triangles, three indices each, counter-clockwise seen from outside.
    pub triangles: Vec<u32>,
    /// Edges worth drawing as lines, two points to an edge, `x y z` each.
    pub edges: Vec<f64>,
}

type P = [f64; 3];

/// A point under a map of 3 rows of 4, row-major.
fn at(m: &[f64; 12], p: P) -> P {
    [0, 1, 2].map(|i| {
        m.get(i * 4).copied().unwrap_or(0.0) * p[0]
            + m.get(i * 4 + 1).copied().unwrap_or(0.0) * p[1]
            + m.get(i * 4 + 2).copied().unwrap_or(0.0) * p[2]
            + m.get(i * 4 + 3).copied().unwrap_or(0.0)
    })
}

/// A direction under a map's turn alone.
fn turn(m: &[f64; 12], n: P) -> P {
    let v = [0, 1, 2].map(|i| {
        m.get(i * 4).copied().unwrap_or(0.0) * n[0]
            + m.get(i * 4 + 1).copied().unwrap_or(0.0) * n[1]
            + m.get(i * 4 + 2).copied().unwrap_or(0.0) * n[2]
    });
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 0.0 { v.map(|c| c / len) } else { v }
}

/// The sign of the map's determinant: negative when it mirrors.
fn mirrors(m: &[f64; 12]) -> bool {
    let g = |i: usize| m.get(i).copied().unwrap_or(0.0);
    let det = g(0) * (g(5) * g(10) - g(6) * g(9)) - g(1) * (g(4) * g(10) - g(6) * g(8))
        + g(2) * (g(4) * g(9) - g(5) * g(8));
    det < 0.0
}

/// Collects the corners, triangles and edges, in the body's own place, then puts them where the
/// body is.
struct Maker<'a> {
    map: &'a [f64; 12],
    flip: bool,
    mesh: Mesh,
}

impl<'a> Maker<'a> {
    fn new(map: &'a [f64; 12]) -> Self {
        Maker {
            map,
            flip: mirrors(map),
            mesh: Mesh::default(),
        }
    }

    /// A corner with its normal; its index.
    fn corner(&mut self, p: P, n: P) -> u32 {
        let index = u32::try_from(self.mesh.positions.len() / 3).unwrap_or(u32::MAX);
        self.mesh.positions.extend(at(self.map, p));
        self.mesh.normals.extend(turn(self.map, n));
        index
    }

    /// A triangle, counter-clockwise seen from outside in the body's own place.
    fn triangle(&mut self, a: u32, b: u32, c: u32) {
        if self.flip {
            self.mesh.triangles.extend([a, c, b]);
        } else {
            self.mesh.triangles.extend([a, b, c]);
        }
    }

    fn edge(&mut self, a: P, b: P) {
        self.mesh.edges.extend(at(self.map, a));
        self.mesh.edges.extend(at(self.map, b));
    }
}

/// A prism: its convex outline, counter-clockwise from above, from `z0` to `z1`.
fn prism(k: &mut Maker<'_>, outline: &[[f64; 2]], z0: f64, z1: f64) {
    let n = outline.len();
    if n < 3 {
        return;
    }
    // Both ends are fans from the first corner (the outline is convex).
    for (z, up) in [(z0, -1.0), (z1, 1.0)] {
        let ring: Vec<u32> = outline
            .iter()
            .map(|p| k.corner([p[0], p[1], z], [0.0, 0.0, up]))
            .collect();
        for i in 1..n - 1 {
            let (a, b, c) = (
                ring.first().copied().unwrap_or(0),
                ring.get(i).copied().unwrap_or(0),
                ring.get(i + 1).copied().unwrap_or(0),
            );
            // Seen from above the outline runs counter-clockwise: the top faces up, the bottom down.
            if up > 0.0 {
                k.triangle(a, b, c);
            } else {
                k.triangle(a, c, b);
            }
        }
    }
    // Each side is a flat quad with the outward normal of its edge.
    for i in 0..n {
        let (p, q) = (
            outline.get(i).copied().unwrap_or([0.0; 2]),
            outline.get((i + 1) % n).copied().unwrap_or([0.0; 2]),
        );
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let len = dx.hypot(dy);
        if len == 0.0 {
            continue;
        }
        let normal = [dy / len, -dx / len, 0.0];
        let a = k.corner([p[0], p[1], z0], normal);
        let b = k.corner([q[0], q[1], z0], normal);
        let c = k.corner([q[0], q[1], z1], normal);
        let d = k.corner([p[0], p[1], z1], normal);
        k.triangle(a, b, c);
        k.triangle(a, c, d);
        k.edge([p[0], p[1], z0], [q[0], q[1], z0]);
        k.edge([p[0], p[1], z1], [q[0], q[1], z1]);
        k.edge([p[0], p[1], z0], [p[0], p[1], z1]);
    }
}

/// A cylinder: the circle of `radius` about `center`, from `z0` to `z1`, as [`SIDES`] sides.
fn cylinder(k: &mut Maker<'_>, center: [f64; 2], radius: f64, z0: f64, z1: f64) {
    let angle = |s: usize| std::f64::consts::TAU * s as f64 / SIDES as f64;
    let rim = |s: usize| {
        let t = angle(s);
        (
            center[0] + radius * t.cos(),
            center[1] + radius * t.sin(),
            t.cos(),
            t.sin(),
        )
    };
    // The side: a ring of shared corners at each end, normals turning with the circle.
    let (mut low, mut high) = (Vec::new(), Vec::new());
    for s in 0..SIDES {
        let (x, y, nx, ny) = rim(s);
        low.push(k.corner([x, y, z0], [nx, ny, 0.0]));
        high.push(k.corner([x, y, z1], [nx, ny, 0.0]));
    }
    for s in 0..SIDES {
        let t = (s + 1) % SIDES;
        let g = |v: &[u32], i: usize| v.get(i).copied().unwrap_or(0);
        k.triangle(g(&low, s), g(&low, t), g(&high, t));
        k.triangle(g(&low, s), g(&high, t), g(&high, s));
        let (x, y, ..) = rim(s);
        let (x2, y2, ..) = rim(t);
        k.edge([x, y, z0], [x2, y2, z0]);
        k.edge([x, y, z1], [x2, y2, z1]);
    }
    // The two ends: a fan from the middle, its own corners (the normal is flat).
    for (z, up) in [(z0, -1.0), (z1, 1.0)] {
        let middle = k.corner([center[0], center[1], z], [0.0, 0.0, up]);
        let ring: Vec<u32> = (0..SIDES)
            .map(|s| {
                let (x, y, ..) = rim(s);
                k.corner([x, y, z], [0.0, 0.0, up])
            })
            .collect();
        for s in 0..SIDES {
            let (a, b) = (
                ring.get(s).copied().unwrap_or(0),
                ring.get((s + 1) % SIDES).copied().unwrap_or(0),
            );
            if up > 0.0 {
                k.triangle(middle, a, b);
            } else {
                k.triangle(middle, b, a);
            }
        }
    }
}

/// The triangles of a built body, where it is; empty for a kind this does not draw.
#[must_use]
pub fn mesh_of(body: &BodyOut) -> Mesh {
    let mut k = Maker::new(&body.m);
    let (z0, z1) = (body.z, body.z + body.height);
    match (body.kind, &body.outline, body.center, body.radius) {
        ("prism", Some(outline), ..) => prism(&mut k, outline, z0, z1),
        ("cylinder", _, Some(center), Some(radius)) => cylinder(&mut k, center, radius, z0, z1),
        _ => {}
    }
    k.mesh
}
