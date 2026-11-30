//! The display index (piece A119): which elements of a document name a display, kept with their
//! built rows so the server can say whether a model uses a display without reading the model.
//!
//! What it promises:
//! - [`write`] puts one row for each distinct display a built row names, and [`clear`] deletes
//!   exactly the rows a built row's displays would have written. The regenerator calls them in the
//!   transaction that writes or replaces the built row and in the one that deletes it, so the
//!   index and the rows cannot disagree: either both are committed or neither is. Nothing else
//!   writes the table but [`build`], which makes it from the built rows. A failed build names no
//!   display and writes none; a rebuild of a project clears the table with the other derived
//!   tables ([`construct_model::keys::list::derived`]).
//! - The index is complete only if every built row was written with it, and only a server that
//!   writes it can say so. So a project's [`Place::ShownVersion`] row holds the version of the
//!   index's rows and how far regeneration had got ([`Marker`]), and [`advance`] moves it with the
//!   regeneration cursor in the same transaction. [`ready`] trusts the index only while the row
//!   has this [`VERSION`] and the cursor is where the row says: a store whose rows were made
//!   before the index existed (an upgrade in place, a backup taken before), a pass run by a
//!   server that does not keep the index (the cursor moves, the row does not), and a rollout
//!   where such a server ran the first step are all found by that, whenever they are found,
//!   and not only at start. Nothing the index's rows say is believed past that.
//! - [`build`] makes the index from the built rows in one transaction that also holds the
//!   regeneration cursor, so a pass that commits meanwhile makes one of the two start again, and
//!   gives up after a few tries with an error, leaving the index as it was. [`build_missing`] does
//!   it for each project in turn and reports each, so one project that cannot be built (a store
//!   that stays busy, a built row that cannot be read) never stops the others. [`Indexing`] keeps
//!   two builders of one project from running at once.
//! - [`check`] compares the index with the built rows, pair by pair and record by record, for
//!   `Regenerator::verify`.
//! - [`names`] answers whether any built row of a document names a display, from the rows of that
//!   display alone. What it reads is as many small rows as there are elements sharing the display
//!   (every door of one type, one), not every built row of the document. The store's [`Reader`]
//!   has no read that stops after the first row (only whole ranges), so a display shared by many
//!   elements reads them all; each is a key and a record hash, and a browser asks once for each
//!   display, so what a whole model costs is its elements' displays read once between them.
//!
//! A row is `<document>/<display>/<element>`, valued with the record hash the element was built
//! from, as an area row is, so a reader of the store can see which record it came from.
//!
//! Depends on construct-model's rows and keys and kit-store. Nothing here is interim.

use construct_model::keys::{Place, list};
use construct_model::rows::{BuiltElement, BuiltResult, Project};
use kit_core::Id;
use kit_store::{Kv, Reader, StoreError, Txn, from_row, read_row, scan_rows, to_row};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

/// The version of the index's rows. Rows written under another version are not trusted: the index
/// is made again from the built rows.
pub const VERSION: u32 = 1;

/// The most tries at making the index while passes of the regenerator keep committing.
const TRIES: usize = 8;

/// What a project's [`Place::ShownVersion`] row holds: the version of the index's rows, and the
/// regeneration cursor they were complete at.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marker {
    /// The version of the index's rows ([`VERSION`]).
    pub version: u32,
    /// How far through the project's log regeneration had got, which the index was complete at.
    pub through: u64,
}

/// The displays a built row names, each once (two levels of detail may share one).
fn shown(row: &BuiltElement) -> BTreeSet<&Id> {
    match &row.result {
        BuiltResult::Shape { displays, .. } => displays.iter().map(|display| &display.id).collect(),
        BuiltResult::Failed { .. } => BTreeSet::new(),
    }
}

fn place(project: &Id, document: &Id, display: &Id, element: &Id) -> Place {
    Place::Shown {
        project: project.clone(),
        document: document.clone(),
        display: display.clone(),
        element: element.clone(),
    }
}

fn marker_key(project: &Id) -> kit_store::Key {
    Place::ShownVersion {
        project: project.clone(),
    }
    .key()
}

fn cursor_key(project: &Id) -> kit_store::Key {
    Place::Regenerated {
        project: project.clone(),
    }
    .key()
}

/// Deletes the index rows of the built row `old` of `element`, before it is replaced or deleted.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn clear<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    element: &Id,
    old: &BuiltElement,
) -> Result<(), StoreError> {
    for display in shown(old) {
        txn.delete(place(project, document, display, element).key())
            .await?;
    }
    Ok(())
}

/// Writes the index rows of the built row `row` of `element`, as it is written.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn write<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    element: &Id,
    row: &BuiltElement,
) -> Result<(), StoreError> {
    for display in shown(row) {
        let key = place(project, document, display, element).key();
        txn.put(key, to_row(&row.input.as_str())?).await?;
    }
    Ok(())
}

/// Moves the project's [`Marker`] from where the cursor was (`through`) to where this transaction
/// moves it (`to`), when the index was complete at `through`: from the start of the log (every
/// built row from there on is written with its index rows) or with a marker that says so. Else it
/// leaves the marker as it is, which no longer matches the cursor.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn advance<T: Txn>(
    txn: &mut T,
    project: &Id,
    through: u64,
    to: u64,
) -> Result<(), StoreError> {
    let held: Option<Marker> = read_row(txn, &marker_key(project)).await?;
    let complete = through == 0
        || held
            == Some(Marker {
                version: VERSION,
                through,
            });
    if complete {
        let marker = Marker {
            version: VERSION,
            through: to,
        };
        txn.put(marker_key(project), to_row(&marker)?).await?;
    }
    Ok(())
}

/// Whether the index of `project` can be trusted: its marker has this [`VERSION`] and says the
/// index was complete where the cursor is now, or regeneration has not begun, so no built row
/// exists for it to lack.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn ready<R: Reader>(reader: &mut R, project: &Id) -> Result<bool, StoreError> {
    let through: u64 = read_row(reader, &cursor_key(project)).await?.unwrap_or(0);
    if through == 0 {
        return Ok(true);
    }
    let held: Option<Marker> = read_row(reader, &marker_key(project)).await?;
    Ok(held
        == Some(Marker {
            version: VERSION,
            through,
        }))
}

/// Whether any built row of `document` names `display`.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn names<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    display: &Id,
) -> Result<bool, StoreError> {
    Ok(!reader
        .scan(&list::shown(project, document, display))
        .await?
        .is_empty())
}

/// Makes the index of `project` from its built rows in `txn`, replacing every row it held, and
/// marks it at the cursor. The cursor is written back as it was read, so a pass that commits
/// before `txn` does makes the store refuse one of the two ([`StoreError::Conflict`]). Returns
/// how many built rows it listed.
///
/// # Errors
///
/// A [`StoreError`] when the store fails or a built row cannot be read.
pub async fn build_in<T: Txn>(txn: &mut T, project: &Id) -> Result<usize, StoreError> {
    let cursor = cursor_key(project);
    let held = txn.get(&cursor).await?;
    let through: u64 = match &held {
        Some(bytes) => from_row(bytes)?,
        None => 0,
    };
    for (key, _) in txn.scan(&list::shown_all(project)).await? {
        txn.delete(key).await?;
    }
    let mut listed = 0_usize;
    for (key, value) in txn.scan(&list::built_all(project)).await? {
        let Some(Place::Built {
            document, element, ..
        }) = Place::parse(&key)
        else {
            return Err(StoreError::Damaged(format!("{key} is not a built row")));
        };
        let row: BuiltElement = from_row(&value)?;
        write(txn, project, &document, &element, &row).await?;
        listed = listed.saturating_add(1);
    }
    let marker = Marker {
        version: VERSION,
        through,
    };
    txn.put(marker_key(project), to_row(&marker)?).await?;
    if let Some(held) = held {
        txn.put(cursor, held).await?;
    }
    Ok(listed)
}

/// Makes the index of `project` from its built rows unless it is [`ready`]. True when it did.
///
/// # Errors
///
/// A [`StoreError`] when the store fails or a built row cannot be read, or when passes of the
/// regenerator kept committing through every try ([`StoreError::Unavailable`]). The index is then
/// as it was.
pub async fn build<K: Kv>(kv: &K, project: &Id) -> Result<bool, StoreError> {
    for _ in 0..TRIES {
        let mut txn = kv.begin().await?;
        if ready(&mut txn, project).await? {
            txn.rollback().await?;
            return Ok(false);
        }
        if let Err(e) = build_in(&mut txn, project).await {
            let _ = txn.rollback().await;
            return Err(e);
        }
        match txn.commit().await {
            Ok(()) => return Ok(true),
            Err(StoreError::Conflict) => {}
            Err(e) => return Err(e),
        }
    }
    Err(StoreError::Unavailable(
        "this project is being regenerated too often to index its displays".to_owned(),
    ))
}

/// The projects whose index is being built now, so that two requests, or a request and the
/// server's own sweep, do not each scan every built row of one project. Clones share the set.
#[derive(Clone, Default)]
pub struct Indexing(Arc<Mutex<BTreeSet<Id>>>);

/// The right to build one project's index, given back when it is dropped.
pub struct Busy {
    set: Arc<Mutex<BTreeSet<Id>>>,
    project: Id,
}

impl Indexing {
    /// The right to build `project`'s index, or nothing when someone holds it.
    #[must_use]
    pub fn begin(&self, project: &Id) -> Option<Busy> {
        let mut set = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        set.insert(project.clone()).then(|| Busy {
            set: self.0.clone(),
            project: project.clone(),
        })
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.set
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.project);
    }
}

/// What [`build_missing`] did for one project.
#[derive(Debug)]
pub enum Made {
    /// It had no usable index and has one now.
    Built,
    /// It had one.
    AlreadyBuilt,
    /// Another builder holds it; nothing was done.
    InFlight,
    /// It could not be built: the store failed, stayed busy, or a built row cannot be read. Its
    /// index is as it was.
    Failed(StoreError),
}

/// Makes the index of every project that lacks one ([`build`]), one project at a time, and says
/// what happened to each. A project that fails is reported and the rest go on.
///
/// # Errors
///
/// A [`StoreError`] when the list of projects cannot be read.
pub async fn build_missing<K: Kv>(
    kv: &K,
    indexing: &Indexing,
) -> Result<Vec<(Id, Made)>, StoreError> {
    let mut snapshot = kv.snapshot().await?;
    let projects: Vec<Project> = scan_rows(&mut snapshot, &list::projects()).await?;
    let mut made = Vec::new();
    for project in projects {
        let Some(_busy) = indexing.begin(&project.id) else {
            made.push((project.id, Made::InFlight));
            continue;
        };
        let did = match build(kv, &project.id).await {
            Ok(true) => Made::Built,
            Ok(false) => Made::AlreadyBuilt,
            Err(e) => Made::Failed(e),
        };
        made.push((project.id, did));
    }
    Ok(made)
}

/// Whether the index of `project` is exactly what its built rows give: marked, one row for each
/// display each built row names and no other, each valued with the record the element was built
/// from. For `Regenerator::verify`.
///
/// # Errors
///
/// What differs, or could not be read, in words.
pub async fn check<R: Reader>(reader: &mut R, project: &Id) -> Result<(), String> {
    let fault = |e: StoreError| e.to_string();
    if !ready(reader, project).await.map_err(fault)? {
        return Err(
            "the display index is not built (spare-server regenerate makes it, and \
                    the server makes it when it finds it missing)"
                .to_owned(),
        );
    }
    let mut wanted = BTreeMap::new();
    for (key, value) in reader
        .scan(&list::built_all(project))
        .await
        .map_err(fault)?
    {
        let Some(Place::Built {
            document, element, ..
        }) = Place::parse(&key)
        else {
            return Err(format!("{key} is not a built row"));
        };
        let row: BuiltElement = from_row(&value).map_err(fault)?;
        for display in shown(&row) {
            let at = place(project, &document, display, &element).key();
            let record = to_row(&row.input.as_str()).map_err(fault)?;
            wanted.insert(at.as_str().to_owned(), record);
        }
    }
    let mut held = BTreeMap::new();
    for (key, value) in reader
        .scan(&list::shown_all(project))
        .await
        .map_err(fault)?
    {
        held.insert(key.as_str().to_owned(), value);
    }
    if let Some(key) = wanted.keys().find(|key| !held.contains_key(*key)) {
        return Err(format!("{key}: the display index lacks it"));
    }
    if let Some(key) = held.keys().find(|key| !wanted.contains_key(*key)) {
        return Err(format!("{key}: no built row names it"));
    }
    if let Some(key) = wanted.keys().find(|key| wanted.get(*key) != held.get(*key)) {
        return Err(format!("{key}: it names another record than its built row"));
    }
    Ok(())
}
