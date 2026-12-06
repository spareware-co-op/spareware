//! Deleting a selection in one step (CON-A3-F3-P2 and CON-A20-F3-P3, plan job 25.1): `modify.delete`
//! deletes every element it names, of any kind, as one entry of the log, so one undo brings every
//! one of them back ([`crate::cloud::undo`]: one entry is one step, however many records it wrote).
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `modify.delete` | `elements` (element IDs) | Each element deleted by its own kind's command, with what that command does beside it |
//!
//! **Each by its own kind's command.** An element is deleted by the command that deletes its kind:
//! the first tool of the list whose [`Tool::deletion`] answers for its record (a roof's
//! `roof.delete`, a text note's `text.note.delete`), else `element.delete`. That command runs as
//! itself, behind the guards of the tools that guard it ([`Tools::apply`]), on this command's own
//! staged transaction, so what it refuses and the words it refuses in are its own, and what it does
//! beside taking the pointer away is done too (a room separation line's rooms are found again).
//! This module names no kind: a new kind is deleted with a selection once its tool answers
//! [`Tool::deletion`], and every other record is `element.delete`'s.
//!
//! **Order.** An element goes before every element named that it refers to: a door before the wall
//! it is hosted on ([`construct_regen::hosting::host_of`]), and anything before what one of its
//! references points into, so a wall named with the door it hosts is deleted after its door, in
//! whatever order the IDs were sent. Among the elements nothing named refers to, the lowest ID goes
//! first; where references go round in a ring, the lowest ID in the ring goes first. An element that
//! an earlier element's command deleted with it is passed over. So the same request on the same
//! model deletes in the same order on every machine.
//!
//! **All or nothing.** The first refusal of any element's command is the command's refusal, in that
//! command's words, and nothing is written: the staged transaction it ran on is dropped
//! ([`crate::cloud::transaction`]). Refused too, writing nothing: no elements named (`"Choose the
//! elements to delete first."`), a name that is no element's ID, an element not in the model, and
//! more than [`MOST_DELETED`] at once, counting what goes with them.
//!
//! **What is hosted goes with its host.** Everything hosted on an element named is deleted with
//! it in the same step, however deep (a wall's doors, windows and openings, a floor's openings and
//! the families on it), as the other program deletes a wall's door with the wall (read from it on
//! 6 Dec 2026). Each is added to the selection before the order is found, so it goes before its
//! host and by its own kind's command; a refusal of any of them (another person's claim on the
//! door) is the command's, and nothing is written. `element.delete` on its own still refuses a host
//! (`"<name> still hosts <n> elements: ..."`): the page deletes through this command.
//!
//! **What the entry records.** Every change of every element's command, one per piece: the first
//! record it had before and the last it had after (a piece two commands changed is changed once);
//! a piece put back as it was is left out. Every claim let go of or taken, the last for each piece.
//! In the order the pieces were first changed.
//!
//! Depends on the tool list ([`Tools`]) and construct-regen's hosting reader. Nothing here reads a
//! clock or a random number: the claims' time is the orderer's.

use crate::cloud::Tools;
use crate::cloud::tool::Tool;
use construct_model::element::Element;
use construct_regen::hosting;
use construct_regen::parameters as records;
use kit_core::Id;
use kit_ops::Edit;
use kit_store::{StoreError, Txn};
use kit_sync::{Applied, Context, Outcome};
use serde::Deserialize;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;

/// Deletes a selection.
pub const DELETE: &str = "modify.delete";
/// Every command here.
pub const COMMANDS: [&str; 1] = [DELETE];
/// The most elements one command deletes.
pub const MOST_DELETED: usize = 10_000;
/// The command that deletes a record no tool answers for.
const GENERIC: &str = "element.delete";

/// Deleting a selection ([`Tool`]): `modify.delete`.
pub struct DeleteTool;

impl Tool for DeleteTool {
    const NAME: &'static str = "delete";
    const COMMANDS: &'static [&'static str] = &COMMANDS;

    async fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        context: &Context<'_>,
        edit: &Edit,
        claim_ms: u64,
    ) -> Result<Outcome, StoreError> {
        apply(txn, project, context, edit, claim_ms).await
    }
}

/// The arguments of `modify.delete`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    elements: Vec<String>,
}

/// The elements a request names, each once, or the refusal.
fn named(args: &Args) -> Result<BTreeSet<Id>, String> {
    if args.elements.is_empty() {
        return Err("Choose the elements to delete first.".to_owned());
    }
    let ids = args
        .elements
        .iter()
        .map(|text| Id::parse(text).map_err(|_| format!("{text:?} is not an element's ID.")))
        .collect::<Result<BTreeSet<_>, _>>()?;
    if ids.len() > MOST_DELETED {
        return Err(format!(
            "At most {MOST_DELETED} elements are deleted at once."
        ));
    }
    Ok(ids)
}

/// The elements of `selection` that `record` refers to, other than itself: its host, and what its
/// references in this document point into.
fn refers_to<'a>(record: &Element, selection: &'a BTreeMap<Id, Element>) -> BTreeSet<&'a Id> {
    let host = hosting::host_of(record);
    record
        .references
        .iter()
        .filter(|reference| reference.doc.is_none())
        .map(|reference| &reference.element)
        .chain(host.as_ref())
        .filter(|other| **other != record.id)
        .filter_map(|other| selection.get_key_value(other).map(|(id, _)| id))
        .collect()
}

/// The order the elements are deleted in: each before every one it refers to, the lowest ID first
/// among those nothing left refers to, and the lowest left when they refer round in a ring.
fn order(selection: &BTreeMap<Id, Element>) -> Vec<Id> {
    let targets: BTreeMap<&Id, BTreeSet<&Id>> = selection
        .iter()
        .map(|(id, record)| (id, refers_to(record, selection)))
        .collect();
    let mut referrers: BTreeMap<&Id, usize> = selection.keys().map(|id| (id, 0)).collect();
    for to in targets.values().flatten() {
        if let Some(count) = referrers.get_mut(to) {
            *count = count.saturating_add(1);
        }
    }
    let mut ready: BTreeSet<&Id> = referrers
        .iter()
        .filter(|(_, count)| **count == 0)
        .map(|(id, _)| *id)
        .collect();
    let mut left: BTreeSet<&Id> = selection.keys().collect();
    let mut out = Vec::with_capacity(selection.len());
    while let Some(next) = ready.pop_first().or_else(|| left.first().copied()) {
        if !left.remove(next) {
            continue;
        }
        out.push(next.clone());
        for to in targets.get(next).into_iter().flatten() {
            if !left.contains(to) {
                continue;
            }
            if let Some(count) = referrers.get_mut(to) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    ready.insert(to);
                }
            }
        }
    }
    out
}

/// What the entry records so far: each piece's change, its first before and its last after; each
/// piece's last claim; and what goes to other logs.
#[derive(Default)]
struct Gathered {
    applied: Applied,
    changed: BTreeMap<Id, usize>,
    claimed: BTreeMap<Id, usize>,
}

impl Gathered {
    /// Adds what one element's command did.
    fn add(&mut self, more: Applied) {
        for change in more.changes {
            if let Some(&at) = self.changed.get(&change.piece) {
                if let Some(earlier) = self.applied.changes.get_mut(at) {
                    earlier.after = change.after;
                }
            } else {
                self.changed
                    .insert(change.piece.clone(), self.applied.changes.len());
                self.applied.changes.push(change);
            }
        }
        for claim in more.claims {
            if let Some(&at) = self.claimed.get(&claim.piece) {
                if let Some(earlier) = self.applied.claims.get_mut(at) {
                    *earlier = claim;
                }
            } else {
                self.claimed
                    .insert(claim.piece.clone(), self.applied.claims.len());
                self.applied.claims.push(claim);
            }
        }
        self.applied.elsewhere.extend(more.elsewhere);
    }

    /// The entry's record: a piece left as it was is no change.
    fn done(mut self) -> Applied {
        self.applied
            .changes
            .retain(|change| change.before != change.after);
        self.applied
    }
}

/// A command's answer, run through the tool list.
type Run<'a> = Pin<Box<dyn Future<Output = Result<Option<Outcome>, StoreError>> + Send + 'a>>;

/// Runs `edit` as the tool whose command it is, behind its guards. Boxed: this command is itself
/// run from the list's dispatch, which it calls again here.
fn run<'a, T: Txn>(
    txn: &'a mut T,
    project: &'a Id,
    context: &'a Context<'_>,
    edit: &'a Edit,
    claim_ms: u64,
) -> Run<'a> {
    Box::pin(Tools::apply(txn, project, context, edit, claim_ms))
}

/// Adds to `selection` everything hosted on an element of it, however deep, read once from the
/// document (construct-regen's `hosting::host_of`, the rule the hosting commands keep).
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
async fn with_what_they_host<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    selection: &mut BTreeMap<Id, Element>,
) -> Result<(), StoreError> {
    let all = records::read_document(txn, project, document).await?;
    let mut guests: BTreeMap<Id, Vec<&Element>> = BTreeMap::new();
    for (_, record) in all.values() {
        if let Some(host) = hosting::host_of(record) {
            guests.entry(host).or_default().push(record);
        }
    }
    let mut hosts: Vec<Id> = selection.keys().cloned().collect();
    while let Some(host) = hosts.pop() {
        for guest in guests.get(&host).into_iter().flatten() {
            if !selection.contains_key(&guest.id) {
                hosts.push(guest.id.clone());
                selection.insert(guest.id.clone(), (*guest).clone());
            }
        }
    }
    Ok(())
}

/// Runs `modify.delete`.
///
/// # Errors
///
/// A store error; a command that cannot be made is the outcome's error instead.
pub async fn apply<T: Txn>(
    txn: &mut T,
    project: &Id,
    context: &Context<'_>,
    edit: &Edit,
    claim_ms: u64,
) -> Result<Outcome, StoreError> {
    let args: Args = match serde_json::from_value(edit.args.clone()) {
        Ok(args) => args,
        Err(e) => return Ok(Err(format!("That edit isn't valid: {e}"))),
    };
    let ids = match named(&args) {
        Ok(ids) => ids,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let document = &edit.target;
    let mut selection = BTreeMap::new();
    for id in ids {
        match records::read_element(txn, project, document, &id).await? {
            Some((_, record)) => {
                selection.insert(id, record);
            }
            None => return Ok(Err(format!("{id} is not in this model."))),
        }
    }
    with_what_they_host(txn, project, document, &mut selection).await?;
    if selection.len() > MOST_DELETED {
        return Ok(Err(format!(
            "At most {MOST_DELETED} elements are deleted at once."
        )));
    }
    let mut gathered = Gathered::default();
    for id in order(&selection) {
        // Deleted with an element before it (a sheet's viewports go with the sheet).
        let Some((_, record)) = records::read_element(txn, project, document, &id).await? else {
            continue;
        };
        let deletion = Tools::deletion(&record);
        let (cmd, args) = match deletion {
            Some(found) => (found.cmd, found.args),
            None => (GENERIC, json!({ "element": id.to_string() })),
        };
        let one = Edit {
            cmd: cmd.to_owned(),
            args,
            ..edit.clone()
        };
        match run(txn, project, context, &one, claim_ms).await? {
            Some(Ok(applied)) => gathered.add(applied),
            Some(Err(refusal)) => return Ok(Err(refusal)),
            None => return Ok(Err(format!("Unknown command {cmd}."))),
        }
    }
    Ok(Ok(gathered.done()))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "test code; the rules are for the crate's own code"
    )]

    use super::{Args, Gathered, order};
    use construct_model::element::{DocRef, Element, Placement, Reference, Want};
    use construct_model::geometry::Recipe;
    use kit_core::Id;
    use kit_ops::{Change, ClaimChange};
    use kit_sync::Applied;
    use std::collections::BTreeMap;

    fn i(text: &str) -> Id {
        Id::parse(text).unwrap()
    }

    fn record(id: &str, refers: &[&str]) -> Element {
        Element {
            id: i(id),
            document: i("doc"),
            kind: "block".to_owned(),
            name: id.to_owned(),
            level: 0,
            placement: Placement { x: 0, y: 0, z: 0 },
            recipe: Recipe {
                owner: "construct".to_owned(),
                schema: 1,
                op: "block".to_owned(),
                op_version: 1,
                args: BTreeMap::new(),
            },
            props: BTreeMap::new(),
            references: refers
                .iter()
                .map(|to| Reference {
                    doc: None,
                    element: i(to),
                    name: "face".to_owned(),
                    kind: "face".to_owned(),
                    want: Want::Carrier,
                    signature: None,
                })
                .collect(),
        }
    }

    fn selection(records: &[Element]) -> BTreeMap<Id, Element> {
        records.iter().map(|r| (r.id.clone(), r.clone())).collect()
    }

    fn ids(order: &[Id]) -> Vec<&str> {
        order.iter().map(Id::as_str).collect()
    }

    #[test]
    fn what_refers_goes_before_what_it_refers_to_else_the_lowest_id_first() {
        // A refers to Z, Z to M: A, then Z, then M; B and C refer to nothing named.
        let named = selection(&[
            record("M", &[]),
            record("Z", &["M"]),
            record("A", &["Z", "elsewhere"]),
            record("C", &[]),
            record("B", &["B"]),
        ]);
        assert_eq!(ids(&order(&named)), ["A", "B", "C", "Z", "M"]);
    }

    #[test]
    fn a_ring_starts_at_its_lowest_id() {
        let named = selection(&[
            record("Q", &["P"]),
            record("P", &["R"]),
            record("R", &["Q"]),
        ]);
        assert_eq!(ids(&order(&named)), ["P", "R", "Q"]);
        // Two referring to one: it waits for both.
        let named = selection(&[record("X", &["H"]), record("Y", &["H"]), record("H", &[])]);
        assert_eq!(ids(&order(&named)), ["X", "Y", "H"]);
    }

    #[test]
    fn a_reference_into_another_document_is_no_order() {
        let mut linked = record("A", &["Z"]);
        linked.references[0].doc = Some(DocRef {
            id: i("other"),
            version: 1,
        });
        let named = selection(&[linked, record("Z", &[])]);
        assert_eq!(ids(&order(&named)), ["A", "Z"]);
        let named = selection(&[record("A", &[]), record("Z", &["A"])]);
        assert_eq!(ids(&order(&named)), ["Z", "A"]);
    }

    fn change(piece: &str, before: Option<&str>, after: Option<&str>) -> Change {
        Change {
            piece: i(piece),
            before: before.map(i),
            after: after.map(i),
        }
    }

    #[test]
    fn a_piece_changed_twice_is_one_change_from_its_first_before_to_its_last_after() {
        let mut gathered = Gathered::default();
        gathered.add(Applied {
            changes: vec![
                change("R-1", Some("h1"), Some("h2")),
                change("A", Some("a"), None),
            ],
            claims: vec![ClaimChange {
                piece: i("A"),
                claim: None,
            }],
            ..Applied::default()
        });
        gathered.add(Applied {
            changes: vec![
                change("B", Some("b"), None),
                change("R-1", Some("h2"), Some("h3")),
                change("R-2", Some("k1"), Some("k2")),
            ],
            claims: vec![
                ClaimChange {
                    piece: i("B"),
                    claim: None,
                },
                ClaimChange {
                    piece: i("A"),
                    claim: None,
                },
            ],
            ..Applied::default()
        });
        gathered.add(Applied {
            changes: vec![change("R-2", Some("k2"), Some("k1"))],
            ..Applied::default()
        });
        let applied = gathered.done();
        assert_eq!(
            applied.changes,
            [
                change("R-1", Some("h1"), Some("h3")),
                change("A", Some("a"), None),
                change("B", Some("b"), None),
            ]
        );
        assert_eq!(
            applied
                .claims
                .iter()
                .map(|c| c.piece.as_str())
                .collect::<Vec<_>>(),
            ["A", "B"]
        );
    }

    #[test]
    fn a_request_names_each_element_once_and_some() {
        let read = |elements: &[&str]| {
            super::named(&Args {
                elements: elements.iter().map(|s| (*s).to_owned()).collect(),
            })
        };
        assert_eq!(
            read(&[]).unwrap_err(),
            "Choose the elements to delete first."
        );
        assert_eq!(read(&["W-2", "W-1", "W-2"]).unwrap().len(), 2);
        assert_eq!(
            read(&["no way"]).unwrap_err(),
            "\"no way\" is not an element's ID."
        );
        let many: Vec<String> = (0..=super::MOST_DELETED)
            .map(|n| format!("E-{n}"))
            .collect();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        assert_eq!(
            read(&refs).unwrap_err(),
            "At most 10000 elements are deleted at once."
        );
        assert_eq!(read(&refs[1..]).unwrap().len(), super::MOST_DELETED);
    }
}
