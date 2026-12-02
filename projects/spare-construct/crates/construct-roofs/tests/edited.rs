//! A flat roof whose top face is shape-edited (piece A121): falls to an outlet, a ridge by a split
//! line, a point put on an edge; its stored form (version 2) and its reset back to the plain
//! roof's bytes; the filled recipe a builder takes (the triangles and one loft per triangle for
//! each layer); what it reads back; and every refusal by name, a pitched roof's among them.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, edges, id, layer, mm, mono, rectangle};
use construct_materials::Materials;
use construct_params::{Area, Value};
use construct_roofs::{
    EDITED_VERSION, FACES_ARG, Form, HIGHEST, LAYERS_ARG, LOWEST, OP_VERSION, Roof, RoofError,
    SLOPE_AREA, Solid, TOP_ARG, filled, quantities, read_only, roof_of, roof_recipe, roof_record,
    shape, slab_shape, with_roof, with_top,
};
use construct_slabs::{EditError, Edits, Function, Layers, SlabError, SplitLine, TopPoint};
use construct_solver::Point;

/// The 6 m by 4 m flat roof with no overhang: a 150 mm deck under a 20 mm finish, 170 mm in all.
fn flat() -> Roof {
    Roof::new(rectangle(), &edges(&[])).unwrap()
}

fn deck() -> Layers {
    Layers::new(vec![
        layer(Function::Finish, 20, "plaster-gypsum"),
        layer(Function::Structure, 150, "timber-douglas-fir"),
    ])
    .unwrap()
}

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

fn edits(points: Vec<TopPoint>, splits: Vec<SplitLine>) -> Edits {
    Edits::new(points, splits).unwrap()
}

/// An outlet in the middle, 30 mm below the roof's plain top: four falls to it.
fn outlet() -> Roof {
    flat()
        .with_edits(Some(edits(vec![point("w", 3000, 2000, -30)], vec![])))
        .unwrap()
}

/// The plain top is 170 mm over the base (20 mm of finish on 150 mm of deck); a point 30 mm down is
/// at 140 mm, and the corners stay at 170 mm. Four triangles, each through the outlet and two
/// corners; each layer is four lofts, one per triangle, every one section 3-cornered.
#[test]
fn an_outlet_makes_four_falls_each_layer_four_lofts() {
    let built = shape(&outlet(), &deck()).unwrap();
    assert_eq!(built.triangles.len(), 4);
    for triangle in &built.triangles {
        let heights: Vec<i64> = triangle.iter().map(|c| c[2]).collect();
        assert_eq!(heights.iter().filter(|z| **z == 140 * MM).count(), 1);
        assert_eq!(heights.iter().filter(|z| **z == 170 * MM).count(), 2);
    }
    assert_eq!(built.solids.len(), 2);
    for solid in &built.solids {
        let Solid::Lofts { pieces } = &solid.solid else {
            panic!("an edited layer is lofts");
        };
        assert_eq!(pieces.len(), 4);
        for [lower, upper] in pieces {
            assert_eq!((lower.len(), upper.len()), (3, 3));
            for (low, high) in lower.iter().zip(upper) {
                assert_eq!(
                    (low[0], low[1]),
                    (high[0], high[1]),
                    "every wall is upright"
                );
                assert!(low[2] < high[2], "the lower face is below the upper");
            }
        }
    }
    // The finish's upper face is the top: its corners at 170 mm, 140 mm at the outlet.
    let Solid::Lofts { pieces } = &built.solids[0].solid else {
        panic!("lofts");
    };
    for [_, upper] in pieces {
        let top: Vec<i64> = upper.iter().map(|c| c[2]).collect();
        assert_eq!(top.iter().filter(|z| **z == 140 * MM).count(), 1);
        assert_eq!(top.iter().filter(|z| **z == 170 * MM).count(), 2);
    }
    assert_eq!(built.plan_area, Area::from_mm2(6000 * 4000));
    assert_eq!(built.height.steps(), 170 * MM);
    // The eaves are the outline's four edges (the outlet is no edge's point), each at 170 mm.
    assert_eq!(built.lines.len(), 4);
    assert!(
        built
            .lines
            .iter()
            .all(|l| l.from[2] == 170 * MM && l.to[2] == 170 * MM)
    );
}

/// Every layer follows the top, measured square to its falls, so each is a little thicker than
/// plain: each layer's volume is more than its plan area times its thickness, and less than 1%
/// more (the falls are 30 mm over 2 m and 3 m). The whole reads back its lowest and highest points
/// (140 mm and 170 mm above the base), a slope area is not claimed, and the plan area is exact.
#[test]
fn the_outlet_roofs_readings() {
    let q = quantities(&outlet(), &deck(), &Materials::default_metric()).unwrap();
    assert_eq!(q.area, Area::from_mm2(24_000_000));
    assert_eq!(
        q.edited.map(|(low, high)| (low.steps(), high.steps())),
        Some((140 * MM, 170 * MM))
    );
    let plain = quantities(&flat(), &deck(), &Materials::default_metric()).unwrap();
    assert!(q.volume > plain.volume);
    for (edited, flat) in q.layers.iter().zip(&plain.layers) {
        assert!(edited.volume > flat.volume);
    }
    // 1% of a 24 m2 x 170 mm roof is 0.04 m3.
    let extra = q.volume.half_cubic_steps() - plain.volume.half_cubic_steps();
    let one_percent = plain.volume.half_cubic_steps() / 100;
    assert!(extra < one_percent, "{extra} against {one_percent}");
    let rows = read_only(&q).unwrap();
    let ids: Vec<&str> = rows.iter().map(|(d, _)| d.id().as_str()).collect();
    assert!(ids.contains(&HIGHEST) && ids.contains(&LOWEST));
    assert!(!ids.contains(&SLOPE_AREA));
    let plain_rows = read_only(&plain).unwrap();
    let plain_ids: Vec<&str> = plain_rows.iter().map(|(d, _)| d.id().as_str()).collect();
    assert!(plain_ids.contains(&SLOPE_AREA));
    assert!(!plain_ids.contains(&HIGHEST));
    let lowest = rows
        .iter()
        .find(|(d, _)| d.id().as_str() == LOWEST)
        .unwrap();
    assert_eq!(
        lowest.1,
        Some(Value::Length(construct_params::Length::from_steps(
            140 * MM
        )))
    );
}

/// The stored roof is version 2 with its `top`; read back, it is the same roof; a reset is the
/// plain roof's recipe again, byte for byte.
#[test]
fn the_stored_form_and_a_reset() {
    let plain = roof_recipe(&flat());
    assert_eq!(plain.op_version, OP_VERSION);
    assert!(!plain.args.contains_key(TOP_ARG));
    let recipe = roof_recipe(&outlet());
    assert_eq!(recipe.op_version, EDITED_VERSION);
    assert!(recipe.args.contains_key(TOP_ARG));
    assert_eq!(roof_of(&recipe).unwrap(), outlet());
    assert_eq!(*roof_of(&recipe).unwrap().form(), Form::Flat);
    let tie = construct_levels::Tie {
        level: id("level-1"),
        offset: mm(3000),
    };
    let record = roof_record(&id("r1"), &id("doc"), "Roof", &id("rt-1"), &tie, &flat());
    let edited = with_top(record.clone(), Some(outlet().edits().unwrap().clone())).unwrap();
    assert_eq!(edited.recipe, recipe);
    let reset = with_top(edited, None).unwrap();
    assert_eq!(reset, record);
    assert_eq!(
        serde_json::to_vec(&reset.recipe).unwrap(),
        serde_json::to_vec(&plain).unwrap()
    );
    // A version-2 recipe without its top, and a version-1 one with it, are refused.
    let mut no_top = recipe.clone();
    no_top.args.remove(TOP_ARG);
    assert!(matches!(roof_of(&no_top), Err(RoofError::NotARoof(_))));
    let mut stray = plain;
    stray
        .args
        .insert(TOP_ARG.to_owned(), recipe.args[TOP_ARG].clone());
    assert!(matches!(roof_of(&stray), Err(RoofError::NotARoof(_))));
}

/// A recipe of another owner, another operation or a version that is neither the plain roof's nor
/// the shape-edited roof's is not a roof's, whichever of the three it is, and says so in words that
/// name it.
#[test]
fn a_recipe_of_another_owner_operation_or_version_is_not_a_roofs() {
    let plain = roof_recipe(&flat());
    let words = |owner: &str, op: &str, version: u32| {
        format!("a recipe of {owner}/{op} version {version} is not a roof's")
    };
    let refused = |recipe: &construct_model::geometry::Recipe| match roof_of(recipe) {
        Err(RoofError::NotARoof(why)) => why,
        other => panic!("{other:?}"),
    };
    let mut owner = plain.clone();
    "other".clone_into(&mut owner.owner);
    assert_eq!(refused(&owner), words("other", &plain.op, plain.op_version));
    let mut op = plain.clone();
    "floor".clone_into(&mut op.op);
    assert_eq!(refused(&op), words("construct", "floor", plain.op_version));
    let mut version = plain.clone();
    version.op_version = 3;
    assert_eq!(refused(&version), words("construct", &plain.op, 3));
    version.op_version = 0;
    assert_eq!(refused(&version), words("construct", &plain.op, 0));
    // The plain recipe itself reads.
    assert_eq!(roof_of(&plain).unwrap(), flat());
}

/// The filled recipe a builder takes: the triangles (`faces`), and each layer's solid as one
/// loft per triangle; a plain roof's holds neither and is as it was.
#[test]
fn the_filled_recipe_holds_the_triangles_and_the_lofts() {
    let built = filled(&roof_recipe(&outlet()), &deck()).unwrap();
    assert_eq!(built.args[FACES_ARG].as_array().unwrap().len(), 4);
    let layers = built.args[LAYERS_ARG].as_array().unwrap();
    assert_eq!(layers.len(), 2);
    for layer in layers {
        assert_eq!(layer["solid"]["lofts"].as_array().unwrap().len(), 4);
    }
    assert!(!built.args.contains_key(TOP_ARG));
    let plain = filled(&roof_recipe(&flat()), &deck()).unwrap();
    assert!(!plain.args.contains_key(FACES_ARG));
    assert!(plain.args[LAYERS_ARG][0]["solid"].get("extrude").is_some());
}

/// A ridge for a falling roof: a split line across it, both ends on its sides, its height 120 mm:
/// the top is 170 mm at the eaves and 290 mm along the ridge (a mono fall each side). A point put
/// on an edge divides the edge there.
#[test]
fn a_ridge_and_a_split_edge() {
    let ridge = flat()
        .with_edits(Some(edits(
            vec![point("a", 0, 2000, 120), point("b", 6000, 2000, 120)],
            vec![split("s0", "a", "b")],
        )))
        .unwrap();
    let built = shape(&ridge, &deck()).unwrap();
    assert_eq!(built.triangles.len(), 4);
    assert_eq!(built.height.steps(), 290 * MM);
    // The two ends sit on the sides: the outline's lines are now six (the sides are each divided).
    assert_eq!(built.lines.len(), 6);
    // A point put on the edge o0 at x = 1 m, 40 mm up, divides it.
    let divided = flat()
        .with_edits(Some(edits(vec![point("e", 1000, 0, 40)], vec![])))
        .unwrap();
    let built = shape(&divided, &deck()).unwrap();
    assert_eq!(built.lines.len(), 5);
    // The new point is at 170 + 40 = 210 mm, where two of the eaves meet.
    let at_point = [1000 * MM, 0, 210 * MM];
    assert_eq!(
        built
            .lines
            .iter()
            .filter(|l| l.from == at_point || l.to == at_point)
            .count(),
        2
    );
}

/// An edited roof's bottom face bends with its top, so sloped glazing, which lays its grid on the
/// bottom face's planes, is refused on it in words; the plain roof's bottom face is one plane.
#[test]
fn an_edited_roofs_bottom_face_is_refused_for_a_grid() {
    let refused = construct_roofs::bottom_shape(&outlet()).unwrap_err();
    assert_eq!(refused, RoofError::EditedBottom);
    assert_eq!(
        refused.to_string(),
        "sloped glazing lays its grid on plane faces, and a roof whose shape is edited has none: \
         reset the shape"
    );
    assert_eq!(
        construct_roofs::bottom_shape(&flat()).unwrap().planes.len(),
        1
    );
}

/// A pitched roof is not edited (one or the other), in words; the pitch is refused on an edited
/// roof and the edits kept through every other change; a point off the roof, an overhang taking a
/// point off the eaves outline, are refused in the roof's words.
#[test]
fn what_is_refused_and_what_is_kept() {
    let some = edits(vec![point("w", 3000, 2000, -30)], vec![]);
    let refused = mono().with_edits(Some(some.clone())).unwrap_err();
    assert_eq!(refused, RoofError::EditedPitched);
    assert_eq!(
        refused.to_string(),
        "a roof either rises from an edge at a pitch or has its shape edited, not both: take the \
         pitch off, or reset the shape"
    );
    let off = flat()
        .with_edits(Some(edits(vec![point("w", 7000, 2000, -30)], vec![])))
        .unwrap_err();
    assert_eq!(
        off.to_string(),
        "point w is not on the roof: it is outside it or in a hole"
    );
    assert!(matches!(
        off,
        RoofError::Slab(SlabError::Edit(EditError::PointOff { .. }))
    ));
    // The eaves outline is where points go: a 300 mm overhang on every edge takes in a point 200
    // mm out of the footprint.
    let overhung = Roof::new(
        rectangle(),
        &edges(&[
            ("o0", 300, None),
            ("o1", 300, None),
            ("o2", 300, None),
            ("o3", 300, None),
        ]),
    )
    .unwrap();
    let out = overhung
        .clone()
        .with_edits(Some(edits(vec![point("w", -200, 2000, -10)], vec![])))
        .unwrap();
    assert_eq!(slab_shape(&out).unwrap().top().unwrap().faces().len(), 4);
    // The record: a footprint or overhang change keeps the edits; a pitch is refused.
    let tie = construct_levels::Tie {
        level: id("level-1"),
        offset: mm(3000),
    };
    let record = roof_record(&id("r1"), &id("doc"), "Roof", &id("rt-1"), &tie, &flat());
    let edited = with_top(record, Some(some)).unwrap();
    let wider = Roof::new(
        rectangle(),
        &edges(&[
            ("o0", 100, None),
            ("o1", 100, None),
            ("o2", 100, None),
            ("o3", 100, None),
        ]),
    )
    .unwrap();
    let kept = with_roof(edited.clone(), &wider).unwrap();
    assert_eq!(kept.recipe.op_version, EDITED_VERSION);
    assert_eq!(kept.recipe.args[TOP_ARG], edited.recipe.args[TOP_ARG]);
    assert_eq!(
        with_roof(edited.clone(), &mono()),
        Err(RoofError::EditedPitched)
    );
    // The footprint made so small that the outlet is off the roof: refused.
    let small = Roof::new(
        construct_slabs::Boundary::from_corners(
            &[
                common::at(0, 0),
                common::at(1000, 0),
                common::at(1000, 1000),
                common::at(0, 1000),
            ],
            &[],
        )
        .unwrap(),
        &edges(&[]),
    )
    .unwrap();
    assert!(matches!(
        with_roof(edited, &small),
        Err(RoofError::Slab(SlabError::Edit(EditError::PointOff { .. })))
    ));
}
