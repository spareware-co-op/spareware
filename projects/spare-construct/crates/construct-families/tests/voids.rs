//! A family's voids (CON-A7-F3-P2, piece A141, job 14.17): what a recipe declares it cuts is
//! solved at each type's values to its outline between its two heights; the checker refuses a
//! void that names what is not there; each evaluation refusal names the void and why; a void is
//! given as the upright prisms it is cut as, one for a level outline and a box for each cell of
//! an upright one, anticlockwise whichever way it was drawn, its cells and the work of cutting
//! it into them counted against the limits; a prism turned is the prism turned
//! exactly, and one seated at any angle has each corner the nearest grid step to where the exact
//! turn puts it; and a document takes a family only if its voids solve and stand upright. Judged
//! through this crate's own types; no engine is asked.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{Fixture, WASTE, assert_has, edit, problems, read};
use construct_families::{
    Base, Constraint, Hosting, Key, Limit, Limits, LoadRefusal, Place, Prism, ProblemKind, Reason,
    Recipe, Seat, SolvedVoid, Sort, Turn, TypeValues, loadable, opening, voids, voids_within,
};
use construct_params::Length;
use serde_json::{Value, json};

fn key(text: &str) -> Key {
    Key::parse(text).unwrap()
}

fn mm(v: i64) -> Length {
    Length::checked_from_mm(v).unwrap()
}

/// A plan point in whole millimetres.
fn at(x: i64, y: i64) -> [Length; 2] {
    [mm(x), mm(y)]
}

/// Twice the area a plan holds, above zero when it runs anticlockwise, by the shoelace rule.
fn twice_area(plan: &[[Length; 2]]) -> i128 {
    (0..plan.len())
        .map(|i| {
            let (a, b) = (plan[i], plan[(i + 1) % plan.len()]);
            i128::from(a[0].steps()) * i128::from(b[1].steps())
                - i128::from(b[0].steps()) * i128::from(a[1].steps())
        })
        .sum()
}

/// The floor waste's values for a type, its cut 40 mm deep.
fn waste_values(recipe: &Recipe, ty: &str, depth: i64) -> TypeValues {
    TypeValues::of(recipe, &key(ty))
        .unwrap()
        .with_instance(key("cut_depth"), format!("length:q0:{}", depth * 6400))
}

/// A recipe that is one void and nothing else: a plane `p` parallel to `base` at `offset`, a
/// sketch `s` on it whose points are `corners` (millimetres, each fixed where it is drawn) joined
/// in order into the loop `l0`, `l1`, and on, and the void `cut` of that loop from `start` to
/// `end`. It has one type, `only`.
fn one_void(base: &str, offset: &str, corners: &[(i64, i64)], start: &str, end: &str) -> Value {
    let name = |n: usize| format!("c{n}");
    let points: Vec<Value> = corners
        .iter()
        .enumerate()
        .map(|(n, (x, y))| {
            json!({
                "key": name(n),
                "x": format!("length:q0:{}", x * 6400),
                "y": format!("length:q0:{}", y * 6400),
            })
        })
        .collect();
    let lines: Vec<Value> = (0..corners.len())
        .map(|n| json!({"key": format!("l{n}"), "start": name(n), "end": name((n + 1) % corners.len())}))
        .collect();
    let fixed: Vec<Value> = (0..corners.len())
        .map(|n| json!({"kind": "fixed", "point": name(n)}))
        .collect();
    let profile: Vec<String> = (0..corners.len()).map(|n| format!("l{n}")).collect();
    json!({
        "format": 1,
        "id": "F-void",
        "name": "One void",
        "category": 2600,
        "parameters": [],
        "planes": [{"key": "p", "base": base, "offset": offset}],
        "sketches": [{
            "key": "s", "plane": "p", "points": points, "lines": lines, "arcs": [],
            "circles": [], "constraints": fixed
        }],
        "steps": [],
        "symbols": [],
        "hosting": {"host": "unhosted"},
        "voids": [{"key": "cut", "sketch": "s", "profile": profile, "start": start, "end": end}],
        "types": [{"key": "only", "name": "Only", "values": []}]
    })
}

/// The one void of [`one_void`], solved.
fn solved(value: &Value) -> SolvedVoid {
    let recipe = Recipe::from_value(value).unwrap();
    let all = voids(&recipe, &TypeValues::of(&recipe, &key("only")).unwrap()).unwrap();
    assert_eq!(all.voids.len(), 1);
    all.voids[0].clone()
}

const RECTANGLE: [(i64, i64); 4] = [(0, 0), (10, 0), (10, 4), (0, 4)];
const L: [(i64, i64); 6] = [(0, 0), (10, 0), (10, 3), (4, 3), (4, 9), (0, 9)];

/// The floor waste declares a floor and one void: at each type's size the square of its grate,
/// centred on the family's origin, from the floor's top face (its `z = 0`) down by the depth each
/// placed copy holds: 500 mm unless it sets one, 40 mm when it does. The outline is a closed loop
/// of four, each corner once, on the level plane; solving it twice gives the same answer, and it
/// uses four corners of the result size and no solid step.
#[test]
fn the_floor_waste_cuts_its_grate_square_down_from_its_floor() {
    let waste = read(WASTE);
    assert_eq!(waste.hosting, Hosting::Floor);
    assert_eq!(waste.voids.len(), 1);
    for (ty, half) in [("w100", 50), ("w150", 75)] {
        let values = TypeValues::of(&waste, &key(ty)).unwrap();
        let all = voids(&waste, &values).unwrap();
        assert_eq!(all.voids.len(), 1, "{ty}");
        let cut = &all.voids[0];
        assert_eq!(cut.key, key("cut"), "{ty}");
        assert_eq!(cut.base, Base::Xy, "{ty}");
        assert_eq!(
            cut.outline,
            [
                at(-half, -half),
                at(half, -half),
                at(half, half),
                at(-half, half)
            ],
            "{ty}"
        );
        assert_eq!((cut.low, cut.high), (mm(-500), mm(0)), "{ty}");
        assert_eq!(all.used.corners, 4, "{ty}");
        assert_eq!(all.used.solid_steps, 0, "{ty}");
        assert!(
            all.used.solver_steps > 0 && all.used.formula_bytes > 0,
            "{ty}"
        );
        assert_eq!(voids(&waste, &values).unwrap(), all, "{ty}: again");
        let shallow = voids(&waste, &waste_values(&waste, ty, 40)).unwrap();
        assert_eq!(
            (shallow.voids[0].low, shallow.voids[0].high),
            (mm(-40), mm(0)),
            "{ty}"
        );
        assert_eq!(shallow.voids[0].outline, cut.outline, "{ty}");
    }
}

/// A recipe with no voids gives none, and uses nothing but its formulas.
#[test]
fn a_family_with_no_voids_cuts_nothing() {
    let door = read(common::DOOR);
    assert_eq!(door.voids, Vec::<construct_families::Void>::new());
    let all = voids(&door, &TypeValues::of(&door, &key("d820")).unwrap()).unwrap();
    assert_eq!(all.voids, Vec::<construct_families::SolvedVoid>::new());
    assert_eq!((all.used.corners, all.used.solver_steps), (0, 0));
}

/// A void's heights are measured from its sketch's plane, written either way round: on a plane
/// 30 mm up, a void from 5 mm to -20 mm lies between 10 mm and 35 mm of the family's frame, the
/// lower first, and the same written from -20 mm to 5 mm.
#[test]
fn a_voids_heights_are_from_its_plane_the_lower_first() {
    for (start, end) in [("5 mm", "0 mm - 20 mm"), ("0 mm - 20 mm", "5 mm")] {
        let cut = solved(&one_void("xy", "30 mm", &RECTANGLE, start, end));
        assert_eq!((cut.low, cut.high), (mm(10), mm(35)), "{start} to {end}");
    }
}

/// A void on a level plane is one upright prism: its outline between its two heights. Drawn
/// clockwise it is the same prism, its outline turned round to run anticlockwise seen from above.
#[test]
fn a_level_void_is_one_prism_anticlockwise_however_it_was_drawn() {
    let cut = solved(&one_void("xy", "0 mm", &RECTANGLE, "0 mm - 40 mm", "0 mm"));
    let prisms = cut.upright();
    assert_eq!(
        prisms,
        [Prism {
            plan: vec![at(0, 0), at(10, 0), at(10, 4), at(0, 4)],
            low: mm(-40),
            high: mm(0),
        }]
    );
    assert_eq!(twice_area(&prisms[0].plan), 2 * 40 * 6400 * 6400);

    let clockwise: Vec<(i64, i64)> = RECTANGLE.iter().rev().copied().collect();
    let cut = solved(&one_void("xy", "0 mm", &clockwise, "0 mm - 40 mm", "0 mm"));
    assert_eq!(cut.outline, [at(0, 4), at(10, 4), at(10, 0), at(0, 0)]);
    let turned_round = cut.upright();
    assert_eq!(turned_round.len(), 1);
    assert_eq!(
        turned_round[0].plan,
        [at(0, 0), at(10, 0), at(10, 4), at(0, 4)]
    );
    assert_eq!(twice_area(&turned_round[0].plan), 2 * 40 * 6400 * 6400);
    assert_eq!(
        (turned_round[0].low, turned_round[0].high),
        (mm(-40), mm(0))
    );

    // Any outline of lines stands on a level plane: a triangle with a sloped edge is one prism.
    let triangle = solved(&one_void(
        "xy",
        "0 mm",
        &[(0, 0), (10, 0), (3, 7)],
        "0 mm",
        "25 mm",
    ));
    let prism = &triangle.upright()[0];
    assert_eq!(prism.plan, [at(0, 0), at(10, 0), at(3, 7)]);
    assert_eq!((prism.low, prism.high), (mm(0), mm(25)));
}

/// A void on an upright plane with square edges is an upright box for each cell of its outline.
/// A rectangle 10 wide and 4 high on the `xz` plane, from 40 mm behind the plane to it, is one
/// box: 10 along x, the 40 across y, between the rectangle's two heights. The same on a `yz`
/// plane lies along y and runs across x. Each box runs anticlockwise.
#[test]
fn an_upright_void_with_square_edges_is_its_upright_boxes() {
    let cut = solved(&one_void("xz", "0 mm", &RECTANGLE, "0 mm - 40 mm", "0 mm"));
    assert_eq!(cut.base, Base::Xz);
    assert_eq!(
        cut.upright(),
        [Prism {
            plan: vec![at(0, -40), at(10, -40), at(10, 0), at(0, 0)],
            low: mm(0),
            high: mm(4),
        }]
    );
    let side = solved(&one_void("yz", "0 mm", &RECTANGLE, "0 mm - 40 mm", "0 mm"));
    assert_eq!(side.base, Base::Yz);
    assert_eq!(
        side.upright(),
        [Prism {
            plan: vec![at(-40, 0), at(0, 0), at(0, 10), at(-40, 10)],
            low: mm(0),
            high: mm(4),
        }]
    );
    // On a plane 30 mm out, the box is 30 mm further along the plane's normal.
    let out = solved(&one_void("xz", "30 mm", &RECTANGLE, "0 mm - 40 mm", "0 mm"));
    assert_eq!(
        out.upright()[0].plan,
        [at(0, -10), at(10, -10), at(10, 30), at(0, 30)]
    );
    // An L is two boxes that share part of a side: its upright leg, 4 wide and 9 high, then its
    // foot, the 6 beyond it and 3 high. Drawn the other way round it is the same two.
    for corners in [L.to_vec(), L.iter().rev().copied().collect::<Vec<_>>()] {
        let l = solved(&one_void("xz", "0 mm", &corners, "0 mm", "25 mm"));
        let boxes = l.upright();
        assert_eq!(
            boxes,
            [
                Prism {
                    plan: vec![at(0, 0), at(4, 0), at(4, 25), at(0, 25)],
                    low: mm(0),
                    high: mm(9),
                },
                Prism {
                    plan: vec![at(4, 0), at(10, 0), at(10, 25), at(4, 25)],
                    low: mm(0),
                    high: mm(3),
                },
            ]
        );
        for b in boxes {
            assert!(twice_area(&b.plan) > 0);
        }
    }
}

/// Why the one void of [`one_void`] is refused, at the void.
fn unsolved(value: &Value) -> Reason {
    let recipe = Recipe::from_value(value).unwrap();
    let e = voids(&recipe, &TypeValues::of(&recipe, &key("only")).unwrap()).unwrap_err();
    assert_eq!(e.place(), &Place::Void(key("cut")), "{e}");
    e.reason().clone()
}

/// What cannot stand upright is refused, at the void, with its reason: a void on an upright plane
/// with a sloped edge, on either upright plane, and an outline whose corners lie along one line,
/// on any plane.
#[test]
fn a_void_that_cannot_stand_upright_says_why() {
    let sloped = [(0, 0), (10, 0), (10, 4), (3, 7)];
    for base in ["xz", "yz"] {
        let why = unsolved(&one_void(base, "0 mm", &sloped, "0 mm", "25 mm"));
        assert_eq!(why, Reason::VoidNotSquare, "{base}");
    }
    assert_eq!(
        Reason::VoidNotSquare.to_string(),
        "the void is on an upright plane and has an edge along neither of its sketch's axes, and \
         a void is cut only as upright prisms: draw it on a level plane, or with every edge along \
         an axis"
    );
    let line = [(0, 0), (5, 0), (10, 0)];
    for base in ["xy", "xz", "yz"] {
        let why = unsolved(&one_void(base, "0 mm", &line, "0 mm", "25 mm"));
        assert_eq!(why, Reason::NoArea, "{base}");
    }
    assert_eq!(Reason::NoArea.to_string(), "its outline has no area");
}

/// A comb on its back, in millimetres: a bar `teeth` times two and one long and 1 high, and a
/// tooth up from every other millimetre of it, each `1 + n % 4` high.
fn comb(teeth: i64) -> Vec<(i64, i64)> {
    let mut ring = vec![(0, 0), (2 * teeth + 1, 0), (2 * teeth + 1, 1)];
    for n in (0..teeth).rev() {
        let (left, right, top) = (2 * n + 1, 2 * n + 2, 2 + n % 4);
        ring.extend([(right, 1), (right, top), (left, top), (left, 1)]);
    }
    ring.push((0, 1));
    ring
}

/// The comb of `teeth` as the one void of [`one_void`] on the `xz` plane, its corners where they
/// are drawn and held by nothing.
fn comb_void(teeth: i64) -> Recipe {
    let mut value = one_void("xz", "0 mm", &comb(teeth), "0 mm", "25 mm");
    value["sketches"][0]["constraints"] = json!([]);
    Recipe::from_value(&value).unwrap()
}

/// An upright void's cells count against the result size, four corners each, after its outline's,
/// as a seated upright profile's boxes do, and cutting it into cells is counted before it is
/// done: an L on the `xz` plane uses its six corners, two cells' eight and six tests (two
/// stretches, three level edges), and one corner fewer is refused at the void; the same L on the
/// level plane is one prism and uses its six corners and no test. A comb's cells and tests are
/// counted the same way, and past the limit it is refused at the void, before any cell is made,
/// and by the document, in words (the build module's own tests refuse a comb of 4,004 corners at
/// the default limit).
#[test]
fn an_upright_voids_cells_are_counted_against_the_limits() {
    let l = Recipe::from_value(&one_void("xz", "0 mm", &L, "0 mm", "25 mm")).unwrap();
    let values = TypeValues::of(&l, &key("only")).unwrap();
    let all = voids(&l, &values).unwrap();
    assert_eq!(all.voids[0].upright().len(), 2);
    assert_eq!((all.used.corners, all.used.cell_tests), (14, 6));
    let mut tight = Limits::DEFAULT;
    tight.corners = 13;
    let e = voids_within(&l, &values, tight).unwrap_err();
    assert_eq!(
        (e.place(), e.reason()),
        (
            &Place::Void(key("cut")),
            &Reason::LimitReached {
                limit: Limit::ResultSize,
                allowed: 13
            }
        )
    );
    tight.corners = 14;
    assert!(voids_within(&l, &values, tight).is_ok());
    let level = Recipe::from_value(&one_void("xy", "0 mm", &L, "0 mm", "25 mm")).unwrap();
    let used = voids(&level, &values).unwrap().used;
    assert_eq!((used.corners, used.cell_tests), (6, 0));

    // A comb of 404 corners: 201 stretches, 202 level edges, 201 cells. Past a limit of fewer
    // tests it is refused at the void, before any cell is made.
    let small = comb_void(100);
    let values = TypeValues::of(&small, &key("only")).unwrap();
    let all = voids(&small, &values).unwrap();
    assert_eq!(all.voids[0].upright().len(), 201);
    assert_eq!(
        (all.used.corners, all.used.cell_tests),
        (404 + 201 * 4, 201 * 202)
    );
    tight = Limits::DEFAULT;
    tight.cell_tests = 201 * 202 - 1;
    let e = voids_within(&small, &values, tight).unwrap_err();
    assert_eq!(
        (e.place(), e.reason()),
        (
            &Place::Void(key("cut")),
            &Reason::LimitReached {
                limit: Limit::CellTests,
                allowed: 201 * 202 - 1
            }
        )
    );
    let fixture = Fixture::new();
    loadable(&small, &fixture.library(), Limits::DEFAULT).unwrap();
    let e = loadable(&small, &fixture.library(), tight).unwrap_err();
    assert_eq!(
        e.to_string(),
        "its type only does not build: void cut: evaluating it would pass the limit of 40601 tests \
         cutting an upright outline into cells for one type"
    );
}

/// A prism turned is the prism turned, corner for corner, its heights kept: a quarter turn takes
/// `(x, y)` to `(-y, x)`, a half turn to `(-x, -y)`, three quarters to `(y, -x)`, and it still
/// runs anticlockwise.
#[test]
fn a_prism_turned_is_the_prism_turned_exactly() {
    let cut = solved(&one_void("xy", "0 mm", &RECTANGLE, "0 mm - 40 mm", "0 mm"));
    let prism = cut.upright()[0].clone();
    let by_hand = |turn: Turn| -> Vec<[Length; 2]> {
        RECTANGLE
            .iter()
            .map(|&(x, y)| match turn {
                Turn::None => at(x, y),
                Turn::Quarter => at(-y, x),
                Turn::Half => at(-x, -y),
                Turn::ThreeQuarters => at(y, -x),
            })
            .collect()
    };
    for turn in Turn::ALL {
        let turned = prism.turned(turn).unwrap();
        assert_eq!(turned.plan, by_hand(turn), "{turn:?}");
        assert_eq!((turned.low, turned.high), (mm(-40), mm(0)), "{turn:?}");
        assert_eq!(
            twice_area(&turned.plan),
            twice_area(&prism.plan),
            "{turn:?}"
        );
    }
    assert_eq!(prism.turned(Turn::None).unwrap(), prism);
    let far = Prism {
        plan: vec![[Length::from_steps(i64::MIN), mm(0)]],
        low: mm(0),
        high: mm(1),
    };
    assert_eq!(far.turned(Turn::Half), Err(Reason::OutOfRange));
}

/// A prism seated along an axis is the prism turned and moved by whole steps; on a 3:4:5 way
/// every corner on a multiple of five steps lands exactly; and at 45 degrees each corner is the
/// nearest grid step to where the exact turn puts it (checked on whole numbers, by squaring: the
/// answer `m` to `n / sqrt 2` has `(2m - 1)^2 * 2 <= (2n)^2 < (2m + 1)^2 * 2`), the heights are
/// kept, and the outline still runs anticlockwise.
#[test]
fn a_prism_seated_has_each_corner_rounded_once_to_the_nearest_step() {
    let cut = solved(&one_void("xy", "0 mm", &RECTANGLE, "0 mm - 40 mm", "0 mm"));
    let prism = cut.upright()[0].clone();

    // Along +y, its origin 3 mm along and 2 mm to the left of a base at (100, 200) mm.
    let step = |v: i64| v * 6400;
    let quarter = Seat::new([0, 7], [step(100), step(200)], [step(3), step(2)]).unwrap();
    let seated = prism.seated(&quarter).unwrap();
    let by_hand: Vec<[Length; 2]> = RECTANGLE
        .iter()
        .map(|&(x, y)| at(100 - (2 + y), 200 + (3 + x)))
        .collect();
    assert_eq!(seated.plan, by_hand);
    assert_eq!((seated.low, seated.high), (mm(-40), mm(0)));

    // 3:4:5: (x, y) lands at ((3x - 4y) / 5, (4x + 3y) / 5); 10 mm and 4 mm are multiples of
    // five steps, so nothing is rounded.
    let slope = Seat::new([3, 4], [0, 0], [0, 0]).unwrap();
    let seated = prism.seated(&slope).unwrap();
    let exact = |x: i64, y: i64| {
        [
            Length::from_steps((3 * step(x) - 4 * step(y)) / 5),
            Length::from_steps((4 * step(x) + 3 * step(y)) / 5),
        ]
    };
    assert_eq!(
        seated.plan,
        [exact(0, 0), exact(10, 0), exact(10, 4), exact(0, 4)]
    );

    // 45 degrees, the corners at odd numbers of steps so that each is rounded.
    let odd = Prism {
        plan: [[1, 0], [64_001, 0], [64_001, 25_601], [1, 25_601]]
            .iter()
            .map(|p: &[i64; 2]| [Length::from_steps(p[0]), Length::from_steps(p[1])])
            .collect(),
        low: mm(-40),
        high: mm(0),
    };
    let diagonal = Seat::new([1, 1], [0, 0], [0, 0]).unwrap();
    let seated = odd.seated(&diagonal).unwrap();
    let nearest = |n: i64, m: i64| {
        let (m, two_n) = (i128::from(m), 2 * i128::from(n));
        (2 * m.abs() - 1).pow(2) * 2 <= two_n.pow(2)
            && two_n.pow(2) < (2 * m.abs() + 1).pow(2) * 2
            && (m == 0 || (m < 0) == (n < 0))
    };
    for (from, to) in odd.plan.iter().zip(&seated.plan) {
        let (x, y) = (from[0].steps(), from[1].steps());
        assert!(nearest(x - y, to[0].steps()), "{from:?} to {to:?}");
        assert!(nearest(x + y, to[1].steps()), "{from:?} to {to:?}");
    }
    assert_eq!((seated.low, seated.high), (mm(-40), mm(0)));
    assert!(twice_area(&seated.plan) > 0);
    // A rounded corner is not where a whole-step turn would put it.
    assert_ne!(
        seated.plan[0],
        [Length::from_steps(0), Length::from_steps(0)]
    );
}

/// Each evaluation refusal names the void and why, or the sketch's own place: a void that starts
/// and ends at one height, an outline that is not a closed loop, two voids with one key, a sketch
/// that is missing, a sketch that cannot be solved at its values, and a result past its limit.
#[test]
fn a_void_that_cannot_be_solved_says_what_and_why() {
    let waste = read(WASTE);
    let values = TypeValues::of(&waste, &key("w100")).unwrap();
    let refused = |recipe: &Recipe| voids(recipe, &values).unwrap_err();
    let cut = Place::Void(key("cut"));

    let mut flat = waste.clone();
    flat.voids[0].start = "0 mm".to_owned();
    let e = refused(&flat);
    assert_eq!((e.place(), e.reason()), (&cut, &Reason::NoThickness));
    assert_eq!(
        e.to_string(),
        "void cut: it starts and ends at the same height"
    );

    let mut open = waste.clone();
    open.voids[0].profile.pop();
    let e = refused(&open);
    assert_eq!((e.place(), e.reason()), (&cut, &Reason::NotALoop));

    let mut twice = waste.clone();
    twice.voids.push(waste.voids[0].clone());
    let e = refused(&twice);
    assert_eq!(e.place(), &cut);
    assert_eq!(
        e.reason(),
        &Reason::Duplicate {
            key: "cut".to_owned()
        }
    );

    let mut missing = waste.clone();
    missing.voids[0].sketch = key("nowhere");
    assert_eq!(refused(&missing).place(), &Place::Sketch(key("nowhere")));

    let mut unsolved = waste.clone();
    unsolved.sketches[0].constraints.push(Constraint::Distance {
        a: key("o"),
        b: key("e"),
        length: "500 mm".to_owned(),
    });
    let e = refused(&unsolved);
    assert!(matches!(e.reason(), Reason::NotSolved(_)), "{e}");
    assert!(
        matches!(e.place(), Place::Constraint { sketch, .. } | Place::Sketch(sketch) if sketch.as_str() == "plan"),
        "{e}"
    );

    let mut bad = waste.clone();
    bad.voids[0].end = "no_such_parameter".to_owned();
    let e = refused(&bad);
    assert_eq!(e.place(), &cut);
    assert!(matches!(e.reason(), Reason::Formula(_)), "{e}");

    // Its four corners count against the result size: three allowed is one too few.
    let mut tight = Limits::DEFAULT;
    tight.corners = 3;
    let e = voids_within(&waste, &values, tight).unwrap_err();
    assert_eq!(e.place(), &cut);
    assert_eq!(
        e.reason(),
        &Reason::LimitReached {
            limit: Limit::ResultSize,
            allowed: 3
        }
    );
    tight.corners = 4;
    assert!(voids_within(&waste, &values, tight).is_ok());
}

/// The checker refuses a void that names what is not there, at its place: a key two voids share,
/// a sketch that is missing, a profile that is not a closed loop or names a point, and a height
/// that is not a length formula or names no parameter. The floor waste as written has no problem.
#[test]
fn the_checker_refuses_a_void_that_names_what_is_not_there() {
    assert_eq!(problems(WASTE), Vec::<construct_families::Problem>::new());
    let changed = |change: &dyn Fn(&mut Value)| problems(&edit(WASTE, change));

    let twice = changed(&|v| {
        let first = v["voids"][0].clone();
        v["voids"].as_array_mut().unwrap().push(first);
    });
    assert_has(
        &twice,
        "/voids/1/key",
        |k| matches!(k, ProblemKind::Duplicate { key } if key == "cut"),
    );
    let missing = changed(&|v| v["voids"][0]["sketch"] = json!("nowhere"));
    assert_has(
        &missing,
        "/voids/0/sketch",
        |k| matches!(k, ProblemKind::Missing { sort: Sort::Sketch, key } if key == "nowhere"),
    );
    let open = changed(&|v| {
        v["voids"][0]["profile"].as_array_mut().unwrap().pop();
    });
    assert_has(&open, "/voids/0/profile", |k| {
        matches!(k, ProblemKind::NotALoop)
    });
    let point = changed(&|v| v["voids"][0]["profile"][0] = json!("g1"));
    assert!(
        point.iter().any(|p| p.at() == "/voids/0/profile/0"),
        "{point:#?}"
    );
    let units = changed(&|v| v["voids"][0]["start"] = json!("2 deg"));
    assert_has(
        &units,
        "/voids/0/start",
        |k| matches!(k, ProblemKind::Formula(e) if e.code == "Units"),
    );
    let unknown = changed(&|v| v["voids"][0]["end"] = json!("no_such_parameter"));
    assert!(
        unknown.iter().any(|p| p.at() == "/voids/0/end"),
        "{unknown:#?}"
    );
    // A void may lie on any plane: the same void on an upright plane checks.
    assert!(
        changed(&|v| v["planes"][0]["base"] = json!("xz"))
            .iter()
            .all(|p| !p.at().starts_with("/voids"))
    );
}

/// A loop that crosses itself as its sketch is drawn is refused by the checker (piece A213), for
/// the grate's extrusion and the void that share it: the grate's square drawn with two of its
/// corners' heights swapped is a bow tie. Drawn as a square, nothing of the kind is said.
#[test]
fn the_checker_refuses_a_profile_that_crosses_itself() {
    let bow = problems(&edit(WASTE, |v| {
        let sketches = v["sketches"].as_array_mut().unwrap();
        let plan = sketches.iter_mut().find(|s| s["key"] == "plan").unwrap();
        for point in plan["points"].as_array_mut().unwrap() {
            match point["key"].as_str().unwrap() {
                "g2" => point["y"] = json!("length:q0:320000"),
                "g3" => point["y"] = json!("length:q0:-320000"),
                _ => {}
            }
        }
    }));
    assert_has(&bow, "/voids/0/profile", |k| {
        matches!(k, ProblemKind::CrossesItself)
    });
    assert_has(&bow, "/steps/0/profile", |k| {
        matches!(k, ProblemKind::CrossesItself)
    });
    assert_eq!(
        ProblemKind::CrossesItself.to_string(),
        "its loop crosses or touches itself: draw it as one loop whose lines meet only where one \
         ends and the next begins"
    );
    let square = problems(WASTE);
    assert!(
        !square
            .iter()
            .any(|p| matches!(p.kind(), ProblemKind::CrossesItself)),
        "{square:#?}"
    );
}

/// The grate with its fourth corner held `drop` below the base line, a type's value: drawn as a
/// square, so the checker says nothing. At 25 mm (under half the 100 mm grate) the loop is a plain
/// four-sided outline and the type builds; at 250 mm (past half the 150 mm grate) its third side
/// crosses its first, and evaluating refuses that type, its void and its solid, by name.
#[test]
fn a_type_whose_values_cross_the_loop_is_refused_when_evaluated() {
    let text = edit(WASTE, |v| {
        v["parameters"].as_array_mut().unwrap().push(json!({
            "key": "drop",
            "definition": {
                "id": "01KAXF3M1Y0F100RWASTE00004.drop",
                "name": "Corner drop",
                "kind": "length",
                "holder": "type",
                "choices": []
            },
            "default": "length:q0:160000"
        }));
        for (ty, drop) in [(0, "length:q0:160000"), (1, "length:q0:1600000")] {
            v["types"][ty]["values"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "parameter": "drop", "value": drop }));
        }
        let sketches = v["sketches"].as_array_mut().unwrap();
        let plan = sketches.iter_mut().find(|s| s["key"] == "plan").unwrap();
        for c in plan["constraints"].as_array_mut().unwrap() {
            if c["point"] == "g4" && c["line"] == "base" {
                c["length"] = json!("drop");
                c["side"] = json!("right");
            }
        }
    });
    assert_eq!(problems(&text), Vec::<construct_families::Problem>::new());
    let recipe = read(&text);
    let plain = TypeValues::of(&recipe, &key("w100")).unwrap();
    assert_eq!(voids(&recipe, &plain).unwrap().voids.len(), 1);
    let bow = TypeValues::of(&recipe, &key("w150")).unwrap();
    let e = voids(&recipe, &bow).unwrap_err();
    assert_eq!(
        (e.place(), e.reason()),
        (&Place::Void(key("cut")), &Reason::CrossesItself)
    );
    let fixture = Fixture::new();
    let e = loadable(&recipe, &fixture.library(), Limits::DEFAULT).unwrap_err();
    let LoadRefusal::Type { key: ty, error } = &e else {
        panic!("{e}");
    };
    assert_eq!(ty.as_str(), "w150");
    assert_eq!(error.reason(), &Reason::CrossesItself);
}

/// A loop drawn at the far ends of what a stored length holds is not tested for crossing (its
/// arithmetic would overflow): the checker passes it over, and loading refuses the family because
/// its points lie beyond the solver's range.
#[test]
fn a_loop_drawn_beyond_the_solvers_range_is_refused_without_overflow() {
    let text = edit(WASTE, |v| {
        let sketches = v["sketches"].as_array_mut().unwrap();
        let plan = sketches.iter_mut().find(|s| s["key"] == "plan").unwrap();
        let far = "length:q0:9223372036854775807";
        let near = "length:q0:-9223372036854775807";
        for point in plan["points"].as_array_mut().unwrap() {
            let (x, y) = match point["key"].as_str().unwrap() {
                "g1" => (near, near),
                "g2" => (far, near),
                "g3" => (far, far),
                "g4" => (near, far),
                _ => continue,
            };
            point["x"] = json!(x);
            point["y"] = json!(y);
        }
    });
    let found = problems(&text);
    assert!(
        !found
            .iter()
            .any(|p| matches!(p.kind(), ProblemKind::CrossesItself)),
        "{found:#?}"
    );
    let fixture = Fixture::new();
    let e = loadable(&read(&text), &fixture.library(), Limits::DEFAULT).unwrap_err();
    assert_eq!(
        e.to_string(),
        "its type w100 does not build: step grate: sketch plan, g1: the sketch solver does not \
         take it: a coordinate or length is beyond 171.8 km (2^40 grid steps)"
    );
}

/// A family that hangs from a ceiling reads, writes and checks as one, and has no opening: what
/// it cuts there is its voids'.
#[test]
fn a_ceiling_is_a_host_with_voids_and_no_opening() {
    let text = edit(WASTE, |v| v["hosting"] = json!({"host": "ceiling"}));
    let hung = read(&text);
    assert_eq!(hung.hosting, Hosting::Ceiling);
    assert_eq!(problems(&text), Vec::<construct_families::Problem>::new());
    let written = hung.to_json();
    assert!(written.contains("\n  \"hosting\": {\n    \"host\": \"ceiling\"\n  },\n"));
    assert_eq!(read(&written), hung);
    let values = TypeValues::of(&hung, &key("w100")).unwrap();
    let e = opening(&hung, &values).unwrap_err();
    assert_eq!(e.reason(), &Reason::NoOpening { host: "ceiling" });
    assert_eq!(
        e.to_string(),
        "hosting: the family is hosted on a ceiling, and declares no opening to cut there"
    );
    assert_eq!(voids(&hung, &values).unwrap().voids.len(), 1);
}

/// A document takes the floor waste; it refuses a family whose void does not solve or cannot
/// stand upright for a type it names, naming the type, the void and why.
#[test]
fn a_document_takes_a_family_only_if_its_voids_solve_and_stand_upright() {
    let fixture = Fixture::new();
    loadable(&read(WASTE), &fixture.library(), Limits::DEFAULT).unwrap();

    let mut flat = read(WASTE);
    flat.voids[0].start = "0 mm".to_owned();
    let e = loadable(&flat, &fixture.library(), Limits::DEFAULT).unwrap_err();
    let LoadRefusal::Type { key: ty, error } = &e else {
        panic!("{e}");
    };
    assert_eq!(ty.as_str(), "w100");
    assert_eq!(
        (error.place(), error.reason()),
        (&Place::Void(key("cut")), &Reason::NoThickness)
    );
    assert_eq!(
        e.to_string(),
        "its type w100 does not build: void cut: it starts and ends at the same height"
    );

    let sloped = Recipe::from_value(&one_void(
        "xz",
        "0 mm",
        &[(0, 0), (10, 0), (10, 4), (3, 7)],
        "0 mm",
        "25 mm",
    ))
    .unwrap();
    let e = loadable(&sloped, &fixture.library(), Limits::DEFAULT).unwrap_err();
    let LoadRefusal::Type { key: ty, error } = &e else {
        panic!("{e}");
    };
    assert_eq!(ty.as_str(), "only");
    assert_eq!(
        (error.place(), error.reason()),
        (&Place::Void(key("cut")), &Reason::VoidNotSquare)
    );
    // The same outline on a level plane stands, and the document takes it.
    let level = Recipe::from_value(&one_void(
        "xy",
        "0 mm",
        &[(0, 0), (10, 0), (10, 4), (3, 7)],
        "0 mm",
        "25 mm",
    ))
    .unwrap();
    loadable(&level, &fixture.library(), Limits::DEFAULT).unwrap();
}
