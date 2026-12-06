//! Sub-divisions cut into the ground (src/refine.rs): every face the site's or one sub-division's,
//! the cut faces meeting with no gap, every new corner on the ground, and a face cut the same way
//! from the faces near it as from the whole ground.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::points_steps;
use construct_site::{Face, Part, Rings, Seg, SiteError, Surface, refine, refine_with, snap_round};
use std::collections::{BTreeMap, BTreeSet};

/// Twice the signed area of `a`, `b`, `c` in plan.
fn orient(a: [i64; 2], b: [i64; 2], c: [i64; 2]) -> i128 {
    let (ux, uy) = (i128::from(b[0] - a[0]), i128::from(b[1] - a[1]));
    let (vx, vy) = (i128::from(c[0] - a[0]), i128::from(c[1] - a[1]));
    ux * vy - uy * vx
}

fn plan(p: [i64; 3]) -> [i64; 2] {
    [p[0], p[1]]
}

/// The ground of `at` (`[x, y, z]` grid steps).
fn ground(at: &[[i64; 3]]) -> Vec<Face> {
    Surface::of(&points_steps(at)).unwrap().faces().to_vec()
}

/// A rectangle's ring, anticlockwise.
fn rectangle(x0: i64, y0: i64, x1: i64, y1: i64) -> Rings {
    vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]]
}

/// Twice the plan area of the parts of `region`.
fn area(parts: &[Part], region: Option<usize>) -> i128 {
    parts
        .iter()
        .filter(|p| p.region == region)
        .map(|p| {
            let [a, b, c] = p.face.corners.map(plan);
            orient(a, b, c)
        })
        .sum()
}

/// The sides of `faces`, each from its start to its end.
fn sides_of(faces: impl Iterator<Item = Face>) -> Vec<Seg> {
    faces
        .flat_map(|f| {
            let [a, b, c] = f.corners.map(plan);
            [[a, b], [b, c], [c, a]]
        })
        .collect()
}

/// The promises for the cut of `faces` along `regions`: every part anticlockwise from its least
/// corner; every side of a part met by one side of another running the other way, save the pieces
/// of the ground's own edge bent as snap rounding bends it; and every corner on the ground, its
/// elevation the plane's there to the nearest step, where a face holds it.
fn keeps(faces: &[Face], regions: &[Rings], parts: &[Part]) {
    for part in parts {
        let [a, b, c] = part.face.corners;
        assert!(
            orient(plan(a), plan(b), plan(c)) > 0,
            "{part:?} does not run anticlockwise"
        );
        assert!(
            plan(a) < plan(b) && plan(a) < plan(c),
            "{part:?} does not start at its least"
        );
    }
    // The ground's edges and the outlines' edges snapped together, as the cut snaps them.
    let mut segments: BTreeSet<Seg> = BTreeSet::new();
    for [p, q] in sides_of(faces.iter().copied()) {
        segments.insert(if p <= q { [p, q] } else { [q, p] });
    }
    for rings in regions {
        for ring in rings {
            for (k, p) in ring.iter().enumerate() {
                let q = ring[(k + 1) % ring.len()];
                if *p != q {
                    segments.insert(if *p <= q { [*p, q] } else { [q, *p] });
                }
            }
        }
    }
    let list: Vec<Seg> = segments.into_iter().collect();
    let chains: BTreeMap<Seg, Vec<[i64; 2]>> = list
        .iter()
        .copied()
        .zip(snap_round(&list).unwrap())
        .collect();
    let ground_sides: BTreeSet<Seg> = sides_of(faces.iter().copied()).into_iter().collect();
    let mut edge: BTreeSet<Seg> = BTreeSet::new();
    for [p, q] in &ground_sides {
        if !ground_sides.contains(&[*q, *p]) {
            let mut chain = chains[&if p <= q { [*p, *q] } else { [*q, *p] }].clone();
            if p > q {
                chain.reverse();
            }
            edge.extend(chain.windows(2).map(|w| [w[0], w[1]]));
        }
    }
    let part_sides: Vec<Seg> = sides_of(parts.iter().map(|p| p.face));
    let mut count: BTreeMap<Seg, usize> = BTreeMap::new();
    for s in &part_sides {
        *count.entry(*s).or_default() += 1;
    }
    for s in &part_sides {
        assert_eq!(count[s], 1, "{s:?} is a side of two parts running one way");
        let across = count.get(&[s[1], s[0]]).copied().unwrap_or(0);
        assert!(
            across == 1 || edge.contains(s),
            "{s:?} has no part across it and is not the ground's edge"
        );
    }
    // A piece of the ground's edge bent onto another running back along it is ground narrower than
    // half a step there, which has no part.
    for s in edge.iter().filter(|s| !edge.contains(&[s[1], s[0]])) {
        assert!(
            count.contains_key(s),
            "the ground's edge {s:?} is no part's side"
        );
    }
    for part in parts {
        for p in part.face.corners {
            let holding = faces.iter().filter(|f| {
                let [a, b, c] = f.corners.map(plan);
                orient(a, b, plan(p)) >= 0
                    && orient(b, c, plan(p)) >= 0
                    && orient(c, a, plan(p)) >= 0
            });
            if let Some(f) = holding.min_by_key(|f| f.corners) {
                let [a, b, c] = f.corners;
                let whole = orient(plan(a), plan(b), plan(c)) as f64;
                let wb = orient(plan(a), plan(p), plan(c)) as f64;
                let wc = orient(plan(a), plan(b), plan(p)) as f64;
                let z =
                    a[2] as f64 + ((b[2] - a[2]) as f64 * wb + (c[2] - a[2]) as f64 * wc) / whole;
                assert!(
                    (p[2] as f64 - z).abs() <= 0.5 + 1e-9,
                    "{p:?} is off the ground's {z}"
                );
            }
        }
    }
}

/// With no outline every face is the site's own, as it was.
#[test]
fn with_no_outline_every_face_is_kept() {
    let faces = ground(&[[0, 0, 0], [40, 0, 5], [40, 30, 9], [0, 30, 2], [17, 11, 30]]);
    let parts = refine(&faces, &[], &[]).unwrap();
    let want: Vec<Part> = faces
        .iter()
        .map(|face| Part {
            face: *face,
            region: None,
        })
        .collect();
    assert_eq!(parts, want);
}

/// A rectangle whose corners and crossings are all grid points: the ground over it is the
/// sub-division's, exactly its area, the rest the site's, and every corner on the ground's plane.
#[test]
fn an_outline_on_grid_points_cuts_exactly() {
    // On the plane z = x + y the square's diagonal runs through its least corner, from 0, 0 to
    // 100, 100; it meets the rectangle at its corner 20, 20 and its top at 40, 40.
    let faces = ground(&[[0, 0, 0], [100, 0, 100], [100, 100, 200], [0, 100, 100]]);
    let regions = [rectangle(20, 20, 60, 40)];
    let parts = refine(&faces, &[], &regions).unwrap();
    assert_eq!(area(&parts, Some(0)), 2 * 40 * 20);
    assert_eq!(area(&parts, None), 2 * 100 * 100 - 2 * 40 * 20);
    for part in &parts {
        for p in part.face.corners {
            assert_eq!(p[2], p[0] + p[1], "{p:?} is off the plane");
        }
    }
    assert!(
        parts
            .iter()
            .any(|p| p.face.corners.iter().any(|c| plan(*c) == [40, 40]))
    );
    keeps(&faces, &regions, &parts);
}

/// A crossing between grid points is rounded to the nearest (a half up), both the ground's edge
/// and the outline bent through it, and the parts on its two sides meet there.
#[test]
fn a_crossing_off_the_grid_is_rounded() {
    // The diagonal from 0, 0 to 100, 50 crosses the rectangle's side x = 31 at y 15.5: rounded up
    // to 31, 16.
    let faces = ground(&[[0, 0, 0], [100, 0, 0], [100, 50, 0], [0, 50, 0]]);
    let regions = [rectangle(31, 5, 70, 45)];
    let parts = refine(&faces, &[], &regions).unwrap();
    assert!(
        parts
            .iter()
            .any(|p| p.face.corners.iter().any(|c| plan(*c) == [31, 16]))
    );
    let inside = area(&parts, Some(0));
    assert!((inside - 2 * 39 * 40).abs() <= 2 * 39, "{inside}");
    keeps(&faces, &regions, &parts);
}

/// A ring inside another is a hole in the sub-division: the ground there is the site's.
#[test]
fn a_ring_inside_another_is_a_hole() {
    let faces = ground(&[[0, 0, 0], [60, 0, 0], [60, 60, 0], [0, 60, 0]]);
    let mut rings = rectangle(10, 10, 50, 50);
    rings.extend(rectangle(20, 20, 40, 40));
    let regions = [rings];
    let parts = refine(&faces, &[], &regions).unwrap();
    assert_eq!(area(&parts, Some(0)), 2 * (40 * 40 - 20 * 20));
    keeps(&faces, &regions, &parts);
}

/// Two sub-divisions holding one face are refused; two that share a side are not.
#[test]
fn overlapping_sub_divisions_are_refused() {
    let faces = ground(&[[0, 0, 0], [60, 0, 0], [60, 60, 0], [0, 60, 0]]);
    let both = refine(
        &faces,
        &[],
        &[rectangle(10, 10, 40, 40), rectangle(20, 20, 50, 50)],
    );
    assert!(matches!(both, Err(SiteError::Triangulation(_))), "{both:?}");
    let regions = [rectangle(10, 10, 30, 40), rectangle(30, 10, 50, 40)];
    let parts = refine(&faces, &[], &regions).unwrap();
    assert_eq!(area(&parts, Some(0)), 2 * 20 * 30);
    assert_eq!(area(&parts, Some(1)), 2 * 20 * 30);
    keeps(&faces, &regions, &parts);
}

/// What a tile takes from the cut besides the parts: each part's face (its middle inside that
/// face, the faces' parts in the faces' order), every piece of the bent outline, each ground edge
/// as it is bent, and the sub-division holding a place.
#[test]
fn the_cut_names_each_parts_face_and_the_outlines_pieces() {
    // The diagonal from 0, 0 to 100, 50 crosses the rectangle's side x = 31 at 31, 16 rounded.
    let faces = ground(&[[0, 0, 0], [100, 0, 0], [100, 50, 0], [0, 50, 0]]);
    let regions = [rectangle(31, 5, 70, 45)];
    let refined = refine_with(&faces, &[], &regions).unwrap();
    assert_eq!(refined.parts, refine(&faces, &[], &regions).unwrap());
    assert_eq!(refined.from.len(), refined.parts.len());
    assert!(refined.from.windows(2).all(|w| w[0] <= w[1]));
    for f in 0..faces.len() {
        assert!(refined.from.contains(&f), "face {f} has no part");
    }
    for (part, from) in refined.parts.iter().zip(&refined.from) {
        let [one, two, three] = part.face.corners.map(plan);
        let middle = [one[0] + two[0] + three[0], one[1] + two[1] + three[1]];
        let [p, q, r] = faces[*from].corners.map(|k| [3 * k[0], 3 * k[1]]);
        assert!(
            orient(p, q, middle) >= 0 && orient(q, r, middle) >= 0 && orient(r, p, middle) >= 0,
            "{part:?} is not in face {from}"
        );
    }
    // The rectangle's side x = 31 bends through the crossing; the diagonal bends through it too.
    assert!(refined.pieces.contains(&[[31, 5], [31, 16]]));
    assert!(refined.pieces.contains(&[[31, 16], [31, 45]]));
    // The two sides the diagonal crosses in two pieces each, the other two whole.
    assert_eq!(refined.pieces.len(), 6);
    assert_eq!(
        refined.bent.get(&[[0, 0], [100, 50]]),
        Some(&vec![[0, 0], [31, 16], [70, 35], [100, 50]])
    );
    assert_eq!(
        refined.bent.get(&[[0, 0], [100, 0]]),
        Some(&vec![[0, 0], [100, 0]])
    );
    assert_eq!(refined.region([3 * 50, 3 * 20], 3), Ok(Some(0)));
    assert_eq!(refined.region([3 * 10, 3 * 20], 3), Ok(None));
    assert_eq!(refined.region([3 * 80, 3 * 20], 3), Ok(None));
}

/// Any ground and outlines keep every promise, and each face is cut the same way from the faces
/// within two grid steps of it as from the whole ground.
#[test]
fn any_ground_and_outlines_keep_every_promise() {
    bolero::check!()
        .with_type::<(Vec<(u8, u8, u8)>, Vec<(u8, u8, u8, u8)>)>()
        .for_each(|(raw, boxes)| {
            let mut seen = BTreeSet::new();
            let at: Vec<[i64; 3]> = raw
                .iter()
                .take(12)
                .map(|(x, y, z)| [i64::from(*x % 40), i64::from(*y % 40), i64::from(*z % 25)])
                .filter(|p| seen.insert([p[0], p[1]]))
                .collect();
            let Ok(surface) = Surface::of(&points_steps(&at)) else {
                return;
            };
            let faces = surface.faces().to_vec();
            let regions: Vec<Rings> = boxes
                .iter()
                .take(3)
                .map(|(a, b, c, d)| {
                    let (x0, x1) = (i64::from(a.min(c) % 41), i64::from(a.max(c) % 41));
                    let (y0, y1) = (i64::from(b.min(d) % 41), i64::from(b.max(d) % 41));
                    rectangle(x0, y0, x1.max(x0 + 1), y1.max(y0 + 1))
                })
                .collect();
            let parts = match refine(&faces, &[], &regions) {
                Ok(parts) => parts,
                // Rectangles drawn at random may overlap, which is refused.
                Err(SiteError::Triangulation(why)) if why.contains("two sub-divisions") => return,
                Err(e) => panic!("{e:?}"),
            };
            keeps(&faces, &regions, &parts);
            for (k, face) in faces.iter().enumerate() {
                let others: Vec<Face> = faces
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != k)
                    .map(|(_, f)| *f)
                    .collect();
                let [lo, hi] = [0, 1].map(|end| {
                    let pick = |axis: usize| {
                        let v = face.corners.iter().map(|c| c[axis]);
                        if end == 0 {
                            v.min().unwrap() - 2
                        } else {
                            v.max().unwrap() + 2
                        }
                    };
                    [pick(0), pick(1)]
                });
                // Every face whose box meets the face's box grown by two steps.
                let near: Vec<Face> = others
                    .iter()
                    .filter(|f| {
                        let xs = f.corners.map(|c| c[0]);
                        let ys = f.corners.map(|c| c[1]);
                        *xs.iter().max().unwrap() >= lo[0]
                            && *xs.iter().min().unwrap() <= hi[0]
                            && *ys.iter().max().unwrap() >= lo[1]
                            && *ys.iter().min().unwrap() <= hi[1]
                    })
                    .copied()
                    .collect();
                assert_eq!(
                    refine(&[*face], &near, &regions).unwrap(),
                    refine(&[*face], &others, &regions).unwrap(),
                    "{face:?} is cut otherwise from the faces near it"
                );
            }
        });
}
