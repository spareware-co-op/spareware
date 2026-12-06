//! What a floor reads back from its boundary and its type: area and perimeter exactly from the
//! corners, holes taken off; volume per layer; mass from construct-materials; and the read-only
//! parameters a schedule lists.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{bare, l_with_hole, layer, mm, slab};
use construct_materials::{MaterialId, Materials};
use construct_params::{Area, Decimal, Kind, Length, Value, Volume};
use construct_slabs::{
    AREA, Boundary, Corner, Function, Layers, MASS, PERIMETER, SlabError, THICKNESS, VOLUME, area,
    layer_read_only, perimeter, quantities, quantities_less, read_only,
};
use construct_solver::Point;

/// The L-shaped floor is 48 m2 less its 4 m2 hole, and its edges add up to 40 m, the hole's
/// included; both exact, from the corners in grid steps.
#[test]
fn area_and_perimeter_of_the_l_with_its_hole() {
    let floor = l_with_hole();
    assert_eq!(area(&floor).unwrap(), Area::from_mm2(44_000_000));
    assert_eq!(perimeter(&floor).unwrap(), mm(40_000));
    let no_hole = Boundary::from_corners(&common::l_corners(), &[]).unwrap();
    assert_eq!(area(&no_hole).unwrap(), Area::from_mm2(48_000_000));
    assert_eq!(perimeter(&no_hole).unwrap(), mm(32_000));
}

/// A sloping edge's length is the nearest whole grid step to its true length, so a 3-4-5
/// triangle is exact and a step-sized right triangle's long side is one step; an area of half a
/// square step is held exactly, never rounded and never refused (piece A103).
#[test]
fn sloping_edges_and_an_area_off_the_grid() {
    let three_four_five =
        Boundary::from_corners(&[bare(0, 0), bare(3, 0), bare(0, 4)], &[]).unwrap();
    assert_eq!(perimeter(&three_four_five).unwrap(), mm(12));
    assert_eq!(area(&three_four_five).unwrap(), Area::from_mm2(6));
    let step = |x: i64, y: i64| Corner {
        id: None,
        at: Point { x, y },
    };
    let tiny = Boundary::from_corners(&[step(0, 0), step(1, 0), step(0, 1)], &[]).unwrap();
    assert_eq!(perimeter(&tiny).unwrap(), Length::from_steps(3));
    assert_eq!(area(&tiny), Ok(Area::from_half_square_steps(1)));
    let two = Boundary::from_corners(&[step(0, 0), step(2, 0), step(0, 1)], &[]).unwrap();
    assert_eq!(area(&two).unwrap(), Area::from_square_steps(1));
    // sqrt(5) is 2.24 steps: 2; sqrt(8) is 2.83: 3.
    assert_eq!(perimeter(&two).unwrap(), Length::from_steps(2 + 1 + 2));
    let wide = Boundary::from_corners(&[step(0, 0), step(2, 0), step(0, 2)], &[]).unwrap();
    assert_eq!(perimeter(&wide).unwrap(), Length::from_steps(2 + 3 + 2));
}

/// Piece A103: twice a floor's area is a whole number of square steps, and the area counts half
/// square steps, so every boundary's area is exact: an odd twice-area, a hole leaving half a step
/// or taking one away, the largest corners the grid holds, and each layer's volume (half square
/// steps by whole steps) and their sum.
#[test]
fn every_area_on_the_grid_is_exact_to_the_half_square_step() {
    let step = |x: i64, y: i64| Corner {
        id: None,
        at: Point { x, y },
    };
    // An odd twice-area: 3 by 5 steps of right triangle is 7.5 square steps.
    let odd = Boundary::from_corners(&[step(0, 0), step(3, 0), step(0, 5)], &[]).unwrap();
    assert_eq!(area(&odd).unwrap(), Area::from_half_square_steps(15));
    assert_eq!(area(&odd).unwrap().whole_square_steps(), None);
    // A 10 by 10 square less a hole of half a square step: 99.5 square steps.
    let square = [step(0, 0), step(10, 0), step(10, 10), step(0, 10)];
    let half_hole = vec![step(2, 2), step(3, 2), step(2, 3)];
    let holed = Boundary::from_corners(&square, std::slice::from_ref(&half_hole)).unwrap();
    assert_eq!(area(&holed).unwrap(), Area::from_half_square_steps(199));
    // An outline of 115.5 square steps less the same hole: 115, whole again.
    let skewed = [step(0, 0), step(11, 0), step(11, 10), step(0, 11)];
    let whole = Boundary::from_corners(&skewed, &[half_hole]).unwrap();
    assert_eq!(area(&whole).unwrap(), Area::from_square_steps(115));
    // The largest corners on the grid: legs of 2^41 - 3 steps, an odd twice-area near 2^82.
    let far = construct_solver::COORD_LIMIT;
    let legs = 2 * far - 1;
    let largest = Boundary::from_corners(
        &[step(-far, -far), step(far - 1, -far), step(-far, far - 1)],
        &[],
    )
    .unwrap();
    let twice = i128::from(legs) * i128::from(legs);
    assert_eq!(twice % 2, 1);
    assert_eq!(area(&largest).unwrap(), Area::from_half_square_steps(twice));
    // Each layer's volume is the area times its thickness, exactly, and the floor's their sum:
    // 7.5 square steps by layers of 1 and 2 steps are 7.5 and 15 cubic steps, 22.5 in all.
    let concrete = MaterialId::parse("concrete-regular").unwrap();
    let thin = Layers::new(vec![
        construct_slabs::FloorLayer::new(Function::Finish, Length::from_steps(1), concrete.clone()),
        construct_slabs::FloorLayer::new(Function::Structure, Length::from_steps(2), concrete),
    ])
    .unwrap();
    let q = quantities(&odd, &thin, &Materials::default_metric()).unwrap();
    assert_eq!(q.area, Area::from_half_square_steps(15));
    assert_eq!(q.layers[0].volume, Volume::from_half_cubic_steps(15));
    assert_eq!(q.layers[1].volume, Volume::from_cubic_steps(15));
    assert_eq!(q.volume, Volume::from_half_cubic_steps(45));
    // The read-only rows carry the halves in their one stored spelling.
    let rows = read_only(&q).unwrap();
    let stored = |id: &str| {
        rows.iter()
            .find(|(def, _)| def.id().as_str() == id)
            .and_then(|(_, v)| v.as_ref())
            .map(Value::stored)
    };
    assert_eq!(stored(AREA).as_deref(), Some("area:q0:7.5"));
    assert_eq!(stored(VOLUME).as_deref(), Some("volume:q0:22.5"));
}

/// Volume per layer is the area times its thickness, and the floor's the sum; mass is each
/// layer's volume of its material, through construct-materials' one function, and the floor's
/// is known only when every layer's material is in the library.
#[test]
fn volume_and_mass_per_layer() {
    let library = Materials::default_metric();
    let floor = l_with_hole();
    let q = quantities(&floor, &slab(), &library).unwrap();
    assert_eq!(q.area, Area::from_mm2(44_000_000));
    assert_eq!(q.perimeter, mm(40_000));
    assert_eq!(q.thickness, mm(200));
    assert_eq!(q.volume, Volume::from_mm3(8_800_000_000));
    assert_eq!(q.layers.len(), 2);
    assert_eq!(q.layers[0].volume, Volume::from_mm3(2_200_000_000));
    assert_eq!(q.layers[1].volume, Volume::from_mm3(6_600_000_000));
    // No screed in the default library yet, so the floor's mass is not known.
    assert_eq!(q.layers[0].mass_grams, None);
    let concrete = MaterialId::parse("concrete-regular").unwrap();
    let expected = library
        .mass_grams(&concrete, Volume::from_mm3(6_600_000_000))
        .unwrap();
    assert_eq!(q.layers[1].mass_grams, Some(expected));
    assert_eq!(q.mass_grams, None);

    let concrete_only =
        Layers::new(vec![layer(Function::Structure, 200, "concrete-regular")]).unwrap();
    let q = quantities(&floor, &concrete_only, &library).unwrap();
    let whole = library
        .mass_grams(&concrete, Volume::from_mm3(8_800_000_000))
        .unwrap();
    assert_eq!(q.mass_grams, Some(whole));
}

/// A floor that a family's voids cut keeps its perimeter and thickness; each layer holds its
/// volume less what the voids take from it, and its mass is worked out from what is left; its
/// area is less what they open of its top. Shares that are not one per layer, or more than a
/// layer holds, are refused.
#[test]
fn a_familys_voids_are_taken_from_the_layers_they_reach() {
    let library = Materials::default_metric();
    let floor = l_with_hole();
    // A waste 100 mm square through the screed and 50 mm into the concrete.
    let taken = [Volume::from_mm3(500_000), Volume::from_mm3(500_000)];
    let q = quantities_less(&floor, &slab(), &library, &taken, Area::from_mm2(10_000)).unwrap();
    assert_eq!(q.area, Area::from_mm2(44_000_000 - 10_000));
    assert_eq!(q.perimeter, mm(40_000));
    assert_eq!(q.thickness, mm(200));
    assert_eq!(
        q.layers[0].volume,
        Volume::from_mm3(2_200_000_000 - 500_000)
    );
    assert_eq!(
        q.layers[1].volume,
        Volume::from_mm3(6_600_000_000 - 500_000)
    );
    assert_eq!(q.volume, Volume::from_mm3(8_800_000_000 - 1_000_000));
    let concrete = MaterialId::parse("concrete-regular").unwrap();
    let left = library
        .mass_grams(&concrete, Volume::from_mm3(6_599_500_000))
        .unwrap();
    assert_eq!(q.layers[1].mass_grams, Some(left));
    assert_ne!(
        q.layers[1].mass_grams,
        quantities(&floor, &slab(), &library).unwrap().layers[1].mass_grams
    );
    let none = [Volume::ZERO, Volume::ZERO];
    assert_eq!(
        quantities_less(&floor, &slab(), &library, &none, Area::ZERO).unwrap(),
        quantities(&floor, &slab(), &library).unwrap()
    );
    for (taken, opened) in [
        (&taken[..1], Area::ZERO),
        (
            &[Volume::from_mm3(2_200_000_001), Volume::ZERO][..],
            Area::ZERO,
        ),
        (&none[..], Area::from_mm2(44_000_001)),
    ] {
        assert_eq!(
            quantities_less(&floor, &slab(), &library, taken, opened),
            Err(SlabError::OutOfRange)
        );
    }
}

/// The read-only parameters: area, perimeter, thickness and volume in their own kinds, mass as a
/// number of kilograms (construct-params has no mass kind yet), each with a fixed ID, held by the
/// instance and never stored.
#[test]
fn the_read_only_parameters() {
    let library = Materials::default_metric();
    let concrete_only =
        Layers::new(vec![layer(Function::Structure, 200, "concrete-regular")]).unwrap();
    let q = quantities(&l_with_hole(), &concrete_only, &library).unwrap();
    let rows = read_only(&q).unwrap();
    let ids: Vec<String> = rows.iter().map(|(d, _)| d.id().to_string()).collect();
    assert_eq!(ids, [AREA, PERIMETER, THICKNESS, VOLUME, MASS]);
    let kinds: Vec<Kind> = rows.iter().map(|(d, _)| d.kind()).collect();
    assert_eq!(
        kinds,
        [
            Kind::Area,
            Kind::Length,
            Kind::Length,
            Kind::Volume,
            Kind::Number
        ]
    );
    assert_eq!(rows[0].1, Some(Value::Area(Area::from_mm2(44_000_000))));
    assert_eq!(rows[2].1, Some(Value::Length(mm(200))));
    let grams = q.mass_grams.unwrap();
    assert_eq!(
        rows[4].1,
        Some(Value::number(Decimal::new(
            i64::try_from(grams).unwrap(),
            3
        )))
    );
    let names: Vec<&str> = rows.iter().map(|(d, _)| d.name()).collect();
    assert_eq!(
        names,
        ["Area", "Perimeter", "Thickness", "Volume", "Mass (kg)"]
    );
    // With a material the library lacks, the mass has no value.
    let rows = read_only(&quantities(&l_with_hole(), &slab(), &library).unwrap()).unwrap();
    assert_eq!(rows[4].1, None);
}

/// Each layer's volume and mass as read-only parameters, top first, named by the layer's place,
/// function and material; a layer whose material the library lacks has no mass; quantities of
/// other layers are refused.
#[test]
fn each_layers_volume_and_mass_as_read_only_parameters() {
    let library = Materials::default_metric();
    let q = quantities(&l_with_hole(), &slab(), &library).unwrap();
    let rows = layer_read_only(&slab(), &q).unwrap();
    let ids: Vec<String> = rows.iter().map(|(d, _)| d.id().to_string()).collect();
    assert_eq!(
        ids,
        [
            "floor.layer-1.volume",
            "floor.layer-1.mass",
            "floor.layer-2.volume",
            "floor.layer-2.mass"
        ]
    );
    let names: Vec<&str> = rows.iter().map(|(d, _)| d.name()).collect();
    assert_eq!(
        names,
        [
            "Layer 1 (finish, screed-cement) volume",
            "Layer 1 (finish, screed-cement) mass (kg)",
            "Layer 2 (structure, concrete-regular) volume",
            "Layer 2 (structure, concrete-regular) mass (kg)"
        ]
    );
    assert_eq!(
        rows[0].1,
        Some(Value::Volume(Volume::from_mm3(2_200_000_000)))
    );
    assert_eq!(rows[1].1, None, "no screed in the library yet");
    let grams = q.layers[1].mass_grams.unwrap();
    assert_eq!(
        rows[3].1,
        Some(Value::number(Decimal::new(
            i64::try_from(grams).unwrap(),
            3
        )))
    );
    let one = Layers::new(vec![layer(Function::Structure, 200, "concrete-regular")]).unwrap();
    assert!(matches!(
        layer_read_only(&one, &q),
        Err(SlabError::Malformed(_))
    ));
}
