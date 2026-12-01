//! A material's fills against the project's fill patterns: every default cut fill is a drafting
//! pattern of the standard set, a surface names a model pattern, and the wrong kind or an unknown
//! name is a refusal as a value.
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

use construct_materials::{
    Class, Drawing, Graphics, MaterialError, MaterialId, Materials, Measure, NewMaterial, Physical,
    RefName,
};
use construct_styles::{
    Colour, FillBody, FillLength, FillPatternTable, LineFamily, ModelLength, patterns::SOLID,
};

fn graphics(fill: Option<&str>) -> Graphics {
    Graphics {
        colour: Colour(10, 20, 30),
        pattern: SOLID,
        fill: fill.map(|name| RefName::new(name).unwrap()),
    }
}

fn material(surface: Option<&str>, cut: Option<&str>) -> NewMaterial {
    NewMaterial {
        name: "Test brick".to_owned(),
        class: Class::Masonry,
        drawing: Drawing {
            surface: graphics(surface),
            cut: graphics(cut),
        },
        physical: Physical {
            density_g_per_m3: Measure {
                value: 1_800_000,
                source: None,
            },
            conductivity_mw_per_m_k: None,
            specific_heat_j_per_kg_k: None,
        },
        look: None,
    }
}

#[test]
fn every_default_material_fill_resolves_to_a_pattern_of_the_right_kind() {
    let fills = FillPatternTable::default_metric();
    let library = Materials::default_metric();
    assert_eq!(library.check_fills(&fills), []);
    // The defaults name drafting patterns for their cuts and no surface pattern; at least these.
    let cut_names: Vec<&str> = library
        .materials()
        .iter()
        .filter_map(|m| m.drawing.cut.fill.as_ref().map(RefName::as_str))
        .collect();
    for name in [
        "concrete",
        "steel",
        "timber",
        "insulation",
        "earth",
        "glass",
    ] {
        assert!(cut_names.contains(&name), "{name}");
    }
    assert!(
        library
            .materials()
            .iter()
            .all(|m| m.drawing.surface.fill.is_none())
    );
}

#[test]
fn a_cut_takes_a_drafting_pattern_and_a_surface_a_model_one() {
    let fills = FillPatternTable::default_metric();
    let (library, id) = Materials::default_metric()
        .with_material(
            MaterialId::parse("user-brick").unwrap(),
            material(Some("brick running"), Some("solid")),
        )
        .unwrap();
    assert_eq!(library.check_fills(&fills), []);
    let brick = library.get(&id).unwrap();
    assert_eq!(brick.drawing.check_fills(&fills), Ok(()));

    // The kinds the wrong way round.
    let mut drawing = brick.drawing.clone();
    drawing.cut.fill = Some(RefName::new("brick running").unwrap());
    assert_eq!(
        drawing.check_fills(&fills),
        Err(MaterialError::WrongFillKind {
            role: "cut",
            name: "brick running".to_owned(),
            wanted: "drafting"
        })
    );
    let mut drawing = brick.drawing.clone();
    drawing.surface.fill = Some(RefName::new("concrete").unwrap());
    assert_eq!(
        drawing.check_fills(&fills),
        Err(MaterialError::WrongFillKind {
            role: "surface",
            name: "concrete".to_owned(),
            wanted: "model"
        })
    );
    // A name the table does not have.
    let mut drawing = brick.drawing.clone();
    drawing.cut.fill = Some(RefName::new("tartan").unwrap());
    let refusal = drawing.check_fills(&fills).unwrap_err();
    assert_eq!(
        refusal,
        MaterialError::UnknownFill {
            role: "cut",
            name: "tartan".to_owned()
        }
    );
    assert!(refusal.to_string().contains("tartan"));
}

#[test]
fn a_library_says_which_of_its_materials_name_no_pattern() {
    let fills = FillPatternTable::default_metric();
    let (library, id) = Materials::default_metric()
        .with_material(
            MaterialId::parse("user-odd").unwrap(),
            material(Some("no such surface"), Some("concrete")),
        )
        .unwrap();
    let found = library.check_fills(&fills);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, id);
    // A pattern of the project's own is found too, and the library itself did not change.
    let length = |units| ModelLength::from_units(units).unwrap();
    let own = fills
        .with_pattern(
            "no such surface",
            1,
            FillBody::Model(vec![LineFamily {
                direction: [1, 0],
                origin: [length(0); 2],
                shift: length(0),
                offset: length(640_000),
                marks: Vec::new(),
            }]),
        )
        .unwrap()
        .0;
    assert_eq!(library.check_fills(&own), []);
}
