//! Layers measured square to their face (piece A113, job 14.15b): a sloped floor of one layer and
//! of three, and a shape-edited floor with a ridge and a valley, every depth and volume worked by
//! hand (a depth `T sqrt(1 + g^2)` rounded once to the nearest grid step, a half up; 6,400 steps
//! to the millimetre); the floor the reference modelling tool gave 2.40017 m3 for; a stored floor
//! whose thin variable layer keeps its faces plumb where square ones would leave it none; a
//! variable layer's volume rounded once as a whole; and a flat floor, byte for byte as before.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{id, layer, mm, rectangle, slab};
use construct_materials::{MaterialId, Materials};
use construct_params::{Length, Slope, Volume};
use construct_slabs::{
    Boundary, Corner, DEPTHS_ARG, Depths, EditError, Edits, FACE_DEPTHS_ARG, FloorLayer, Function,
    Layers, Rise, Shape, SlabError, SplitLine, TopPoint, area, filled, floor_recipe, quantities,
    shape_layer_quantities, shaped_recipe,
};
use construct_solver::Point;
use serde_json::json;

/// Steps in a millimetre.
const MM: i64 = 6400;
/// Square steps in a square millimetre.
const MM2: i128 = 6400 * 6400;
/// Cubic steps in a cubic millimetre.
const MM3: i128 = 6400 * 6400 * 6400;

/// A rectangle `w` by `d` millimetres from the origin, edges `e0` to `e3`.
fn rect(w: i32, d: i32) -> Boundary {
    Boundary::from_corners(&rectangle("e", 0, 0, w, d), &[]).unwrap()
}

/// One 200 mm layer of concrete.
fn one_layer() -> Layers {
    Layers::new(vec![layer(Function::Structure, 200, "concrete-regular")]).unwrap()
}

/// A floor sloping along x from the origin, its top 0 at the tail.
fn sloped(boundary: Boundary, run: i32, rise: Rise) -> Shape {
    let arrow = construct_slabs::SlopeArrow::new(
        Point::mm(0, 0),
        Point::mm(run, 0),
        Length::from_mm(0),
        rise,
    )
    .unwrap();
    Shape::new(boundary, Some(arrow), Vec::new()).unwrap()
}

/// Each layer's volume, top first.
fn volumes(shape: &Shape, layers: &Layers) -> Vec<Volume> {
    shape_layer_quantities(shape, layers, &Materials::default_metric())
        .unwrap()
        .layers
        .iter()
        .map(|l| l.volume)
        .collect()
}

/// A point at whole millimetres, `height` whole millimetres from the top face.
fn point(name: &str, x: i32, y: i32, height: i64) -> TopPoint {
    TopPoint {
        id: id(name),
        at: Point::mm(x, y),
        height: mm(height),
    }
}

fn split(name: &str, from: &str, to: &str) -> SplitLine {
    SplitLine {
        id: id(name),
        from: id(from),
        to: id(to),
    }
}

/// One 200 mm layer on a 4 m by 3 m floor falling 40 mm over 4 m along x: a fall of 1 in 100,
/// so `1 + g^2` is 10001/10000. The bottom face is 200 mm x sqrt(1.0001) = 1,280,063.998 steps
/// down, rounded once to 1,280,064 (200.01 mm): the floor holds 12 m2 x 200.01 mm = 2.40012 m3
/// exactly, where plumb it held 2.4 m3, and its lowest point is 240.01 mm down. Rising 3 m over
/// 4 m the root is whole, 5/4: 250 mm down exactly, 12 m2 x 250 mm = 3 m3.
#[test]
fn a_single_layer_slope_is_its_thickness_square_to_the_slope() {
    let shape = sloped(rect(4000, 3000), 4000, Rise::Heights { at_head: mm(-40) });
    let layers = one_layer();
    assert_eq!(
        shape.depths(&layers).unwrap(),
        Depths::Sloped(vec![Length::from_steps(0), Length::from_steps(1_280_064)])
    );
    let plan = 12_000_000 * MM2;
    assert_eq!(
        volumes(&shape, &layers),
        [Volume::checked_from_cubic_steps(plan * 1_280_064).unwrap()]
    );
    assert_eq!(
        Volume::checked_from_cubic_steps(plan * 1_280_064).unwrap(),
        Volume::checked_from_cubic_steps(2_400_120_000 * MM3).unwrap()
    );
    let (lowest, highest) = shape.lowest_and_highest(&layers).unwrap();
    assert_eq!(lowest, Length::from_steps(-40 * MM - 1_280_064));
    assert_eq!(lowest.to_string(), "-240.01 mm");
    assert_eq!(highest, mm(0));
    // The builder is handed each face's depth.
    let built = filled(&shaped_recipe(&shape), &layers).unwrap();
    assert_eq!(built.args[DEPTHS_ARG], json!([0, 1_280_064]));

    let steep = sloped(
        rect(4000, 3000),
        4000,
        Rise::Gradient {
            slope: Slope::new(3, 4).unwrap(),
        },
    );
    assert_eq!(
        steep.depths(&layers).unwrap(),
        Depths::Sloped(vec![mm(0), mm(250)])
    );
    assert_eq!(
        volumes(&steep, &layers),
        [Volume::checked_from_cubic_steps(3_000_000_000 * MM3).unwrap()]
    );
    assert_eq!(
        steep.lowest_and_highest(&layers).unwrap(),
        (mm(-250), mm(3000))
    );
}

/// Three layers, 20 mm of screed, 150 mm of concrete and 50 mm of insulation, on a 6 m by 3 m
/// floor falling 1 in 60 along x (`1 + g^2` = 3601/3600, the root 1.000138879...). Each face is
/// let down from its plain depth and rounded once: 20 mm (128,000 steps) to 128,017.777 ->
/// 128,018; 170 mm to 1,088,151.101 -> 1,088,151; 220 mm to 1,408,195.542 -> 1,408,196. Rounding
/// each layer's thickness and adding them up would give 1,408,195 at the bottom: rounded twice.
/// The layers hold 18 m2 times 128,018, 960,133 and 320,045 steps: 0.360050625, 2.700374062 5 and
/// 0.900126562 5 m3, 3.960551250 m3 in all; the lowest point is 100 mm + 220.030625 mm down.
#[test]
fn a_three_layer_slope_rounds_each_face_once() {
    let layers = Layers::new(vec![
        layer(Function::Finish, 20, "screed-cement"),
        layer(Function::Structure, 150, "concrete-regular"),
        layer(Function::Thermal, 50, "insulation-board"),
    ])
    .unwrap();
    let shape = sloped(
        rect(6000, 3000),
        6000,
        Rise::Gradient {
            slope: Slope::new(-1, 60).unwrap(),
        },
    );
    let steps = |s: &[i64]| s.iter().map(|&s| Length::from_steps(s)).collect::<Vec<_>>();
    assert_eq!(
        shape.depths(&layers).unwrap(),
        Depths::Sloped(steps(&[0, 128_018, 1_088_151, 1_408_196]))
    );
    let plan = 18_000_000 * MM2;
    let expected: Vec<Volume> = [128_018, 960_133, 320_045]
        .iter()
        .map(|&t| Volume::checked_from_cubic_steps(plan * t).unwrap())
        .collect();
    assert_eq!(volumes(&shape, &layers), expected);
    let q = shape_layer_quantities(&shape, &layers, &Materials::default_metric()).unwrap();
    assert_eq!(
        q.volume,
        Volume::checked_from_cubic_steps(plan * 1_408_196).unwrap()
    );
    assert_eq!(q.thickness, mm(220));
    let (lowest, _) = shape.lowest_and_highest(&layers).unwrap();
    assert_eq!(lowest, Length::from_steps(-100 * MM - 1_408_196));
    assert_eq!(lowest.to_string(), "-320.030625 mm");
    let built = filled(&shaped_recipe(&shape), &layers).unwrap();
    assert_eq!(
        built.args[DEPTHS_ARG],
        json!([0, 128_018, 1_088_151, 1_408_196])
    );
}

/// The 4 m by 3 m floor with a waste at its middle 20 mm down, 50 mm of screed over 150 mm of
/// concrete, both following the top: the floor a reference modelling tool gave 2.40017 m3 for
/// (checked 28 Nov), where plumb layers gave exactly 2.4. Its four triangles each hold 3 m2 and
/// fall 1 in 75 (the long sides) or 1 in 100 (the short), and every corner meets one of each, so
/// under every corner `g^2` is their mean, (1/5625 + 1/10000) / 2 = 1/7200: the screed's bottom
/// 50 mm x sqrt(7201/7200) -> 320,022 steps, the concrete's 200 mm x the same -> 1,280,089 steps,
/// at every corner. So the screed holds 12 m2 x 320,022 steps = 0.60004125 m3 and the concrete
/// 12 m2 x 960,067 steps = 1.800125625 m3: 2.400166875 m3, the tool's 2.40017 to its five
/// places; the bottom is 220.01390625 mm down under the waste.
#[test]
fn the_reference_floor_holds_what_the_architect_expects() {
    let shape = Shape::flat(rect(4000, 3000))
        .with_edits(Some(
            Edits::new(vec![point("w", 2000, 1500, -20)], vec![]).unwrap(),
        ))
        .unwrap();
    let layers = slab();
    let Depths::Edited(under) = shape.depths(&layers).unwrap() else {
        panic!("a shape-edited floor's depths are under its triangles");
    };
    assert_eq!(under.len(), 4);
    for corners in &under {
        for depths in corners {
            assert_eq!(
                *depths,
                [0, 320_022, 1_280_089].map(Length::from_steps).to_vec()
            );
        }
    }
    let v = volumes(&shape, &layers);
    assert_eq!(
        v,
        [
            Volume::checked_from_cubic_steps(600_041_250 * MM3).unwrap(),
            Volume::checked_from_cubic_steps(1_800_125_625 * MM3).unwrap()
        ]
    );
    let total = shape_layer_quantities(&shape, &layers, &Materials::default_metric())
        .unwrap()
        .volume;
    assert_eq!(
        total,
        Volume::checked_from_cubic_steps(2_400_166_875 * MM3).unwrap()
    );
    let (lowest, _) = shape.lowest_and_highest(&layers).unwrap();
    assert_eq!(lowest, Length::from_steps(-20 * MM - 1_280_089));
    assert_eq!(lowest.to_string(), "-220.01390625 mm");
    let built = filled(&shaped_recipe(&shape), &layers).unwrap();
    let corner = json!([0, 320_022, 1_280_089]);
    assert_eq!(
        built.args[FACE_DEPTHS_ARG],
        json!(vec![json!([&corner, &corner, &corner]); 4])
    );
}

/// A 6 m by 2 m floor with a ridge and a valley: a split line at x = 2 m raised 40 mm (the top
/// rises 40 mm over the first 2 m and falls 60 mm over the next) and one at x = 4 m lowered 20 mm
/// (it rises 20 mm over the last 2 m), and a point in the middle of each 2 m strip on its plane
/// (20, 10 and -10 mm), so each strip is four triangles of 1 m2 round its middle and nothing is
/// left to the order of insertion. The strips fall 1 in 50, 3 in 100 and 1 in 100 (`g^2` 4, 9 and
/// 1 in 10,000). Under a corner of one strip `1 + g^2` is its own: 2501/2500, 10009/10000 and
/// 10001/10000; on the ridge two triangles of each side meet, so 1 + 13/20000; in the valley
/// 1 + 10/20000. The screed's bottom (50 mm, 320,000 steps) and the concrete's (200 mm) are let
/// down by the root of each and rounded once: 320,064 and 1,280,256 under the first strip,
/// 320,104 and 1,280,416 on the ridge, 320,144 and 1,280,576 at the middle strip's point, 320,080
/// and 1,280,320 in the valley, 320,016 and 1,280,064 under the last strip. Each triangle's piece
/// holds its plan area times the mean of its three corners' thicknesses: in all the screed holds
/// 600,140,000 mm3 and the concrete 1,800,420,000 mm3, 2.40056 m3, the thickness times the true
/// area of the top to five places (2.400559902 m3); the lowest point is in the valley, 20 mm +
/// 200.05 mm down.
#[test]
fn a_floor_with_a_ridge_and_a_valley_is_square_to_each_fall() {
    let made = Edits::new(
        vec![
            point("r1", 2000, 0, 40),
            point("r2", 2000, 2000, 40),
            point("v1", 4000, 0, -20),
            point("v2", 4000, 2000, -20),
            point("a", 1000, 1000, 20),
            point("b", 3000, 1000, 10),
            point("c", 5000, 1000, -10),
        ],
        vec![split("ridge", "r1", "r2"), split("valley", "v1", "v2")],
    )
    .unwrap();
    let shape = Shape::flat(rect(6000, 2000))
        .with_edits(Some(made))
        .unwrap();
    let top = shape.top().unwrap();
    assert_eq!(top.faces().len(), 12);
    assert!(
        top.faces()
            .iter()
            .all(|f| f.twice_area() == 2 * 1_000_000 * MM2),
        "every triangle 1 m2"
    );
    let layers = slab();
    let Depths::Edited(under) = shape.depths(&layers).unwrap() else {
        panic!("a shape-edited floor's depths are under its triangles");
    };
    let expected = |x: i64| -> [i64; 3] {
        match x {
            0 | 1000 => [0, 320_064, 1_280_256],
            2000 => [0, 320_104, 1_280_416],
            3000 => [0, 320_144, 1_280_576],
            4000 => [0, 320_080, 1_280_320],
            _ => [0, 320_016, 1_280_064],
        }
    };
    for (face, corners) in top.faces().iter().zip(&under) {
        for (corner, depths) in face.corners.iter().zip(corners) {
            let steps: Vec<i64> = depths.iter().map(|d| d.steps()).collect();
            assert_eq!(steps, expected(corner[0] / MM), "under {corner:?}");
        }
    }
    assert_eq!(
        volumes(&shape, &layers),
        [
            Volume::checked_from_cubic_steps(600_140_000 * MM3).unwrap(),
            Volume::checked_from_cubic_steps(1_800_420_000 * MM3).unwrap()
        ]
    );
    let (lowest, highest) = shape.lowest_and_highest(&layers).unwrap();
    assert_eq!(lowest, Length::from_steps(-20 * MM - 1_280_320));
    assert_eq!(lowest.to_string(), "-220.05 mm");
    assert_eq!(highest, mm(40));
}

/// A stored floor whose layers over a thin variable layer, measured square, would reach past it
/// at a corner reads and is filled as before, those faces kept plumb there (main's floor of this
/// kind was read and built; nothing new refuses it): 100 mm of screed over a 1 mm variable layer
/// over 150 mm of concrete, the middle of a 4 m by 3 m floor raised 300 mm. Its four triangles of
/// 3 m2 fall 1 in 5 (along the long sides) and 3 in 20 (the short), every corner meets one of
/// each, so under every corner `1 + g^2` is 1 + (1/25 + 9/400) / 2 = 33/32 and the screed's
/// bottom is 100 mm x sqrt(33/32) = 649,923.07 -> 649,923 steps (101.55 mm). The variable layer's
/// flat bottom is 101 mm (646,400 steps) down, so at each of the floor's corners (height 0) the
/// square face would leave it -3,523 steps: there the screed's bottom stays plumb at 640,000; at
/// the raised middle it leaves 1,920,000 + 646,400 - 649,923 = 1,916,477 and is square. So the
/// screed holds 12 m2 x (640,000 + 640,000 + 649,923) / 3 steps = 1,206,201,875 mm3, the variable
/// layer 12 m2 x (6,400 + 6,400 + 1,916,477) / 3 steps = 1,205,798,125 mm3, the concrete 12 m2 x
/// 150 mm; together 4,212,000,000 mm3, exactly what the floor held before this piece (12 m2 x
/// 251 mm, and the rise's 12 m2 x 300 mm / 3), since the screed and the variable layer fill from
/// the top to the flat bottom at every corner whatever the face between them.
#[test]
fn a_stored_floor_with_a_thin_variable_layer_reads_as_before() {
    let raised = Shape::flat(rect(4000, 3000))
        .with_edits(Some(
            Edits::new(vec![point("w", 2000, 1500, 300)], vec![]).unwrap(),
        ))
        .unwrap();
    let thin = Layers::new(vec![
        layer(Function::Finish, 100, "screed-cement"),
        layer(Function::Finish, 1, "screed-cement"),
        layer(Function::Structure, 150, "concrete-regular"),
    ])
    .unwrap()
    .with_variable(Some(1))
    .unwrap();
    // As before this piece: the point leaves the variable layer some thickness, plumb.
    raised.edits().unwrap().fit_layers(&thin).unwrap();
    let Depths::Edited(under) = raised.depths(&thin).unwrap() else {
        panic!("a shape-edited floor's depths are under its triangles");
    };
    let top = raised.top().unwrap();
    for (face, corners) in top.faces().iter().zip(&under) {
        for (corner, depths) in face.corners.iter().zip(corners) {
            let steps: Vec<i64> = depths.iter().map(|d| d.steps()).collect();
            let expected = if corner[2] == 300 * MM {
                [0, 649_923]
            } else {
                [0, 640_000]
            };
            assert_eq!(steps, expected, "under {corner:?}");
        }
    }
    let mm3 = |n: i128| Volume::checked_from_cubic_steps(n * MM3).unwrap();
    assert_eq!(
        volumes(&raised, &thin),
        [mm3(1_206_201_875), mm3(1_205_798_125), mm3(1_800_000_000)]
    );
    let q = shape_layer_quantities(&raised, &thin, &Materials::default_metric()).unwrap();
    assert_eq!(q.volume, mm3(4_212_000_000));
    assert_eq!(
        raised.lowest_and_highest(&thin).unwrap(),
        (mm(-251), mm(300))
    );
    // Filled for the builder, the faces as worked out above.
    let built = filled(&shaped_recipe(&raised), &thin).unwrap();
    let face_depths = built.args[FACE_DEPTHS_ARG].as_array().unwrap();
    assert_eq!(face_depths.len(), 4);
    for corners in face_depths {
        let corners = corners.as_array().unwrap();
        assert_eq!(
            corners
                .iter()
                .filter(|c| **c == json!([0, 649_923]))
                .count(),
            1
        );
        assert_eq!(
            corners
                .iter()
                .filter(|c| **c == json!([0, 640_000]))
                .count(),
            2
        );
    }
    // Lowered so far that even plumb layers leave it none, it is refused as before.
    let lowered = Shape::flat(rect(4000, 3000))
        .with_edits(Some(
            Edits::new(vec![point("w", 2000, 1500, -1)], vec![]).unwrap(),
        ))
        .unwrap();
    assert_eq!(
        filled(&shaped_recipe(&lowered), &thin).unwrap_err(),
        SlabError::Edit(EditError::VariableTooThin {
            point: id("w"),
            layer: 1
        })
    );
}

/// A variable layer's volume is its sixfold sum rounded once, not the plan area times its
/// thickness (exact) plus the top's rise rounded on its own. A triangular floor with legs of
/// 3,000 mm and one step (19,200,001 steps) has twice its plan area N = 19,200,001^2 =
/// 368,640,038,400,001 square steps, odd, so its plan area is a half; a variable top layer 50 mm
/// and one step (320,001 steps) thick, and a point at (1 m, 1 m) lowered 20 mm (-128,000 steps),
/// on which all three triangles stand. Six times the variable layer's volume is
/// 3 N 320,001 - 128,000 N = 306,709,617,868,916,032,003 cubic steps, which 3 does not divide, so
/// it is no whole number of half cubic steps: rounded once to the nearest cubic step it is
/// 51,118,269,644,819,338,667 (the true volume less a sixth). Adding the exact N x 320,001 / 2
/// (a half) to the rise -128,000 N / 6 rounded on its own gives 51,118,269,644,819,338,667.5,
/// half a cubic step more and a third from the truth: a value that ends in a half only because a
/// part was rounded, which construct-params keeps for a value that is exactly a half (piece A103).
#[test]
fn a_variable_layer_is_rounded_once_as_a_whole() {
    let leg = 3000 * MM + 1;
    let corner = |edge: &str, x: i64, y: i64| Corner {
        id: Some(id(edge)),
        at: Point { x, y },
    };
    let boundary = Boundary::from_corners(
        &[
            corner("e0", 0, 0),
            corner("e1", leg, 0),
            corner("e2", 0, leg),
        ],
        &[],
    )
    .unwrap();
    let shape = Shape::flat(boundary)
        .with_edits(Some(
            Edits::new(vec![point("p", 1000, 1000, -20)], vec![]).unwrap(),
        ))
        .unwrap();
    let thickness = Length::from_steps(320_001);
    let layers = Layers::new(vec![
        FloorLayer::new(
            Function::Finish,
            thickness,
            MaterialId::parse("screed-cement").unwrap(),
        ),
        layer(Function::Structure, 150, "concrete-regular"),
    ])
    .unwrap()
    .with_variable(Some(0))
    .unwrap();
    let n = i128::from(leg) * i128::from(leg);
    assert_eq!(n, 368_640_038_400_001);
    let plan = area(shape.boundary()).unwrap();
    assert_eq!(plan.half_square_steps(), n);
    let top = shape.top().unwrap();
    assert_eq!(top.faces().len(), 3);
    let rise = top.sixfold_rise().unwrap();
    assert_eq!(rise, -128_000 * n);
    let six = 3 * n * 320_001 + rise;
    assert_eq!(six, 306_709_617_868_916_032_003);
    assert_ne!(six % 3, 0);
    let once = Volume::checked_from_cubic_steps(51_118_269_644_819_338_667).unwrap();
    assert_eq!(volumes(&shape, &layers)[0], once);
    // The other way: the exact part plus the rise rounded alone, half a cubic step more.
    let apart = plan
        .checked_mul(thickness)
        .unwrap()
        .checked_add(Volume::checked_from_cubic_steps((rise + 3).div_euclid(6)).unwrap())
        .unwrap();
    assert_eq!(apart.half_cubic_steps(), 102_236_539_289_638_677_335);
    assert_eq!(apart.half_cubic_steps() - once.half_cubic_steps(), 1);
}

/// A flat floor is as before: its layers at their plain depths, its quantities a plain floor's,
/// and its filled recipe exactly its loops and layers, byte for byte.
#[test]
fn a_flat_floor_is_unchanged_byte_for_byte() {
    let flat = Shape::flat(rect(4000, 3000));
    assert_eq!(flat.depths(&slab()).unwrap(), Depths::Plain);
    assert_eq!(flat.layer_volumes(&slab()).unwrap(), None);
    let library = Materials::default_metric();
    assert_eq!(
        shape_layer_quantities(&flat, &slab(), &library).unwrap(),
        quantities(flat.boundary(), &slab(), &library).unwrap()
    );
    let built = filled(&floor_recipe(&rect(4000, 3000)), &slab()).unwrap();
    assert_eq!(
        serde_json::to_string(&built.args).unwrap(),
        concat!(
            r#"{"layers":[{"function":"finish","material":"screed-cement","thickness":320000},"#,
            r#"{"function":"structure","material":"concrete-regular","thickness":960000}],"#,
            r#""loops":[[{"at":[0,0],"id":"e0"},{"at":[25600000,0],"id":"e1"},"#,
            r#"{"at":[25600000,19200000],"id":"e2"},{"at":[0,19200000],"id":"e3"}]]}"#
        )
    );
}
