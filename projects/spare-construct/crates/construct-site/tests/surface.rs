//! A site's ground: the Delaunay triangles of its points, one surface for one set of points, the
//! lower diagonal where four points stand on one circle, faces in their one order.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{grid, orient, points_mm, pt, s3};
use construct_site::{Face, Points, SiteError, Surface};

/// Faces of `[x, y, z]` millimetre corners, as grid steps.
fn faces(corners: &[[[i64; 3]; 3]]) -> Vec<Face> {
    corners
        .iter()
        .map(|c| Face { corners: c.map(s3) })
        .collect()
}

/// Three points make one face, from its least corner anticlockwise, and the outline is the three.
#[test]
fn three_points_make_one_face() {
    let surface = Surface::of(&points_mm(&[[0, 1000, 200], [1000, 0, 100], [0, 0, 0]])).unwrap();
    assert_eq!(
        surface.faces(),
        faces(&[[[0, 0, 0], [1000, 0, 100], [0, 1000, 200]]])
    );
    assert_eq!(
        surface.outline(),
        [[0, 0, 0], [1000, 0, 100], [0, 1000, 200]].map(s3)
    );
}

/// Fewer than three points, or every point on one line, is refused in words.
#[test]
fn too_few_or_one_line_is_refused() {
    assert_eq!(
        Surface::of(&points_mm(&[])),
        Err(SiteError::TooFew { count: 0 })
    );
    assert_eq!(
        Surface::of(&points_mm(&[[0, 0, 0], [1000, 0, 0]])),
        Err(SiteError::TooFew { count: 2 })
    );
    for line in [
        vec![[0, 0, 0], [1000, 1000, 5], [2000, 2000, 9]],
        vec![
            [0, 0, 0],
            [0, 1000, 5],
            [0, 3000, 9],
            [0, -7000, 1],
            [0, 200, 0],
        ],
    ] {
        assert_eq!(
            Surface::of(&points_mm(&line)),
            Err(SiteError::OnOneLine),
            "{line:?}"
        );
    }
}

/// Four corners of a square stand on one circle, so either diagonal is Delaunay; the one taken is
/// the lower where the diagonals cross. Each case below takes a different diagonal, so whichever
/// the library picks, one of them has to be changed.
#[test]
fn of_two_diagonals_the_lower_is_taken() {
    // Raised at (0, 1000): the diagonal from (0, 0) to (1000, 1000) is lower.
    let one = Surface::of(&points_mm(&[
        [0, 0, 0],
        [1000, 0, 0],
        [1000, 1000, 0],
        [0, 1000, 1000],
    ]))
    .unwrap();
    assert_eq!(
        one.faces(),
        faces(&[
            [[0, 0, 0], [1000, 0, 0], [1000, 1000, 0]],
            [[0, 0, 0], [1000, 1000, 0], [0, 1000, 1000]],
        ])
    );
    assert_eq!(
        one.outline(),
        [[0, 0, 0], [1000, 0, 0], [1000, 1000, 0], [0, 1000, 1000]].map(s3)
    );
    // Raised at (1000, 1000): the other diagonal is lower.
    let other = Surface::of(&points_mm(&[
        [0, 0, 0],
        [1000, 0, 0],
        [1000, 1000, 1000],
        [0, 1000, 0],
    ]))
    .unwrap();
    assert_eq!(
        other.faces(),
        faces(&[
            [[0, 0, 0], [1000, 0, 0], [0, 1000, 0]],
            [[0, 1000, 0], [1000, 0, 0], [1000, 1000, 1000]],
        ])
    );
    assert_eq!(
        other.outline(),
        [[0, 0, 0], [1000, 0, 0], [1000, 1000, 1000], [0, 1000, 0]].map(s3)
    );
}

/// Where the four are on one plane both diagonals give the same ground, and the one through the
/// least of the four is taken: flat or sloping, either way round.
#[test]
fn on_one_plane_the_diagonal_through_the_least_point_is_taken() {
    let expected = |z: [i64; 4]| {
        faces(&[
            [[0, 0, z[0]], [1000, 0, z[1]], [1000, 1000, z[2]]],
            [[0, 0, z[0]], [1000, 1000, z[2]], [0, 1000, z[3]]],
        ])
    };
    // z at (0,0), (1000,0), (1000,1000), (0,1000).
    for z in [
        [0, 0, 0, 0],
        [0, 1000, 1000, 0],
        [0, 0, 1000, 1000],
        [500, -500, 500, 1500],
    ] {
        let surface = Surface::of(&points_mm(&[
            [0, 0, z[0]],
            [1000, 0, z[1]],
            [1000, 1000, z[2]],
            [0, 1000, z[3]],
        ]))
        .unwrap();
        assert_eq!(surface.faces(), expected(z), "{z:?}");
    }
}

/// A survey's square grid, every four of it on one circle: the same surface for its points in
/// any order and, moved in plan, the same surface moved.
#[test]
fn one_surface_whatever_the_order_or_place() {
    let at = grid(5, 1000, |i, j| {
        (i * 37 + j * 11) % 7 * 100 + (i * j) % 3 * 40
    });
    let surface = Surface::of(&points_mm(&at)).unwrap();
    let mut reversed = at.clone();
    reversed.reverse();
    let mut dealt: Vec<[i64; 3]> = at.iter().step_by(2).copied().collect();
    dealt.extend(at.iter().skip(1).step_by(2).copied());
    for order in [reversed, dealt] {
        assert_eq!(Surface::of(&points_mm(&order)).unwrap(), surface);
    }
    let moved: Vec<[i64; 3]> = at.iter().map(|[x, y, z]| [x + 7, y - 3_000, *z]).collect();
    let moved_surface = Surface::of(&points_mm(&moved)).unwrap();
    let shift = |p: [i64; 3]| [p[0] + 7 * 6400, p[1] - 3_000 * 6400, p[2]];
    let expected: Vec<Face> = surface
        .faces()
        .iter()
        .map(|f| Face {
            corners: f.corners.map(shift),
        })
        .collect();
    assert_eq!(moved_surface.faces(), expected);
    let outline: Vec<[i64; 3]> = surface.outline().iter().copied().map(shift).collect();
    assert_eq!(moved_surface.outline(), outline);
}

/// The faces cover the outline once, each anticlockwise from its least corner; the first is the
/// least, and each next is the least of those beside the faces already listed.
#[test]
fn faces_cover_the_ground_in_their_one_order() {
    let mut at = grid(4, 1000, |i, j| (i * 5 + j * 3) % 4 * 250);
    at.extend([[1500, 500, 2000], [2500, 1700, 50], [300, 2900, 800]]);
    let surface = Surface::of(&points_mm(&at)).unwrap();
    let list = surface.faces();
    // Area: the 3 m square, twice, in square steps.
    let twice: i128 = list
        .iter()
        .map(|f| orient(f.corners[0], f.corners[1], f.corners[2]))
        .sum();
    assert_eq!(twice, 2 * i128::from(3000 * 6400) * i128::from(3000 * 6400));
    for face in list {
        let [a, b, c] = face.corners;
        assert!(orient(a, b, c) > 0, "{face:?}");
        assert!(a < b && a < c, "{face:?}");
    }
    let least = list.iter().min_by_key(|f| f.corners).unwrap();
    assert_eq!(&list[0], least);
    let edges = |f: &Face| {
        let [a, b, c] = f.corners;
        [(a, b), (b, c), (c, a)]
    };
    for n in 1..list.len() {
        let beside = |f: &Face| {
            list[..n]
                .iter()
                .any(|e| edges(e).iter().any(|(p, q)| edges(f).contains(&(*q, *p))))
        };
        let next = list[n..]
            .iter()
            .filter(|f| beside(f))
            .min_by_key(|f| f.corners)
            .unwrap();
        assert_eq!(&list[n], next, "face {n}");
    }
}

/// The outline runs anticlockwise from its least point and holds every point on the hull's
/// edges, but no point inside.
#[test]
fn the_outline_holds_every_hull_point() {
    let at = grid(3, 1000, |i, j| i * 10 + j);
    let surface = Surface::of(&points_mm(&at)).unwrap();
    let expected = [
        [0, 0, 0],
        [1000, 0, 10],
        [2000, 0, 20],
        [2000, 1000, 21],
        [2000, 2000, 22],
        [1000, 2000, 12],
        [0, 2000, 2],
        [0, 1000, 1],
    ]
    .map(s3);
    assert_eq!(surface.outline(), expected);
    assert_eq!(surface.faces().len(), 8);
}

/// Points of other names and order give the same surface: only places and elevations count.
#[test]
fn names_do_not_count() {
    let one = Points::new(vec![
        pt("a", 0, 0, 0),
        pt("b", 1000, 0, 5),
        pt("c", 0, 1000, 9),
    ])
    .unwrap();
    let two = Points::new(vec![
        pt("z", 0, 1000, 9),
        pt("y", 0, 0, 0),
        pt("x", 1000, 0, 5),
    ])
    .unwrap();
    assert_eq!(Surface::of(&one), Surface::of(&two));
}
