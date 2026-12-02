//! The document's profiles a member is made from (job 14.1c, CON-A4-F6-P1, piece A126): a recipe
//! whose member names profiles (a curtain wall type's mullions, construct-curtain's
//! `profiles_named`) is handed each of them before it is built, read as the document stands, so a
//! builder reads no document.
//!
//! What it promises:
//! - [`filled`]: a recipe that names no profile is returned as it is; one that names some is
//!   handed construct-profiles' `PROFILES_ARG`, each named id to its record's text, or `null` for
//!   one the document does not hold (the builder then refuses it by name). Each record is read
//!   strictly (construct-profiles' `read_record`): one that does not read is handed as `null` too,
//!   and named in the build's failure as missing.
//! - [`read`]: every id a filled recipe was handed, the ones it lacks too. The regenerator lists
//!   them among what the member reads, so a profile changed, or one made under an id that was
//!   missing, builds every member made from it again.
//!
//! Depends on construct-profiles (the record and the recipe argument), construct-curtain (which
//! profiles a curtain wall names) and the parameters module's reads. Nothing here is interim.

use crate::parameters::{At, read_at};
use construct_model::element::Element;
use construct_model::geometry::{GeometryError, Recipe};
use construct_profiles::{KIND, is_record, read_record, with_profiles};
use kit_core::Id;
use kit_store::{Reader, StoreError};
use std::collections::{BTreeMap, BTreeSet};

/// The profiles a recipe's member names: a curtain wall's type's mullions. Beams (job 18.1) add
/// their own line here when they are made from profiles.
fn named(recipe: &Recipe) -> BTreeSet<Id> {
    construct_curtain::profiles_named(recipe)
}

/// The record of the profile `id` of a document as it stands `at` that state; none when the
/// document does not hold it or its record does not read.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn read_profile_at<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    id: &Id,
    at: At,
) -> Result<Option<Element>, StoreError> {
    Ok(read_at(reader, project, document, KIND, id, at)
        .await?
        .filter(|record| is_record(record) && read_record(record).is_ok()))
}

/// `recipe` handed the profiles its member names, as the module header says.
///
/// # Errors
/// A [`StoreError`] when the store fails. The inner result is never a failure today: a profile
/// the document lacks is the builder's to refuse, by name.
pub async fn filled<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    recipe: Recipe,
    at: At,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    let ids = named(&recipe);
    if ids.is_empty() {
        return Ok(Ok(recipe));
    }
    let mut found = BTreeMap::new();
    for id in ids {
        let text = read_profile_at(reader, project, document, &id, at)
            .await?
            .and_then(|record| record.props.get(construct_profiles::SHAPE_KEY).cloned());
        found.insert(id, text);
    }
    Ok(Ok(with_profiles(&recipe, &found)))
}

/// Every profile id a filled recipe was handed, as the module header says.
#[must_use]
pub fn read(recipe: &Recipe) -> Vec<String> {
    construct_profiles::ids_in(recipe)
}
