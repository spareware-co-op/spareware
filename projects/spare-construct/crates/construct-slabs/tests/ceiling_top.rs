//! A shape-edited ceiling (piece A121): the same points and split lines as a floor's top, held in
//! the ceiling's recipe (version 3, its own operation, its grid kept), reset to its plain bytes,
//! read by the builders' filled recipe, and read back as the exposed face's highest and lowest
//! points; every refusal by name, and a floor's and a ceiling's edits judged alike.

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
use construct_slabs::{
    Boundary, CEILING_OP, EDITED_VERSION, EditError, Edits, FACE_DEPTHS_ARG, FACES_ARG, FLOOR_OP,
    Function, GRID_ARG, Grid, Layers, OP_VERSION, SlabError, SplitLine, TOP_ARG, TopPoint,
    ceiling_boundary, ceiling_read_only, ceiling_record, ceiling_shape_of, ceiling_shape_read_only,
    filled, grid_of, quantities, shape_layer_quantities, shape_of, underside_range,
    with_ceiling_boundary, with_ceiling_top, with_grid, with_top,
};
use construct_solver::Point;

/// Steps in a millimetre.
const MM: i64 = 6400;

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

/// A ceiling raised 100 mm at the middle of its outline, so a dome of four triangles.
fn domed() -> Element {
    with_ceiling_top(
        ceiling(),
        Some(edits(vec![point("p0", 2000, 1500, 100)], vec![])),
    )
    .unwrap()
}

/// An edited ceiling is recipe version 3 under the ceiling's own operation, holding its points and
/// lines beside its boundary and its grid; the floor's reader and the ceiling's read it alike; a
/// plain ceiling stays version 1 with no `top`.
#[test]
fn an_edited_ceiling_is_version_three_under_its_own_operation() {
    let plain = ceiling();
    assert_eq!(plain.recipe.op_version, OP_VERSION);
    assert!(!plain.recipe.args.contains_key(TOP_ARG));
    let dome = domed();
    assert_eq!(dome.recipe.op, CEILING_OP);
    assert_eq!(dome.recipe.op_version, EDITED_VERSION);
    assert!(dome.recipe.args.contains_key(TOP_ARG));
    assert!(dome.recipe.args.contains_key(GRID_ARG));
    let shape = ceiling_shape_of(&dome.recipe).unwrap();
    assert_eq!(shape.boundary(), &outline());
    assert_eq!(shape.edits().unwrap().points().len(), 1);
    assert_eq!(shape.top().unwrap().faces().len(), 4);
    // The builders' reader is the floor's, and reads the same shape.
    assert_eq!(shape_of(&dome.recipe).unwrap(), shape);
    assert_eq!(ceiling_boundary(&dome.recipe).unwrap(), outline());
    assert_eq!(grid_of(&dome.recipe).unwrap(), Some(grid()));
    // The same recipe under the floor's operation is a floor's, which a ceiling's reader refuses.
    let mut as_floor = dome.recipe.clone();
    FLOOR_OP.clone_into(&mut as_floor.op);
    assert!(ceiling_shape_of(&as_floor).is_err());
    assert!(shape_of(&as_floor).is_ok());
}

/// A reset is the plain ceiling again, byte for byte, grid and all; so is a no-edit "edit".
#[test]
fn a_reset_ceiling_is_its_plain_bytes_again() {
    let plain = ceiling();
    let reset = with_ceiling_top(domed(), None).unwrap();
    assert_eq!(reset, plain);
    assert_eq!(
        serde_json::to_vec(&reset.recipe).unwrap(),
        serde_json::to_vec(&plain.recipe).unwrap()
    );
    let nothing = with_ceiling_top(domed(), Some(edits(vec![], vec![]))).unwrap();
    assert_eq!(nothing, plain);
}

/// The grid is kept through every edit, and the edits through a grid change and a boundary change
/// that leaves them on the ceiling; a boundary that leaves a point off the ceiling is refused.
#[test]
fn edits_and_grid_are_kept_through_each_others_changes() {
    let dome = domed();
    let regridded = with_grid(
        dome.clone(),
        Some(&Grid::new(mm(300), mm(300), Point { x: 0, y: 0 }, 0).unwrap()),
    )
    .unwrap();
    assert_eq!(regridded.recipe.op_version, EDITED_VERSION);
    assert_eq!(regridded.recipe.args[TOP_ARG], dome.recipe.args[TOP_ARG]);
    let ungridded = with_grid(dome.clone(), None).unwrap();
    assert!(ungridded.recipe.args.contains_key(TOP_ARG));
    assert!(!ungridded.recipe.args.contains_key(GRID_ARG));
    // Drawn 6 m by 4 m, the middle point (2 m, 1.5 m) is still on it.
    let bigger = Boundary::from_corners(&rectangle("c", 0, 0, 6000, 4000), &[]).unwrap();
    let moved = with_ceiling_boundary(dome.clone(), &bigger).unwrap();
    assert_eq!(ceiling_boundary(&moved.recipe).unwrap(), bigger);
    assert_eq!(moved.recipe.args[TOP_ARG], dome.recipe.args[TOP_ARG]);
    assert_eq!(grid_of(&moved.recipe).unwrap(), Some(grid()));
    // Drawn 1 m square, it is not.
    let small = Boundary::from_corners(&rectangle("c", 0, 0, 1000, 1000), &[]).unwrap();
    assert!(matches!(
        with_ceiling_boundary(dome, &small),
        Err(SlabError::Edit(EditError::PointOff { .. }))
    ));
}

/// The filled recipe a builder takes holds the triangles of the top, anticlockwise, each corner's
/// `z` the point's height in steps (0 at the outline's corners), and, for every triangle, the
/// depth under each corner of each layer face; a plain ceiling's holds neither.
#[test]
fn the_filled_recipe_holds_the_triangles_and_their_depths() {
    let built = filled(&domed().recipe, &plaster()).unwrap();
    assert_eq!(built.op, CEILING_OP);
    let faces = built.args[FACES_ARG].as_array().unwrap();
    assert_eq!(faces.len(), 4);
    for face in faces {
        let corners = face.as_array().unwrap();
        assert_eq!(corners.len(), 3);
        let heights: Vec<i64> = corners.iter().map(|c| c[2].as_i64().unwrap()).collect();
        assert_eq!(
            heights.iter().filter(|z| **z == 100 * MM).count(),
            1,
            "every triangle reaches the raised point"
        );
        assert_eq!(heights.iter().filter(|z| **z == 0).count(), 2);
    }
    assert_eq!(built.args[FACE_DEPTHS_ARG].as_array().unwrap().len(), 4);
    let flat = filled(&ceiling().recipe, &plaster()).unwrap();
    assert!(!flat.args.contains_key(FACES_ARG));
    assert!(!flat.args.contains_key(FACE_DEPTHS_ARG));
}

/// The exposed face of the dome: every layer follows the top, so it is raised where the top is,
/// less what the plaster's thickness measured square to the falls adds to its depth. A corner is
/// at 0 less that, so just under 0; the raised point is 100 mm less that, so just under 100 mm.
/// The plaster is 13 mm and the falls about 1 in 15, so the square depth is 13 mm x 1.002, and the
/// rows lie within a tenth of a millimetre of 0 and 100 mm. A plain ceiling gives none.
#[test]
fn a_domes_exposed_face_reads_back_its_highest_and_lowest_points() {
    let shape = ceiling_shape_of(&domed().recipe).unwrap();
    let (lowest, highest) = underside_range(&shape, &plaster()).unwrap().unwrap();
    assert!(
        lowest.steps() <= 0 && lowest.steps() > -MM / 10,
        "{lowest:?}"
    );
    assert!(
        highest.steps() < 100 * MM && highest.steps() > 100 * MM - MM / 2,
        "{highest:?}"
    );
    let rows = ceiling_shape_read_only(&shape, &plaster()).unwrap();
    let ids: Vec<&str> = rows.iter().map(|(d, _)| d.id().as_str()).collect();
    assert_eq!(ids, ["ceiling.highest", "ceiling.lowest"]);
    let plain = ceiling_shape_of(&ceiling().recipe).unwrap();
    assert!(underside_range(&plain, &plaster()).unwrap().is_none());
    assert_eq!(
        ceiling_shape_read_only(&plain, &plaster()).unwrap().len(),
        0
    );
}

/// A point added at the height the top has there changes nothing: the edited ceiling's exposed
/// face is exactly its tie's, 0 above and 0 below, because no face is tilted and every depth is
/// the plain thickness.
#[test]
fn a_point_at_the_tops_own_height_leaves_the_exposed_face_where_it_was() {
    let level = with_ceiling_top(
        ceiling(),
        Some(edits(vec![point("p0", 2000, 1500, 0)], vec![])),
    )
    .unwrap();
    let shape = ceiling_shape_of(&level.recipe).unwrap();
    let (lowest, highest) = underside_range(&shape, &plaster()).unwrap().unwrap();
    assert_eq!((lowest.steps(), highest.steps()), (0, 0));
    let library = construct_materials::Materials::default_metric();
    let plain = ceiling_shape_of(&ceiling().recipe).unwrap();
    let flat = shape_layer_quantities(&shape, &plaster(), &library).unwrap();
    // 12 m2 x 13 mm, exactly, the same as the plain ceiling's.
    assert_eq!(
        flat.volume,
        shape_layer_quantities(&plain, &plaster(), &library)
            .unwrap()
            .volume
    );
}

/// A raised ceiling holds more plaster than a flat one (the top's rise adds to each triangle's
/// volume and the square measure to every layer), and a lowered one no less than the plan area
/// times the thickness either: a layer following a tilted top is thicker measured square. The
/// flat ceiling's volume is exactly 12 m2 x 13 mm = 0.156 m3.
#[test]
fn a_domes_plaster_is_measured_square_to_its_falls() {
    let library = construct_materials::Materials::default_metric();
    let plain = ceiling_shape_of(&ceiling().recipe).unwrap();
    let flat = shape_layer_quantities(&plain, &plaster(), &library).unwrap();
    let by_hand = quantities(plain.boundary(), &plaster(), &library).unwrap();
    assert_eq!(flat.volume, by_hand.volume);
    let dome = ceiling_shape_of(&domed().recipe).unwrap();
    let raised = shape_layer_quantities(&dome, &plaster(), &library).unwrap();
    assert!(raised.volume > flat.volume);
    let rows = ceiling_read_only(&raised, None).unwrap();
    assert_eq!(rows.len(), 5);
}

/// A split line is a crease the top folds along: a ridge from the raised point to the middle of
/// one end makes a different set of triangles than the dome's, still covering the ceiling.
#[test]
fn a_split_line_folds_the_ceiling_along_a_ridge() {
    let ridge = with_ceiling_top(
        ceiling(),
        Some(edits(
            vec![point("a", 0, 1500, 150), point("b", 4000, 1500, 150)],
            vec![split("s0", "a", "b")],
        )),
    )
    .unwrap();
    let shape = ceiling_shape_of(&ridge.recipe).unwrap();
    let top = shape.top().unwrap();
    // The ridge divides the 4 m by 3 m outline into two halves of 2 m x 4 m... each of two
    // triangles over the outline's corners and the ridge's two ends.
    assert_eq!(top.faces().len(), 4);
    let twice: i128 = top
        .faces()
        .iter()
        .map(construct_slabs::Face::twice_area)
        .sum();
    // The plan area is 12 m2 = 12,000,000 mm2; twice it, in square steps.
    assert_eq!(twice, 2 * 12_000_000 * i128::from(MM) * i128::from(MM));
    assert_eq!(top.range(), (0, 150 * MM));
    // Halfway from the ridge to the eaves the top is half way up.
    let (num, den) = top.height_at(Point::mm(2000, 750)).unwrap();
    assert_eq!(num * 2, 150 * i128::from(MM) * den);
}

/// Refused in words, nothing changed: a point off the ceiling, a point 10 m or more from it, two
/// at one place; and a record that is not a ceiling's (a floor's is edited by `with_top`, and
/// refused here); the floor's own refusals are the same refusals.
#[test]
fn a_ceiling_refuses_what_a_floor_refuses_and_a_floor_is_not_a_ceiling() {
    let off = with_ceiling_top(
        ceiling(),
        Some(edits(vec![point("p0", 5000, 1500, 10)], vec![])),
    );
    assert!(matches!(
        off,
        Err(SlabError::Edit(EditError::PointOff { ref point })) if point == &id("p0")
    ));
    // The refusal says "ceiling" where a floor's says "floor", and means the same.
    let refused = off.unwrap_err();
    assert_eq!(
        refused.in_words("ceiling"),
        "point p0 is not on the ceiling: it is outside it or in a hole"
    );
    assert_eq!(
        refused.in_words("floor"),
        "point p0 is not on the floor: it is outside it or in a hole"
    );
    assert_eq!(refused.to_string(), refused.in_words("floor"));
    let far = Edits::new(vec![point("p0", 2000, 1500, 10_001)], vec![]);
    assert!(matches!(
        far,
        Err(SlabError::Edit(EditError::PointTooFar { .. }))
    ));
    let twice = Edits::new(
        vec![point("p0", 2000, 1500, 10), point("p1", 2000, 1500, 20)],
        vec![],
    );
    assert!(matches!(
        twice,
        Err(SlabError::Edit(EditError::PointsMeet { .. }))
    ));
    let floor = construct_slabs::floor_record(
        &id("f1"),
        &id("doc"),
        "Slab",
        &id("ft-1"),
        &Tie {
            level: id("level-1"),
            offset: mm(0),
        },
        &outline(),
    );
    let some = edits(vec![point("p0", 2000, 1500, 10)], vec![]);
    assert!(matches!(
        with_ceiling_top(floor.clone(), Some(some.clone())),
        Err(SlabError::NotACeiling(_))
    ));
    // The same edits on the floor are the same shape as on the ceiling.
    let on_floor = shape_of(&with_top(floor, Some(some.clone())).unwrap().recipe).unwrap();
    let on_ceiling =
        ceiling_shape_of(&with_ceiling_top(ceiling(), Some(some)).unwrap().recipe).unwrap();
    assert_eq!(on_floor, on_ceiling);
}

/// A ceiling of version 3 with no `top` is refused, as a floor's is; and one of version 2 with no
/// slope arrow still.
#[test]
fn an_edited_ceiling_recipe_without_its_top_is_refused() {
    let mut recipe = domed().recipe;
    recipe.args.remove(TOP_ARG);
    assert!(ceiling_shape_of(&recipe).is_err());
    let mut sloped = ceiling().recipe;
    sloped.op_version = construct_slabs::SHAPED_VERSION;
    assert!(ceiling_shape_of(&sloped).is_err());
}
