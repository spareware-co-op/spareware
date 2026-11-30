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
//! - The index is complete only if every built row was written with it. A project regenerated
//!   from the start of its log is, and says so in its [`Place::ShownVersion`] row, written in the
//!   transaction that takes the first step. A project whose rows were made before the index
//!   existed (a store upgraded in place, a backup taken before) has built rows and no such row:
//!   [`ready`] says it is not, [`build`] makes the index from its built rows in one transaction
//!   that also holds the regeneration cursor, so a pass that commits meanwhile makes one of the
//!   two start again, and [`build_missing`] does it for every project when a server starts. Until
//!   then the server's route says the index is not built, in words, and never answers "not
//!   found" for a display that is there.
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
use std::collections::{BTreeMap, BTreeSet};

/// The version of the index's rows. Rows written under another version are not trusted: the index
/// is made again from the built rows.
pub const VERSION: u32 = 1;

/// The most tries at making the index while passes of the regenerator keep committing.
const TRIES: usize = 8;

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

/// Says the index of `project` is written with every built row from here on: called in the
/// transaction that takes a pass's first step from the start of the log, when no built row exists
/// that it did not write.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn mark<T: Txn>(txn: &mut T, project: &Id) -> Result<(), StoreError> {
    let key = Place::ShownVersion {
        project: project.clone(),
    }
    .key();
    txn.put(key, to_row(&VERSION)?).await
}

/// Whether the index of `project` can be trusted: it is marked with this [`VERSION`], or
/// regeneration has not begun, so no built row exists for it to lack.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn ready<R: Reader>(reader: &mut R, project: &Id) -> Result<bool, StoreError> {
    let cursor = Place::Regenerated {
        project: project.clone(),
    };
    let through: u64 = read_row(reader, &cursor.key()).await?.unwrap_or(0);
    if through == 0 {
        return Ok(true);
    }
    let version = Place::ShownVersion {
        project: project.clone(),
    };
    let marked: Option<u32> = read_row(reader, &version.key()).await?;
    Ok(marked == Some(VERSION))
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
/// marks it. The regeneration cursor is written back as it was read, so a pass that commits
/// before `txn` does makes the store refuse one of the two ([`StoreError::Conflict`]). Returns
/// how many built rows it listed.
///
/// # Errors
///
/// A [`StoreError`] when the store fails or a built row cannot be read.
pub async fn build_in<T: Txn>(txn: &mut T, project: &Id) -> Result<usize, StoreError> {
    let cursor = Place::Regenerated {
        project: project.clone(),
    }
    .key();
    let held = txn.get(&cursor).await?;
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
    mark(txn, project).await?;
    if let Some(held) = held {
        txn.put(cursor, held).await?;
    }
    Ok(listed)
}

/// Makes the index of `project` from its built rows unless it is [`ready`]. True when it did.
///
/// # Errors
///
/// A [`StoreError`] when the store fails, or when passes of the regenerator kept committing
/// through every try.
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

/// Makes the index of every project that lacks one ([`build`]), as a server does when it starts.
/// Returns the projects it made one for.
///
/// # Errors
///
/// A [`StoreError`] as [`build`] gives.
pub async fn build_missing<K: Kv>(kv: &K) -> Result<Vec<Id>, StoreError> {
    let mut snapshot = kv.snapshot().await?;
    let projects: Vec<Project> = scan_rows(&mut snapshot, &list::projects()).await?;
    let mut made = Vec::new();
    for project in projects {
        if build(kv, &project.id).await? {
            made.push(project.id);
        }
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
                    the server makes it when it starts)"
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
