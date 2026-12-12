//! What makes a wall type's layers and core valid: every refusal of `Assembly::new`, the zones,
//! wrapping, and the join rule from each function's priority.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use std::cmp::Ordering;

use common::{finish, layer, membrane, mm, structure, three};
use construct_materials::MaterialId;
use construct_params::Length;
use construct_walls::{
    Assembly, Extends, Function, Join, Layer, MOST_TOTAL, Side, WallError, Zone, join,
};

/// The three zones, the core test and the total of a valid type.
#[test]
fn zones_core_and_total() {
    let wall = three();
    assert_eq!(wall.layers().len(), 3);
    assert_eq!(wall.boundary(Side::Exterior), 1);
    assert_eq!(wall.boundary(Side::Interior), 2);
    assert_eq!(wall.zone(0), Some(Zone::ExteriorShell));
    assert_eq!(wall.zone(1), Some(Zone::Core));
    assert_eq!(wall.zone(2), Some(Zone::InteriorShell));
    assert_eq!(wall.zone(3), None);
    assert!(!wall.in_core(0) && wall.in_core(1) && !wall.in_core(2) && !wall.in_core(3));
    assert_eq!(wall.total(), mm(60));
    assert_eq!(wall.layer(1), Some(&structure(20)));
    assert_eq!(wall.layer(3), None);
}

/// A wall that is all core has no shells.
#[test]
fn all_core() {
    let wall = Assembly::new(vec![structure(100), structure(50)], 0, 2).unwrap();
    assert!(wall.in_core(0) && wall.in_core(1));
    assert_eq!(wall.total(), mm(150));
}

#[test]
fn refuses_no_layers() {
    assert_eq!(Assembly::new(vec![], 0, 0), Err(WallError::NoLayers));
}

/// Only a membrane may be 0 thick, and it always is; the refusal names the first layer that breaks
/// it.
#[test]
fn refuses_zero_thickness_but_a_membrane() {
    for function in [
        Function::Structure,
        Function::Substrate,
        Function::Thermal,
        Function::Finish,
    ] {
        let layers = vec![finish(10), structure(20), layer(function, 0, "x", false)];
        assert_eq!(
            Assembly::new(layers, 1, 2),
            Err(WallError::ZeroThickness { layer: 2 })
        );
    }
    let wall = Assembly::new(vec![membrane(0), structure(20)], 1, 2).unwrap();
    assert_eq!(wall.total(), mm(20));
    // A membrane is always 0 thick, as the other program refuses one with a thickness.
    assert_eq!(
        Assembly::new(vec![membrane(1), structure(20)], 1, 2),
        Err(WallError::MembraneThick { layer: 0 })
    );
}

#[test]
fn refuses_negative_thickness() {
    assert_eq!(
        Assembly::new(vec![structure(20), membrane(-1)], 0, 1),
        Err(WallError::NegativeThickness { layer: 1 })
    );
}

/// The total may be 10 m and no more; the refusal names the layer that passes it.
#[test]
fn refuses_more_than_ten_metres() {
    assert_eq!(MOST_TOTAL, mm(10_000));
    let wall = Assembly::new(vec![structure(6_000), finish(4_000)], 0, 1).unwrap();
    assert_eq!(wall.total(), MOST_TOTAL);
    assert_eq!(
        Assembly::new(vec![structure(6_000), finish(4_001)], 0, 1),
        Err(WallError::TooThick { layer: 1 })
    );
    let huge = |function| {
        Layer::new(
            function,
            Length::from_steps(i64::MAX),
            MaterialId::parse("huge").unwrap(),
            false,
        )
    };
    assert_eq!(
        Assembly::new(
            vec![huge(Function::Structure), huge(Function::Finish)],
            0,
            1
        ),
        Err(WallError::TooThick { layer: 0 })
    );
}

#[test]
fn refuses_a_boundary_past_the_last_layer() {
    let layers = || vec![finish(10), structure(20), finish(30)];
    assert_eq!(
        Assembly::new(layers(), 4, 4),
        Err(WallError::BoundaryOutOfRange {
            side: Side::Exterior,
            at: 4,
            layers: 3
        })
    );
    assert_eq!(
        Assembly::new(layers(), 1, 4),
        Err(WallError::BoundaryOutOfRange {
            side: Side::Interior,
            at: 4,
            layers: 3
        })
    );
}

#[test]
fn refuses_an_empty_core() {
    let layers = || vec![finish(10), structure(20), finish(30)];
    for (exterior, interior) in [(1, 1), (2, 1), (3, 3), (0, 0)] {
        assert_eq!(
            Assembly::new(layers(), exterior, interior),
            Err(WallError::EmptyCore { exterior, interior })
        );
    }
}

/// A core of membranes alone has no thickness.
#[test]
fn refuses_a_core_without_thickness() {
    let layers = vec![finish(10), membrane(0), membrane(0), structure(20)];
    assert_eq!(
        Assembly::new(layers, 1, 3),
        Err(WallError::CoreWithoutThickness { first: 1, last: 2 })
    );
}

/// A shell layer may wrap; a core layer may not, and the refusal names it.
#[test]
fn only_a_shell_layer_wraps() {
    let wrapping = |function, thickness| layer(function, thickness, "x", true);
    let wall = Assembly::new(
        vec![
            wrapping(Function::Finish, 10),
            structure(20),
            wrapping(Function::Membrane, 0),
            wrapping(Function::Finish, 10),
        ],
        1,
        2,
    )
    .unwrap();
    assert_eq!(wall.wrapping(), vec![0, 2, 3]);
    assert_eq!(
        Assembly::new(
            vec![finish(10), structure(20), wrapping(Function::Structure, 20)],
            1,
            3
        ),
        Err(WallError::CoreLayerWraps { layer: 2 })
    );
}

/// The refusals are checked in a fixed order, so one input always gives the same refusal.
#[test]
fn first_broken_rule_is_refused() {
    let layers = vec![finish(0), layer(Function::Structure, 20, "x", true)];
    assert_eq!(
        Assembly::new(layers, 5, 1),
        Err(WallError::ZeroThickness { layer: 0 })
    );
    // A membrane with a thickness, as the other program refuses it.
    let thick = vec![
        finish(20),
        layer(Function::Membrane, 5, "w", false),
        layer(Function::Structure, 200, "x", false),
    ];
    assert_eq!(
        Assembly::new(thick, 2, 3),
        Err(WallError::MembraneThick { layer: 1 })
    );
    assert_eq!(
        WallError::MembraneThick { layer: 1 }.to_string(),
        "layer 1 is a membrane, which is always 0 thick"
    );
}

/// The messages name the layer.
#[test]
fn messages_name_the_layer() {
    assert_eq!(
        WallError::ZeroThickness { layer: 2 }.to_string(),
        "layer 2 is 0 thick; only a membrane may be 0"
    );
    assert_eq!(
        WallError::CoreLayerWraps { layer: 1 }.to_string(),
        "layer 1 is in the core and so cannot wrap; only a shell layer wraps"
    );
}

/// The other program's order: structure 1, substrate 2, thermal or air 3, finish 1 4, finish 2 5,
/// membrane none.
#[test]
fn priorities_pinned() {
    let priorities: Vec<Option<u8>> = Function::ALL.iter().map(|f| f.priority()).collect();
    assert_eq!(
        priorities,
        vec![Some(1), Some(2), Some(3), Some(4), Some(5), None]
    );
    assert!(Function::Membrane.may_be_zero());
    assert!(!Function::Finish.may_be_zero());
}

/// The stronger priority cuts the weaker, whichever wall is first; a membrane never cuts.
#[test]
fn join_stronger_cuts_weaker() {
    for (a, first) in Function::ALL.iter().enumerate() {
        for (b, second) in Function::ALL.iter().enumerate() {
            let x = layer(*first, 10, "one", false);
            let y = layer(*second, 10, "two", false);
            let expected = match a.cmp(&b) {
                Ordering::Less => Join::FirstCuts,
                Ordering::Greater => Join::SecondCuts,
                Ordering::Equal => Join::Meet {
                    drawn_as_one: false,
                },
            };
            assert_eq!(join(&x, &y), expected, "{first:?} against {second:?}");
        }
    }
}

/// A tie meets on the join line; of one material it is drawn as one.
#[test]
fn join_tie_rule() {
    let a = layer(Function::Finish, 13, "board", false);
    let b = layer(Function::Finish, 10, "board", true);
    let c = layer(Function::Finish, 13, "paint", false);
    assert_eq!(join(&a, &b), Join::Meet { drawn_as_one: true });
    assert_eq!(
        join(&a, &c),
        Join::Meet {
            drawn_as_one: false
        }
    );
    let wrap = layer(Function::Membrane, 0, "wrap", true);
    assert_eq!(join(&wrap, &wrap), Join::Meet { drawn_as_one: true });
    assert_eq!(join(&wrap, &a), Join::SecondCuts);
}

/// Going out from the core the priority numbers must not fall; membranes are passed over. Each
/// case is one the other program's own check was asked (2027, 11 Dec 2026): `[...]` is the core.
#[test]
fn shell_order_as_the_other_program() {
    use Function::{Finish, Finish2, Membrane, Structure, Substrate, Thermal};
    let made = |functions: &[Function], exterior: usize, interior: usize| {
        let layers = functions
            .iter()
            .map(|f| layer(*f, if *f == Membrane { 0 } else { 10 }, "m", false))
            .collect();
        Assembly::new(layers, exterior, interior).map(|_| ())
    };
    // Exterior shell, read from the outside in.
    assert_eq!(made(&[Finish, Substrate, Structure], 2, 3), Ok(()));
    assert_eq!(made(&[Finish2, Finish, Structure], 2, 3), Ok(()));
    assert_eq!(
        made(&[Finish, Membrane, Substrate, Structure], 3, 4),
        Ok(())
    );
    assert_eq!(made(&[Membrane, Finish, Structure], 2, 3), Ok(()));
    assert_eq!(
        made(&[Substrate, Finish, Structure], 2, 3),
        Err(WallError::ShellOrder { layer: 0, inner: 1 })
    );
    assert_eq!(
        made(&[Finish, Finish2, Structure], 2, 3),
        Err(WallError::ShellOrder { layer: 0, inner: 1 })
    );
    assert_eq!(
        made(&[Structure, Finish, Structure], 2, 3),
        Err(WallError::ShellOrder { layer: 0, inner: 1 })
    );
    assert_eq!(
        made(&[Substrate, Membrane, Finish, Structure], 3, 4),
        Err(WallError::ShellOrder { layer: 0, inner: 2 })
    );
    // Interior shell, read from the core out.
    assert_eq!(made(&[Structure, Substrate, Finish], 0, 1), Ok(()));
    assert_eq!(made(&[Structure, Thermal, Finish], 0, 1), Ok(()));
    assert_eq!(
        made(&[Structure, Finish, Substrate], 0, 1),
        Err(WallError::ShellOrder { layer: 2, inner: 1 })
    );
    // One each side, and equal numbers side by side.
    assert_eq!(made(&[Finish, Structure, Finish], 1, 2), Ok(()));
    assert_eq!(made(&[Finish, Finish, Structure], 2, 3), Ok(()));
    // The core itself has no order.
    assert_eq!(made(&[Finish, Structure, Substrate], 0, 3), Ok(()));
}

/// The structural material: at most one layer, a core layer. The variable layer: at most one, never
/// 0 thick, of any function.
#[test]
fn structural_and_variable_layers() {
    let finish = || layer(Function::Finish, 10, "f", false);
    let structure = || layer(Function::Structure, 100, "s", false);
    let ok = Assembly::new(vec![finish(), structure().with_structural(true)], 1, 2).unwrap();
    assert!(ok.layers()[1].structural);
    assert_eq!(
        Assembly::new(vec![finish().with_structural(true), structure()], 1, 2),
        Err(WallError::StructuralInShell { layer: 0 })
    );
    assert_eq!(
        Assembly::new(
            vec![
                structure().with_structural(true),
                structure().with_structural(true)
            ],
            0,
            2
        ),
        Err(WallError::TwoStructural {
            first: 0,
            second: 1
        })
    );
    // Any core layer may give it, whatever its function.
    assert!(Assembly::new(vec![finish().with_structural(true), structure()], 0, 2).is_ok());
    assert!(Assembly::new(vec![finish().with_variable(true), structure()], 1, 2).is_ok());
    assert_eq!(
        Assembly::new(
            vec![
                finish().with_variable(true),
                structure().with_variable(true)
            ],
            1,
            2
        ),
        Err(WallError::TwoVariable {
            first: 0,
            second: 1
        })
    );
    let membrane = layer(Function::Membrane, 0, "w", false).with_variable(true);
    assert_eq!(
        Assembly::new(vec![membrane, structure()], 1, 2),
        Err(WallError::VariableZero { layer: 0 })
    );
    assert_eq!(
        WallError::ShellOrder { layer: 0, inner: 1 }.to_string(),
        "layer 0 is outside layer 1 but has a higher priority (a lower number): going out from \
         the core the numbers must not fall"
    );
    assert_eq!(
        WallError::StructuralInShell { layer: 0 }.to_string(),
        "layer 0 is outside the core and so cannot give the structural material"
    );
}

/// Finish 2 and the two flags are stored, and a record from before them reads and writes back the
/// same bytes.
#[test]
fn new_parts_stored_and_old_records_unchanged() {
    let made = Assembly::new(
        vec![
            layer(Function::Finish2, 5, "paint", false),
            layer(Function::Finish, 10, "f", false).with_variable(true),
            layer(Function::Structure, 100, "s", false).with_structural(true),
        ],
        2,
        3,
    )
    .unwrap();
    let text = made.to_text().unwrap();
    assert!(text.contains(r#""function":"finish_2""#), "{text}");
    assert!(
        text.contains(r#""variable":true"#) && text.contains(r#""structural":true"#),
        "{text}"
    );
    assert_eq!(Assembly::from_text(&text).unwrap(), made);
    let old = Assembly::new(
        vec![
            layer(Function::Finish, 10, "f", false),
            layer(Function::Structure, 100, "s", false),
        ],
        1,
        2,
    )
    .unwrap();
    let old_text = old.to_text().unwrap();
    assert!(
        !old_text.contains("structural") && !old_text.contains("variable"),
        "{old_text}"
    );
    assert!(old_text.contains(r#""function":"finish""#), "{old_text}");
    assert_eq!(Assembly::from_text(&old_text).unwrap(), old);
}

/// A layer extending past its wall's top or base, as the other program's 2027 unlocks a region's
/// edge (read 12 Dec 2026): any layer with a thickness, core or shell, at its top, its bottom or
/// both; a membrane has none to unlock, and a layer made a membrane loses it. It is stored only
/// where it extends, so a record from before it reads the same bytes.
#[test]
fn a_layer_extends_past_the_top_or_the_base() {
    let finish = || layer(Function::Finish, 10, "f", false);
    let structure = || layer(Function::Structure, 100, "s", false);
    assert_eq!(Extends::of(false, false), Extends::None);
    assert_eq!(Extends::of(true, false), Extends::Top);
    assert_eq!(Extends::of(false, true), Extends::Bottom);
    assert_eq!(Extends::of(true, true), Extends::Both);
    for extends in [Extends::None, Extends::Top, Extends::Bottom, Extends::Both] {
        assert_eq!(Extends::from_key(extends.key()), Some(extends));
        assert_eq!(Extends::of(extends.top(), extends.bottom()), extends);
    }
    assert_eq!(Extends::from_key("up"), None);
    assert!(Extends::None.is_none() && !Extends::Top.is_none());
    let made = Assembly::new(
        vec![
            finish().with_extends(Extends::Top),
            structure().with_extends(Extends::Both),
            finish().with_extends(Extends::Bottom),
        ],
        1,
        2,
    )
    .unwrap();
    let text = made.to_text().unwrap();
    assert!(
        text.contains(r#""wraps":false,"extends":"top"}"#)
            && text.contains(r#""extends":"both""#)
            && text.contains(r#""extends":"bottom""#),
        "{text}"
    );
    assert_eq!(Assembly::from_text(&text).unwrap(), made);
    let plain = Assembly::new(vec![finish(), structure(), finish()], 1, 2).unwrap();
    assert!(!plain.to_text().unwrap().contains("extends"));
    assert!(
        Assembly::from_text(&text.replace(r#""extends":"top""#, r#""extends":"none""#)).is_err(),
        "none is never written, so it is not read"
    );
    let membrane = layer(Function::Membrane, 0, "w", false).with_extends(Extends::Top);
    assert_eq!(
        Assembly::new(vec![membrane, structure()], 1, 2),
        Err(WallError::ExtendsZero { layer: 0 })
    );
    assert_eq!(
        WallError::ExtendsZero { layer: 0 }.to_string(),
        "layer 0 is 0 thick and so has no region to extend past the wall's top or base"
    );
    let made_a_membrane = finish()
        .with_extends(Extends::Both)
        .with_function(Function::Membrane);
    assert_eq!(made_a_membrane.extends, Extends::None);
    assert_eq!(
        finish()
            .with_extends(Extends::Top)
            .with_function(Function::Substrate)
            .extends,
        Extends::Top
    );
}

/// Each layer's own priority, as the other program's 2027 layers have it (read 11 Dec 2026): its
/// function's to start; a new function keeps it, but a membrane has none and a layer that was one
/// takes its new function's; 1 to 5 only; the shell order and the join rule read it.
#[test]
fn a_layers_own_priority() {
    use Function::{Finish, Finish2, Membrane, Structure, Substrate};
    let finish = layer(Finish, 10, "f", false);
    assert_eq!(finish.priority, Some(4));
    assert_eq!(
        finish
            .clone()
            .with_priority(Some(2))
            .with_function(Finish2)
            .priority,
        Some(2)
    );
    assert_eq!(finish.clone().with_function(Membrane).priority, None);
    assert_eq!(
        layer(Membrane, 0, "w", false)
            .with_function(Substrate)
            .priority,
        Some(2)
    );
    // A substrate set to priority 1 may lie outside a structure layer; at its own 2 it may not.
    let outer = layer(Structure, 10, "s", false);
    let substrate = layer(Substrate, 10, "b", false);
    let core = layer(Structure, 100, "c", false);
    assert_eq!(
        Assembly::new(vec![outer.clone(), substrate.clone(), core.clone()], 2, 3),
        Err(WallError::ShellOrder { layer: 0, inner: 1 })
    );
    let lifted = substrate.clone().with_priority(Some(1));
    let made = Assembly::new(vec![outer.clone(), lifted.clone(), core.clone()], 2, 3).unwrap();
    // Stored only where it is not the function's, and read back the same.
    let text = made.to_text().unwrap();
    assert_eq!(text.matches(r#""priority":1"#).count(), 1, "{text}");
    assert_eq!(Assembly::from_text(&text).unwrap(), made);
    for bad in [Some(0), Some(6), None] {
        assert_eq!(
            Assembly::new(
                vec![substrate.clone().with_priority(bad), core.clone()],
                1,
                2
            ),
            Err(WallError::BadPriority {
                layer: 0,
                priority: bad
            })
        );
    }
    assert_eq!(
        Assembly::new(
            vec![
                layer(Membrane, 0, "w", false).with_priority(Some(3)),
                core.clone()
            ],
            1,
            2
        ),
        Err(WallError::BadPriority {
            layer: 0,
            priority: Some(3)
        })
    );
    // The join rule reads the layer's priority: a finish set to 1 cuts a structure set to 2.
    let strong_finish = layer(Finish, 10, "f", false).with_priority(Some(1));
    let weak_structure = layer(Structure, 10, "s", false).with_priority(Some(2));
    assert_eq!(
        construct_walls::join(&strong_finish, &weak_structure),
        construct_walls::Join::FirstCuts
    );
}
