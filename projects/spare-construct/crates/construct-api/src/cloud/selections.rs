//! The commands that save, rename, change and delete saved selections (A234; construct-standard,
//! the page's sheet, section 4, line 7). They go through the same edit log as `element.*`, with the
//! same access check (`model.edit`) and the same claims, so two people never write one saved
//! selection at once and one person's edits land in log order. Each is checked with
//! [`construct_selections`]' own rules, against the document's saved selections, and writes the one
//! record that changed. A refusal is the command's result, in that crate's words, and changes
//! nothing. Nothing here reads a clock.
//!
//! | Command | Arguments | What it does |
//! | --- | --- | --- |
//! | `selection.save` | `selection` (a new ID), `name`, `members` (element IDs) | A new saved selection; a name another has is refused |
//! | `selection.rename` | `selection`, `name` | Renames it |
//! | `selection.set` | `selection`, `members` | Makes these its members, in place of its own: the real program's "replace it with this selection", and the Edit Selection Set mode's Finish; none is allowed, and it stays |
//! | `selection.delete` | `selection` | Deletes it |
//!
//! A member is an element of the document now: not a type, the parameter table or a saved
//! selection. One deleted later stays in the record, and the page chooses only the members still
//! in the model (construct-selections). Undo and redo cover each command as an ordinary step
//! ([`crate::cloud::undo`]); one that would leave two saved selections of one name is turned back
//! ([`SelectionTool`]'s undo rules). `element.*` refuses a saved selection's record, as it does every
//! record with no shape, and `element.delete` of one names `selection.delete`.

use crate::cloud::elements::write_record;
use crate::cloud::tool::{Deletion, Tool};
use construct_model::element::Element;
use construct_regen::parameters::{self as records, TYPE_KIND};
use construct_selections::{SET_KIND, SelectionError, SelectionSet, SelectionSets};
use kit_core::Id;
use kit_ops::{Change, Claim, Edit};
use kit_store::{Place, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Context as Ordered, Outcome, claims};
use serde::Deserialize;

/// Every command here.
pub const COMMANDS: [&str; 4] = [
    "selection.save",
    "selection.rename",
    "selection.set",
    "selection.delete",
];

/// Whether a command is one of these.
#[must_use]
pub fn is_command(cmd: &str) -> bool {
    COMMANDS.contains(&cmd)
}

/// The saved selection tool ([`Tool`]): a document's saved selections.
pub struct SelectionTool;

impl Tool for SelectionTool {
    const NAME: &'static str = "selection";
    const COMMANDS: &'static [&'static str] = &COMMANDS;

    async fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        context: &kit_sync::Context<'_>,
        edit: &Edit,
        claim_ms: u64,
    ) -> Result<Outcome, StoreError> {
        apply(txn, project, context, edit, claim_ms).await
    }

    // A saved selection is deleted with its own command.
    fn deletion(record: &Element) -> Option<Deletion> {
        (record.kind == SET_KIND).then(|| Deletion::by("selection.delete", "selection", record))
    }

    // An undo of a rename, or of a delete, could bring back a name another saved selection has
    // taken since: the document's saved selections are read again whenever one was written.
    async fn undo_rules<T: Txn>(
        txn: &mut T,
        project: &Id,
        document: &Id,
        written: &[Element],
        _deleted: &[Id],
        _whole: bool,
    ) -> Result<Result<(), String>, StoreError> {
        if !written.iter().any(|record| record.kind == SET_KIND) {
            return Ok(Ok(()));
        }
        let all = records::read_document(txn, project, document).await?;
        Ok(
            SelectionSets::from_records(all.values().map(|(_, record)| record))
                .map(|_| ())
                .map_err(|e| e.to_string()),
        )
    }
}

/// The arguments of every command here; each uses some of them.
#[derive(Deserialize, Default)]
struct Args {
    #[serde(default, with = "kit_ops::id::option")]
    selection: Option<Id>,
    name: Option<String>,
    members: Option<Vec<String>>,
}

/// The part of a person's row a claim needs.
#[derive(Deserialize)]
struct Named {
    name: String,
}

/// What a command is run against: the store, where, who, and when the orderer says it is.
struct Run<'a, T: Txn> {
    txn: &'a mut T,
    project: &'a Id,
    document: &'a Id,
    edit: &'a Edit,
    now_ms: u64,
    claim_ms: u64,
}

/// A command's answer: a store failure, or the command's own result.
type Answer = Result<Outcome, StoreError>;

fn why(error: &SelectionError) -> String {
    error.to_string()
}

fn need<T>(value: Option<T>, what: &str) -> Result<T, String> {
    value.ok_or_else(|| format!("That edit needs {what}."))
}

impl<T: Txn> Run<'_, T> {
    /// The claim this person takes on a piece, or who else holds it.
    async fn claim(&mut self, piece: &Id) -> Result<Result<Claim, String>, StoreError> {
        let holder = claims::held_by_another(
            self.txn,
            self.project,
            self.document,
            piece,
            &self.edit.person,
            self.now_ms,
        )
        .await?;
        if let Some(claim) = holder {
            return Ok(Err(format!("{} is working on this.", claim.name)));
        }
        let person: Option<Named> =
            read_row(self.txn, &Place::Person(self.edit.person.clone()).key()).await?;
        let name = person.map_or_else(|| self.edit.person.to_string(), |person| person.name);
        Ok(Ok(Claim {
            person: self.edit.person.clone(),
            name,
            // milliseconds since 1970 plus a claim's length: far below u64::MAX
            until_ms: self.now_ms.saturating_add(self.claim_ms),
        }))
    }

    /// Writes one record whose piece this person claims, as one command's whole result.
    async fn put_claimed(&mut self, record: &Element, before: Option<Id>) -> Answer {
        let claim = match self.claim(&record.id).await? {
            Ok(claim) => claim,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let hash = write_record(self.txn, self.project, record).await?;
        let pointer = Place::Piece {
            project: self.project.clone(),
            document: self.document.clone(),
            piece: record.id.clone(),
        };
        self.txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
        let claim = claims::take(self.txn, self.project, self.document, &record.id, claim).await?;
        Ok(Ok(Applied {
            changes: vec![Change {
                piece: record.id.clone(),
                before,
                after: Some(hash),
            }],
            claims: vec![claim],
            ..Applied::default()
        }))
    }

    /// Deletes one piece this person claims: its pointer goes and its claim is let go.
    async fn delete_claimed(&mut self, id: &Id, hash: Id) -> Answer {
        if let Err(refusal) = self.claim(id).await? {
            return Ok(Err(refusal));
        }
        let pointer = Place::Piece {
            project: self.project.clone(),
            document: self.document.clone(),
            piece: id.clone(),
        };
        self.txn.delete(pointer.key()).await?;
        let released = claims::release(self.txn, self.project, self.document, id).await?;
        Ok(Ok(Applied {
            changes: vec![Change {
                piece: id.clone(),
                before: Some(hash),
                after: None,
            }],
            claims: vec![released],
            ..Applied::default()
        }))
    }

    /// The members asked for, each an element of the document now that can be chosen.
    async fn members(
        &mut self,
        asked: Option<Vec<String>>,
    ) -> Result<Result<Vec<Id>, String>, StoreError> {
        let asked = match need(asked, "the elements to save") {
            Ok(asked) => asked,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let mut members = Vec::with_capacity(asked.len());
        for text in asked {
            let Ok(id) = Id::parse(&text) else {
                return Ok(Err(format!("{text:?} is not an element's ID.")));
            };
            match records::read_element(self.txn, self.project, self.document, &id).await? {
                None => return Ok(Err(format!("There is no element {id} in this model."))),
                Some((_, record))
                    if record.kind == TYPE_KIND
                        || record.kind == records::TABLE_KIND
                        || record.kind == SET_KIND =>
                {
                    return Ok(Err(format!(
                        "{id} is not an element that can be chosen, so it can't be saved."
                    )));
                }
                Some(_) => members.push(id),
            }
        }
        Ok(Ok(members))
    }
}

/// The document's saved selections, and their records by ID with their hashes.
async fn read_sets<T: Txn>(
    run: &mut Run<'_, T>,
) -> Result<Result<(SelectionSets, Vec<(Id, Element)>), String>, StoreError> {
    let all = records::read_document(run.txn, run.project, run.document).await?;
    let found: Vec<(Id, Element)> = all
        .into_values()
        .filter(|(_, record)| record.kind == SET_KIND)
        .collect();
    Ok(
        SelectionSets::from_records(found.iter().map(|(_, record)| record))
            .map(|sets| (sets, found))
            .map_err(|e| why(&e)),
    )
}

/// The hash of a saved selection's record now.
fn hash_of(found: &[(Id, Element)], id: &Id) -> Option<Id> {
    found
        .iter()
        .find(|(_, record)| &record.id == id)
        .map(|(hash, _)| hash.clone())
}

/// Runs one of these commands.
///
/// # Errors
///
/// A store error; a command that cannot be made is the outcome's error instead.
pub async fn apply<T: Txn>(
    txn: &mut T,
    project: &Id,
    context: &Ordered<'_>,
    edit: &Edit,
    claim_ms: u64,
) -> Result<Outcome, StoreError> {
    let args: Args = match serde_json::from_value(edit.args.clone()) {
        Ok(args) => args,
        Err(e) => return Ok(Err(format!("That edit isn't valid: {e}"))),
    };
    let mut run = Run {
        txn,
        project,
        document: &edit.target,
        edit,
        now_ms: context.now_ms,
        claim_ms,
    };
    let (sets, found) = match read_sets(&mut run).await? {
        Ok(read) => read,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let id = match need(args.selection.clone(), "a saved selection") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    match edit.cmd.as_str() {
        "selection.save" => save(&mut run, sets, id, args).await,
        "selection.rename" | "selection.set" | "selection.delete" => {
            let Some(hash) = hash_of(&found, &id) else {
                return Ok(Err(why(&SelectionError::UnknownSet(id))));
            };
            change(&mut run, sets, id, hash, args).await
        }
        other => Ok(Err(format!("Unknown command {other}."))),
    }
}

async fn save<T: Txn>(run: &mut Run<'_, T>, mut sets: SelectionSets, id: Id, args: Args) -> Answer {
    if records::read_element(run.txn, run.project, run.document, &id)
        .await?
        .is_some()
    {
        return Ok(Err("That element already exists.".to_owned()));
    }
    let name = match need(args.name, "a name") {
        Ok(name) => name,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let members = match run.members(args.members).await? {
        Ok(members) => members,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let made = SelectionSet::new(id, &name, members).and_then(|set| {
        sets.add(set.clone())?;
        Ok(set)
    });
    match made {
        Ok(set) => run.put_claimed(&set.to_record(run.document), None).await,
        Err(e) => Ok(Err(why(&e))),
    }
}

async fn change<T: Txn>(
    run: &mut Run<'_, T>,
    mut sets: SelectionSets,
    id: Id,
    hash: Id,
    args: Args,
) -> Answer {
    let changed = match run.edit.cmd.as_str() {
        "selection.delete" => return run.delete_claimed(&id, hash).await,
        "selection.rename" => match need(args.name, "a name") {
            Ok(name) => sets.rename(&id, &name).cloned(),
            Err(refusal) => return Ok(Err(refusal)),
        },
        _ => match run.members(args.members).await? {
            Ok(members) => sets.set_members(&id, members).cloned(),
            Err(refusal) => return Ok(Err(refusal)),
        },
    };
    match changed {
        Ok(set) => {
            run.put_claimed(&set.to_record(run.document), Some(hash))
                .await
        }
        Err(e) => Ok(Err(why(&e))),
    }
}
