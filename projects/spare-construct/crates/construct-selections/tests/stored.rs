//! The stored form: a saved selection is an element record of kind `selection-set`; one spelling,
//! the same bytes for the same saved selection, and anything writing would not give is refused on
//! reading.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_model::element::{Element, Placement, Reference, Want};
use construct_selections::{MEMBERS_KEY, SET_KIND, SelectionError, SelectionSet};
use kit_core::Id;

const SET_ROW: &str = concat!(
    r#"{"id":"S-1","document":"DOC-1","kind":"selection-set","name":"Two walls","level":0,"#,
    r#""placement":{"x":0,"y":0,"z":0},"#,
    r#""recipe":{"owner":"construct","schema":1,"op":"selection-set","op_version":1,"args":{}},"#,
    r#""props":{"@members":"W-1;W-2"},"#,
    r#""references":[]}"#
);

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn two_walls() -> SelectionSet {
    SelectionSet::new(id("S-1"), "Two walls", [id("W-2"), id("W-1")]).unwrap()
}

fn row() -> Element {
    serde_json::from_str(SET_ROW).unwrap()
}

/// Refused on reading, with the record named.
fn refused(record: &Element) -> String {
    match SelectionSet::from_record(record) {
        Err(SelectionError::Malformed(why)) => {
            assert!(why.starts_with("The saved selection record S-1 "), "{why}");
            why
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// A saved selection's record, byte for byte: members sorted, joined by `;`.
#[test]
fn set_record_bytes_pinned() {
    let record = two_walls().to_record(&id("DOC-1"));
    assert_eq!(record.kind, SET_KIND);
    assert_eq!(serde_json::to_string(&record).unwrap(), SET_ROW);
    assert_eq!(SelectionSet::from_record(&row()).unwrap(), two_walls());
}

/// The same members in another order, or one given twice, are the same saved selection.
#[test]
fn members_are_sorted_and_kept_once() {
    let again =
        SelectionSet::new(id("S-1"), "Two walls", [id("W-1"), id("W-2"), id("W-1")]).unwrap();
    assert_eq!(again, two_walls());
    let members: Vec<&str> = again.members().iter().map(Id::as_str).collect();
    assert_eq!(members, ["W-1", "W-2"]);
}

/// A name is kept trimmed and one of nothing but spaces refused; a new one needs a member, and
/// its members can later all go.
#[test]
fn names_are_trimmed_and_a_new_one_needs_a_member() {
    let set = SelectionSet::new(id("S-1"), "  Two walls  ", [id("W-1")]).unwrap();
    assert_eq!(set.name(), "Two walls");
    assert_eq!(
        SelectionSet::new(id("S-1"), "   ", [id("W-1")]),
        Err(SelectionError::EmptyName)
    );
    assert_eq!(
        SelectionSet::new(id("S-1"), "Two walls", []),
        Err(SelectionError::NoMembers)
    );
    let mut set = two_walls();
    assert_eq!(set.rename(" "), Err(SelectionError::EmptyName));
    assert_eq!(set, two_walls(), "a refusal changes nothing");
    set.rename(" Walls ").unwrap();
    set.set_members([id("W-3")]);
    assert_eq!(set.name(), "Walls");
    assert_eq!(set.members().len(), 1);
    set.set_members([]);
    assert!(set.members().is_empty());
}

/// One with no members left is written with an empty list, and read back.
#[test]
fn one_with_no_members_is_kept() {
    let mut set = two_walls();
    set.set_members([]);
    let record = set.to_record(&id("DOC-1"));
    assert_eq!(record.props.get(MEMBERS_KEY).map(String::as_str), Some(""));
    assert_eq!(SelectionSet::from_record(&record), Ok(set));
}

/// Anything the writer would not give is refused, never repaired.
#[test]
fn records_not_as_written_are_refused() {
    let mut other_kind = row();
    other_kind.kind = "level".to_owned();
    assert!(refused(&other_kind).contains("is not of kind selection-set"));

    let mut no_members = row();
    no_members.props.remove(MEMBERS_KEY);
    assert!(refused(&no_members).contains("has no list of members"));

    for (members, why) in [
        (";", "is not an ID"),
        ("W-1;", "is not an ID"),
        ("W-1;;W-2", "is not an ID"),
        ("W 1", "is not an ID"),
        ("W-2;W-1", "is not as a saved selection's record is written"),
        (
            "W-1;W-1;W-2",
            "is not as a saved selection's record is written",
        ),
    ] {
        let mut record = row();
        record
            .props
            .insert(MEMBERS_KEY.to_owned(), members.to_owned());
        assert!(refused(&record).contains(why), "{members:?}");
    }

    let mut spaced = row();
    spaced.name = " Two walls".to_owned();
    assert!(refused(&spaced).contains("is not as a saved selection's record is written"));

    let mut unnamed = row();
    unnamed.name = " ".to_owned();
    assert!(refused(&unnamed).contains("A saved selection needs a name."));

    let mut placed = row();
    placed.placement = Placement { x: 1, y: 0, z: 0 };
    refused(&placed);

    let mut levelled = row();
    levelled.level = 1;
    refused(&levelled);

    let mut extra = row();
    extra
        .props
        .insert("@category".to_owned(), "3600".to_owned());
    refused(&extra);

    let mut referring = row();
    referring.references.push(Reference {
        doc: None,
        element: id("W-1"),
        name: "box.top".to_owned(),
        kind: "face".to_owned(),
        want: Want::Carrier,
        signature: None,
    });
    refused(&referring);
}
