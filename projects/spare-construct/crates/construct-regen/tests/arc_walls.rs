//! Curved walls (piece A102, note CON-A4-F2-P3-curved-walls): a quarter circle of 5 m about the
//! origin, from (5000, 0) anticlockwise to (0, 5000) mm, 3000 mm high, of a 250 mm type (a 10 mm
//! finish, 230 mm of structure and a 10 mm finish, its faces about its centreline), every number
//! worked out by hand in the comments: its length along its arc, its facets, a door's place along
//! it, its quantities with the door taken out, its joint with a straight wall at a corner (a
//! mitre, and a butt either way) and its free ends wrapped. All on the stand-in's edition and the
//! builders' own rules; the kernel suite (`kernel_suite`) builds it on an engine.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "tests; the rules are for the crate's own code"
)]

use construct_model::geometry::{Geometry, Hosted, Recipe};
use construct_params::{Length, Value};
use construct_regen::arc::{ArcWall, seat};
use construct_regen::stand_in::Boxes;
use construct_regen::{families, joins, kernel, wall_measure};
use construct_walls::{Choice, JoinKind, Joining};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

const MM: i64 = 6_400;

fn q0(steps: i64) -> String {
    Value::Length(Length::from_steps(steps)).stored()
}

fn point(x: i64, y: i64) -> Json {
    json!([q0(x * MM), q0(y * MM)])
}

fn layer(function: &str, exterior: i64, interior: i64) -> Json {
    json!({ "function": function, "material": "m", "exterior": q0(exterior * MM), "interior": q0(interior * MM) })
}

/// The 250 mm type's layers, filled about the centreline.
fn layers() -> Json {
    json!([
        layer("finish", 125, 115),
        layer("structure", 115, -115),
        layer("finish", -115, -125)
    ])
}

fn recipe(op: &str, args: Json) -> Recipe {
    Recipe::construct(op, serde_json::from_value(args).unwrap())
}

/// The quarter circle, with `extra` arguments.
fn arc_wall(extra: &Json) -> Recipe {
    let mut args = json!({
        "centre": point(0, 0),
        "radius": q0(5_000 * MM),
        "start": point(5_000, 0),
        "end": point(0, 5_000),
        "turn": "left",
        "height": q0(3_000 * MM),
        "layers": layers(),
    });
    for (k, v) in extra.as_object().unwrap() {
        args[k] = v.clone();
    }
    recipe("wall.arc", args)
}

fn straight(start: [i64; 2], end: [i64; 2], extra: &Json) -> Recipe {
    let mut args = json!({
        "start": point(start[0], start[1]),
        "end": point(end[0], end[1]),
        "height": q0(3_000 * MM),
        "layers": layers(),
    });
    for (k, v) in extra.as_object().unwrap() {
        args[k] = v.clone();
    }
    recipe("wall.layered", args)
}

fn door() -> Recipe {
    recipe(
        "door.single",
        json!({ "width": 900, "thickness": 100, "height": 2100, "axis": "x" }),
    )
}

/// The joined outline a filled recipe holds, in steps.
fn outline(filled: &Recipe) -> Vec<[i64; 2]> {
    let stepped = |v: &Json| -> i64 {
        v.as_str()
            .unwrap()
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    filled.args["joins"]["outline"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| [stepped(&p[0]), stepped(&p[1])])
        .collect()
}

/// Whether `ring` has a corner within `mm` millimetres of `(x, y)` mm.
fn has_near(ring: &[[i64; 2]], x: f64, y: f64, mm: f64) -> bool {
    ring.iter().any(|p| {
        (p[0] as f64 / MM as f64 - x).abs() < mm && (p[1] as f64 / MM as f64 - y).abs() < mm
    })
}

fn twice_area(ring: &[[i64; 2]]) -> i128 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            i128::from(a[0]) * i128::from(b[1]) - i128::from(a[1]) * i128::from(b[0])
        })
        .sum()
}

#[test]
fn a_quarter_circle_wall_is_as_long_as_its_arc_and_built_of_facets() {
    let wall = ArcWall::of(&arc_wall(&json!({}))).unwrap();
    // A quarter of 2 pi 5000 mm is 7853.98 mm: 50,265,482.46 steps, the nearest 50,265,482.
    assert_eq!(wall.arc.length().unwrap(), 50_265_482);
    // Its outermost face has a radius of 5125 mm, so n^2 >= 5125 (pi/2)^2 / (8 x 1) = 1580.7: 40
    // facets, each chord straying at most 5125 (pi/80)^2 / 8 = 0.99 mm from its arc.
    let pieces = wall.facetted().unwrap();
    for layer in &pieces.layers {
        assert_eq!(layer.len(), 40);
    }
    assert_eq!(pieces.outline.len(), 82);
    // The stand-in draws each facet of each layer, and names the wall as a box.
    let built = Boxes.build(&arc_wall(&json!({}))).unwrap();
    assert_eq!(built.displays[0].parts.len(), 120);
    assert_eq!(built.names.len(), 6);
    // Its exterior face's first facet starts on the start's radius at 5125 mm, exactly on the
    // axis, and the last ends at (0, 5125) mm.
    assert!(pieces.outline.contains(&[5_125 * MM, 0]));
    assert!(pieces.outline.contains(&[0, 5_125 * MM]));
}

#[test]
fn a_door_stands_square_to_the_arc_at_its_middle_and_moves_along_it() {
    let wall = ArcWall::of(&arc_wall(&json!({}))).unwrap();
    // The door 900 mm wide 3477 mm along has its middle 3927 mm along, half the arc: at 45
    // degrees, (3535.53, 3535.53) mm on the reference arc. Its frame is the tangent there, the way
    // (-1, 1) / sqrt 2; its origin, its near jamb on the exterior face, is 450 mm back along the
    // tangent and 125 mm out: (3535.53 + 88.39 + 318.20, 3535.53 + 88.39 - 318.20) =
    // (3942.12, 3305.72) mm, so it is placed at (3942, 3306) mm.
    let along = Length::from_mm(3_477);
    let (at, seated) =
        seat::seat_on_arc(&wall, "D-1", &door(), "exterior", along, Length::from_mm(0)).unwrap();
    assert_eq!((at.x, at.y, at.z), (3_942, 3_306, 0));
    // Its way is the tangent there, 3927 / 5000 radians round: 90 + 45.0001 degrees.
    let way = seated.args["seat"]["way"].as_array().unwrap();
    let turned = (way[1].as_f64().unwrap())
        .atan2(way[0].as_f64().unwrap())
        .to_degrees();
    let expected = 90.0 + 3_927.0 / 5_000.0 * 180.0 / std::f64::consts::PI;
    assert!((turned - expected).abs() < 1e-6, "{turned} {expected}");
    // Moved along to 1000 mm (its middle 1450 mm along, 16.6 degrees round), its way turns with it.
    let (_, moved) = seat::seat_on_arc(
        &wall,
        "D-1",
        &door(),
        "exterior",
        Length::from_mm(1_000),
        Length::from_mm(0),
    )
    .unwrap();
    let way = moved.args["seat"]["way"].as_array().unwrap();
    let turned = (way[1].as_f64().unwrap())
        .atan2(way[0].as_f64().unwrap())
        .to_degrees();
    let expected = 90.0 + 1_450.0 / 5_000.0 * 180.0 / std::f64::consts::PI;
    assert!((turned - expected).abs() < 1e-6, "{turned} {expected}");
    // Past either end it is refused: at -1 mm, or 7000 mm along (to 7900 mm, past 7853.98 mm).
    for mm in [-1, 7_000] {
        let refused = seat::seat_on_arc(
            &wall,
            "D-1",
            &door(),
            "exterior",
            Length::from_mm(mm),
            Length::from_mm(0),
        )
        .unwrap_err();
        assert_eq!(refused.code, "OpeningPastEnd", "{mm}");
    }
}

/// A curved wall whose type's layers change up its height (job 28.35) is refused by name until it
/// is read in the other program and built: never built as though its layers ran its whole height.
#[test]
fn a_curved_wall_with_regions_is_refused_by_name() {
    let regions = json!([{
        "layer": 0,
        "exterior": q0(100 * MM),
        "interior": q0(0),
        "up": [{ "base": q0(0) }, { "top": q0(0) }],
    }]);
    let refused = ArcWall::of(&arc_wall(&json!({ "regions": regions }))).unwrap_err();
    assert_eq!(
        (refused.code.as_str(), refused.message.as_str()),
        (
            "RegionsNotYet",
            "a curved wall whose type's layers change up its height is not built yet (job 28.35)"
        )
    );
}

#[test]
fn its_quantities_are_along_its_arc_with_the_door_taken_out() {
    let filled = arc_wall(&json!({}));
    let wall = ArcWall::of(&filled).unwrap();
    let (at, seated) = seat::seat_on_arc(
        &wall,
        "D-1",
        &door(),
        "exterior",
        Length::from_mm(3_477),
        Length::from_mm(0),
    )
    .unwrap();
    let hosted = [Hosted {
        key: "D-1",
        recipe: &seated,
        at,
    }];
    let cells = kernel::arc_cells(&Boxes.edition(), &filled, &hosted, &*families::baked()).unwrap();
    assert_eq!(cells.openings, vec![[900 * MM, 0, 2_100 * MM]]);
    let q = wall_measure::arc_quantities(&wall, &cells).unwrap();
    assert_eq!(q.length, Length::from_steps(50_265_482));
    // Its face: 50,265,482 x 19,200,000 square steps (7853.98 x 3000 mm), less the door's
    // 900 x 2100 mm.
    let face = 50_265_482_i128 * 19_200_000 - (900 * 6_400) * (2_100 * 6_400);
    assert_eq!(
        Some(q.area),
        construct_params::Area::checked_from_square_steps(face)
    );
    // Its volume: forty facets of the annulus between 5125 and 4875 mm, 20 sin(pi/80)
    // (5125^2 - 4875^2) = 1,962,990.8 mm2, times 3000 mm = 5,888,972,300 mm3 (the true annulus is
    // 5,890,486,225 mm3: the facets' chords lose 0.03 %); less the door's opening, between its two
    // jambs 900 mm apart square to the arc, through the 250 mm of the wall (a little more toward
    // its jambs, 251.0 mm there) and 2100 mm high: about 900 x 250.3 x 2100 = 473,100,000 mm3.
    // A volume holds half cubic steps (piece A103).
    let mm3 = |v: construct_params::Volume| v.half_cubic_steps() as f64 / 2.0 / (MM as f64).powi(3);
    let total = mm3(q.volume);
    let facets = 20.0
        * (std::f64::consts::PI / 80.0).sin()
        * (5_125.0_f64.powi(2) - 4_875.0_f64.powi(2))
        * 3_000.0;
    let cut = facets - total;
    assert!(
        (cut - 473_100_000.0).abs() < 600_000.0,
        "the door takes {cut} mm3"
    );
    let summed: f64 = q.layers.iter().map(|l| mm3(l.volume)).sum();
    assert!((summed - total).abs() < 1e-3);
    // The structure's share is 230 / 250 of the facets' less its own share of the cut.
    assert!(mm3(q.layers[1].volume) > mm3(q.layers[0].volume) * 20.0);
}

/// The arc wall W-a and a straight wall W-s from (2000, 0) to (5000, 0) mm, meeting at the arc's
/// start at a right angle: the arc leaves (5000, 0) going +y, its exterior outward (+x); W-s
/// arrives going +x, its exterior on its right (-y). So the corner's outside is toward +x, -y.
fn corner(arc_extra: &Json) -> (Recipe, Recipe) {
    corner_with(arc_extra, &json!({}))
}

fn corner_with(arc_extra: &Json, wall_extra: &Json) -> (Recipe, Recipe) {
    let arc = arc_wall(arc_extra);
    let wall = straight([2_000, 0], [5_000, 0], wall_extra);
    let filled = joins::among(&[("W-a", &arc), ("W-s", &wall)]);
    (filled[0].clone(), filled[1].clone())
}

#[test]
fn an_arc_and_a_straight_wall_mitre_at_a_corner_and_share_its_corners() {
    let (arc, wall) = corner(&json!({}));
    assert_eq!(arc.args["joins"]["with"], json!(["W-s"]));
    assert_eq!(wall.args["joins"]["with"], json!(["W-a"]));
    // The same type both sides: every layer mitres, from where the exterior faces cross, near
    // (5125, -125) mm, to where the interior faces cross, near (4875, 125) mm. The straight
    // wall's faces are y = -125 and 125 mm; the arc's, across the joint's band, are the chords of
    // its faces' arcs (interim): the joint reaches 125 mm round it, so the band is 125 x 5000 /
    // 4875 mm and 1 mm, 129.2 mm, and the chords lean 129.2 / 10,000 of a radian, which puts each
    // corner 125 x 0.0129 = 1.6 mm out along y = -125 and in along y = 125.
    let (a, s) = (outline(&arc), outline(&wall));
    for ring in [&a, &s] {
        assert!(has_near(ring, 5_126.6, -125.0, 0.2), "{ring:?}");
        assert!(has_near(ring, 4_873.4, 125.0, 0.2), "{ring:?}");
    }
    // The two walls share those corners bit for bit.
    let shared: Vec<&[i64; 2]> = a.iter().filter(|p| s.contains(p)).collect();
    assert!(shared.len() >= 2, "{shared:?}");
    // The arc's pieces tile its outline: their areas add up to the outline's.
    let filled = ArcWall::of(&arc).unwrap();
    let pieces = filled.joined.as_ref().unwrap();
    let sum: i128 = pieces.layers.iter().flatten().map(|p| twice_area(p)).sum();
    assert_eq!(sum, twice_area(&pieces.outline));
    // It builds, its far end on the end's radius as before.
    assert!(Boxes.build(&arc).is_ok());
    assert!(pieces.outline.contains(&[0, 5_125 * MM]));
}

#[test]
fn a_butt_runs_the_first_wall_through_either_way() {
    let choice = |kind: JoinKind, first: Option<&str>| {
        let mut with = BTreeMap::new();
        with.insert(
            "W-s".to_owned(),
            Choice {
                kind,
                first: first.map(str::to_owned),
            },
        );
        let joining = Joining {
            allowed: [true, true],
            with,
            ..Joining::default()
        };
        // W-a's ID is the lower: it keeps the choice.
        json!({ "joining": joining.to_json().unwrap() })
    };
    // The other program's plan of a butt (read in its 2027, 13 Dec 2026, construct-standard
    // 02-walls "Default corner in PLAN"): the layers pair as a mitre pairs them, so with one
    // material everywhere the butt draws the mitre, whichever wall is first.
    let (mitre_arc, mitre_wall) = corner(&choice(JoinKind::Mitre, None));
    for first in ["W-s", "W-a"] {
        let (arc, wall) = corner(&choice(JoinKind::Butt, Some(first)));
        assert_eq!(outline(&arc), outline(&mitre_arc), "{first} first");
        assert_eq!(outline(&wall), outline(&mitre_wall), "{first} first");
    }
    // A pair of one priority and different materials gives its crossing whole to the wall there
    // first: with W-s's structure of another material, the first wall's structure runs through
    // the other's to its far face, and the other's stops on it, while the finishes still mitre.
    let other = json!({ "layers": [
        layer("finish", 125, 115),
        { "function": "structure", "material": "n", "exterior": q0(115 * MM), "interior": q0(-115 * MM) },
        layer("finish", -115, -125)
    ] });
    let arc_structure_low = |first: &str| {
        let (arc, _) = corner_with(&choice(JoinKind::Butt, Some(first)), &other);
        let filled = ArcWall::of(&arc).unwrap();
        let pieces = filled.joined.as_ref().unwrap();
        let low = |k: usize| {
            pieces.layers[k]
                .iter()
                .flatten()
                .map(|p| p[1])
                .min()
                .unwrap() as f64
                / MM as f64
        };
        (low(0), low(1))
    };
    // W-s first: the arc's structure stops on W-s's, at y = 115 mm; its exterior finish mitres
    // to the corner of the exterior faces, y = -125 mm.
    let (finish, structure) = arc_structure_low("W-s");
    assert!((structure - 115.0).abs() < 0.01, "{structure}");
    assert!((finish + 125.0).abs() < 0.01, "{finish}");
    // The arc first: its structure runs through W-s's to W-s's far structure face, y = -115 mm.
    let (finish, structure) = arc_structure_low("W-a");
    assert!((structure + 115.0).abs() < 0.01, "{structure}");
    assert!((finish + 125.0).abs() < 0.01, "{finish}");
}

#[test]
fn a_free_end_wraps_as_its_type_says() {
    // The exterior finish wraps at free ends: at each end it turns across the structure to the
    // core's far face, and the structure is set back 10 mm, the finish's thickness.
    let wrap = json!({ "wrap": { "core": [1, 2], "ends": "exterior", "inserts": "none", "layers": [true, false, false] } });
    let filled = joins::among(&[("W-a", &arc_wall(&wrap))]);
    let wall = ArcWall::of(&filled[0]).unwrap();
    let pieces = wall.joined.as_ref().unwrap();
    // The structure's nearest corner to the start's radius (y = 0 there) is 10 mm round the arc.
    let structure_low = pieces.layers[1]
        .iter()
        .flatten()
        .filter(|p| p[0] > 4_000 * MM)
        .map(|p| p[1])
        .min()
        .unwrap();
    assert!(
        (structure_low as f64 / MM as f64 - 10.0).abs() < 0.5,
        "{structure_low}"
    );
    // The finish runs on round the end: it reaches the end, y = 0, across the structure's width.
    assert!(
        pieces.layers[0]
            .iter()
            .flatten()
            .any(|p| p[1].abs() < MM / 2 && p[0] < 5_100 * MM && p[0] > 4_880 * MM)
    );
    assert!(Boxes.build(&filled[0]).is_ok());
}

#[test]
fn a_free_end_whose_wrapping_is_switched_off_ends_square() {
    // As above, its wrapping switched off at its start: there the structure runs to the end
    // (y = 0), not set back; at its end, (0, 5000) mm, it is still set back 10 mm round the arc.
    // Switched off at its end instead, the two swap. A fill that lists an end twice, out of
    // order or by another name is not read.
    let structure_near = |wrap: &serde_json::Value, start: bool| {
        let filled = joins::among(&[("W-a", &arc_wall(wrap))]);
        let wall = ArcWall::of(&filled[0]).unwrap();
        assert!(Boxes.build(&filled[0]).is_ok());
        let pieces = wall.joined.as_ref().unwrap();
        let points = pieces.layers[1].iter().flatten();
        if start {
            points
                .filter(|p| p[0] > 4_000 * MM)
                .map(|p| p[1])
                .min()
                .unwrap()
        } else {
            points
                .filter(|p| p[1] > 4_000 * MM)
                .map(|p| p[0])
                .min()
                .unwrap()
        }
    };
    let off = |ends: serde_json::Value| {
        json!({ "wrap": { "core": [1, 2], "ends": "exterior", "inserts": "none",
                          "layers": [true, false, false], "off": ends } })
    };
    let mm = |steps: i64| steps as f64 / MM as f64;
    let at_start = off(json!(["start"]));
    assert!(mm(structure_near(&at_start, true)).abs() < 0.5);
    assert!((mm(structure_near(&at_start, false)) - 10.0).abs() < 0.5);
    let at_end = off(json!(["end"]));
    assert!((mm(structure_near(&at_end, true)) - 10.0).abs() < 0.5);
    assert!(mm(structure_near(&at_end, false)).abs() < 0.5);
    for bad in [
        json!([]),
        json!(["end", "start"]),
        json!(["start", "start"]),
        json!(["middle"]),
        json!("start"),
    ] {
        let filled = joins::among(&[("W-a", &arc_wall(&off(bad.clone())))]);
        assert!(
            ArcWall::of(&filled[0]).is_err() || Boxes.build(&filled[0]).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn two_curved_walls_mitre_where_they_meet() {
    // The quarter circle W-a ends at (0, 5000) mm going -x, its exterior outward (+y). W-b, a
    // quarter of 5 m about (-5000, 5000) mm, starts there going +y, its exterior outward (+x).
    // So they meet at a right angle with the corner's outside toward +x, +y, and mitre: each
    // reads the other's tangent stub to find its band, and both are handed each other's chord.
    let a = arc_wall(&json!({}));
    let b = arc_wall(&json!({
        "centre": point(-5_000, 5_000),
        "start": point(0, 5_000),
        "end": point(-5_000, 10_000),
    }));
    let filled = joins::among(&[("W-a", &a), ("W-b", &b)]);
    assert_eq!(filled[0].args["joins"]["with"], json!(["W-b"]));
    assert_eq!(filled[1].args["joins"]["with"], json!(["W-a"]));
    let (one, two) = (outline(&filled[0]), outline(&filled[1]));
    // The exterior faces cross near (125, 5125) mm and the interior ones near (-125, 4875) mm, each
    // a little off by the chords' lean (interim), the same corner in both walls.
    for ring in [&one, &two] {
        assert!(has_near(ring, 125.0, 5_125.0, 2.5), "{ring:?}");
        assert!(has_near(ring, -125.0, 4_875.0, 2.5), "{ring:?}");
    }
    let shared = one.iter().filter(|p| two.contains(p)).count();
    assert!(shared >= 2, "{shared}");
    for wall in &filled {
        assert!(Boxes.build(wall).is_ok());
    }
}
