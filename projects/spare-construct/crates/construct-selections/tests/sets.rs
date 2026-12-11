//! A document's saved selections: names unique, compared exactly once trimmed, as the real program
//! compares them (read 11 Dec: "  Two walls  " is "Two walls"; "two walls" is another name).

#![allow(
    clippy::unwrap_used,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_model::element::Element;
use construct_selections::{SelectionError, SelectionSet, SelectionSets};
use kit_core::Id;

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn set(set_id: &str, name: &str, members: &[&str]) -> SelectionSet {
    SelectionSet::new(id(set_id), name, members.iter().map(|m| id(m))).unwrap()
}

fn two() -> SelectionSets {
    let mut sets = SelectionSets::default();
    sets.add(set("S-1", "Two walls", &["W-1", "W-2"])).unwrap();
    sets.add(set("S-2", "Doors", &["D-1"])).unwrap();
    sets
}

/// A name already here is refused, spaces around it or not; one differing in case is another name.
#[test]
fn names_are_unique_exactly() {
    let mut sets = two();
    let before = sets.clone();
    assert_eq!(
        sets.add(set("S-3", "  Two walls ", &["W-3"])),
        Err(SelectionError::NameTaken("Two walls".to_owned()))
    );
    assert_eq!(
        sets.add(set("S-1", "Other", &["W-3"])),
        Err(SelectionError::DuplicateSet(id("S-1")))
    );
    assert_eq!(sets, before, "a refusal changes nothing");
    sets.add(set("S-3", "two walls", &["W-3"])).unwrap();
    assert_eq!(sets.len(), 3);
    assert_eq!(sets.named(" two walls ").unwrap().id(), &id("S-3"));
    assert_eq!(sets.named("Two walls").unwrap().id(), &id("S-1"));
    assert!(sets.named("TWO WALLS").is_none());
}

/// Renaming: to its own name again is no clash; to another's is refused; an unknown one is named.
#[test]
fn renaming_keeps_names_unique() {
    let mut sets = two();
    assert_eq!(
        sets.rename(&id("S-1"), " Two walls ").unwrap().name(),
        "Two walls"
    );
    assert_eq!(
        sets.rename(&id("S-1"), "Doors"),
        Err(SelectionError::NameTaken("Doors".to_owned()))
    );
    assert_eq!(sets.rename(&id("S-1"), ""), Err(SelectionError::EmptyName));
    assert_eq!(
        sets.rename(&id("S-9"), "Doors"),
        Err(SelectionError::UnknownSet(id("S-9")))
    );
    assert_eq!(sets, two(), "a refusal changes nothing");
    assert_eq!(sets.rename(&id("S-1"), "Walls").unwrap().name(), "Walls");
    assert!(sets.named("Two walls").is_none());
}

/// Changing the members and taking one away.
#[test]
fn members_change_and_sets_go() {
    let mut sets = two();
    let changed = sets.set_members(&id("S-1"), [id("W-3")]).unwrap();
    assert_eq!(
        changed.members().iter().map(Id::as_str).collect::<Vec<_>>(),
        ["W-3"]
    );
    assert_eq!(
        sets.set_members(&id("S-1"), [])
            .map(|set| set.members().len()),
        Ok(0)
    );
    assert_eq!(
        sets.set_members(&id("S-9"), [id("W-1")]),
        Err(SelectionError::UnknownSet(id("S-9")))
    );
    assert_eq!(sets.remove(&id("S-2")).unwrap().name(), "Doors");
    assert_eq!(
        sets.remove(&id("S-2")),
        Err(SelectionError::UnknownSet(id("S-2")))
    );
    assert_eq!(
        sets.iter().map(SelectionSet::name).collect::<Vec<_>>(),
        ["Two walls"]
    );
    sets.remove(&id("S-1")).unwrap();
    assert!(sets.is_empty());
}

/// Read from a document's records: other kinds are passed over; two of one name, or a record not
/// as written, refuse the whole read.
#[test]
fn read_from_records() {
    let doc = id("DOC-1");
    let mut records: Vec<Element> = two().iter().map(|s| s.to_record(&doc)).collect();
    let mut level = records[0].clone();
    level.kind = "level".to_owned();
    level.id = id("L-1");
    records.push(level);
    assert_eq!(SelectionSets::from_records(&records).unwrap(), two());

    let mut clash = set("S-3", "Doors", &["D-2"]).to_record(&doc);
    records.push(clash.clone());
    assert_eq!(
        SelectionSets::from_records(&records),
        Err(SelectionError::NameTaken("Doors".to_owned()))
    );
    records.pop();
    clash.props.clear();
    records.push(clash);
    assert!(matches!(
        SelectionSets::from_records(&records),
        Err(SelectionError::Malformed(_))
    ));
}

/// Every refusal's words, as a person reads them.
#[test]
fn refusals_read_plainly() {
    assert_eq!(
        SelectionError::EmptyName.to_string(),
        "A saved selection needs a name."
    );
    assert_eq!(
        SelectionError::NoMembers.to_string(),
        "A saved selection needs at least one element."
    );
    assert_eq!(
        SelectionError::NameTaken("Doors".to_owned()).to_string(),
        "There is already a saved selection named \"Doors\" in this model."
    );
    assert_eq!(
        SelectionError::DuplicateSet(id("S-1")).to_string(),
        "There is already a saved selection S-1."
    );
    assert_eq!(
        SelectionError::UnknownSet(id("S-9")).to_string(),
        "There is no saved selection S-9 in this model."
    );
}
