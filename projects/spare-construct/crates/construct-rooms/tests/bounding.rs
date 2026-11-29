//! Room bounding (job 6.3b): what the tools declare, the order an element reads its setting in (its
//! own, its type's, its category's), and the one spelling of an element's own choice.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_categories::{COLUMNS, CURTAIN_WALLS, FLOORS, ROOMS, WALLS};
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use construct_rooms::{
    BOUNDING_KEY, Bounding, Bounds, RoomError, Setting, Source, own_of, with_own,
};
use kit_core::Id;
use std::collections::BTreeMap;

const WALL_TOOL: &[Bounding] = &[Bounding {
    category: WALLS,
    default: true,
}];
const COLUMN_TOOL: &[Bounding] = &[Bounding {
    category: COLUMNS,
    default: false,
}];
const CURTAIN_TOOL: &[Bounding] = &[
    Bounding {
        category: CURTAIN_WALLS,
        default: true,
    },
    Bounding {
        category: FLOORS,
        default: true,
    },
];
const DECLARED: &[(&str, &[Bounding])] = &[
    ("wall", WALL_TOOL),
    ("column", COLUMN_TOOL),
    ("curtain-wall", CURTAIN_TOOL),
];
const TWICE: &[(&str, &[Bounding])] = &[
    ("wall", WALL_TOOL),
    ("column", COLUMN_TOOL),
    ("other", WALL_TOOL),
];

fn record() -> Element {
    Element {
        id: Id::parse("w-1").unwrap(),
        document: Id::parse("doc").unwrap(),
        kind: "wall".to_owned(),
        name: String::new(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: Recipe::construct("wall.layered", BTreeMap::new()),
        props: BTreeMap::new(),
        references: Vec::new(),
    }
}

#[test]
fn each_category_reads_the_default_its_tool_declares() {
    let bounds = Bounds::new(DECLARED);
    assert_eq!(bounds.default_of(WALLS), Some(true));
    assert_eq!(bounds.default_of(COLUMNS), Some(false));
    assert_eq!(bounds.default_of(CURTAIN_WALLS), Some(true));
    assert_eq!(bounds.default_of(FLOORS), Some(true));
    assert_eq!(bounds.default_of(ROOMS), None);
    assert!(bounds.declares(COLUMNS) && !bounds.declares(ROOMS));
    let tools: Vec<&str> = bounds.declared().map(|(tool, _)| tool).collect();
    assert_eq!(tools, ["wall", "column", "curtain-wall", "curtain-wall"]);
    assert_eq!(bounds.twice(), None);
    assert_eq!(Bounds::new(TWICE).twice(), Some((WALLS, "wall", "other")));
    assert_eq!(Bounds::NONE.default_of(WALLS), None);
    assert_eq!(Bounds::default(), Bounds::NONE);
}

#[test]
fn an_element_reads_its_own_then_its_types_then_its_categorys() {
    let bounds = Bounds::new(DECLARED);
    let setting = |own, of_type| bounds.setting(Some(COLUMNS), own, of_type);
    assert_eq!(
        setting(None, None),
        Some(Setting {
            bounds: false,
            from: Source::Category
        })
    );
    assert_eq!(
        setting(None, Some(true)),
        Some(Setting {
            bounds: true,
            from: Source::Type
        })
    );
    assert_eq!(
        setting(Some(false), Some(true)),
        Some(Setting {
            bounds: false,
            from: Source::Element
        })
    );
    assert_eq!(
        setting(Some(true), None),
        Some(Setting {
            bounds: true,
            from: Source::Element
        })
    );
    assert!(bounds.bounds(Some(WALLS), None, None));
    assert!(!bounds.bounds(Some(WALLS), Some(false), None));
    assert!(!bounds.bounds(Some(WALLS), None, Some(false)));
    // A category no tool declares bounds nothing, whatever its record says, and has no choice.
    assert_eq!(bounds.setting(Some(ROOMS), Some(true), None), None);
    assert!(!bounds.bounds(Some(ROOMS), Some(true), Some(true)));
    assert_eq!(bounds.setting(None, Some(true), None), None);
    assert_eq!(
        [Source::Element, Source::Type, Source::Category].map(Source::word),
        ["element", "type", "category"]
    );
}

#[test]
fn an_elements_own_choice_is_yes_or_no_and_taken_out_when_cleared() {
    let plain = record();
    assert_eq!(own_of(&plain).unwrap(), None);
    let off = with_own(&plain, Some(false));
    assert_eq!(off.props.get(BOUNDING_KEY).map(String::as_str), Some("no"));
    assert_eq!(BOUNDING_KEY, "@room_bounding");
    assert_eq!(own_of(&off).unwrap(), Some(false));
    let on = with_own(&off, Some(true));
    assert_eq!(on.props.get(BOUNDING_KEY).map(String::as_str), Some("yes"));
    assert_eq!(own_of(&on).unwrap(), Some(true));
    assert_eq!(with_own(&on, None), plain);
    for bad in ["Yes", "true", "", "off"] {
        let mut odd = plain.clone();
        odd.props.insert(BOUNDING_KEY.to_owned(), bad.to_owned());
        assert!(
            matches!(own_of(&odd), Err(RoomError::Malformed(_))),
            "{bad:?}"
        );
    }
}
