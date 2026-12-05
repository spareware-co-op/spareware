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
use construct_profiles::{
    Holds, LEAST_SIZE, MOST_CORNERS, MOST_SIZE, Profile, ProfileError, Shape, Size, fields, words,
};

fn mm(v: i32) -> Length {
    Length::from_mm(v)
}

fn at(u: i32, v: i32) -> [Length; 2] {
    [mm(u), mm(v)]
}

/// A shape of the kind `word`, each size given in mm.
fn shape(word: &str, sizes: &[(&str, i32)]) -> Shape {
    let sizes: Vec<(&str, Length)> = sizes.iter().map(|&(n, v)| (n, mm(v))).collect();
    Shape::of_lengths(word, &sizes).unwrap()
}

/// A profile of the kind `word`, each size given in mm.
fn made(word: &str, sizes: &[(&str, i32)]) -> Result<Profile, ProfileError> {
    Profile::new(shape(word, sizes))
}

/// A person's own outline.
fn own(outline: Vec<[Length; 2]>) -> Result<Profile, ProfileError> {
    Profile::new(Shape::new("own", vec![("outline", Size::Corners(outline))]).unwrap())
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

/// Whether no corner of a ring is on a straight line through its neighbours.
fn every_corner_turns(ring: &[[Length; 2]]) -> bool {
    let n = ring.len();
    (0..n).all(|k| {
        let [a, b, c] = [ring[k], ring[(k + 1) % n], ring[(k + 2) % n]]
            .map(|[u, v]| [i128::from(u.steps()), i128::from(v.steps())]);
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) != 0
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
    assert!(every_corner_turns(outline.outer()), "a straight corner");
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
    let p = made("rectangle", &[("width", 50), ("depth", 150)]).unwrap();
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
    let p = made("angle", &[("width", 100), ("depth", 60), ("thickness", 10)]).unwrap();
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
    let p = made(
        "tee",
        &[("width", 100), ("depth", 80), ("flange", 10), ("web", 8)],
    )
    .unwrap();
    assert_eq!(checked(&p, 100, 80), Area::from_mm2(1_560));
    assert!(p.outline().outer().contains(&at(4, -40)));
    assert!(p.outline().outer().contains(&at(50, 30)));
}

#[test]
fn an_i() {
    let p = made(
        "i",
        &[("width", 100), ("depth", 200), ("flange", 10), ("web", 6)],
    )
    .unwrap();
    assert_eq!(checked(&p, 100, 200), Area::from_mm2(3_080));
    assert_eq!(p.outline().outer().len(), 12);
    assert!(p.outline().outer().contains(&at(-3, 90)));
}

#[test]
fn a_hollow_box() {
    let p = made("box", &[("width", 60), ("depth", 120), ("wall", 5)]).unwrap();
    assert_eq!(checked(&p, 60, 120), Area::from_mm2(1_700));
    assert_eq!(p.outline().holes().len(), 1);
    assert_eq!(p.outline().pieces().len(), 4);
    assert!(p.outline().holes()[0].contains(&at(25, 55)));
    // It does not fill its box.
    assert!(!p.is_rectangle());
}

#[test]
fn a_corner_angle() {
    let p = made(
        "corner-angle",
        &[("width", 100), ("depth", 60), ("thickness", 10)],
    )
    .unwrap();
    assert_eq!(checked(&p, 100, 60), Area::from_mm2(1_500));
    // The outside corner is the box's high u, high v corner.
    assert!(p.outline().outer().contains(&at(50, 30)));
    assert!(!p.outline().outer().contains(&at(-50, -30)));
    assert!(p.is_corner());
}

#[test]
fn a_corner_v() {
    let p = made("corner-v", &[("size", 100), ("thickness", 10)]).unwrap();
    // An L of two 100 mm legs 10 mm thick, less a 10 by 10 half square at each mitred end.
    assert_eq!(checked(&p, 100, 100), Area::from_mm2(1_800));
    assert!(p.outline().outer().contains(&at(-40, 40)));
    assert!(p.outline().outer().contains(&at(40, -40)));
    assert!(p.is_corner());
}

#[test]
fn a_corner_trapezoid() {
    let p = made("corner-trapezoid", &[("size", 80), ("cut", 20)]).unwrap();
    // Half the 80 mm square, less the 20 by 20 half square cut off its outside corner.
    assert_eq!(checked(&p, 80, 80), Area::from_mm2(3_000));
    assert_eq!(
        p.outline().outer(),
        [at(40, -40), at(40, 20), at(20, 40), at(-40, 40)]
    );
    assert_eq!(p.outline().pieces().len(), 1);
    assert!(p.is_corner());
}

/// The square mm in `area`, to the nearest.
fn square_mm(area: Area) -> i128 {
    let per = 6_400_i128 * 6_400 * 2;
    (area.half_square_steps() + per / 2) / per
}

#[test]
fn a_circle() {
    let p = made("circle", &[("diameter", 100)]).unwrap();
    let area = checked(&p, 100, 100);
    // A regular polygon of 48 corners on a 50 mm circle: 24 r^2 sin(7.5 degrees) = 7831.6 mm^2.
    assert_eq!(square_mm(area), 7_832);
    assert_eq!(p.outline().outer().len(), 48);
    assert_eq!(p.outline().outer()[0], at(50, 0));
    assert_eq!(p.outline().outer()[12], at(0, 50));
    assert_eq!(p.outline().pieces().len(), 1);
    assert!(!p.is_rectangle());
    assert!(!p.is_corner());
}

#[test]
fn a_corner_quarter_round() {
    let p = made("corner-round", &[("radius", 100)]).unwrap();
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
    let p = own(given).unwrap();
    assert_eq!(checked(&p, 60, 60), Area::from_mm2(1_100));
    let Some(Size::Corners(outline)) = p.shape().size("outline") else {
        panic!("not an own outline");
    };
    assert_eq!(outline[0], at(30, -30));
    assert_eq!(outline.as_slice(), p.outline().outer());
    assert!(p.outline().pieces().len() >= 4);
    assert!(!p.is_corner());
    // The same outline given anticlockwise where it is kept is the same profile.
    let again = own(outline.clone()).unwrap();
    assert_eq!(again, p);
}

/// A person's outline with corners on a straight line through their neighbours keeps them as it
/// was given, and its outline, which a builder is handed, leaves them out.
#[test]
fn an_own_outline_with_straight_corners_leaves_them_out_of_its_rings() {
    let given = vec![
        at(0, 0),
        at(20, 0),
        at(40, 0),
        at(40, 10),
        at(10, 10),
        at(10, 40),
        at(0, 40),
        at(0, 20),
    ];
    let p = own(given).unwrap();
    assert_eq!(checked(&p, 40, 40), Area::from_mm2(700));
    let Some(Size::Corners(kept)) = p.shape().size("outline") else {
        panic!("not an own outline");
    };
    assert_eq!(kept.len(), 8);
    assert_eq!(
        p.outline().outer(),
        [
            at(-20, -20),
            at(20, -20),
            at(20, -10),
            at(-10, -10),
            at(-10, 20),
            at(-20, 20)
        ]
    );
    // An own rectangle with a corner along an edge fills its box, as a rectangle does.
    let oblong = own(vec![at(0, 0), at(10, 0), at(30, 0), at(30, 10), at(0, 10)]).unwrap();
    assert_eq!(oblong.outline().outer().len(), 4);
    assert!(oblong.is_rectangle());
}

#[test]
fn every_refusal_is_named() {
    let small = Shape::of_lengths(
        "rectangle",
        &[("width", Length::from_steps(6_398)), ("depth", mm(10))],
    )
    .unwrap();
    assert!(
        matches!(Profile::new(small), Err(ProfileError::TooSmall { least, .. }) if least == LEAST_SIZE)
    );
    let large = made("circle", &[("diameter", 2_002)]);
    assert!(matches!(large, Err(ProfileError::TooLarge { most, .. }) if most == MOST_SIZE));
    assert!(made("circle", &[("diameter", 2_000)]).is_ok());
    let odd = Shape::of_lengths(
        "rectangle",
        &[("width", Length::from_steps(64_001)), ("depth", mm(10))],
    )
    .unwrap();
    assert!(
        matches!(Profile::new(odd), Err(ProfileError::OddSteps { what, .. }) if what == "width")
    );
    let odd_web = Shape::of_lengths(
        "tee",
        &[
            ("width", mm(100)),
            ("depth", mm(100)),
            ("flange", mm(10)),
            ("web", Length::from_steps(64_001)),
        ],
    )
    .unwrap();
    assert!(
        matches!(Profile::new(odd_web), Err(ProfileError::OddSteps { what, .. }) if what == "web")
    );
}

/// A shape is a kind's word and its sizes, each by name in the kind's order, each holding what it
/// holds: anything else is refused by name before a size is looked at.
#[test]
fn a_shape_is_given_its_kinds_sizes() {
    assert_eq!(
        Shape::of_lengths("oval", &[("width", mm(10))]),
        Err(ProfileError::UnknownShape("oval".to_owned()))
    );
    let wrong = |sizes: &[(&str, Length)]| match Shape::of_lengths("rectangle", sizes) {
        Err(ProfileError::WrongSizes(why)) => why,
        other => panic!("{other:?}"),
    };
    let said = "the rectangle shape is given width, depth, in that order";
    assert_eq!(wrong(&[("width", mm(10))]), said);
    assert_eq!(wrong(&[("depth", mm(10)), ("width", mm(10))]), said);
    assert_eq!(
        wrong(&[("width", mm(10)), ("depth", mm(10)), ("web", mm(1))]),
        said
    );
    assert_eq!(
        Shape::new("own", vec![("outline", Size::Length(mm(10)))]),
        Err(ProfileError::WrongSizes(
            "the own shape's outline is a ring of corners".to_owned()
        ))
    );
    assert_eq!(
        Shape::new(
            "circle",
            vec![("diameter", Size::Corners(vec![at(0, 0); 3]))]
        ),
        Err(ProfileError::WrongSizes(
            "the circle shape's diameter is a length".to_owned()
        )),
    );
    // Every kind's sizes say what they hold; only a person's outline holds corners.
    for word in words() {
        for field in fields(word).unwrap() {
            assert_eq!(field.holds == Holds::Corners, word == "own", "{word}");
        }
    }
    assert_eq!(fields("oval"), None);
    let named = ProfileError::UnknownShape("oval".to_owned()).to_string();
    assert!(named.starts_with("\"oval\" is not a profile shape; the shapes are rectangle, circle"));
    assert!(named.ends_with("corner-round"));
}

/// The limits themselves are allowed: a size of exactly 1 mm, a person's outline of exactly
/// [`MOST_CORNERS`] corners, and one reaching exactly 2 m from where it was drawn.
#[test]
fn the_limits_themselves_are_allowed() {
    let least = Profile::new(
        Shape::of_lengths("rectangle", &[("width", LEAST_SIZE), ("depth", LEAST_SIZE)]).unwrap(),
    )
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
    let p = own(stairs).unwrap();
    assert_eq!(p.width(), mm(k));
    assert_eq!(p.outline().outer().len(), MOST_CORNERS);

    let far = own(vec![
        at(1_990, 0),
        at(2_000, 0),
        at(2_000, 10),
        at(1_990, 10),
    ])
    .unwrap();
    assert_eq!(far.outline().area().unwrap(), Area::from_mm2(100));
    let past = own(vec![
        at(1_990, 0),
        at(2_001, 0),
        at(2_001, 10),
        at(1_990, 10),
    ]);
    assert!(matches!(past, Err(ProfileError::TooLarge { .. })));
}

/// A part that leaves less than a millimetre of what it sits in is refused, naming the shape.
#[test]
fn parts_that_do_not_fit_are_refused() {
    let cases: [(&str, &[(&str, i32)]); 13] = [
        ("angle", &[("width", 10), ("depth", 60), ("thickness", 10)]),
        ("angle", &[("width", 60), ("depth", 10), ("thickness", 10)]),
        (
            "corner-angle",
            &[("width", 10), ("depth", 60), ("thickness", 10)],
        ),
        (
            "corner-angle",
            &[("width", 60), ("depth", 10), ("thickness", 10)],
        ),
        (
            "tee",
            &[("width", 100), ("depth", 10), ("flange", 10), ("web", 6)],
        ),
        (
            "tee",
            &[("width", 10), ("depth", 100), ("flange", 10), ("web", 10)],
        ),
        (
            "i",
            &[("width", 100), ("depth", 20), ("flange", 10), ("web", 6)],
        ),
        (
            "i",
            &[("width", 10), ("depth", 100), ("flange", 10), ("web", 10)],
        ),
        ("box", &[("width", 20), ("depth", 100), ("wall", 10)]),
        ("box", &[("width", 100), ("depth", 20), ("wall", 10)]),
        ("corner-v", &[("size", 20), ("thickness", 10)]),
        ("corner-trapezoid", &[("size", 20), ("cut", 20)]),
        // The review's case: 1 mm along each side, 0.71 mm between the faces.
        ("corner-trapezoid", &[("size", 22), ("cut", 21)]),
    ];
    for (word, sizes) in cases {
        assert!(
            matches!(made(word, sizes), Err(ProfileError::DoesNotFit(_))),
            "{word} {sizes:?} that does not fit"
        );
    }
    // One millimetre left over is enough.
    let just_under = Length::from_steps(20 * 6_400 + 6_398);
    let hollow = |width: Length| {
        Profile::new(
            Shape::of_lengths(
                "box",
                &[("width", width), ("depth", mm(100)), ("wall", mm(10))],
            )
            .unwrap(),
        )
    };
    assert!(hollow(just_under).is_err());
    assert!(hollow(mm(21)).is_ok());
}

/// Every part is held to 1 mm across, square to its faces: exactly 1 mm (or, across a corner
/// profile's diagonal faces, the first step at or past it) is taken, a step less is refused.
#[test]
fn every_part_is_at_least_a_millimetre_thick() {
    let step = |v: i64| Length::from_steps(v);
    let mm = |v: i64| step(v * 6_400);
    let fits = |word: &str, sizes: &[(&str, Length)]| match Profile::new(
        Shape::of_lengths(word, sizes).unwrap(),
    ) {
        Ok(_) => true,
        Err(ProfileError::DoesNotFit(_)) => false,
        Err(other) => panic!("{word}: {other:?}"),
    };
    let tee = |web: Length| {
        [
            ("width", mm(100)),
            ("depth", mm(80)),
            ("flange", mm(10)),
            ("web", web),
        ]
    };
    // A 100 mm flange stands 1 mm past a 98 mm web on each side; past a web two steps thicker, a
    // step less.
    assert!(fits("tee", &tee(mm(98))));
    assert!(!fits("tee", &tee(step(98 * 6_400 + 2))));
    assert!(fits("i", &tee(mm(98))));
    assert!(!fits("i", &tee(step(98 * 6_400 + 2))));
    // A tee's web below its flange, and an I's between its flanges.
    let deep = |depth: i64, flange: Length| {
        [
            ("width", mm(100)),
            ("depth", mm(depth)),
            ("flange", flange),
            ("web", mm(8)),
        ]
    };
    assert!(fits("tee", &deep(11, mm(10))));
    assert!(!fits("tee", &deep(11, step(10 * 6_400 + 1))));
    assert!(fits("i", &deep(22, step(10 * 6_400 + 3_200))));
    assert!(!fits("i", &deep(22, step(10 * 6_400 + 3_201))));
    // An angle's leg past the other leg.
    for word in ["angle", "corner-angle"] {
        let angle = |thickness: Length| {
            [
                ("width", mm(60)),
                ("depth", mm(80)),
                ("thickness", thickness),
            ]
        };
        assert!(fits(word, &angle(mm(59))));
        assert!(!fits(word, &angle(step(59 * 6_400 + 1))));
    }
    // A hollow box's hollow, each way.
    let hollow = |width: Length, depth: Length| {
        [
            ("width", width),
            ("depth", depth),
            ("wall", step(10 * 6_400 + 3_200)),
        ]
    };
    assert!(fits("box", &hollow(mm(22), mm(100))));
    assert!(!fits("box", &hollow(step(22 * 6_400 - 2), mm(100))));
    assert!(fits("box", &hollow(mm(100), mm(22))));
    assert!(!fits("box", &hollow(mm(100), step(22 * 6_400 - 2))));
    // A corner V's inside faces.
    let v = |thickness: Length| [("size", mm(22)), ("thickness", thickness)];
    assert!(fits("corner-v", &v(step(10 * 6_400 + 3_200))));
    assert!(!fits("corner-v", &v(step(10 * 6_400 + 3_201))));
    // A corner trapezoid's faces, square to its bisector: (size - cut) / sqrt 2 apart, at least
    // 6,400 steps from 9,051 steps of size less cut.
    let trapezoid = |cut: i64| [("size", mm(100)), ("cut", step(100 * 6_400 - cut))];
    assert!(fits("corner-trapezoid", &trapezoid(9_051)));
    assert!(!fits("corner-trapezoid", &trapezoid(9_050)));
}

#[test]
fn an_outline_that_is_not_one_is_refused() {
    let own_at = |points: &[(i32, i32)]| own(points.iter().map(|&(u, v)| at(u, v)).collect());
    let bad = |points: &[(i32, i32)], says: &str| match own_at(points) {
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
    assert!(own_at(&[(0, 0), (10, 0), (20, 0)]).is_err());
    // Too far from the origin, too wide, or a box that does not halve on the grid.
    assert!(matches!(
        own_at(&[(1_990, 0), (2_010, 0), (2_000, 10)]),
        Err(ProfileError::TooLarge { .. })
    ));
    assert!(matches!(
        own_at(&[(-1_000, 0), (1_002, 0), (0, 10)]),
        Err(ProfileError::TooLarge { .. })
    ));
    let odd = own(vec![
        [Length::from_steps(0), Length::from_steps(0)],
        [Length::from_steps(64_001), Length::from_steps(0)],
        [Length::from_steps(0), Length::from_steps(64_000)],
    ]);
    assert!(matches!(odd, Err(ProfileError::OddSteps { .. })));
}

/// A corner profile at a member's other end is its mirror: the outside corner moves to low u.
#[test]
fn a_mirrored_corner() {
    let p = made("corner-round", &[("radius", 100)]).unwrap();
    let m = p.outline().mirrored().unwrap();
    assert!(twice(m.outer()) > 0);
    assert_eq!(m.area().unwrap(), p.outline().area().unwrap());
    assert!(m.outer().contains(&at(50, -50)));
    assert!(m.outer().contains(&at(-50, -50)));
    assert!(m.outer().contains(&at(50, 50)));
    assert!(!m.outer().contains(&at(-50, 50)));
    assert!(m.pieces().iter().all(|piece| convex(piece)));
}
