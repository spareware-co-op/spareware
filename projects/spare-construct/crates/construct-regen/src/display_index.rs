//! The display index (piece A119): which elements of a document name a display, kept with their
//! built rows so the server can say whether a model uses a display without reading the model.
//!
//! What it promises:
//! - [`write`] puts one row for each distinct display a built row names, and [`clear`] deletes
//!   exactly the rows a built row's displays would have written. The regenerator calls them in the
//!   transaction that writes or replaces the built row and in the one that deletes it, so the
//!   index and the rows cannot disagree: either both are committed or neither is. Nothing else
//!   writes the table. A failed build names no display and writes none; a rebuild of a project
//!   clears the table with the other derived tables ([`construct_model::keys::list::derived`]).
//! - [`names`] answers whether any built row of a document names a display, from the rows of that
//!   display alone. What it reads is as many small rows as there are elements sharing the display
//!   (every door of one type, one), not every built row of the document.
//!
//! A row is `<document>/<display>/<element>`, valued with the record hash the element was built
//! from, as an area row is, so a reader of the store can see which record it came from.
//!
//! Depends on construct-model's rows and keys and kit-store. Nothing here is interim.

use construct_model::keys::{Place, list};
use construct_model::rows::{BuiltElement, BuiltResult};
use kit_core::Id;
use kit_store::{Reader, StoreError, Txn, to_row};
use std::collections::BTreeSet;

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
