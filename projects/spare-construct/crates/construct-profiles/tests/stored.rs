//! A profile's text, its record in a document and the profiles a member's recipe is handed: each
//! written in one spelling and read back only in that one.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_model::element::Element;
use construct_model::geometry::Recipe;
use construct_params::Length;
use construct_profiles::{
    KIND, PROFILES_ARG, Profile, ProfileError, SHAPE_KEY, Shape, Size, ids_in, is_record,
    profile_in, read_record, record, with_profiles,
};
use kit_core::Id;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn mm(v: i32) -> Length {
    Length::from_mm(v)
}

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn every_shape() -> Vec<Profile> {
    let lengths = |word: &str, sizes: &[(&str, i32)]| {
        let sizes: Vec<(&str, Length)> = sizes.iter().map(|&(n, v)| (n, mm(v))).collect();
        Shape::of_lengths(word, &sizes).unwrap()
    };
    [
        lengths("rectangle", &[("width", 50), ("depth", 150)]),
        lengths("circle", &[("diameter", 60)]),
        lengths("angle", &[("width", 100), ("depth", 60), ("thickness", 10)]),
        lengths(
            "tee",
            &[("width", 100), ("depth", 80), ("flange", 10), ("web", 8)],
        ),
        lengths(
            "i",
            &[("width", 100), ("depth", 200), ("flange", 10), ("web", 6)],
        ),
        lengths("box", &[("width", 60), ("depth", 120), ("wall", 5)]),
        Shape::new(
            "own",
            vec![(
                "outline",
                Size::Corners(vec![[mm(-10), mm(-20)], [mm(10), mm(-20)], [mm(0), mm(20)]]),
            )],
        )
        .unwrap(),
        lengths(
            "corner-angle",
            &[("width", 100), ("depth", 60), ("thickness", 10)],
        ),
        lengths("corner-v", &[("size", 100), ("thickness", 10)]),
        lengths("corner-trapezoid", &[("size", 80), ("cut", 20)]),
        lengths("corner-round", &[("radius", 100)]),
    ]
    .into_iter()
    .map(|shape| Profile::new(shape).unwrap())
    .collect()
}

#[test]
fn a_profile_is_written_in_one_spelling() {
    let rectangle = Profile::new(
        Shape::of_lengths("rectangle", &[("width", mm(50)), ("depth", mm(150))]).unwrap(),
    )
    .unwrap();
    assert_eq!(
        rectangle.to_text().unwrap(),
        r#"{"version":1,"profile":{"shape":"rectangle","width":"length:q0:320000","depth":"length:q0:960000"}}"#
    );
    let own = Profile::new(
        Shape::new(
            "own",
            vec![(
                "outline",
                Size::Corners(vec![[mm(0), mm(0)], [mm(20), mm(0)], [mm(10), mm(40)]]),
            )],
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        own.to_text().unwrap(),
        r#"{"version":1,"profile":{"shape":"own","outline":[["length:q0:-64000","length:q0:-128000"],["length:q0:64000","length:q0:-128000"],["length:q0:0","length:q0:128000"]]}}"#
    );
    let words: Vec<&str> = every_shape().iter().map(|p| p.shape().word()).collect();
    assert_eq!(
        words,
        [
            "rectangle",
            "circle",
            "angle",
            "tee",
            "i",
            "box",
            "own",
            "corner-angle",
            "corner-v",
            "corner-trapezoid",
            "corner-round"
        ]
    );
    assert_eq!(construct_profiles::words().collect::<Vec<_>>(), words);
    for profile in every_shape() {
        let text = profile.to_text().unwrap();
        assert!(text.contains(&format!(r#""shape":"{}""#, profile.shape().word())));
        assert_eq!(Profile::from_text(&text).unwrap(), profile);
    }
}

#[test]
fn only_that_spelling_is_read() {
    let good = r#"{"version":1,"profile":{"shape":"rectangle","width":"length:q0:320000","depth":"length:q0:960000"}}"#;
    assert!(Profile::from_text(good).is_ok());
    for bad in [
        // Spaced, reordered, a field added or missing, another version.
        r#"{"version": 1,"profile":{"shape":"rectangle","width":"length:q0:320000","depth":"length:q0:960000"}}"#,
        r#"{"profile":{"shape":"rectangle","width":"length:q0:320000","depth":"length:q0:960000"},"version":1}"#,
        r#"{"version":1,"profile":{"shape":"rectangle","depth":"length:q0:960000","width":"length:q0:320000"}}"#,
        r#"{"version":1,"profile":{"shape":"rectangle","width":"length:q0:320000","depth":"length:q0:960000","web":"length:q0:0"}}"#,
        r#"{"version":1,"profile":{"shape":"rectangle","width":"length:q0:320000"}}"#,
        r#"{"version":2,"profile":{"shape":"rectangle","width":"length:q0:320000","depth":"length:q0:960000"}}"#,
        // A shape this crate does not know, a length in another spelling, a size refused.
        r#"{"version":1,"profile":{"shape":"oval","width":"length:q0:320000","depth":"length:q0:960000"}}"#,
        r#"{"version":1,"profile":{"shape":"rectangle","width":"50 mm","depth":"length:q0:960000"}}"#,
        r#"{"version":1,"profile":{"shape":"rectangle","width":"area:q0:320000","depth":"length:q0:960000"}}"#,
        r#"{"version":1,"profile":{"shape":"rectangle","width":"length:q0:320001","depth":"length:q0:960000"}}"#,
        // No version, no profile, no shape's word; a size that is not text, an outline that is not
        // a list of pairs.
        r#"{"profile":{"shape":"rectangle","width":"length:q0:320000","depth":"length:q0:960000"}}"#,
        r#"{"version":1}"#,
        r#"{"version":1,"profile":{"width":"length:q0:320000","depth":"length:q0:960000"}}"#,
        r#"{"version":1,"profile":{"shape":"rectangle","width":320000,"depth":"length:q0:960000"}}"#,
        r#"{"version":1,"profile":{"shape":"own","outline":"length:q0:0"}}"#,
        r#"{"version":1,"profile":{"shape":"own","outline":[["length:q0:-64000","length:q0:-128000","length:q0:0"],["length:q0:64000","length:q0:-128000"],["length:q0:0","length:q0:128000"]]}}"#,
        // A person's outline not as it is kept: clockwise, or away from the origin.
        r#"{"version":1,"profile":{"shape":"own","outline":[["length:q0:-64000","length:q0:-128000"],["length:q0:0","length:q0:128000"],["length:q0:64000","length:q0:-128000"]]}}"#,
        r#"{"version":1,"profile":{"shape":"own","outline":[["length:q0:0","length:q0:0"],["length:q0:128000","length:q0:0"],["length:q0:64000","length:q0:256000"]]}}"#,
    ] {
        assert!(Profile::from_text(bad).is_err(), "{bad}");
    }
    assert!(matches!(
        Profile::from_text(&good.replace("320000", "320001")),
        Err(ProfileError::OddSteps { .. })
    ));
}

#[test]
fn a_profile_record_is_written_and_read_strictly() {
    let doc = id("doc");
    let profile = &every_shape()[3];
    let element = record(&doc, &id("tee-100"), "Tee 100", profile).unwrap();
    assert_eq!(element.kind, KIND);
    assert_eq!(element.name, "Tee 100");
    assert_eq!(
        element.recipe,
        Recipe::construct("profile", BTreeMap::new())
    );
    assert_eq!(element.props[SHAPE_KEY], profile.to_text().unwrap());
    assert_eq!(element.props.len(), 1);
    assert!(is_record(&element));
    assert_eq!(&read_record(&element).unwrap(), profile);
    let changed = |change: &dyn Fn(&mut Element)| {
        let mut e = element.clone();
        change(&mut e);
        read_record(&e)
    };
    assert!(changed(&|e| e.level = 1).is_err());
    assert!(changed(&|e| e.placement = e.placement.with_x(6_400)).is_err());
    assert!(changed(&|e| e.kind = "family.recipe".to_owned()).is_err());
    assert!(
        changed(&|e| {
            e.recipe.args.insert("x".to_owned(), json!(1));
        })
        .is_err()
    );
    assert!(
        changed(&|e| {
            e.props.insert("@other".to_owned(), String::new());
        })
        .is_err()
    );
    assert!(
        changed(&|e| {
            e.props.remove(SHAPE_KEY);
        })
        .is_err()
    );
    assert!(
        changed(&|e| {
            e.props.insert(SHAPE_KEY.to_owned(), "{}".to_owned());
        })
        .is_err()
    );
    // Its name is its own: any name reads.
    assert!(changed(&|e| e.name = "Another".to_owned()).is_ok());
    let mut other = element.clone();
    other.kind = "type".to_owned();
    assert!(!is_record(&other));
}

#[test]
fn a_recipe_is_handed_its_profiles() {
    let bare = Recipe::construct("wall.curtain", BTreeMap::new());
    assert_eq!(with_profiles(&bare, &BTreeMap::new()), bare);
    assert_eq!(ids_in(&bare), Vec::<String>::new());
    let profile = &every_shape()[1];
    let mut found = BTreeMap::new();
    found.insert(id("round-60"), Some(profile.to_text().unwrap()));
    found.insert(id("gone"), None);
    let handed = with_profiles(&bare, &found);
    assert_eq!(
        handed.args[PROFILES_ARG],
        json!({ "gone": null, "round-60": profile.to_text().unwrap() })
    );
    assert_eq!(ids_in(&handed), ["gone", "round-60"]);
    assert_eq!(&profile_in(&handed, &id("round-60")).unwrap(), profile);
    assert_eq!(
        profile_in(&handed, &id("gone")),
        Err(ProfileError::Missing(id("gone")))
    );
    assert_eq!(
        profile_in(&handed, &id("never")),
        Err(ProfileError::Missing(id("never")))
    );
    assert_eq!(
        profile_in(&bare, &id("never")),
        Err(ProfileError::Missing(id("never")))
    );
    let mut odd = handed.clone();
    odd.args
        .insert(PROFILES_ARG.to_owned(), json!({ "round-60": 3 }));
    assert!(matches!(
        profile_in(&odd, &id("round-60")),
        Err(ProfileError::Malformed(_))
    ));
    odd.args
        .insert(PROFILES_ARG.to_owned(), json!({ "round-60": "{}" }));
    assert!(matches!(
        profile_in(&odd, &id("round-60")),
        Err(ProfileError::Malformed(_))
    ));
    odd.args.insert(PROFILES_ARG.to_owned(), Value::Null);
    assert_eq!(ids_in(&odd), Vec::<String>::new());
}

#[test]
fn every_refusal_reads_in_words() {
    let said = [
        ProfileError::Malformed("x".to_owned()).to_string(),
        ProfileError::TooSmall {
            what: "width".to_owned(),
            value: mm(0),
            least: mm(1),
        }
        .to_string(),
        ProfileError::TooLarge {
            what: "width".to_owned(),
            value: mm(3),
            most: mm(2),
        }
        .to_string(),
        ProfileError::OddSteps {
            what: "web".to_owned(),
            value: mm(1),
        }
        .to_string(),
        ProfileError::DoesNotFit("x".to_owned()).to_string(),
        ProfileError::BadOutline("x".to_owned()).to_string(),
        ProfileError::Missing(id("p")).to_string(),
        ProfileError::OutOfRange.to_string(),
        ProfileError::UnknownShape("oval".to_owned()).to_string(),
        ProfileError::WrongSizes("x".to_owned()).to_string(),
    ];
    assert_eq!(said[0], "not a profile in its one spelling: x");
    assert!(said[1].starts_with("the width is "));
    assert!(said[1].contains("it must be at least"));
    assert!(said[2].contains("it may be at most"));
    assert!(said[3].contains("cannot be centred"));
    assert_eq!(said[4], "the profile's parts do not fit: x");
    assert_eq!(said[5], "the outline is not one closed outline: x");
    assert_eq!(said[6], "the profile p is not in this document");
    assert_eq!(said[7], "a length is beyond what a profile holds");
    assert!(said[8].starts_with("\"oval\" is not a profile shape; the shapes are rectangle, "));
    assert_eq!(said[9], "the sizes are not the shape's: x");
}
