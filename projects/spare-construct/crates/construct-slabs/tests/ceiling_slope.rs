//! A ceiling sloped by a slope arrow (piece A172, plan job 28.12): held as a floor's slope is, beside
//! its grid; taken off back to the very recipe it had; kept when its outline changes; never held
//! with shape edits; and its exposed face's lowest and highest points the arrow's own heights, with
//! the numbers worked by hand in each test's comment.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{id, layer, mm, rectangle};
use construct_levels::Tie;
use construct_model::element::Element;
use construct_params::{Length, Value};
use construct_slabs::{
    Boundary, CEILING_HIGHEST, CEILING_LOWEST, CEILING_OP, EditError, Edits, Function, Grid,
    Layers, OP_VERSION, Rise, SHAPED_VERSION, SlabError, SlopeArrow, TopPoint, ceiling_record,
    ceiling_shape_of, ceiling_shape_read_only, grid_of, underside_range, with_ceiling_boundary,
    with_ceiling_slope, with_ceiling_top,
};
use construct_solver::Point;

/// The 4 m by 3 m ceiling outline, edges `c0` to `c3` anticlockwise from the origin.
fn outline() -> Boundary {
    Boundary::from_corners(&rectangle("c", 0, 0, 4000, 3000), &[]).unwrap()
}

/// 13 mm of plaster board, the one layer of a ceiling type.
fn plaster() -> Layers {
    Layers::new(vec![layer(Function::Finish, 13, "plaster-gypsum")]).unwrap()
}

fn grid() -> Grid {
    Grid::new(mm(600), mm(1200), Point { x: 0, y: 0 }, 0).unwrap()
}

/// A ceiling over level 1, its exposed face 2.7 m up, with the pattern.
fn ceiling() -> Element {
    let tie = Tie {
        level: id("level-1"),
        offset: mm(2700),
    };
    ceiling_record(
        &id("c1"),
        &id("doc"),
        "Hall ceiling",
        &id("ct-1"),
        &tie,
        &outline(),
        Some(&grid()),
    )
}

/// An arrow along x from the origin to (4 m, 0): the exposed face 0 at its tail and 300 mm higher
/// at its head, so the corners at x 4 m stand 300 mm up and those at x 0 where the tie puts them.
fn rising() -> SlopeArrow {
    SlopeArrow::new(
        Point::mm(0, 0),
        Point::mm(4000, 0),
        Length::from_mm(0),
        Rise::Heights {
            at_head: Length::from_mm(300),
        },
    )
    .unwrap()
}

#[test]
fn a_ceiling_slopes_by_an_arrow_beside_its_grid_and_comes_back_flat_byte_for_byte() {
    let flat = ceiling();
    let sloped = with_ceiling_slope(flat.clone(), Some(rising())).unwrap();
    assert_eq!(sloped.recipe.op, CEILING_OP);
    assert_eq!(sloped.recipe.op_version, SHAPED_VERSION);
    assert_eq!(grid_of(&sloped.recipe).unwrap(), Some(grid()));
    let shape = ceiling_shape_of(&sloped.recipe).unwrap();
    assert_eq!(shape.slope(), Some(&rising()));
    // Corners c0 (0, 0), c1 (4 m, 0), c2 (4 m, 3 m), c3 (0, 3 m): 0, 300, 300, 0 mm.
    let up = Length::from_mm(300).steps();
    assert_eq!(shape.tops(), [vec![0, up, up, 0]]);
    let back = with_ceiling_slope(sloped, None).unwrap();
    assert_eq!(back.recipe.op_version, OP_VERSION);
    assert_eq!(back.recipe, flat.recipe);
}

#[test]
fn a_sloped_ceilings_exposed_face_runs_between_the_arrows_heights() {
    let sloped = with_ceiling_slope(ceiling(), Some(rising())).unwrap();
    let shape = ceiling_shape_of(&sloped.recipe).unwrap();
    // Lifted by its layers' depth square to the slope, the exposed face is the arrow's plane:
    // lowest 0 at x 0, highest 300 mm at x 4 m, whatever the plaster's 13 mm.
    assert_eq!(
        underside_range(&shape, &plaster()).unwrap(),
        Some((Length::from_mm(0), Length::from_mm(300)))
    );
    let rows = ceiling_shape_read_only(&shape, &plaster()).unwrap();
    let value = |key: &str| {
        rows.iter()
            .find(|(def, _)| def.id().as_str() == key)
            .and_then(|(_, value)| value.clone())
    };
    assert_eq!(
        value(CEILING_HIGHEST),
        Some(Value::Length(Length::from_mm(300)))
    );
    assert_eq!(
        value(CEILING_LOWEST),
        Some(Value::Length(Length::from_mm(0)))
    );
    // A flat ceiling's exposed face is at its tie: no range, no rows.
    let flat = ceiling_shape_of(&ceiling().recipe).unwrap();
    assert_eq!(underside_range(&flat, &plaster()).unwrap(), None);
    assert_eq!(ceiling_shape_read_only(&flat, &plaster()).unwrap().len(), 0);
}

#[test]
fn a_new_outline_keeps_the_slope_and_the_grid() {
    let sloped = with_ceiling_slope(ceiling(), Some(rising())).unwrap();
    let wider = Boundary::from_corners(&rectangle("c", 0, 0, 8000, 3000), &[]).unwrap();
    let moved = with_ceiling_boundary(sloped, &wider).unwrap();
    assert_eq!(moved.recipe.op_version, SHAPED_VERSION);
    assert_eq!(grid_of(&moved.recipe).unwrap(), Some(grid()));
    let shape = ceiling_shape_of(&moved.recipe).unwrap();
    assert_eq!(shape.slope(), Some(&rising()));
    // The plane runs on: x 8 m stands 600 mm up.
    let up = Length::from_mm(600).steps();
    assert_eq!(shape.tops(), [vec![0, up, up, 0]]);
}

#[test]
fn a_slope_and_shape_edits_are_not_held_together() {
    let edits = Edits::new(
        vec![TopPoint {
            id: id("p1"),
            at: Point::mm(2000, 1500),
            height: mm(-100),
        }],
        Vec::new(),
    )
    .unwrap();
    let sloped = with_ceiling_slope(ceiling(), Some(rising())).unwrap();
    assert!(matches!(
        with_ceiling_top(sloped, Some(edits.clone())),
        Err(SlabError::Edit(EditError::WithSlope))
    ));
    let edited = with_ceiling_top(ceiling(), Some(edits)).unwrap();
    assert!(matches!(
        with_ceiling_slope(edited, Some(rising())),
        Err(SlabError::Edit(EditError::WithSlope))
    ));
}

#[test]
fn only_a_ceiling_takes_a_ceilings_slope() {
    let mut floor = ceiling();
    floor.kind = "floor".to_owned();
    assert!(matches!(
        with_ceiling_slope(floor, Some(rising())),
        Err(SlabError::NotACeiling(_))
    ));
}
