//! Every shape's outline, worked out by hand: its corners, its box, its exact area, its convex
//! pieces covering it, and every refusal by name.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_params::{Area, Length};
use construct_profiles::{LEAST_SIZE, MOST_CORNERS, MOST_SIZE, Profile, ProfileError, Shape};

fn mm(v: i32) -> Length {
    Length::from_mm(v)
}

fn at(u: i32, v: i32) -> [Length; 2] {
    [mm(u), mm(v)]
}

/// Twice a ring's signed area in square steps.
fn twice(ring: &[[Length; 2]]) -> i128 {
    let count = ring.len();
    (0..count)
        .map(|at| {
            let [u0, v0] = ring[at];
            let [u1, v1] = ring[(at + 1) % count];
            i128::from(u0.steps()) * i128::from(v1.steps())
                - i128::from(u1.steps()) * i128::from(v0.steps())
        })
        .sum()
}

/// Whether a ring turns anticlockwise with no corner turning back.
fn convex(ring: &[[Length; 2]]) -> bool {
    let n = ring.len();
    twice(ring) > 0
        && (0..n).all(|k| {
            let [a, b, c] = [ring[k], ring[(k + 1) % n], ring[(k + 2) % n]]
                .map(|[u, v]| [i128::from(u.steps()), i128::from(v.steps())]);
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) >= 0
        })
}

/// A profile's outline checked against what any outline promises, and its area in square mm.
fn checked(profile: &Profile, width: i32, depth: i32) -> Area {
    let outline = profile.outline();
    assert_eq!(profile.width(), mm(width));
    assert_eq!(profile.depth(), mm(depth));
    // The box's middle is the origin.
    let (lo_u, hi_u) = bounds(outline.outer(), 0);
    let (lo_v, hi_v) = bounds(outline.outer(), 1);
    assert_eq!(lo_u + hi_u, 0, "box not centred along u");
    assert_eq!(lo_v + hi_v, 0, "box not centred along v");
    assert!(twice(outline.outer()) > 0, "outer ring not anticlockwise");
    for hole in outline.holes() {
        assert!(twice(hole) < 0, "hole not clockwise");
    }
    let area = outline.area().unwrap();
    let pieces: i128 = outline.pieces().iter().map(|p| twice(p)).sum();
    assert_eq!(pieces, area.half_square_steps(), "pieces do not cover it");
    assert!(
        outline.pieces().iter().all(|p| convex(p)),
        "a piece is not convex"
    );
    area
}

fn bounds(ring: &[[Length; 2]], axis: usize) -> (i64, i64) {
    let values = ring.iter().map(|p| p[axis].steps());
    (values.clone().min().unwrap(), values.max().unwrap())
}

#[test]
fn a_rectangle() {
    let p = Profile::new(Shape::Rectangle {
        width: mm(50),
        depth: mm(150),
    })
    .unwrap();
    assert_eq!(checked(&p, 50, 150), Area::from_mm2(7_500));
    assert_eq!(
        p.outline().outer(),
        [at(-25, -75), at(25, -75), at(25, 75), at(-25, 75)]
    );
    assert_eq!(p.outline().pieces().len(), 1);
    assert!(p.is_rectangle());
    assert!(!p.is_corner());
}

#[test]
fn an_angle() {
    let p = Profile::new(Shape::Angle {
        width: mm(100),
        depth: mm(60),
        thickness: mm(10),
    })
    .unwrap();
    assert_eq!(checked(&p, 100, 60), Area::from_mm2(1_500));
    assert_eq!(
        p.outline().outer(),
        [
            at(-50, -30),
            at(50, -30),
            at(50, -20),
            at(-40, -20),
            at(-40, 30),
            at(-50, 30)
        ]
    );
    assert!(!p.is_rectangle());
}

#[test]
fn a_tee() {
    let p = Profile::new(Shape::Tee {
        width: mm(100),
        depth: mm(80),
        flange: mm(10),
        web: mm(8),
    })
    .unwrap();
    assert_eq!(checked(&p, 100, 80), Area::from_mm2(1_560));
    assert!(p.outline().outer().contains(&at(4, -40)));
    assert!(p.outline().outer().contains(&at(50, 30)));
}

#[test]
fn an_i() {
    let p = Profile::new(Shape::I {
        width: mm(100),
        depth: mm(200),
        flange: mm(10),
        web: mm(6),
    })
    .unwrap();
    assert_eq!(checked(&p, 100, 200), Area::from_mm2(3_080));
    assert_eq!(p.outline().outer().len(), 12);
    assert!(p.outline().outer().contains(&at(-3, 90)));
}

#[test]
fn a_hollow_box() {
    let p = Profile::new(Shape::Hollow {
        width: mm(60),
        depth: mm(120),
        wall: mm(5),
    })
    .unwrap();
    assert_eq!(checked(&p, 60, 120), Area::from_mm2(1_700));
    assert_eq!(p.outline().holes().len(), 1);
    assert_eq!(p.outline().pieces().len(), 4);
    assert!(p.outline().holes()[0].contains(&at(25, 55)));
}

#[test]
fn a_corner_angle() {
    let p = Profile::new(Shape::CornerAngle {
        width: mm(100),
        depth: mm(60),
        thickness: mm(10),
    })
    .unwrap();
    assert_eq!(checked(&p, 100, 60), Area::from_mm2(1_500));
    // The outside corner is the box's high u, high v corner.
    assert!(p.outline().outer().contains(&at(50, 30)));
    assert!(!p.outline().outer().contains(&at(-50, -30)));
    assert!(p.is_corner());
}

#[test]
fn a_corner_v() {
    let p = Profile::new(Shape::CornerV {
        size: mm(100),
        thickness: mm(10),
    })
    .unwrap();
    // An L of two 100 mm legs 10 mm thick, less a 10 by 10 half square at each mitred end.
    assert_eq!(checked(&p, 100, 100), Area::from_mm2(1_800));
    assert!(p.outline().outer().contains(&at(-40, 40)));
    assert!(p.outline().outer().contains(&at(40, -40)));
    assert!(p.is_corner());
}

#[test]
fn a_corner_trapezoid() {
    let p = Profile::new(Shape::CornerTrapezoid {
        size: mm(80),
        cut: mm(20),
    })
    .unwrap();
    // Half the 80 mm square, less the 20 by 20 half square cut off its outside corner.
    assert_eq!(checked(&p, 80, 80), Area::from_mm2(3_000));
    assert_eq!(
        p.outline().outer(),
        [at(40, -40), at(40, 20), at(20, 40), at(-40, 40)]
    );
    assert_eq!(p.outline().pieces().len(), 1);
}

/// The square mm in `area`, to the nearest.
fn square_mm(area: Area) -> i128 {
    let per = 6_400_i128 * 6_400 * 2;
    (area.half_square_steps() + per / 2) / per
}

#[test]
fn a_circle() {
    let p = Profile::new(Shape::Circle { diameter: mm(100) }).unwrap();
    let area = checked(&p, 100, 100);
    // A regular polygon of 48 corners on a 50 mm circle: 24 r^2 sin(7.5 degrees) = 7831.6 mm^2.
    assert_eq!(square_mm(area), 7_832);
    assert_eq!(p.outline().outer().len(), 48);
    assert_eq!(p.outline().outer()[0], at(50, 0));
    assert_eq!(p.outline().outer()[12], at(0, 50));
    assert_eq!(p.outline().pieces().len(), 1);
}

#[test]
fn a_corner_quarter_round() {
    let p = Profile::new(Shape::CornerRound { radius: mm(100) }).unwrap();
    let area = checked(&p, 100, 100);
    // A quarter of a 48-corner polygon on a 100 mm circle: 6 r^2 sin(7.5 degrees).
    assert_eq!(square_mm(area), 7_832);
    let outer = p.outline().outer();
    assert_eq!(outer[0], at(-50, -50));
    assert_eq!(outer[1], at(50, -50));
    assert_eq!(outer[13], at(-50, 50));
    assert!(p.is_corner());
}

/// A person's outline given clockwise and away from the origin is kept anticlockwise with its
/// box's middle at the origin, and cut into triangles that cover it.
#[test]
fn a_persons_own_outline() {
    let given = vec![
        at(100, 100),
        at(100, 160),
        at(110, 160),
        at(110, 110),
        at(160, 110),
        at(160, 100),
    ];
    let p = Profile::new(Shape::Own { outline: given }).unwrap();
    assert_eq!(checked(&p, 60, 60), Area::from_mm2(1_100));
    let Shape::Own { outline } = p.shape() else {
        panic!("not an own outline");
    };
    assert_eq!(outline[0], at(30, -30));
    assert_eq!(outline.as_slice(), p.outline().outer());
    assert!(p.outline().pieces().len() >= 4);
    // The same outline given anticlockwise where it is kept is the same profile.
    let again = Profile::new(Shape::Own {
        outline: outline.clone(),
    })
    .unwrap();
    assert_eq!(again, p);
}

#[test]
fn every_refusal_is_named() {
    let small = Profile::new(Shape::Rectangle {
        width: Length::from_steps(6_398),
        depth: mm(10),
    });
    assert!(matches!(small, Err(ProfileError::TooSmall { least, .. }) if least == LEAST_SIZE));
    let large = Profile::new(Shape::Circle {
        diameter: mm(2_002),
    });
    assert!(matches!(large, Err(ProfileError::TooLarge { most, .. }) if most == MOST_SIZE));
    assert!(
        Profile::new(Shape::Circle {
            diameter: mm(2_000)
        })
        .is_ok()
    );
    let odd = Profile::new(Shape::Rectangle {
        width: Length::from_steps(64_001),
        depth: mm(10),
    });
    assert!(matches!(odd, Err(ProfileError::OddSteps { what, .. }) if what == "width"));
    let odd_web = Profile::new(Shape::Tee {
        width: mm(100),
        depth: mm(100),
        flange: mm(10),
        web: Length::from_steps(64_001),
    });
    assert!(matches!(odd_web, Err(ProfileError::OddSteps { what, .. }) if what == "web"));
}

/// The limits themselves are allowed: a size of exactly 1 mm, a person's outline of exactly
/// [`MOST_CORNERS`] corners, and one reaching exactly 2 m from where it was drawn.
#[test]
fn the_limits_themselves_are_allowed() {
    let least = Profile::new(Shape::Rectangle {
        width: LEAST_SIZE,
        depth: LEAST_SIZE,
    })
    .unwrap();
    assert_eq!(least.outline().area().unwrap(), Area::from_mm2(1));

    // A staircase of 127 steps, 1 mm each way: two corners along the bottom and two a step.
    let k = 127;
    let mut stairs = vec![at(0, 0), at(k, 0)];
    for i in 0..k {
        stairs.push(at(k - i, i + 1));
        stairs.push(at(k - i - 1, i + 1));
    }
    assert_eq!(stairs.len(), MOST_CORNERS);
    let p = Profile::new(Shape::Own { outline: stairs }).unwrap();
    assert_eq!(p.width(), mm(k));
    assert_eq!(p.outline().outer().len(), MOST_CORNERS);

    let far = Profile::new(Shape::Own {
        outline: vec![at(1_990, 0), at(2_000, 0), at(2_000, 10), at(1_990, 10)],
    })
    .unwrap();
    assert_eq!(far.outline().area().unwrap(), Area::from_mm2(100));
    let past = Profile::new(Shape::Own {
        outline: vec![at(1_990, 0), at(2_001, 0), at(2_001, 10), at(1_990, 10)],
    });
    assert!(matches!(past, Err(ProfileError::TooLarge { .. })));
}

/// A part that leaves less than a millimetre of what it sits in is refused, naming the shape.
#[test]
fn parts_that_do_not_fit_are_refused() {
    for shape in [
        Shape::Angle {
            width: mm(10),
            depth: mm(60),
            thickness: mm(10),
        },
        Shape::Angle {
            width: mm(60),
            depth: mm(10),
            thickness: mm(10),
        },
        Shape::CornerAngle {
            width: mm(10),
            depth: mm(60),
            thickness: mm(10),
        },
        Shape::CornerAngle {
            width: mm(60),
            depth: mm(10),
            thickness: mm(10),
        },
        Shape::Tee {
            width: mm(100),
            depth: mm(10),
            flange: mm(10),
            web: mm(6),
        },
        Shape::Tee {
            width: mm(10),
            depth: mm(100),
            flange: mm(10),
            web: mm(10),
        },
        Shape::I {
            width: mm(100),
            depth: mm(20),
            flange: mm(10),
            web: mm(6),
        },
        Shape::I {
            width: mm(10),
            depth: mm(100),
            flange: mm(10),
            web: mm(10),
        },
        Shape::Hollow {
            width: mm(20),
            depth: mm(100),
            wall: mm(10),
        },
        Shape::Hollow {
            width: mm(100),
            depth: mm(20),
            wall: mm(10),
        },
        Shape::CornerV {
            size: mm(20),
            thickness: mm(10),
        },
        Shape::CornerTrapezoid {
            size: mm(20),
            cut: mm(20),
        },
    ] {
        let word = shape.word();
        assert!(
            matches!(Profile::new(shape), Err(ProfileError::DoesNotFit(_))),
            "{word} that does not fit"
        );
    }
    // One millimetre left over is enough.
    let just_under = Length::from_steps(20 * 6_400 + 6_398);
    assert!(
        Profile::new(Shape::Hollow {
            width: just_under,
            depth: mm(100),
            wall: mm(10)
        })
        .is_err()
    );
    assert!(
        Profile::new(Shape::Hollow {
            width: mm(21),
            depth: mm(100),
            wall: mm(10)
        })
        .is_ok()
    );
    assert!(
        Profile::new(Shape::CornerTrapezoid {
            size: mm(22),
            cut: mm(21)
        })
        .is_ok()
    );
}

#[test]
fn an_outline_that_is_not_one_is_refused() {
    let own = |points: &[(i32, i32)]| {
        Profile::new(Shape::Own {
            outline: points.iter().map(|&(u, v)| at(u, v)).collect(),
        })
    };
    let bad = |points: &[(i32, i32)], says: &str| match own(points) {
        Err(ProfileError::BadOutline(why)) => assert!(why.contains(says), "{why}"),
        other => panic!("{other:?}"),
    };
    bad(&[(0, 0), (10, 0)], "at least 3");
    bad(&[(0, 0), (10, 10), (10, 0), (0, 10)], "meets");
    bad(&[(0, 0), (10, 0), (10, 0), (0, 10)], "same point");
    bad(&[(0, 0), (20, 0), (10, 0), (10, 10)], "straight back");
    let many: Vec<(i32, i32)> = (0..=i32::try_from(MOST_CORNERS).unwrap())
        .map(|k| (k, k * k))
        .collect();
    bad(&many, "at most");
    // Every corner on one line: no area, refused as a fold.
    assert!(own(&[(0, 0), (10, 0), (20, 0)]).is_err());
    // Too far from the origin, too wide, or a box that does not halve on the grid.
    assert!(matches!(
        own(&[(1_990, 0), (2_010, 0), (2_000, 10)]),
        Err(ProfileError::TooLarge { .. })
    ));
    assert!(matches!(
        own(&[(-1_000, 0), (1_002, 0), (0, 10)]),
        Err(ProfileError::TooLarge { .. })
    ));
    let odd = Profile::new(Shape::Own {
        outline: vec![
            [Length::from_steps(0), Length::from_steps(0)],
            [Length::from_steps(64_001), Length::from_steps(0)],
            [Length::from_steps(0), Length::from_steps(64_000)],
        ],
    });
    assert!(matches!(odd, Err(ProfileError::OddSteps { .. })));
}

/// A corner profile at a member's other end is its mirror: the outside corner moves to low u.
#[test]
fn a_mirrored_corner() {
    let p = Profile::new(Shape::CornerRound { radius: mm(100) }).unwrap();
    let m = p.outline().mirrored().unwrap();
    assert!(twice(m.outer()) > 0);
    assert_eq!(m.area().unwrap(), p.outline().area().unwrap());
    assert!(m.outer().contains(&at(50, -50)));
    assert!(m.outer().contains(&at(-50, -50)));
    assert!(m.outer().contains(&at(50, 50)));
    assert!(!m.outer().contains(&at(-50, 50)));
    assert!(m.pieces().iter().all(|piece| convex(piece)));
}
