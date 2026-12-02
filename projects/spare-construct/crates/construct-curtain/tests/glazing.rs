//! A sloped glazing type and a curtain system on a wall's face, as data (CON-A4-F6-P2, piece
//! A124): a glazing type is a roof type with a curtain block; a curtain wall type is never turned;
//! a curtain system is laid out once its host's face is written in.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{all, every, mm, mullion, spec};
use construct_categories::{CURTAIN_WALLS, CategoryTable, ROOFS};
use construct_curtain::{
    Crossing, CurtainError, CurtainSpec, DoorPanel, Edits, Filled, Layout, Mullions, OWNER, Panel,
    curtain_recipe, default_glazing, glazing_spec_of, is_glazing_type, is_system, new_curtain_type,
    new_glazing_type, spec_of, system_recipe, type_arg, with_face, with_glazing_spec, with_spec,
};
use construct_params::{Angle, Length};
use kit_core::Id;

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn bays() -> CurtainSpec {
    spec(
        every(1200),
        every(1500),
        all(&mullion(50, 100)),
        Crossing::Vertical,
    )
}

/// A glazing type is of the roofs category, its block a curtain wall type's text under the same
/// owner, read back as it was written, turned or not; a curtain wall type is never turned.
#[test]
fn a_glazing_type_is_a_roof_type_with_a_curtain_block() {
    let categories = CategoryTable::new();
    let turned = bays()
        .with_turn(Angle::from_units(30 * Angle::UNITS_PER_DEGREE))
        .unwrap();
    let ty = new_glazing_type(id("glazing-a"), "Glazing A", &turned, &categories).unwrap();
    assert_eq!(ty.category(), ROOFS);
    assert_eq!(ty.system().unwrap().owner(), OWNER);
    assert!(is_glazing_type(&ty));
    assert_eq!(glazing_spec_of(&ty).unwrap(), turned);
    // Its spec read as a curtain wall type's is refused: it is not of curtain walls.
    assert_eq!(
        spec_of(&ty),
        Err(CurtainError::NotACurtainType { category: ROOFS })
    );
    // Changed: the same type, the new grid.
    let changed = with_glazing_spec(ty, &bays()).unwrap();
    assert_eq!(glazing_spec_of(&changed).unwrap(), bays());
    // A curtain wall type is no glazing type, and takes no turn.
    let wall = new_curtain_type(id("cw"), "Wall", &bays(), &categories).unwrap();
    assert!(!is_glazing_type(&wall));
    assert_eq!(
        glazing_spec_of(&wall),
        Err(CurtainError::NotAFaceType {
            category: CURTAIN_WALLS
        })
    );
    assert_eq!(
        with_spec(wall, &turned),
        Err(CurtainError::TurnedOnWall(turned.turn()))
    );
    // A door panel stands upright in a wall only.
    let door = CurtainSpec::new(
        Layout::None,
        Layout::None,
        Panel::Door(
            DoorPanel::new(
                "sha256:1111111111111111111111111111111111111111111111111111111111111111",
                "single",
            )
            .unwrap(),
        ),
        Mullions::default(),
        Crossing::Vertical,
    )
    .unwrap();
    assert_eq!(
        new_glazing_type(id("glazing-door"), "Door", &door, &categories),
        Err(CurtainError::DoorOnFace)
    );
    // A roof type of layers holds no curtain block: no glazing.
    let layers = construct_types::ElementType::new(id("roof-x"), "Roof", ROOFS, &categories)
        .unwrap()
        .with_system(construct_types::SystemData::new("roof", "{}").unwrap());
    assert!(!is_glazing_type(&layers));
    assert_eq!(
        glazing_spec_of(&layers),
        Err(CurtainError::NoCurtainBlock { ty: id("roof-x") })
    );
    // The default glazing type reads back as made.
    let defaults = default_glazing().unwrap();
    assert_eq!(defaults.len(), 1);
    let made = new_glazing_type(
        defaults[0].id.clone(),
        defaults[0].name,
        &defaults[0].spec,
        &categories,
    )
    .unwrap();
    assert_eq!(glazing_spec_of(&made).unwrap(), defaults[0].spec);
}

/// A curtain system on a face holds no line and no height of its own: it is laid out only once
/// its host's face and height are written in, and is then a curtain wall on that line.
#[test]
fn a_curtain_system_is_laid_out_on_its_hosts_face() {
    let recipe = system_recipe(&Edits::new()).unwrap();
    assert!(is_system(&recipe));
    assert_eq!(recipe.args.get("curtain"), Some(&type_arg()));
    assert!(matches!(
        Filled::of(&recipe),
        Err(CurtainError::Malformed(_))
    ));
    assert!(construct_curtain::line_of(&recipe).is_err());
    let filled = construct_curtain::filled(&recipe, &bays()).unwrap();
    let seated = with_face(&filled, [mm(0), mm(100)], [mm(6000), mm(100)], mm(3000)).unwrap();
    assert!(!is_system(&seated));
    let laid = Filled::of(&seated).unwrap();
    assert_eq!(laid.curtain.length(), mm(6000));
    assert_eq!(laid.curtain.height(), mm(3000));
    let grid = laid.curtain.grid().unwrap();
    // Bars every 1.2 m along 6 m and every 1.5 m up 3 m: 5 by 2 panels.
    assert_eq!(grid.panels.len(), 10);
    // Seating a free curtain wall as a system is refused.
    let free = curtain_recipe(
        [mm(0), mm(0)],
        [mm(1000), mm(0)],
        serde_json::json!(construct_params::Value::Length(mm(3000)).stored()),
        &Edits::new(),
    )
    .unwrap();
    assert!(with_face(&free, [mm(0), mm(0)], [mm(1), mm(0)], Length::from_steps(1)).is_err());
}
