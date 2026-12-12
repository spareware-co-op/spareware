//! A floor type's layer flags and its structural deck (piece A300, as the other program's Edit
//! Assembly has them, read from its 2027 on 12 Dec 2026): each layer's own Wraps tick (a core
//! layer cannot wrap), the one layer whose material is the type's Structural Material (a core
//! layer; the first core structure layer unless the type says otherwise), and the Structural Deck
//! function (the default "160 Concrete With 50 Metal Deck" type's deck is 0 thick, in its core).

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::mm;
use construct_materials::MaterialId;
use construct_slabs::{FloorLayer, Function, Layers, SlabError};

fn layer(function: Function, thick: i64, material: &str) -> FloorLayer {
    FloorLayer::new(function, mm(thick), MaterialId::parse(material).unwrap())
}

/// Finish 20 above, structure 150 and 50 (the core), finish 10 below.
fn four() -> Vec<FloorLayer> {
    vec![
        layer(Function::Finish, 20, "screed-cement"),
        layer(Function::Structure, 150, "concrete-regular"),
        layer(Function::Structure, 50, "concrete-regular"),
        layer(Function::Finish, 10, "plaster-gypsum"),
    ]
}

#[test]
fn a_structural_deck_is_a_floor_layers_function() {
    assert_eq!(serde_json::to_string(&Function::StructuralDeck).unwrap(), "\"structural_deck\"");
    assert_eq!(Function::StructuralDeck.priority(), Some(1));
    assert!(Function::ALL.contains(&Function::StructuralDeck));
    // The default deck type's deck layer is 0 thick, under its concrete, in the core.
    let deck = Layers::new(vec![
        layer(Function::Structure, 210, "concrete-regular"),
        layer(Function::StructuralDeck, 0, "steel"),
    ])
    .unwrap();
    assert_eq!(deck.core(), [0, 1]);
    assert_eq!(deck.total(), mm(210));
    // A deck may also have a thickness; a membrane still may not.
    assert!(Layers::new(vec![layer(Function::Structure, 100, "concrete-regular"), layer(Function::StructuralDeck, 50, "steel")]).is_ok());
    assert_eq!(
        Layers::new(vec![layer(Function::Structure, 100, "concrete-regular"), layer(Function::Membrane, 1, "steel")]),
        Err(SlabError::MembraneThick { layer: 1 })
    );
    // Only a membrane must be 0; a deck may be 0 or more.
    assert!(Function::StructuralDeck.may_be_zero() && !Function::StructuralDeck.must_be_zero());
    assert!(Function::Membrane.may_be_zero() && Function::Membrane.must_be_zero());
    assert!(!Function::Structure.may_be_zero() && !Function::Structure.must_be_zero());
}

#[test]
fn a_shell_layer_may_wrap_and_a_core_layer_may_not() {
    let mut layers = four();
    layers[0] = layers[0].clone().with_wraps(true);
    layers[3] = layers[3].clone().with_wraps(true);
    let read = Layers::new(layers).unwrap();
    assert!(read.layer(0).unwrap().wraps && read.layer(3).unwrap().wraps);
    assert!(!read.layer(1).unwrap().wraps);

    let mut core_wraps = four();
    core_wraps[2] = core_wraps[2].clone().with_wraps(true);
    assert_eq!(Layers::new(core_wraps), Err(SlabError::CoreLayerWraps { layer: 2 }));

    // A core moved over a wrapping layer is refused too.
    let mut wraps_top = four();
    wraps_top[0] = wraps_top[0].clone().with_wraps(true);
    assert_eq!(
        Layers::new(wraps_top).unwrap().with_core(0, 3),
        Err(SlabError::CoreLayerWraps { layer: 0 })
    );
}

#[test]
fn the_structural_material_is_the_first_core_structure_layers_unless_the_type_says() {
    let plain = Layers::new(four()).unwrap();
    assert_eq!(plain.structural(), Some(1));
    // Chosen: another core layer.
    let second = plain.clone().with_structural(Some(2)).unwrap();
    assert_eq!(second.structural(), Some(2));
    assert_ne!(second, plain);
    // Chosen as it would be anyway: the same type as one that says nothing.
    assert_eq!(plain.clone().with_structural(Some(1)).unwrap(), plain);
    // None: no layer gives it.
    let none = plain.clone().with_structural(None).unwrap();
    assert_eq!(none.structural(), None);
    // A layer outside the core may not give it, nor one past the last.
    assert_eq!(plain.clone().with_structural(Some(0)), Err(SlabError::StructuralOutsideCore { layer: 0 }));
    assert_eq!(plain.clone().with_structural(Some(4)), Err(SlabError::StructuralOutsideCore { layer: 4 }));
    // Unless chosen, it follows the core: a core starting at the second structure layer.
    assert_eq!(plain.clone().with_core(2, 3).unwrap().structural(), Some(2));
    // A choice the new core leaves outside is refused.
    assert_eq!(second.clone().with_core(1, 2), Err(SlabError::StructuralOutsideCore { layer: 2 }));
    // A core with no structure layer and no choice: none gives it.
    let finishes = Layers::new(vec![layer(Function::Finish, 20, "screed-cement"), layer(Function::Substrate, 30, "plywood")]).unwrap();
    assert_eq!(finishes.structural(), None);
    assert_eq!(finishes.clone().with_structural(Some(1)).unwrap().structural(), Some(1));
}

const FOUR: &str = r#"{"function":"finish","thickness":"length:q0:128000","material":"screed-cement"},{"function":"structure","thickness":"length:q0:960000","material":"concrete-regular"},{"function":"structure","thickness":"length:q0:320000","material":"concrete-regular"},{"function":"finish","thickness":"length:q0:64000","material":"plaster-gypsum"}"#;

#[test]
fn layer_flags_are_kept_in_version_4_and_only_when_they_differ() {
    // No flag beyond what a type says unless it says otherwise: the older version, as before.
    let plain = Layers::new(four()).unwrap();
    assert_eq!(plain.to_text().unwrap(), format!(r#"{{"version":1,"layers":[{FOUR}]}}"#));
    assert_eq!(plain.clone().with_structural(Some(1)).unwrap().to_text().unwrap(), plain.to_text().unwrap());

    // A wrapping layer: version 4, "wraps":true after its material, and the structural layer named.
    let mut wrapping = four();
    wrapping[0] = wrapping[0].clone().with_wraps(true);
    let wrapping = Layers::new(wrapping).unwrap();
    let text = wrapping.to_text().unwrap();
    assert_eq!(
        text,
        format!(r#"{{"version":4,"layers":[{}]}}"#, FOUR.replacen(r#""screed-cement"}"#, r#""screed-cement","wraps":true}"#, 1).replacen(r#""concrete-regular"}"#, r#""concrete-regular","structural":true}"#, 1))
    );
    assert_eq!(Layers::from_text(&text).unwrap(), wrapping);

    // Another structural layer, and none.
    for chosen in [Some(2), None] {
        let layers = plain.clone().with_structural(chosen).unwrap();
        let text = layers.to_text().unwrap();
        assert!(text.starts_with(r#"{"version":4,"layers":"#), "{text}");
        assert_eq!(text.matches("\"structural\":true").count(), usize::from(chosen.is_some()));
        assert_eq!(Layers::from_text(&text).unwrap(), layers);
    }

    // With an own core and a variable layer as well.
    let mut both = four();
    both[3] = both[3].clone().with_wraps(true);
    let both = Layers::new(both).unwrap().with_core(1, 2).unwrap().with_variable(Some(1)).unwrap();
    let text = both.to_text().unwrap();
    assert!(text.starts_with(r#"{"version":4,"core":[1,2],"layers":"#), "{text}");
    assert!(text.contains(r#""variable":true,"structural":true"#), "{text}");
    assert_eq!(Layers::from_text(&text).unwrap(), both);
}

#[test]
fn a_version_4_text_out_of_its_one_spelling_is_refused() {
    let mut wrapping = four();
    wrapping[0] = wrapping[0].clone().with_wraps(true);
    let good = Layers::new(wrapping).unwrap().to_text().unwrap();
    for bad in [
        // Flags no different from an older version's: that version is the one spelling.
        good.replace(r#","wraps":true"#, ""),
        // A flag written off.
        good.replace(r#""concrete-regular"}"#, r#""concrete-regular","wraps":false}"#),
        // Two structural layers.
        good.replacen(r#""concrete-regular"},"#, r#""concrete-regular","structural":true},"#, 1),
        // Its core when it is the structural one.
        good.replace(r#"{"version":4,"#, r#"{"version":4,"core":[1,3],"#),
        // A core layer that wraps.
        good.replace(r#""structural":true"#, r#""wraps":true,"structural":true"#),
    ] {
        assert!(Layers::from_text(&bad).is_err(), "{bad}");
    }
    // Flags in an older version are refused.
    assert!(Layers::from_text(&format!(r#"{{"version":1,"layers":[{}]}}"#, FOUR.replacen(r#""screed-cement"}"#, r#""screed-cement","wraps":true}"#, 1))).is_err());
}

/// The version 4 example in FORMAT.md is what this crate writes, and reads back the same.
#[test]
fn the_format_example_of_version_4_is_what_the_crate_writes() {
    let mut layers = common::slab().layers().to_vec();
    layers[0] = layers[0].clone().with_wraps(true);
    let wrapping = Layers::new(layers).unwrap();
    let text = wrapping.to_text().unwrap();
    assert_eq!(
        text,
        r#"{"version":4,"layers":[{"function":"finish","thickness":"length:q0:320000","material":"screed-cement","wraps":true},{"function":"structure","thickness":"length:q0:960000","material":"concrete-regular","structural":true}]}"#
    );
    assert!(include_str!("../FORMAT.md").contains(&text));
    assert_eq!(Layers::from_text(&text).unwrap(), wrapping);
}
