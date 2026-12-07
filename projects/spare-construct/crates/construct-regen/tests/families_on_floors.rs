//! A placed family at a point on a floor or a ceiling (piece A146, job 14.17): its record read and
//! written as hosted ([`hosting::read`], [`hosting::write_at_point`]), where it sits
//! ([`hosting::seat`]: on its host's top face or its underside, turned as its record says), and
//! each refusal in its words. What its host cuts for it is the kernel suite's
//! (`kernel_suite/families_on_floors.rs`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests; the rules are for the crate's own code"
)]

use construct_families::{Key, Recipe as FamilyRecipe};
use construct_model::element::{DocRef, Element, Placement, Reference, Want};
use construct_model::geometry::{Edition, FaceName, Geometry, GeometryError, Hosted, Recipe};
use construct_params::{Angle, Length, Value};
use construct_regen::families::{self, Heading};
use construct_regen::hosting::{self, Hosting};
use construct_regen::stand_in::Boxes;
use kit_core::Id;
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

/// The example floor waste: a grate on a floor's top face and a square void `cut_depth` down.
const WASTE: &str = include_str!("../../construct-families/recipes/floor-waste.json");

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn mm(v: i32) -> Length {
    Length::from_mm(v)
}

/// A slab of `op` (`floor` or `ceiling`), 4 m by 3 m, of layers `layers` millimetres thick.
fn slab(op: &str, layers: &[i64]) -> Recipe {
    let steps: Vec<i64> = layers.iter().map(|t| t * 6400).collect();
    slab_steps(op, &steps)
}

/// A slab of `op`, 4 m by 3 m, of layers `layers` grid steps thick.
fn slab_steps(op: &str, layers: &[i64]) -> Recipe {
    let at = |x: i64, y: i64| json!([x * 6400, y * 6400]);
    let corners = [(0, 0), (4000, 0), (4000, 3000), (0, 3000)];
    let ring: Vec<Json> = corners
        .iter()
        .enumerate()
        .map(|(k, &(x, y))| json!({ "id": format!("e{k}"), "at": at(x, y) }))
        .collect();
    let layers: Vec<Json> = layers
        .iter()
        .map(
            |&t| json!({ "function": "structure", "material": "concrete-regular", "thickness": t }),
        )
        .collect();
    Recipe::construct(
        op,
        serde_json::from_value(json!({ "loops": [ring], "layers": layers })).unwrap(),
    )
}

fn element(id: &str, kind: &str, recipe: Recipe) -> Element {
    Element {
        id: i(id),
        document: i("doc"),
        kind: kind.to_owned(),
        name: id.to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe,
        props: BTreeMap::new(),
        references: Vec::new(),
    }
}

/// The floor waste's recipe hosted on a ceiling instead, its void `cut_depth` up from its origin.
fn ceiling_text() -> String {
    let mut recipe: Json = serde_json::from_str(WASTE).unwrap();
    recipe["hosting"] = json!({ "host": "ceiling" });
    recipe["voids"][0]["start"] = json!("0 mm");
    recipe["voids"][0]["end"] = json!("cut_depth");
    recipe.to_string()
}

/// A placed copy of the family `text` of type `w100`, its recipe text carried as a builder is
/// handed it.
fn family(id: &str, text: &str) -> Element {
    let own = FamilyRecipe::from_json(text).unwrap();
    let mut recipe = families::recipe(&own.content_id(), &Key::parse("w100").unwrap());
    recipe
        .args
        .insert(families::RECIPE_ARG.to_owned(), Json::from(text));
    element(id, "family", recipe)
}

/// The face of `recipe` whose role is `role`, as the stand-in names it.
fn face(edition: &Edition, recipe: &Recipe, role: &str) -> FaceName {
    construct_regen::face_names(edition, recipe)
        .unwrap()
        .into_iter()
        .find(|n| n.role == role)
        .unwrap()
}

/// Where `hosted`, written at `x`, `y` on the face `role` of `host`, sits, and its recipe.
fn seat(
    host: &Element,
    hosted: &mut Element,
    role: &str,
    at: [Length; 2],
) -> Result<(Placement, Recipe), GeometryError> {
    let edition = Boxes.edition();
    let on = face(&edition, &host.recipe, role);
    hosting::write_at_point(hosted, &host.id, &on, at[0], at[1]);
    let how = hosting::read(hosted).unwrap().unwrap();
    hosting::seat(&edition, host, &host.recipe, hosted, &hosted.recipe, &how)
}

/// Its point and face are its record's: one face reference and two stored lengths, read back as
/// they were written; writing it at offsets on a face takes the point away, and back again.
#[test]
fn a_family_at_a_point_reads_as_it_was_written() {
    let floor = element("F-1", "floor", slab("floor", &[50, 150]));
    let edition = Boxes.edition();
    let top = face(&edition, &floor.recipe, "top");
    let mut waste = family("W-1", WASTE);
    hosting::write_at_point(&mut waste, &floor.id, &top, mm(1000), mm(2000));
    assert_eq!(
        hosting::read(&waste).unwrap(),
        Some(Hosting::AtPoint {
            host: i("F-1"),
            face: top.name.clone(),
            x: mm(1000),
            y: mm(2000),
        })
    );
    assert_eq!(
        waste.props[hosting::X_KEY],
        Value::Length(mm(1000)).stored()
    );
    assert_eq!(waste.references.len(), 1);
    assert_eq!(hosting::host_of(&waste), Some(i("F-1")));
    let read = hosting::read(&waste).unwrap().unwrap();
    assert_eq!((read.host(), read.face()), (&i("F-1"), top.name.as_str()));
    hosting::write(&mut waste, &floor.id, &top, mm(5), mm(6));
    assert!(!waste.props.contains_key(hosting::X_KEY));
    assert!(!waste.props.contains_key(hosting::Y_KEY));
    assert!(matches!(
        hosting::read(&waste),
        Ok(Some(Hosting::OnFace { .. }))
    ));
    hosting::write_at_point(&mut waste, &floor.id, &top, mm(7), mm(8));
    assert!(!waste.props.contains_key(hosting::ALONG_KEY));
    assert!(!waste.props.contains_key(hosting::UP_KEY));
    assert_eq!(waste.references.len(), 1);
}

/// Writing a family at a point replaces only its one face reference in this document: a
/// reference of another kind, and a face of an element in a linked document, stay as they were.
#[test]
fn writing_a_point_keeps_every_other_reference() {
    let floor = element("F-1", "floor", slab("floor", &[200]));
    let top = face(&Boxes.edition(), &floor.recipe, "top");
    let mut waste = family("W-1", WASTE);
    let other = |doc: Option<DocRef>, kind: &str| Reference {
        doc,
        element: i("E-9"),
        name: "n".to_owned(),
        kind: kind.to_owned(),
        want: Want::One,
        signature: None,
    };
    let linked = other(
        Some(DocRef {
            id: i("D-2"),
            version: 1,
        }),
        hosting::FACE_KIND,
    );
    let edge = other(None, "edge");
    waste.references = vec![linked.clone(), edge.clone()];
    hosting::write_at_point(&mut waste, &floor.id, &top, mm(1000), mm(2000));
    hosting::write_at_point(&mut waste, &floor.id, &top, mm(1500), mm(2000));
    assert_eq!(waste.references.len(), 3);
    assert_eq!(waste.references[..2], [linked, edge]);
    assert_eq!(waste.references[2].element, i("F-1"));
}

/// A point half written, a point and offsets both, a point with no face or two, and a point that is
/// not a stored length are each refused in words.
#[test]
fn a_point_that_does_not_read_is_refused_in_words() {
    let floor = element("F-1", "floor", slab("floor", &[200]));
    let top = face(&Boxes.edition(), &floor.recipe, "top");
    let mut written = family("W-1", WASTE);
    hosting::write_at_point(&mut written, &floor.id, &top, mm(1000), mm(2000));
    let mut half = written.clone();
    half.props.remove(hosting::Y_KEY);
    assert_eq!(
        hosting::read(&half),
        Err("W-1: its point on its host is half written".to_owned())
    );
    let mut x_gone = written.clone();
    x_gone.props.remove(hosting::X_KEY);
    assert_eq!(
        hosting::read(&x_gone),
        Err("W-1: its point on its host is half written".to_owned())
    );
    let mut both = written.clone();
    both.props
        .insert(hosting::UP_KEY.to_owned(), Value::Length(mm(1)).stored());
    let said = "W-1: it is written as at a point on its host and at offsets on its face, not one \
                of the two";
    assert_eq!(hosting::read(&both), Err(said.to_owned()));
    let mut along = written.clone();
    along
        .props
        .insert(hosting::ALONG_KEY.to_owned(), Value::Length(mm(1)).stored());
    assert_eq!(hosting::read(&along), Err(said.to_owned()));
    let mut faceless = written.clone();
    faceless.references.clear();
    assert_eq!(
        hosting::read(&faceless),
        Err("W-1: a hosted element names one face of its host, not 0".to_owned())
    );
    let mut text = written.clone();
    text.props
        .insert(hosting::X_KEY.to_owned(), "12".to_owned());
    assert_eq!(
        hosting::read(&text),
        Err("W-1: @host.x is 12, not a stored length".to_owned())
    );
    let mut y_text = written;
    y_text
        .props
        .insert(hosting::Y_KEY.to_owned(), "13".to_owned());
    assert_eq!(
        hosting::read(&y_text),
        Err("W-1: @host.y is 13, not a stored length".to_owned())
    );
}

/// A family hosted on a floor sits at its point on its host's top face, `z` 0; one hosted on a
/// ceiling on its host's underside, the host's whole thickness down, on a floor or a ceiling; each
/// turned by its record's turn, handed to its builder as `turn`.
#[test]
fn a_family_sits_on_the_top_of_a_floor_or_the_underside_of_a_slab() {
    let floor = element("F-1", "floor", slab("floor", &[50, 150]));
    let ceiling = element("C-1", "ceiling", slab("ceiling", &[13, 27]));
    let mut waste = family("W-1", WASTE);
    Heading::of_quarters(1).write(&mut waste.props);
    let (at, recipe) = seat(&floor, &mut waste, "top", [mm(1000), mm(2000)]).unwrap();
    assert_eq!(
        at,
        Placement {
            x: 1000,
            y: 2000,
            z: 0
        }
    );
    assert_eq!(recipe.args[families::TURN_ARG], json!(1));
    let mut light = family("L-1", &ceiling_text());
    let (under, recipe) = seat(&floor, &mut light, "bottom", [mm(-300), mm(400)]).unwrap();
    assert_eq!(
        under,
        Placement {
            x: -300,
            y: 400,
            z: -200
        }
    );
    assert_eq!(recipe.args[families::TURN_ARG], json!(0));
    let (under, _) = seat(&ceiling, &mut light, "bottom", [mm(10), mm(20)]).unwrap();
    assert_eq!(
        under,
        Placement {
            x: 10,
            y: 20,
            z: -40
        }
    );
}

/// A family on the wrong face of its host, on a host it is not made for, or made for no floor or
/// ceiling is refused, naming it and why.
#[test]
fn a_family_that_cannot_sit_at_its_point_is_refused_by_name() {
    let edition = Boxes.edition();
    let floor = element("F-1", "floor", slab("floor", &[200]));
    let ceiling = element("C-1", "ceiling", slab("ceiling", &[40]));
    let refused = |result: Result<(Placement, Recipe), GeometryError>| {
        let error = result.unwrap_err();
        (error.code, error.message)
    };
    // On the floor's underside, a family hosted on a floor.
    let mut waste = family("W-1", WASTE);
    assert_eq!(
        refused(seat(&floor, &mut waste, "bottom", [mm(1), mm(1)])),
        (
            "NotASide".to_owned(),
            format!(
                "family W-1: the face {} is not F-1's top face: a family hosted on a floor sits on \
                 its host's top",
                face(&edition, &floor.recipe, "bottom").name
            )
        )
    );
    // On its top, a family hosted on a ceiling.
    let mut light = family("L-1", &ceiling_text());
    assert_eq!(
        refused(seat(&floor, &mut light, "top", [mm(1), mm(1)])),
        (
            "NotASide".to_owned(),
            format!(
                "family L-1: the face {} is not F-1's bottom face: a family hosted on a ceiling \
                 sits on its host's underside",
                face(&edition, &floor.recipe, "top").name
            )
        )
    );
    // On a ceiling, a family hosted on a floor.
    assert_eq!(
        refused(seat(&ceiling, &mut waste, "top", [mm(1), mm(1)])),
        (
            "NotAHost".to_owned(),
            "family W-1: C-1 is a ceiling: a family hosted on a floor sits on the top of a floor"
                .to_owned()
        )
    );
    // A family hosted on nothing.
    let mut free: Json = serde_json::from_str(WASTE).unwrap();
    free["hosting"] = json!({ "host": "unhosted" });
    let mut chair = family("U-1", &free.to_string());
    assert_eq!(
        refused(seat(&floor, &mut chair, "top", [mm(1), mm(1)])),
        (
            "NotAHost".to_owned(),
            "family U-1: its family is hosted on neither a floor nor a ceiling, so it is not put \
             at a point on one"
                .to_owned()
        )
    );
}

/// A point on any grid step and a turn by any angle are taken (piece A146's review): a quarter turn
/// on whole millimetres is handed a turn as before; a point half a millimetre off one is placed at
/// the nearest millimetre (a half away from zero) and handed a seat along the axis holding the half
/// back; a turn of 30 degrees is handed a seat along the turn's way. The seat reads back as
/// written, and a point of the family put through it is the nearest grid point to where the exact
/// turn puts it: (50, 0) mm lands at (25 root 3, 25) mm.
#[test]
fn a_family_at_a_point_takes_any_grid_point_and_any_turn() {
    let floor = element("F-1", "floor", slab("floor", &[200]));
    let mut waste = family("W-1", WASTE);
    let half = Length::from_steps(3200);
    let (at, recipe) = seat(&floor, &mut waste, "top", [half, mm(-1)]).unwrap();
    assert_eq!(at, Placement { x: 1, y: -1, z: 0 });
    assert_eq!(recipe.args.get(families::TURN_ARG), None);
    assert_eq!(
        recipe.args[hosting::SEAT_ARG],
        json!({ "way": [1, 0], "base": [-3200, 0], "at": [0, 0] })
    );
    let mut turned = family("W-2", WASTE);
    let thirty = 30 * Angle::UNITS_PER_DEGREE;
    Heading::of(Angle::from_units(thirty)).write(&mut turned.props);
    let (at, recipe) = seat(&floor, &mut turned, "top", [mm(1000), mm(2000)]).unwrap();
    assert_eq!(
        at,
        Placement {
            x: 1000,
            y: 2000,
            z: 0
        }
    );
    assert_eq!(recipe.args.get(families::TURN_ARG), None);
    let held = hosting::seat_of(&recipe).unwrap().unwrap();
    assert_eq!(held.way(), construct_families::trig::way_of(thirty));
    assert_eq!((held.base(), held.at(), held.lift()), ([0, 0], [0, 0], 0));
    let [x, y] = held.plan([320_000, 0]).unwrap();
    assert_eq!(y, 160_000);
    let root = 3 * 320_000_i64.pow(2);
    assert!(
        (2 * x - 1).pow(2) <= root && root <= (2 * x + 1).pow(2),
        "{x}"
    );
}

/// A floor as a host of a family at a point gives the layers its voids cut, top first, each its
/// function, its material and its faces' heights in grid steps; and asks its builder's rules what
/// fits it (the kernel's `fits`), so a family inside the floor fits and one past its edge is
/// refused in the builder's words.
#[test]
fn a_floor_host_gives_its_layers_and_asks_its_builder_what_fits() {
    use construct_regen::hosting::point::Band;
    let floor = slab("floor", &[50, 150]);
    let kind = hosting::point_host(&floor).unwrap();
    let band = |bottom: i64, top: i64| Band {
        function: "structure".to_owned(),
        material: "concrete-regular".to_owned(),
        bottom,
        top,
    };
    assert_eq!(
        kind.layers(&floor).unwrap(),
        [band(-50 * 6400, 0), band(-200 * 6400, -50 * 6400)]
    );
    let waste = family("W-1", WASTE);
    let edition = Boxes.edition();
    let at = |x: i64| Hosted {
        key: "W-1",
        recipe: &waste.recipe,
        at: Placement { x, y: 1000, z: 0 },
    };
    assert_eq!(kind.fits(&edition, &floor, &[at(1000)]), Ok(()));
    let outside = kind.fits(&edition, &floor, &[at(9000)]).unwrap_err();
    assert_eq!(outside.code, "OpeningOutsideHost");
    assert_eq!(
        outside.message,
        "family W-1 lies outside its floor: an opening is cut wholly inside the floor it is in"
    );
}

/// What the families on a floor cut from it, asked without the engine (construct-regen's
/// `kernel::recesses`): a 100 mm floor waste at (1000, 2000) mm, cut its default 500 mm deep, is
/// one prism of its void `cut`, the grate's square about its point from 500 mm under the top face
/// to the top face, in grid steps. Nothing hosted cuts nothing, and a host that is no floor or
/// ceiling has no recesses.
#[test]
fn what_a_family_cuts_from_a_floor_is_listed_without_the_engine() {
    let floor = slab("floor", &[50, 150]);
    let waste = family("W-1", WASTE);
    let hosted = [Hosted {
        key: "W-1",
        recipe: &waste.recipe,
        at: Placement {
            x: 1000,
            y: 2000,
            z: 0,
        },
    }];
    let found = construct_regen::kernel::recesses(&floor, &hosted).unwrap();
    assert_eq!(found.len(), 1);
    let cut = &found[0];
    assert_eq!(
        (cut.key.as_str(), cut.role.as_str(), cut.low, cut.high),
        ("W-1", "cut.0", -500 * 6400, 0)
    );
    let mut ring = cut.ring.clone();
    ring.sort_unstable();
    let s = 6400;
    assert_eq!(
        ring,
        [
            [950 * s, 1950 * s],
            [950 * s, 2050 * s],
            [1050 * s, 1950 * s],
            [1050 * s, 2050 * s]
        ]
    );
    assert_eq!(
        construct_regen::kernel::recesses(&floor, &[])
            .unwrap()
            .len(),
        0
    );
    let wall = Recipe::construct(
        "wall.straight",
        serde_json::from_value(json!({ "length": 4000, "thickness": 200, "height": 2700 }))
            .unwrap(),
    );
    assert_eq!(
        construct_regen::kernel::recesses(&wall, &hosted)
            .unwrap()
            .len(),
        0
    );
}

/// A void wholly under a floor's underside still cuts a downturn slab edge it reaches into (main's
/// ruling on piece A146): a floor waste set 250 mm down, its void from 750 mm to 250 mm down, over
/// the downturn edge along `y = 0` (the floor 200 mm thick, the edge's foot 600 mm down) is listed
/// as a cut; on the same floor without the edge the void is under the floor and cuts nothing.
#[test]
fn a_void_under_the_underside_cuts_a_downturn_edge_it_reaches() {
    let s = 6400;
    let plain = slab("floor", &[50, 150]);
    let mut edged = plain.clone();
    edged.op_version = 2;
    let at = |z: i64| -> Vec<[i64; 3]> {
        [[0, 0], [4000, 0], [4000, 300], [0, 300]]
            .iter()
            .map(|&[x, y]| [x * s, y * s, z * s])
            .collect()
    };
    edged.args.insert(
        "edges".to_owned(),
        json!([{ "id": "e0", "kind": "downturn", "top": at(-200), "foot": at(-600) }]),
    );
    let waste = family("W-1", WASTE);
    let hosted = [Hosted {
        key: "W-1",
        recipe: &waste.recipe,
        at: Placement {
            x: 1000,
            y: 150,
            z: -250,
        },
    }];
    let found = construct_regen::kernel::recesses(&edged, &hosted).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].low, found[0].high), (-750 * s, -250 * s));
    assert_eq!(
        construct_regen::kernel::recesses(&plain, &hosted)
            .unwrap()
            .len(),
        0
    );
}

/// A ceiling need only be whole grid steps thick, not whole millimetres (piece A146's review): on
/// the underside of a 12.5 mm board a downlight's origin is 80,000 steps down, placed at the nearest
/// millimetre, 13 mm down, and its seat lifts it the half millimetre back, so what it is built and
/// cuts from is the board's underside exactly.
#[test]
fn a_board_ceiling_of_whole_steps_takes_a_downlight() {
    let board = element("C-1", "ceiling", slab_steps("ceiling", &[80_000]));
    let mut light = family("L-1", &ceiling_text());
    let (under, recipe) = seat(&board, &mut light, "bottom", [mm(10), mm(20)]).unwrap();
    assert_eq!(
        under,
        Placement {
            x: 10,
            y: 20,
            z: -13
        }
    );
    assert_eq!(
        recipe.args[hosting::SEAT_ARG],
        json!({ "way": [1, 0], "base": [0, 0], "at": [0, 0], "lift": 3200 })
    );
    let held = hosting::seat_of(&recipe).unwrap().unwrap();
    assert_eq!(held.lift(), 3200);
    assert_eq!(held.plan([7, 9]), Some([7, 9]));
}

/// A sloped floor, a shape-edited floor, a host that is no floor or ceiling and an element that is
/// no placed family are each refused, naming it and why.
#[test]
fn a_sloped_floor_a_wall_or_a_door_is_refused_by_name() {
    let edition = Boxes.edition();
    let floor = element("F-1", "floor", slab("floor", &[200]));
    let refused = |result: Result<(Placement, Recipe), GeometryError>| {
        let error = result.unwrap_err();
        (error.code, error.message)
    };
    let mut waste = family("W-1", WASTE);
    // A sloped floor (construct-slabs' filled form, version 2: its corners' tops and its layers'
    // depths square to the slope).
    let mut sloped = slab("floor", &[200]);
    sloped.op_version = 2;
    sloped
        .args
        .insert("tops".to_owned(), json!([[0, -40 * 6400, -40 * 6400, 0]]));
    sloped
        .args
        .insert("depths".to_owned(), json!([0, 1_280_064]));
    let sloped = element("F-2", "floor", sloped);
    assert_eq!(
        refused(seat(&sloped, &mut waste, "top", [mm(1), mm(1)])),
        (
            construct_regen::kernel::SHAPED_FLOOR_CUT.to_owned(),
            "family W-1: F-2 is sloped or its shape is edited, and a family is not put on such a \
             floor yet: put it on a flat one"
                .to_owned()
        )
    );
    // A shape-edited floor (version 3: its top's triangles, one corner a step down, and the depth
    // of each layer face under each corner).
    let mut edited = slab("floor", &[200]);
    edited.op_version = 3;
    let (x, y) = (4000 * 6400, 3000 * 6400);
    edited.args.insert(
        "faces".to_owned(),
        json!([
            [[0, 0, 0], [x, 0, 0], [x, y, 0]],
            [[0, 0, 0], [x, y, 0], [0, y, -6400]]
        ]),
    );
    let under = json!([[0, 1_280_000], [0, 1_280_000], [0, 1_280_000]]);
    edited
        .args
        .insert("face_depths".to_owned(), json!([under.clone(), under]));
    let edited = element("F-3", "floor", edited);
    assert_eq!(
        refused(seat(&edited, &mut waste, "top", [mm(1), mm(1)])),
        (
            construct_regen::kernel::SHAPED_FLOOR_CUT.to_owned(),
            "family W-1: F-3 is sloped or its shape is edited, and a family is not put on such a \
             floor yet: put it on a flat one"
                .to_owned()
        )
    );
    // A wall, and a door at a point.
    let on = face(&edition, &floor.recipe, "top");
    let wall = element(
        "A-1",
        "wall",
        Recipe::construct(
            "wall.straight",
            serde_json::from_value(json!({ "length": 4000, "thickness": 200, "height": 2700 }))
                .unwrap(),
        ),
    );
    hosting::write_at_point(&mut waste, &wall.id, &on, mm(1), mm(1));
    let how = hosting::read(&waste).unwrap().unwrap();
    let said = hosting::seat(&edition, &wall, &wall.recipe, &waste, &waste.recipe, &how);
    assert_eq!(
        refused(said),
        (
            "NotAHost".to_owned(),
            "family W-1: A-1 is a wall.straight, not a floor or a ceiling: a family is put at a \
             point only on a floor or a ceiling"
                .to_owned()
        )
    );
    let mut door = element(
        "D-1",
        "door",
        Recipe::construct("door.single", BTreeMap::new()),
    );
    hosting::write_at_point(&mut door, &floor.id, &on, mm(1), mm(1));
    let how = hosting::read(&door).unwrap().unwrap();
    let said = hosting::seat(&edition, &floor, &floor.recipe, &door, &door.recipe, &how);
    assert_eq!(
        refused(said),
        (
            "NotAHost".to_owned(),
            "door D-1: only a placed family is put at a point on F-1".to_owned()
        )
    );
}
