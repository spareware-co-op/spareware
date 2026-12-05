//! What the page's project browser is told of a project or a model beyond its row: a project's
//! number, and who put a project or a model in the bin and when. Kept apart from the rows they
//! describe (construct-model's FORMAT.md), so a row reads as it always did.

use construct_model::keys::{Place, list};
use construct_model::rows::{Binned, Model, Project};
use kit_accounts::rows::Person;
use kit_core::Id;
use kit_store::{Place as KitPlace, Reader, StoreError, read_row};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A project's number: empty text for none.
///
/// # Errors
///
/// A store error.
pub async fn number<R: Reader>(reader: &mut R, project: &Id) -> Result<String, StoreError> {
    let number: Option<String> =
        read_row(reader, &Place::ProjectNumber(project.clone()).key()).await?;
    Ok(number.unwrap_or_default())
}

/// A project's row as the page lists it: its own fields and its number (empty text for none).
///
/// # Errors
///
/// A store error.
pub async fn project<R: Reader>(reader: &mut R, row: &Project) -> Result<Value, StoreError> {
    Ok(json!({
        "id": row.id.as_str(),
        "name": row.name,
        "hub": row.hub.as_str(),
        "number": number(reader, &row.id).await?,
    }))
}

/// A project in the bin as an administrator's page lists it: as [`project`], and who put it there
/// and when.
///
/// # Errors
///
/// A store error.
pub async fn project_in_bin<R: Reader>(
    reader: &mut R,
    row: &Project,
    in_bin: &Binned,
) -> Result<Value, StoreError> {
    Ok(json!({
        "id": row.id.as_str(),
        "name": row.name,
        "hub": row.hub.as_str(),
        "number": number(reader, &row.id).await?,
        "binned": binned(reader, in_bin).await?,
    }))
}

/// Who put something in the bin, by name (their ID when they have no row), and when.
///
/// # Errors
///
/// A store error.
pub async fn binned<R: Reader>(reader: &mut R, row: &Binned) -> Result<Value, StoreError> {
    let person: Option<Person> = read_row(reader, &KitPlace::Person(row.by.clone()).key()).await?;
    let by = person.map_or_else(|| row.by.as_str().to_owned(), |person| person.name);
    Ok(json!({ "by": by, "at_ms": row.at_ms }))
}

/// A project's bin row, if it is in the bin.
///
/// # Errors
///
/// A store error.
pub async fn project_bin<R: Reader>(
    reader: &mut R,
    project: &Id,
) -> Result<Option<Binned>, StoreError> {
    read_row(reader, &Place::ProjectBinned(project.clone()).key()).await
}

/// Every model of a project in its team's bin, by model.
///
/// # Errors
///
/// A store error, or a bin row that isn't one.
pub async fn models_in_bin<R: Reader>(
    reader: &mut R,
    project: &Id,
) -> Result<BTreeMap<Id, Binned>, StoreError> {
    let mut found = BTreeMap::new();
    for (key, value) in reader.scan(&list::binned_models(project)).await? {
        let Some(Place::ModelBinned { model, .. }) = Place::parse(&key) else {
            return Err(StoreError::Damaged(format!("{key} isn't a bin row")));
        };
        found.insert(model, kit_store::from_row(&value)?);
    }
    Ok(found)
}

/// A model in the bin as the page lists it: its header, and who put it there and when.
///
/// # Errors
///
/// A store error.
pub async fn model_in_bin<R: Reader>(
    reader: &mut R,
    model: &Model,
    row: &Binned,
) -> Result<Value, StoreError> {
    let mut listed = serde_json::to_value(model).map_err(|e| StoreError::Damaged(e.to_string()))?;
    if let Some(fields) = listed.as_object_mut() {
        fields.insert("binned".to_owned(), binned(reader, row).await?);
    }
    Ok(listed)
}
