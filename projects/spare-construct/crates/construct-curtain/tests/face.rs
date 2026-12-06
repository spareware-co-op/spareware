//! A curtain grid on a roof's faces (CON-A4-F6-P2, piece A124): where its lines stand in the
//! model, exactly where the slope allows; how many panels and how long the mullions are, each
//! worked by hand; the rule at a hip; a turned grid; and what a face refuses.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{all, every, glazed, material, mm, mullion, spec};
use construct_curtain::{
    Crossing, CurtainError, CurtainSpec, Edits, Face, FaceFrame, FaceGrid, Justify, Layout,
    Mullions, Panel, Part, face_quantities, lay,
};
use construct_params::{Angle, Area, Length, Slope};
use std::collections::BTreeMap;

/// A model point of whole millimetres, in steps.
fn pt(x: i64, y: i64, z: i64) -> [i64; 3] {
    [mm(x).steps(), mm(y).steps(), mm(z).steps()]
}

/// A plan point of whole millimetres, in steps.
fn plan(x: i64, y: i64) -> [i64; 2] {
    [mm(x).steps(), mm(y).steps()]
}

/// A model point back in whole millimetres; a point off the millimetre is a failure.
fn in_mm(p: [i64; 3]) -> [i64; 3] {
    p.map(|c| Length::from_steps(c).whole_mm().unwrap())
}

/// The 3 in 4 slope: along it, 5 for every 4 across in plan and 3 up, so a whole millimetre
/// along the slope lands on whole millimetres of the model wherever it is a multiple of 5.
fn three_four() -> Slope {
    Slope::new(3, 4).unwrap()
}

/// A lean-to 6 m along x by 4 m deep in plan, rising at 3 in 4 from its eaves on `y = 0` to its
/// high side 3 m up: 5 m along the slope.
fn lean_to() -> Face {
    Face {
        name: "o0".to_owned(),
        frame: FaceFrame::new(pt(0, 0, 0), plan(6000, 0), plan(0, 1), Some(three_four())).unwrap(),
        outline: vec![
            pt(0, 0, 0),
            pt(6000, 0, 0),
            pt(6000, 4000, 3000),
            pt(0, 4000, 3000),
        ],
    }
}

/// A 1.5 m by 1 m grid, both from the start, glazing 24 mm, these mullions.
fn bays(mullions: Mullions) -> CurtainSpec {
    spec(every(1500), every(1000), mullions, Crossing::Vertical)
}

/// The places of a face's lines of one direction, each line's two ends in whole millimetres.
fn ends(grid: &FaceGrid, vertical: bool) -> Vec<[[i64; 3]; 2]> {
    grid.lines
        .iter()
        .filter(|l| (l.direction == construct_curtain::Direction::Vertical) == vertical)
        .map(|l| l.ends.map(in_mm))
        .collect()
}

/// The grid's lines on a 3 in 4 slope stand exactly where they are worked by hand: up the slope
/// at every 1.5 m along it, across it at every 1 m measured along the slope, which is 0.8 m in plan
/// and 0.6 m up.
#[test]
fn lines_on_a_sloped_face_stand_exactly() {
    let grid = lay(&lean_to(), &bays(Mullions::default())).unwrap();
    assert_eq!(
        ends(&grid, true),
        vec![
            [[1500, 0, 0], [1500, 4000, 3000]],
            [[3000, 0, 0], [3000, 4000, 3000]],
            [[4500, 0, 0], [4500, 4000, 3000]],
        ]
    );
    assert_eq!(
        ends(&grid, false),
        vec![
            [[0, 800, 600], [6000, 800, 600]],
            [[0, 1600, 1200], [6000, 1600, 1200]],
            [[0, 2400, 1800], [6000, 2400, 1800]],
            [[0, 3200, 2400], [6000, 3200, 2400]],
        ]
    );
    // 4 bays along by 5 up the slope, each 1.5 m by 1 m on the face: 30 m2, the face's own.
    assert_eq!(grid.panels.len(), 20);
    let q = face_quantities(std::slice::from_ref(&grid)).unwrap();
    assert_eq!(q.panels, 20);
    assert_eq!(
        q.area,
        Area::from_square_steps(mm(6000).steps() * mm(5000).steps())
    );
    assert_eq!(q.panel_area, q.area);
    assert_eq!(q.glazed_area, q.area);
    assert_eq!((q.mullions, q.mullion_length), (0, Length::from_steps(0)));
}

/// With 50 by 150 mm mullions on every line and every edge, worked by hand: the border ring is
/// the face less its inside 5.9 m by 4.9 m; three bars up the slope each 4.9 m long; four bars
/// across, each 5.9 m less three bars' 50 mm; the four borders their edges' lengths.
#[test]
fn mullions_on_a_sloped_face_are_as_long_as_worked_by_hand() {
    let grid = lay(&lean_to(), &bays(all(&mullion(50, 150)))).unwrap();
    let q = face_quantities(std::slice::from_ref(&grid)).unwrap();
    assert_eq!(q.panels, 20);
    let by_kind = |border: bool| -> (usize, i64) {
        let list: Vec<_> = grid
            .mullions
            .iter()
            .filter(|m| m.direction.is_none() == border)
            .collect();
        let sum = list.iter().map(|m| m.length.whole_mm().unwrap()).sum();
        (list.len(), sum)
    };
    // Up the slope: 3 lines of 5 segments, 950 + 1000 * 3 + 950 = 4,900 each. Across: 4 lines of
    // 4 segments, 1,425 + 1,450 * 2 + 1,425 = 5,750 each.
    let up: i64 = grid
        .mullions
        .iter()
        .filter(|m| m.direction == Some(construct_curtain::Direction::Vertical))
        .map(|m| m.length.whole_mm().unwrap())
        .sum();
    assert_eq!(up, 3 * 4900);
    assert_eq!(by_kind(false), (15 + 16, 3 * 4900 + 4 * 5750));
    // The eaves and the high side 6 m, the verges 5 m along the slope.
    assert_eq!(by_kind(true), (4, 6000 + 5000 + 6000 + 5000));
    assert_eq!(q.mullions, 35);
    assert_eq!(q.mullion_length, mm(3 * 4900 + 4 * 5750 + 22_000));
    // The panels' area is the face's less every mullion's: the ring 30 - 5.9 x 4.9, the bars up
    // 3 x 0.05 x 4.9, the bars across 4 x 0.05 x 5.75 square metres.
    let square_mm = |a: i64| Area::from_square_steps(a * 6400 * 6400);
    let ring = 30_000_000 - 5_900 * 4_900;
    let bars = 3 * 50 * 4_900 + 4 * 50 * 5_750;
    assert_eq!(q.panel_area, square_mm(30_000_000 - ring - bars));
    assert_eq!(q.glazed_area, q.panel_area);
}

/// Each glazed panel and mullion is a solid on the face, its thickness carried upright as a
/// roof's layers are: 24 mm of glass square to a 3 in 4 slope stands 30 mm upright, and 150 mm of
/// mullion 187.5 mm. A rectangle on the slope is one flat piece.
#[test]
fn solids_rise_upright_by_their_thickness_on_the_slope() {
    let grid = lay(&lean_to(), &bays(all(&mullion(50, 150)))).unwrap();
    let solids = grid.solids().unwrap();
    assert_eq!(solids.len(), 20 + 35);
    let first = &solids[0];
    assert_eq!(
        first.part,
        Part::Panel(construct_curtain::PanelKind::Glazed)
    );
    assert_eq!(first.key, "panel.o0.0.0");
    assert_eq!(first.by, [0, 0, mm(30).steps()]);
    assert_eq!(first.pieces.len(), 1);
    // Its lowest corner: 50 mm in from the verge and the eaves along the slope (40 mm in plan,
    // 30 mm up), 15 mm below the face.
    assert!(
        first.pieces[0]
            .iter()
            .any(|p| *p == [mm(50).steps(), mm(40).steps(), mm(30 - 15).steps()]),
        "{:?}",
        first.pieces[0]
    );
    let bar = solids.iter().find(|s| s.part == Part::Mullion).unwrap();
    assert_eq!(
        bar.by,
        [0, 0, Length::from_steps(mm(150).steps() * 5 / 4).steps()]
    );
    assert_eq!(bar.material, material("timber-douglas-fir"));
    for solid in &solids {
        for piece in &solid.pieces {
            assert!(piece.len() >= 3);
            // Anticlockwise seen from above.
            let mut twice = 0_i128;
            for (a, b) in piece.iter().zip(piece.iter().cycle().skip(1)) {
                twice += i128::from(a[0]) * i128::from(b[1]) - i128::from(b[0]) * i128::from(a[1]);
            }
            assert!(twice > 0, "{}", solid.key);
        }
    }
}

/// The far slope of a gable sets out its lines from the same end: on a 5 m gable with bars every
/// 1.2 m from the start, both slopes' bars stand at 1.2, 2.4, 3.6 and 4.8 m along x and meet at
/// the ridge.
#[test]
fn a_gables_two_slopes_meet_at_the_ridge() {
    let s = spec(
        every(1200),
        every(1000),
        Mullions::default(),
        Crossing::Vertical,
    );
    let near = Face {
        name: "south".to_owned(),
        frame: FaceFrame::new(pt(0, 0, 0), plan(5000, 0), plan(0, 1), Some(three_four())).unwrap(),
        outline: vec![
            pt(0, 0, 0),
            pt(5000, 0, 0),
            pt(5000, 4000, 3000),
            pt(0, 4000, 3000),
        ],
    };
    let far = Face {
        name: "north".to_owned(),
        // Its eaves run from east to west, its slope rising toward -y.
        frame: FaceFrame::new(
            pt(5000, 8000, 0),
            plan(-5000, 0),
            plan(0, -1),
            Some(three_four()),
        )
        .unwrap(),
        outline: vec![
            pt(5000, 8000, 0),
            pt(0, 8000, 0),
            pt(0, 4000, 3000),
            pt(5000, 4000, 3000),
        ],
    };
    let at_ridge = |grid: &FaceGrid| -> Vec<[i64; 3]> {
        let mut tops: Vec<[i64; 3]> = ends(grid, true)
            .into_iter()
            .map(|[a, b]| if a[2] > b[2] { a } else { b })
            .collect();
        tops.sort_unstable();
        tops
    };
    let (n, f) = (lay(&near, &s).unwrap(), lay(&far, &s).unwrap());
    let expected: Vec<[i64; 3]> = [1200, 2400, 3600, 4800]
        .into_iter()
        .map(|x| [x, 4000, 3000])
        .collect();
    assert_eq!(at_ridge(&n), expected);
    assert_eq!(at_ridge(&f), expected);
}

/// Whether plan point `p` is inside the plan polygon `poly` (anticlockwise), or within `slack`
/// steps of it.
fn inside_plan(poly: &[[i64; 2]], p: [i64; 2], slack: i64) -> bool {
    poly.iter().zip(poly.iter().cycle().skip(1)).all(|(a, b)| {
        let (ex, ey) = (i128::from(b[0] - a[0]), i128::from(b[1] - a[1]));
        let (px, py) = (i128::from(p[0] - a[0]), i128::from(p[1] - a[1]));
        let cross = ex * py - ey * px;
        cross >= 0 || cross * cross <= i128::from(slack * slack) * (ex * ex + ey * ey)
    })
}

/// A hip roof 8 m by 6 m at 3 in 4 on every side: its two long slopes are trapezoids and its two
/// ends triangles, meeting at hips. The rule at a hip: each face's border mullion stands inside
/// its own face, the two as long as the hip, and every solid rises upright from inside its own
/// face, so the solids of two faces meet in the upright plane over the hip and never overlap.
/// The four faces of a hip roof `x` by `y` mm in plan (`x` at least `y`, `y` a multiple of 8) at
/// 3 in 4 from eaves at 0: south and north run the length, east and west are the ends, and the
/// ridge runs from `(y/2, y/2)` to `(x - y/2, y/2)`, `3y/8` up (a point where `x` is `y`).
fn hip_faces(x: i64, y: i64) -> [Face; 4] {
    let hip =
        |name: &str, origin: [i64; 2], eaves: [i64; 2], up: [i64; 2], corners: &[[i64; 3]]| Face {
            name: name.to_owned(),
            frame: FaceFrame::new(
                pt(origin[0], origin[1], 0),
                plan(eaves[0], eaves[1]),
                plan(up[0], up[1]),
                Some(three_four()),
            )
            .unwrap(),
            outline: corners.iter().map(|c| pt(c[0], c[1], c[2])).collect(),
        };
    let (h, top) = (y / 2, y * 3 / 8);
    let (west_end, east_end) = (h, x - h);
    [
        hip(
            "south",
            [0, 0],
            [x, 0],
            [0, 1],
            &[[0, 0, 0], [x, 0, 0], [east_end, h, top], [west_end, h, top]],
        ),
        hip(
            "east",
            [x, 0],
            [0, y],
            [-1, 0],
            &[[x, 0, 0], [x, y, 0], [east_end, h, top]],
        ),
        hip(
            "north",
            [x, y],
            [-x, 0],
            [0, -1],
            &[[x, y, 0], [0, y, 0], [west_end, h, top], [east_end, h, top]],
        ),
        hip(
            "west",
            [0, y],
            [0, -y],
            [1, 0],
            &[[0, y, 0], [0, 0, 0], [west_end, h, top]],
        ),
    ]
}

/// Every solid of each face rises from inside that face in plan (within two steps), so no solid
/// of one face reaches into another's.
fn each_inside_its_face(faces: &[Face], grids: &[FaceGrid]) {
    for (face, grid) in faces.iter().zip(grids) {
        let outline: Vec<[i64; 2]> = face.outline.iter().map(|p| [p[0], p[1]]).collect();
        for solid in grid.solids().unwrap() {
            for piece in &solid.pieces {
                for p in piece {
                    assert!(
                        inside_plan(&outline, [p[0], p[1]], 2),
                        "{} {} at {p:?}",
                        face.name,
                        solid.key
                    );
                }
            }
        }
    }
}

#[test]
fn at_a_hip_each_face_keeps_its_own_border_and_nothing_overlaps() {
    let faces = hip_faces(8000, 6000);
    let s = bays(all(&mullion(50, 150)));
    let grids: Vec<FaceGrid> = faces.iter().map(|f| lay(f, &s).unwrap()).collect();
    // The hip from the south-east corner to the ridge's east end, 3 m each way in plan and 2.25 m
    // up: sqrt(3^2 + 3^2 + 2.25^2) = 4.80234 m, to the nearest step. Each face's border mullion
    // on it is that long: the south slope has its eaves, two hips and the ridge, the east end its
    // eaves and two hips.
    let squares: u128 = [3000_i64, 3000, 2250]
        .iter()
        .map(|c| u128::try_from(mm(*c).steps()).unwrap().pow(2))
        .sum();
    let root = squares.isqrt();
    let near_hip = |l: i64| (i128::try_from(root).unwrap() - i128::from(l)).abs() <= 1;
    let borders = |grid: &FaceGrid| -> Vec<i64> {
        grid.mullions
            .iter()
            .filter(|m| m.direction.is_none())
            .map(|m| m.length.steps())
            .collect()
    };
    let (south, east) = (borders(&grids[0]), borders(&grids[1]));
    assert_eq!(south.len(), 4, "eaves, hip, ridge, hip: {south:?}");
    assert_eq!(east.len(), 3, "eaves and two hips: {east:?}");
    assert_eq!(
        south.iter().filter(|l| near_hip(**l)).count(),
        2,
        "{south:?}"
    );
    assert_eq!(east.iter().filter(|l| near_hip(**l)).count(), 2, "{east:?}");
    assert!(south.contains(&mm(8000).steps()) && south.contains(&mm(2000).steps()));
    assert!(east.contains(&mm(6000).steps()));
    each_inside_its_face(&faces, &grids);
    // A triangle's grid: its cells cut to it, none narrower than the tolerance.
    assert!(grids[1].panels.len() > 1, "a triangle holds cells");
    for panel in &grids[1].panels {
        assert!(panel.area > Area::from_square_steps(0), "{}", panel.key);
    }
}

/// A turned grid: on a level face 4 m square with bars every 1 m both ways turned 45 degrees, the
/// lines run corner to corner. The panels and mullions together cover the face to within a
/// rounding of a step along every cut edge; a turn of a right angle is refused, and so is a
/// curtain wall of a turned type.
#[test]
fn a_turned_grid_is_laid_in_the_face_and_a_wall_refuses_it() {
    let square = Face {
        name: "level".to_owned(),
        frame: FaceFrame::new(pt(0, 0, 3000), plan(1, 0), plan(0, 1), None).unwrap(),
        outline: vec![
            pt(0, 0, 3000),
            pt(4000, 0, 3000),
            pt(4000, 4000, 3000),
            pt(0, 4000, 3000),
        ],
    };
    let eighth = Angle::from_units(45 * Angle::UNITS_PER_DEGREE);
    let turned = spec(
        Layout::Spacing {
            spacing: mm(1000),
            justify: Justify::Centre,
        },
        Layout::Spacing {
            spacing: mm(1000),
            justify: Justify::Centre,
        },
        Mullions::default(),
        Crossing::Vertical,
    )
    .with_turn(eighth)
    .unwrap();
    let grid = lay(&square, &turned).unwrap();
    // Every line's ends lie on the square's edges (within the rounding of a step), at the level
    // face's height exactly.
    let near = |a: i64, b: i64| (a - b).abs() <= 2;
    let on_edge = |p: [i64; 3]| {
        let [x, y, _] = p;
        let (low, high) = (0, mm(4000).steps());
        near(x, low) || near(x, high) || near(y, low) || near(y, high)
    };
    for line in &grid.lines {
        for end in line.ends {
            assert_eq!(end[2], mm(3000).steps());
            assert!(on_edge(end), "{end:?}");
        }
    }
    // A line through the middle, corner to corner: the bars centred on the face.
    let corner =
        |p: [i64; 3], x: i64, y: i64| near(p[0], mm(x).steps()) && near(p[1], mm(y).steps());
    assert!(
        grid.lines.iter().any(|l| {
            let [a, b] = l.ends;
            (corner(a, 4000, 0) && corner(b, 0, 4000)) || (corner(a, 0, 4000) && corner(b, 4000, 0))
        }),
        "{:?}",
        grid.lines
    );
    let q = face_quantities(std::slice::from_ref(&grid)).unwrap();
    let face = q.area.half_square_steps();
    let covered = q.panel_area.half_square_steps();
    // Every cut corner is within half a step of its place and neighbouring panels share theirs, so
    // the panels cover the face to within a step along its 16 m edge: 16,000 x 6,400 square steps,
    // twice that in half square steps (about 2.5 square millimetres).
    assert!(
        (face - covered).abs() < 2 * 16_000 * 6_400,
        "{face} {covered}"
    );
    let right = Angle::from_units(90 * Angle::UNITS_PER_DEGREE);
    assert_eq!(
        turned.clone().with_turn(right),
        Err(CurtainError::BadTurn(right))
    );
    assert_eq!(
        construct_curtain::Curtain::new(mm(4000), mm(3000), turned.clone(), Edits::new()),
        Err(CurtainError::TurnedOnWall(eighth))
    );
    // Its text is version 2, the turn after the rest; read back, the same grid.
    let text = turned.to_text().unwrap();
    assert!(text.starts_with(r#"{"version":2,"#), "{text}");
    assert!(text.ends_with(r#","angle":"angle:405000000"}"#), "{text}");
    assert_eq!(CurtainSpec::from_text(&text).unwrap(), turned);
    // A turn of none is version 1, as every type written before it.
    let straight = turned.with_turn(Angle::from_units(0)).unwrap();
    assert!(straight.to_text().unwrap().starts_with(r#"{"version":1,"#));
    // Version 1 holds no turn and version 2 always one; version 3 is not one this reads.
    for wrong in [
        text.replacen(r#""version":2"#, r#""version":1"#, 1),
        straight
            .to_text()
            .unwrap()
            .replacen(r#""version":1"#, r#""version":2"#, 1),
        text.replacen(r#""version":2"#, r#""version":3"#, 1),
    ] {
        assert!(
            matches!(
                CurtainSpec::from_text(&wrong),
                Err(CurtainError::Malformed(_))
            ),
            "{wrong}"
        );
    }
}

/// What a face refuses: a door panel, a frame off the plan's axes, a face with an inside corner,
/// and border mullions that leave no room.
#[test]
fn a_face_refuses_what_it_cannot_lay() {
    let door = CurtainSpec::new(
        Layout::None,
        Layout::None,
        Panel::Door(
            construct_curtain::DoorPanel::new(
                "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                "single",
            )
            .unwrap(),
        ),
        Mullions::default(),
        Crossing::Vertical,
    )
    .unwrap();
    assert_eq!(lay(&lean_to(), &door), Err(CurtainError::DoorOnFace));
    assert_eq!(
        FaceFrame::new(
            pt(0, 0, 0),
            plan(3000, 4000),
            plan(-4, 3),
            Some(three_four())
        ),
        Err(CurtainError::FaceOffAxis)
    );
    assert_eq!(
        FaceFrame::new(pt(0, 0, 0), plan(1, 0), plan(1, 0), None),
        Err(CurtainError::BadFace(
            "the way it rises is not square to the line it rises from".to_owned()
        ))
    );
    assert_eq!(
        FaceFrame::new(
            pt(0, 0, 0),
            plan(1, 0),
            plan(0, 1),
            Some(Slope::new(-1, 4).unwrap())
        ),
        Err(CurtainError::BadFace(
            "a face rises from the line it is set out from".to_owned()
        ))
    );
    let notched = Face {
        name: "l".to_owned(),
        frame: FaceFrame::new(pt(0, 0, 0), plan(1, 0), plan(0, 1), None).unwrap(),
        outline: vec![
            pt(0, 0, 0),
            pt(4000, 0, 0),
            pt(4000, 2000, 0),
            pt(2000, 2000, 0),
            pt(2000, 4000, 0),
            pt(0, 4000, 0),
        ],
    };
    assert_eq!(
        lay(&notched, &bays(Mullions::default())),
        Err(CurtainError::BadFace(
            "face l: it is not convex (a roof plane with an inside corner is laid out later)"
                .to_owned()
        ))
    );
    // An outline that holds no area: along one line, or crossing itself as a bow tie whose two
    // halves turn opposite ways.
    let level = || FaceFrame::new(pt(0, 0, 0), plan(1, 0), plan(0, 1), None).unwrap();
    for outline in [
        vec![pt(0, 0, 0), pt(4000, 0, 0), pt(2000, 0, 0)],
        vec![
            pt(0, 0, 0),
            pt(4000, 4000, 0),
            pt(4000, 0, 0),
            pt(0, 4000, 0),
        ],
        vec![pt(0, 0, 0), pt(0, 0, 0)],
    ] {
        let flat = Face {
            name: "n".to_owned(),
            frame: level(),
            outline,
        };
        assert_eq!(
            lay(&flat, &bays(Mullions::default())),
            Err(CurtainError::BadFace("face n: it has no area".to_owned()))
        );
    }
    let narrow = Face {
        name: "strip".to_owned(),
        frame: FaceFrame::new(pt(0, 0, 0), plan(1, 0), plan(0, 1), None).unwrap(),
        outline: vec![pt(0, 0, 0), pt(4000, 0, 0), pt(4000, 80, 0), pt(0, 80, 0)],
    };
    assert_eq!(
        lay(&narrow, &bays(all(&mullion(50, 150)))),
        Err(CurtainError::NoRoomOnFace {
            face: "strip".to_owned()
        })
    );
}

/// The two border profiles go where the module header says: the vertical one on the edges that
/// run up the slope (the verges), the horizontal one on the eaves and the high side; and a face
/// with only vertical borders has mullions on its verges alone, the bars inside them.
#[test]
fn each_edge_takes_its_own_border_profile() {
    let verges_only = Mullions::default().with_ends(Some(mullion(50, 150)));
    let grid = lay(&lean_to(), &bays(verges_only)).unwrap();
    let lengths: Vec<i64> = grid
        .mullions
        .iter()
        .map(|m| m.length.whole_mm().unwrap())
        .collect();
    assert_eq!(lengths, [5000, 5000]);
    assert!(grid.mullions.iter().all(|m| m.direction.is_none()));
    let eaves_only = Mullions::default().with_foot_and_head(Some(mullion(50, 150)));
    let grid = lay(&lean_to(), &bays(eaves_only)).unwrap();
    let lengths: Vec<i64> = grid
        .mullions
        .iter()
        .map(|m| m.length.whole_mm().unwrap())
        .collect();
    assert_eq!(lengths, [6000, 6000]);
    // The panels stop at the borders' inner faces: 5 rows of 1.5 m less the two 50 mm verges.
    let q = face_quantities(std::slice::from_ref(&grid)).unwrap();
    let square_mm = |a: i64| Area::from_square_steps(a * 6400 * 6400);
    assert_eq!(q.panel_area, square_mm(6000 * 4900));
}

/// Only a verge (an edge running straight up the slope in plan) takes the type's vertical border;
/// an eaves, a ridge and a hip take its horizontal one. With a 50 mm vertical border and an 80 mm
/// horizontal one, the lean-to's two verges are 50 mm and its eaves and top 80 mm, and every
/// border of a hip roof's faces is 80 mm, its hips too (they run as much up the slope as along).
#[test]
fn a_hip_takes_the_horizontal_border_and_only_a_verge_the_vertical() {
    let (verge, other) = (mullion(50, 150), mullion(80, 150));
    let two = Mullions::default()
        .with_ends(Some(verge.clone()))
        .with_foot_and_head(Some(other.clone()));
    let borders = |grid: &FaceGrid| -> Vec<(i64, i64)> {
        grid.mullions
            .iter()
            .filter(|m| m.direction.is_none())
            .map(|m| {
                (
                    m.length.whole_mm().unwrap_or(-1),
                    m.profile.width().whole_mm().unwrap(),
                )
            })
            .collect()
    };
    let grid = lay(&lean_to(), &bays(two.clone())).unwrap();
    let mut lean = borders(&grid);
    lean.sort_unstable();
    assert_eq!(lean, [(5000, 50), (5000, 50), (6000, 80), (6000, 80)]);
    let faces = hip_faces(8000, 6000);
    let grids: Vec<FaceGrid> = faces
        .iter()
        .map(|f| lay(f, &bays(two.clone())).unwrap())
        .collect();
    for grid in &grids {
        let widths: Vec<i64> = borders(grid).iter().map(|b| b.1).collect();
        assert!(!widths.is_empty(), "{}", grid.name);
        assert!(widths.iter().all(|w| *w == 80), "{}: {widths:?}", grid.name);
    }
    assert!(
        grids[0]
            .mullions
            .iter()
            .all(|m| m.direction.is_some() || m.profile == other),
        "the south slope's hips, eaves and ridge"
    );
    each_inside_its_face(&faces, &grids);
}

/// A hip roof all but square in plan has a ridge shorter than its border mullions are wide, and
/// one square has none: the ridge's border drops out where the hips' borders meet below it, and
/// every face is laid, its borders inside it. On 6020 by 6000 mm each long slope keeps a border
/// on its eaves and two hips (and on its 20 mm ridge a sliver, or none); on 6000 square every face
/// is a triangle of three borders. (The grid is of equal bays, so no bay of the box is narrower
/// than a mullion: that is refused on a face as on a wall.)
#[test]
fn a_hip_roof_all_but_square_or_square_is_laid() {
    let s = spec(
        Layout::Most { spacing: mm(1500) },
        Layout::Most { spacing: mm(1000) },
        all(&mullion(50, 150)),
        Crossing::Vertical,
    );
    for (x, long_borders) in [(6020, 3..=4), (6000, 3..=3)] {
        let faces = hip_faces(x, 6000);
        let grids: Vec<FaceGrid> = faces
            .iter()
            .map(|f| lay(f, &s).unwrap_or_else(|e| panic!("{x} by 6000, {}: {e}", f.name)))
            .collect();
        for grid in &grids {
            let count = grid
                .mullions
                .iter()
                .filter(|m| m.direction.is_none())
                .count();
            let want = if grid.name == "south" || grid.name == "north" {
                long_borders.clone()
            } else {
                3..=3
            };
            assert!(
                want.contains(&count),
                "{x}: {} has {count} borders",
                grid.name
            );
            assert!(grid.panels.len() > 1, "{x}: {}", grid.name);
        }
        each_inside_its_face(&faces, &grids);
    }
}

/// The box's own borders carry no mullion: on a level face shaped as a parallelogram none of whose
/// edges is a verge, a type with vertical border mullions only puts none anywhere, and its one
/// panel is the whole face.
#[test]
fn the_box_round_a_face_carries_no_border() {
    let face = Face {
        name: "flat".to_owned(),
        frame: FaceFrame::new(pt(0, 0, 0), plan(1, 0), plan(0, 1), None).unwrap(),
        outline: vec![
            pt(0, 0, 0),
            pt(4000, 0, 0),
            pt(6000, 500, 0),
            pt(2000, 500, 0),
        ],
    };
    let verges_only = Mullions::default().with_ends(Some(mullion(50, 150)));
    let s = spec(Layout::None, Layout::None, verges_only, Crossing::Vertical);
    let grid = lay(&face, &s).unwrap();
    assert_eq!(grid.mullions.len(), 0);
    assert_eq!(grid.panels.len(), 1);
    assert_eq!(grid.panels[0].area, grid.area);
    assert_eq!(
        grid.area,
        Area::from_square_steps(mm(4000).steps() * mm(500).steps())
    );
}

/// An outline given closed (its first corner again at its end) is the same face; the far slope of
/// a gable, whose frame is a mirror of the plan, still gives every solid anticlockwise from above.
#[test]
fn a_closed_outline_and_a_mirrored_face_lay_alike() {
    let s = bays(all(&mullion(50, 150)));
    let mut closed = lean_to();
    closed.outline.push(closed.outline[0]);
    assert_eq!(lay(&closed, &s).unwrap(), lay(&lean_to(), &s).unwrap());
    let far = Face {
        name: "north".to_owned(),
        frame: FaceFrame::new(
            pt(6000, 8000, 0),
            plan(-6000, 0),
            plan(0, -1),
            Some(three_four()),
        )
        .unwrap(),
        outline: vec![
            pt(6000, 8000, 0),
            pt(0, 8000, 0),
            pt(0, 4000, 3000),
            pt(6000, 4000, 3000),
        ],
    };
    let grid = lay(&far, &s).unwrap();
    assert_eq!(grid.panels.len(), 20);
    for solid in grid.solids().unwrap() {
        for piece in &solid.pieces {
            let mut twice = 0_i128;
            for (a, b) in piece.iter().zip(piece.iter().cycle().skip(1)) {
                twice += i128::from(a[0]) * i128::from(b[1]) - i128::from(b[0]) * i128::from(a[1]);
            }
            assert!(twice > 0, "{}", solid.key);
        }
    }
    // What sloped glazing reads back from the two faces together, under a curtain wall's IDs.
    let both = [lay(&lean_to(), &s).unwrap(), grid];
    let q = face_quantities(&both).unwrap();
    let rows = construct_curtain::face_read_only(&q).unwrap();
    let shown: Vec<(String, String)> = rows
        .iter()
        .map(|(def, value)| (def.id().to_string(), value.clone().unwrap().stored()))
        .collect();
    let square_mm = |a: i64| Area::from_square_steps(a * 6400 * 6400);
    let panel_area = construct_params::Value::Area(q.panel_area).stored();
    assert_eq!(q.panel_area, square_mm(2 * 27_025_000));
    assert_eq!(
        shown,
        [
            ("curtain.panels".to_owned(), "number:40".to_owned()),
            ("curtain.panel-area".to_owned(), panel_area.clone()),
            ("curtain.glazed-area".to_owned(), panel_area),
            ("curtain.mullions".to_owned(), "number:70".to_owned()),
            (
                "curtain.mullion-length".to_owned(),
                construct_params::Value::Length(mm(2 * (3 * 4900 + 4 * 5750 + 22_000))).stored()
            ),
        ]
    );
}

/// The same face and grid give the same layout, every time and in every order of asking.
#[test]
fn a_face_is_laid_the_same_every_time() {
    let s = bays(all(&mullion(50, 150)));
    let once = lay(&lean_to(), &s).unwrap();
    let keys: BTreeMap<String, usize> = once
        .solids()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(n, solid)| (solid.key.clone(), n))
        .collect();
    assert_eq!(keys.len(), once.solids().unwrap().len(), "every key once");
    for _ in 0..3 {
        assert_eq!(lay(&lean_to(), &s).unwrap(), once);
    }
    // A glazed panel's slab is the type's.
    assert_eq!(once.panels[0].panel, glazed(24));
}

/// Each border on its own: on the lean-to, its start's profile stands on the verge at the low end
/// along its eaves, its end's on the verge at the high end, its foot's on its eaves and its head's
/// on its high side; on a hip roof's long face, the eaves take the foot's and the hips and the
/// ridge the head's.
#[test]
fn each_edge_of_a_face_takes_its_own_border() {
    let own = Mullions {
        border_start: Some(mullion(50, 150)),
        border_end: Some(mullion(60, 150)),
        border_foot: Some(mullion(70, 150)),
        border_head: Some(mullion(80, 150)),
        ..Mullions::default()
    };
    let grid = lay(&lean_to(), &bays(own.clone())).unwrap();
    // Each border by its width: its length, and the low corner of its outline in the grid's frame.
    let borders: BTreeMap<i64, (i64, [i64; 2])> = grid
        .mullions
        .iter()
        .filter(|m| m.direction.is_none())
        .map(|m| {
            let low = [0, 1].map(|i| m.outline.iter().map(|c| c[i]).min().unwrap());
            (
                m.profile.width().whole_mm().unwrap(),
                (m.length.whole_mm().unwrap(), low),
            )
        })
        .collect();
    assert_eq!(
        borders.keys().copied().collect::<Vec<_>>(),
        [50, 60, 70, 80]
    );
    let [start, end, foot, head] = [50, 60, 70, 80].map(|w| borders[&w]);
    assert_eq!([start.0, end.0, foot.0, head.0], [5000, 5000, 6000, 6000]);
    assert!(
        start.1[0] < end.1[0],
        "the start's verge is the low one along the eaves"
    );
    assert!(foot.1[1] < head.1[1], "the foot is the eaves");
    let faces = hip_faces(8000, 6000);
    let south = lay(&faces[0], &bays(own)).unwrap();
    let widths: Vec<(i64, i64)> = south
        .mullions
        .iter()
        .filter(|m| m.direction.is_none())
        .map(|m| {
            (
                m.length.whole_mm().unwrap_or(-1),
                m.profile.width().whole_mm().unwrap(),
            )
        })
        .collect();
    assert_eq!(widths.iter().filter(|(_, w)| *w == 70).count(), 1);
    assert!(widths.contains(&(8000, 70)), "{widths:?}");
    assert!(
        widths.iter().all(|(_, w)| *w == 70 || *w == 80),
        "{widths:?}"
    );
    assert_eq!(widths.len(), 4, "{widths:?}");
}
