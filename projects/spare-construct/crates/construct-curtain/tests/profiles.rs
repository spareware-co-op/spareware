//! Mullions made from the document's profiles (job 14.1c, piece A126): how a type names one and
//! is written, how a profile is read in as its box, where a corner profile may stand, the outline
//! each mullion carries to its builders (a corner one mirrored at the wall's start), and what is
//! refused.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{all, every, material, mm, mullion, spec, wall};
use construct_categories::CategoryTable;
use construct_curtain::{
    Crossing, CurtainError, CurtainSpec, Direction, Edits, Face, FaceFrame, Filled, MullionSection,
    Mullions, Part, Profile, SPEC_ARG, Slot, Solid, curtain_recipe, filled, lay, new_curtain_type,
    new_glazing_type, profiles_named, spec_in,
};
use construct_model::geometry::Recipe;
use construct_params::Value;
use construct_profiles::{Profile as Section, ProfileError, Shape, with_profiles};
use kit_core::Id;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// A mullion made from the document's profile `name`, centred on the wall's line.
fn made_from(name: &str) -> Profile {
    Profile::made_from(id(name), mm(0), material("timber-douglas-fir")).unwrap()
}

/// A tee 60 mm wide and 120 mm deep.
fn tee() -> Section {
    let sizes = [
        ("width", mm(60)),
        ("depth", mm(120)),
        ("flange", mm(10)),
        ("web", mm(8)),
    ];
    Section::new(Shape::of_lengths("tee", &sizes).unwrap()).unwrap()
}

/// A corner angle 100 mm each way.
fn corner() -> Section {
    let sizes = [
        ("width", mm(100)),
        ("depth", mm(100)),
        ("thickness", mm(10)),
    ];
    Section::new(Shape::of_lengths("corner-angle", &sizes).unwrap()).unwrap()
}

/// A rectangle 50 mm by 150 mm, as one of the document's profiles.
fn square() -> Section {
    let sizes = [("width", mm(50)), ("depth", mm(150))];
    Section::new(Shape::of_lengths("rectangle", &sizes).unwrap()).unwrap()
}

/// The document's profiles these tests name.
fn find(named: &Id) -> Result<Section, ProfileError> {
    match named.as_str() {
        "tee-60" => Ok(tee()),
        "corner-100" => Ok(corner()),
        "square" => Ok(square()),
        _ => Err(ProfileError::Missing(named.clone())),
    }
}

/// The 6 m by 3 m grid with a tee on the interior lines, the corner angle on the vertical borders
/// and the square on the horizontal ones.
fn named_spec() -> CurtainSpec {
    spec(
        every(1500),
        every(1000),
        Mullions::paired(
            Some(made_from("tee-60")),
            Some(made_from("tee-60")),
            Some(made_from("corner-100")),
            Some(made_from("square")),
        ),
        Crossing::Vertical,
    )
}

/// `profile` on the one mullion `slot` of the six, in their order.
fn on_slot(slot: usize, profile: &Profile) -> Mullions {
    let wanted = Slot::ALL.get(slot).copied();
    Mullions::try_from_slots(|at| {
        Ok::<_, CurtainError>((Some(at) == wanted).then(|| profile.clone()))
    })
    .unwrap()
}

/// A type made from a profile is written as version 3, the profile by its id; one whose mullions
/// are all rectangles stays version 1, and neither reads under the other's version.
#[test]
fn a_type_made_from_a_profile_is_written_as_version_three() {
    let named = spec(
        every(1500),
        every(1000),
        Mullions {
            interior_vertical: Some(made_from("tee-60")),
            ..Mullions::default()
        }
        .with_ends(Some(mullion(50, 150))),
        Crossing::Vertical,
    );
    let text = named.to_text().unwrap();
    let profile = r#"{"shape":"profile","profile":"tee-60","offset":"length:q0:0","material":"timber-douglas-fir"}"#;
    let rectangle = r#"{"shape":"rectangle","width":"length:q0:320000","depth":"length:q0:960000","offset":"length:q0:0","material":"timber-douglas-fir"}"#;
    let expected = format!(
        r#"{{"version":3,"vertical":{{"layout":"spacing","spacing":"length:q0:9600000","justify":"start"}},"horizontal":{{"layout":"spacing","spacing":"length:q0:6400000","justify":"start"}},"panel":{{"kind":"glazed","thickness":"length:q0:153600","offset":"length:q0:0","material":"glass-plate"}},"mullions":{{"interior-vertical":{profile},"interior-horizontal":null,"border-vertical":{rectangle},"border-horizontal":null}},"crossing":"vertical"}}"#
    );
    assert_eq!(text, expected);
    assert_eq!(CurtainSpec::from_text(&text).unwrap(), named);
    for other in [r#""version":1"#, r#""version":2"#] {
        let moved = text.replacen(r#""version":3"#, other, 1);
        assert!(CurtainSpec::from_text(&moved).is_err(), "{moved}");
    }
    let plain = spec(
        every(1500),
        every(1000),
        all(&mullion(50, 150)),
        Crossing::Vertical,
    )
    .to_text()
    .unwrap();
    assert!(plain.starts_with(r#"{"version":1,"#));
    let raised = plain.replacen(r#""version":1"#, r#""version":3"#, 1);
    assert!(CurtainSpec::from_text(&raised).is_err());
    assert!(matches!(
        CurtainSpec::from_text(&text.replace("tee-60", "tee 60")),
        Err(CurtainError::Malformed(_))
    ));
    // The read-in profile is not written: a type names its profile, the document holds it.
    let read = named.read_in(find).unwrap();
    assert_eq!(read.to_text().unwrap(), text);
}

/// A mullion made from a profile is the profile's box once it is read in, and not before; a
/// rectangle is read in as it is; an offset beyond what a mullion takes is refused.
#[test]
fn a_profile_is_read_in_as_its_box() {
    let named = named_spec();
    let ids: Vec<Id> = named.profiles_named().into_iter().collect();
    assert_eq!(ids, [id("corner-100"), id("square"), id("tee-60")]);
    assert_eq!(named.unread(), Some(&id("tee-60")));
    let unread = named.mullions().interior_vertical.clone().unwrap();
    assert_eq!(unread.profile_id(), Some(&id("tee-60")));
    assert_eq!(unread.section(), None);
    let read = named.read_in(find).unwrap();
    assert_eq!(read.unread(), None);
    assert_eq!(read.profiles_named(), named.profiles_named());
    let mullions = read.mullions();
    for (profile, section, box_size) in [
        (&mullions.interior_vertical, tee(), [60, 120]),
        (&mullions.interior_horizontal, tee(), [60, 120]),
        (&mullions.border_start, corner(), [100, 100]),
        (&mullions.border_end, corner(), [100, 100]),
        (&mullions.border_foot, square(), [50, 150]),
        (&mullions.border_head, square(), [50, 150]),
    ] {
        let profile = profile.as_ref().unwrap();
        assert_eq!(profile.section(), Some(&section));
        assert_eq!([profile.width(), profile.depth()], box_size.map(mm));
        assert_eq!(profile.offset(), mm(0));
        assert_eq!(profile.material(), &material("timber-douglas-fir"));
    }
    assert_eq!(mullion(50, 150).read_in(tee()).unwrap(), mullion(50, 150));
    assert_eq!(mullion(50, 150).profile_id(), None);
    // Its middle is set off across the wall as a rectangle's is, within the same bound.
    let off = Profile::made_from(id("tee-60"), mm(-40), material("timber-douglas-fir")).unwrap();
    assert_eq!(
        off.read_in(tee()).unwrap().across().unwrap(),
        [mm(-100), mm(20)]
    );
    assert!(matches!(
        Profile::made_from(id("tee-60"), mm(2001), material("timber-douglas-fir")),
        Err(CurtainError::TooLarge { .. })
    ));
    // A wall is not laid out before its type's profiles are read in.
    assert_eq!(
        wall(6000, 3000, named).grid().err(),
        Some(CurtainError::ProfileNotRead(id("tee-60")))
    );
}

/// A profile the document lacks is refused by name, and a corner profile stands only on the
/// vertical borders, where a curtain wall ends: so a change to a profile is asked of the types
/// made from it, which look only at that profile.
#[test]
fn a_missing_profile_or_a_corner_off_the_ends_is_refused() {
    let gone = spec(
        every(1500),
        every(1000),
        on_slot(0, &made_from("gone")),
        Crossing::Vertical,
    );
    assert_eq!(
        gone.read_in(find),
        Err(CurtainError::Profile {
            id: id("gone"),
            why: ProfileError::Missing(id("gone")),
        })
    );
    for (at, slot) in Slot::ALL.into_iter().enumerate() {
        let one = spec(
            every(1500),
            every(1000),
            on_slot(at, &made_from("corner-100")),
            Crossing::Vertical,
        );
        let refused = CurtainError::CornerNotAtEnd {
            id: id("corner-100"),
            mullion: slot,
        };
        for other in Slot::ALL {
            assert_eq!(one.mullions().get(other).is_some(), other == slot);
        }
        if matches!(slot, Slot::BorderStart | Slot::BorderEnd) {
            assert!(slot.takes_corner());
            assert!(one.read_in(find).is_ok());
            assert_eq!(one.takes(&id("corner-100"), &corner()), Ok(()));
        } else {
            assert!(!slot.takes_corner());
            assert_eq!(one.read_in(find), Err(refused.clone()), "{slot}");
            assert_eq!(one.takes(&id("corner-100"), &corner()), Err(refused));
        }
        assert_eq!(one.takes(&id("corner-100"), &tee()), Ok(()));
    }
    let both = spec(
        every(1500),
        every(1000),
        Mullions {
            interior_vertical: Some(made_from("tee-60")),
            ..Mullions::default()
        }
        .with_ends(Some(made_from("gone"))),
        Crossing::Vertical,
    );
    assert_eq!(
        both.takes(&id("tee-60"), &corner()),
        Err(CurtainError::CornerNotAtEnd {
            id: id("tee-60"),
            mullion: Slot::InteriorVertical,
        })
    );
    assert_eq!(both.takes(&id("gone"), &corner()), Ok(()));
    assert_eq!(both.takes(&id("never"), &corner()), Ok(()));
}

/// The solid of a mullion made from a profile other than a rectangle carries the profile's outline
/// and which way it runs; a corner profile's is mirrored on the border at the wall's start, so its
/// outside corner is at the wall's end of its box there too. Its box is the profile's.
#[test]
fn a_mullion_made_from_a_profile_carries_its_outline() {
    let read = named_spec().read_in(find).unwrap();
    let solids = wall(6000, 3000, read).grid().unwrap().solids().unwrap();
    let solid = |key: &str| -> Solid { solids.iter().find(|s| s.key == key).cloned().unwrap() };
    let section = |profile: &str, direction, outline| {
        Some(MullionSection {
            profile: id(profile),
            direction,
            outline,
        })
    };
    let start = solid("mullion.v.0.0");
    assert_eq!(start.part, Part::Mullion);
    assert_eq!(
        start.section,
        section(
            "corner-100",
            construct_curtain::Direction::Vertical,
            corner().outline().mirrored().unwrap()
        )
    );
    assert_ne!(corner().outline().mirrored().unwrap(), *corner().outline());
    let end = solid("mullion.v.38400000.0");
    assert_eq!(
        end.section,
        section(
            "corner-100",
            construct_curtain::Direction::Vertical,
            corner().outline().clone()
        )
    );
    let interior = solid("mullion.v.9600000.0");
    assert_eq!(
        interior.section,
        section(
            "tee-60",
            construct_curtain::Direction::Vertical,
            tee().outline().clone()
        )
    );
    assert_eq!(interior.frame.along, [mm(1470), mm(1530)]);
    assert_eq!(interior.frame.across, [mm(-60), mm(60)]);
    let across = solid("mullion.h.6400000.9600000");
    assert_eq!(
        across.section,
        section(
            "tee-60",
            construct_curtain::Direction::Horizontal,
            tee().outline().clone()
        )
    );
    // A rectangle from the document is a box, as a type's own rectangle is.
    let base = solid("mullion.h.0.9600000");
    assert_eq!(base.section, None);
    assert_eq!(base.frame.across, [mm(-75), mm(75)]);
    assert!(
        solids
            .iter()
            .filter(|s| s.part != Part::Mullion)
            .all(|s| s.section.is_none())
    );
}

/// A face's grid (sloped glazing, a curtain system) takes rectangular mullions only for now; a
/// curtain wall type takes a profile.
#[test]
fn a_face_refuses_a_profile() {
    let named = spec(
        every(1000),
        every(1000),
        on_slot(0, &made_from("tee-60")),
        Crossing::Vertical,
    );
    let categories = CategoryTable::new();
    assert_eq!(
        new_glazing_type(id("glazing"), "Glazing", &named, &categories).err(),
        Some(CurtainError::ProfileOnFace(id("tee-60")))
    );
    assert!(new_curtain_type(id("curtain"), "Curtain", &named, &categories).is_ok());
    let pt = |x: i64, y: i64, z: i64| [mm(x).steps(), mm(y).steps(), mm(z).steps()];
    let square = Face {
        name: "level".to_owned(),
        frame: FaceFrame::new(pt(0, 0, 3000), [1, 0], [0, 1], None).unwrap(),
        outline: vec![
            pt(0, 0, 3000),
            pt(4000, 0, 3000),
            pt(4000, 4000, 3000),
            pt(0, 4000, 3000),
        ],
    };
    assert_eq!(
        lay(&square, &named).err(),
        Some(CurtainError::ProfileOnFace(id("tee-60")))
    );
    let plain = spec(
        every(1000),
        every(1000),
        on_slot(0, &mullion(50, 150)),
        Crossing::Vertical,
    );
    assert!(lay(&square, &plain).is_ok());
}

/// A free wall's recipe names its type's profiles once its type is read in, and is laid out with
/// the profiles it is handed; one it is not handed is refused by name.
#[test]
fn a_recipe_reads_in_the_profiles_it_is_handed() {
    let named = named_spec();
    let height = json!(Value::Length(mm(3000)).stored());
    let recipe = curtain_recipe([mm(0), mm(0)], [mm(6000), mm(0)], height, &Edits::new()).unwrap();
    assert_eq!(profiles_named(&recipe), BTreeSet::new());
    let built = filled(&recipe, &named).unwrap();
    assert_eq!(profiles_named(&built), named.profiles_named());
    let mut other = Recipe::construct("wall", BTreeMap::new());
    other
        .args
        .insert(SPEC_ARG.to_owned(), json!(named.to_text().unwrap()));
    assert_eq!(profiles_named(&other), BTreeSet::new());
    assert_eq!(
        spec_in(&built),
        Err(CurtainError::Profile {
            id: id("tee-60"),
            why: ProfileError::Missing(id("tee-60")),
        })
    );
    let found: BTreeMap<Id, Option<String>> = ["tee-60", "corner-100", "square"]
        .into_iter()
        .map(|name| (id(name), Some(find(&id(name)).unwrap().to_text().unwrap())))
        .collect();
    let handed = with_profiles(&built, &found);
    let read = named.read_in(find).unwrap();
    assert_eq!(spec_in(&handed).unwrap(), read);
    assert_eq!(Filled::of(&handed).unwrap().curtain.spec(), &read);
}

/// A mullion slot is the way its lines run and whether they are borders, and which border, and
/// reads in words.
#[test]
fn a_slot_is_its_direction_and_place() {
    for direction in [Direction::Vertical, Direction::Horizontal] {
        assert_eq!(Slot::interior(direction).direction(), direction);
        assert!(!Slot::interior(direction).is_border());
        for last in [false, true] {
            assert_eq!(Slot::border(direction, last).direction(), direction);
            assert!(Slot::border(direction, last).is_border());
        }
    }
    assert_eq!(
        [false, true].map(|last| Slot::border(Direction::Vertical, last)),
        [Slot::BorderStart, Slot::BorderEnd]
    );
    assert_eq!(
        [false, true].map(|last| Slot::border(Direction::Horizontal, last)),
        [Slot::BorderFoot, Slot::BorderHead]
    );
    assert_eq!(
        Slot::ALL.map(|slot| slot.to_string()),
        [
            "interior vertical",
            "interior horizontal",
            "start border",
            "end border",
            "foot border",
            "head border"
        ]
    );
    assert_eq!(
        Slot::ALL.map(Slot::takes_corner),
        [false, false, true, true, false, false]
    );
}
