//! A floor type's core (piece A250), as the other program's Core Boundary rows place it: from its
//! first structure layer to its last unless the type says otherwise, as every default floor,
//! ceiling and roof type of that program has it (read 12 Dec 2026 in its 2027 metric template);
//! moved by the type, checked, and stored only when it is not that one.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{layer, mm, slab};
use construct_slabs::{CORE_VERSION, Function, Layers, SlabError, default_floors};

/// Finish, membrane, structure, substrate, structure, finish 2: 10, 0, 100, 20, 150, 12.
fn stack() -> Layers {
    Layers::new(vec![
        layer(Function::Finish, 10, "screed-cement"),
        layer(Function::Membrane, 0, "membrane-polyethylene"),
        layer(Function::Structure, 100, "concrete-regular"),
        layer(Function::Substrate, 20, "concrete-regular"),
        layer(Function::Structure, 150, "concrete-regular"),
        layer(Function::Finish2, 12, "plaster-gypsum"),
    ])
    .unwrap()
}

/// Unless a type says otherwise its core runs from its first structure layer to its last, the
/// layers between them inside it; the whole stack with no structure layer. The default floors.
#[test]
fn the_core_is_the_structure_unless_a_type_says_otherwise() {
    assert_eq!(stack().core(), [2, 5]);
    assert!(stack().core_is_structural());
    assert_eq!(stack().core_depths(), [mm(10), mm(280)]);
    assert_eq!(slab().core(), [1, 2]);
    let lining = Layers::new(vec![
        layer(Function::Finish, 13, "plaster-gypsum"),
        layer(Function::Thermal, 90, "insulation-glass-wool"),
    ])
    .unwrap();
    assert_eq!(lining.core(), [0, 2]);
    let cores: Vec<[usize; 2]> = default_floors()
        .unwrap()
        .iter()
        .map(|floor| floor.layers.core())
        .collect();
    assert_eq!(cores, [[0, 1], [1, 2], [1, 2]]);
}

/// A type moves its core's boundaries; each is checked: past the last layer, a core with no
/// layer, and a core with no thickness are refused, in that order.
#[test]
fn a_type_moves_its_core() {
    let moved = stack().with_core(0, 6).unwrap();
    assert_eq!(moved.core(), [0, 6]);
    assert!(!moved.core_is_structural());
    assert_eq!(moved.core_depths(), [mm(0), mm(292)]);
    assert_eq!(
        stack().with_core(3, 4).unwrap().core_depths(),
        [mm(110), mm(130)]
    );
    assert_eq!(
        stack().with_core(2, 7),
        Err(SlabError::CoreBoundary { at: 7, layers: 6 })
    );
    assert_eq!(
        stack().with_core(7, 7),
        Err(SlabError::CoreBoundary { at: 7, layers: 6 })
    );
    assert_eq!(
        stack().with_core(3, 3),
        Err(SlabError::EmptyCore { top: 3, bottom: 3 })
    );
    assert_eq!(
        stack().with_core(4, 2),
        Err(SlabError::EmptyCore { top: 4, bottom: 2 })
    );
    assert_eq!(
        stack().with_core(1, 2),
        Err(SlabError::CoreWithoutThickness { first: 1, last: 1 })
    );
    assert_eq!(
        SlabError::EmptyCore { top: 3, bottom: 3 }.to_string(),
        "the core's top boundary (3) is not above its bottom boundary (3), so the core holds no layer"
    );
    assert_eq!(
        SlabError::CoreBoundary { at: 7, layers: 6 }.to_string(),
        "a core boundary below layer 7 lies past the last of the 6 layers"
    );
    assert_eq!(
        SlabError::CoreWithoutThickness { first: 1, last: 1 }.to_string(),
        "every core layer, 1 to 1, is 0 thick: the core needs a thickness"
    );
}

/// A structural core is written as before, byte for byte; a moved one as version 3 with its two
/// boundaries after the version, with a variable layer or none. A core in an older version, none
/// in version 3, or the structural core spelt as version 3 is refused.
#[test]
fn a_moved_core_is_stored_as_version_3() {
    let plain = slab().to_text().unwrap();
    assert!(plain.starts_with(r#"{"version":1,"layers":["#), "{plain}");
    let moved = slab().with_core(0, 2).unwrap();
    let text = moved.to_text().unwrap();
    assert_eq!(CORE_VERSION, 3);
    assert_eq!(
        text,
        plain.replace(r#"{"version":1,"#, r#"{"version":3,"core":[0,2],"#)
    );
    assert_eq!(Layers::from_text(&text).unwrap(), moved);
    let variable = slab()
        .with_variable(Some(0))
        .unwrap()
        .with_core(0, 2)
        .unwrap();
    let both = variable.to_text().unwrap();
    assert!(
        both.contains(r#""variable":true"#) && both.starts_with(r#"{"version":3,"core":[0,2],"#)
    );
    assert_eq!(Layers::from_text(&both).unwrap(), variable);
    for bad in [
        text.replace(r#""version":3"#, r#""version":1"#),
        text.replace(r#""version":3"#, r#""version":2"#),
        text.replace(r#""core":[0,2],"#, ""),
        text.replace(r#""core":[0,2]"#, r#""core":[1,2]"#),
        text.replace(r#""core":[0,2]"#, r#""core":[0, 2]"#),
        text.replace(r#""screed-cement"}"#, r#""screed-cement","variable":true}"#)
            .replace(
                r#""concrete-regular"}"#,
                r#""concrete-regular","variable":true}"#,
            ),
    ] {
        assert!(
            matches!(Layers::from_text(&bad), Err(SlabError::Malformed(_))),
            "{bad}"
        );
    }
    assert_eq!(
        Layers::from_text(&text.replace(r#""core":[0,2]"#, r#""core":[2,2]"#)),
        Err(SlabError::EmptyCore { top: 2, bottom: 2 })
    );
}

/// The four elevations: from a top face at 3000 down through the stack and its core, in the
/// other program's names and order; a sloped or shape-edited floor's without values.
#[test]
fn the_four_elevations() {
    use construct_params::Value;
    let rows = construct_slabs::elevations_read_only(&stack(), Some(mm(3000))).unwrap();
    let read: Vec<(&str, Option<Value>)> = rows
        .iter()
        .map(|(def, value)| (def.name(), value.clone()))
        .collect();
    assert_eq!(
        read,
        [
            ("Elevation at Top", Some(Value::Length(mm(3000)))),
            ("Elevation at Bottom", Some(Value::Length(mm(2708)))),
            ("Elevation at Top Core", Some(Value::Length(mm(2990)))),
            ("Elevation at Bottom Core", Some(Value::Length(mm(2720)))),
        ]
    );
    let empty = construct_slabs::elevations_read_only(&stack(), None).unwrap();
    assert_eq!(empty.len(), 4);
    assert!(empty.iter().all(|(_, value)| value.is_none()));
}
