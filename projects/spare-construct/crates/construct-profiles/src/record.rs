//! A profile in a document, and the profiles a member's recipe is handed.
//!
//! **The record.** A profile is a record of kind [`KIND`] of its own, as a family in a document is:
//! its element id the profile's id, its name the profile's name, at level 0 and placement
//! `{0,0,0}` with no references, its recipe `construct` / [`KIND`] with no arguments, and its
//! text ([`Profile::to_text`]) in `props` under [`SHAPE_KEY`]. It has no shape of its own.
//! [`record`] writes it and [`read_record`] reads it strictly.
//!
//! **The recipe argument.** A member made from profiles names them by id in its own data (a
//! curtain wall type's mullion slot). Before it is built, the regenerator reads each named record
//! as the document stands and hands the member's recipe [`PROFILES_ARG`]: an object from each id
//! to the profile's text, or `null` for one the document does not hold ([`with_profiles`]). The
//! builders read the profiles from it ([`profile_in`]), so a builder reads no document; the
//! regenerator lists every id in it among what the member reads ([`ids_in`]), so a change to a
//! profile, or a profile made under a missing id, builds the member again.

use crate::error::ProfileError;
use crate::shape::Profile;
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use kit_core::Id;
use serde_json::Value as Json;
use std::collections::BTreeMap;

/// The kind of a profile's record, and its recipe's operation.
pub const KIND: &str = "profile";

/// The props key of a profile's text in its record.
pub const SHAPE_KEY: &str = "@profile.shape";

/// The recipe argument a member is handed its profiles in.
pub const PROFILES_ARG: &str = "profiles";

/// A document's record of the profile `id` named `name`, as the module header says.
///
/// # Errors
/// [`ProfileError::Malformed`] only if the JSON writer fails, which it does not for a profile.
pub fn record(
    document: &Id,
    id: &Id,
    name: &str,
    profile: &Profile,
) -> Result<Element, ProfileError> {
    let mut props = BTreeMap::new();
    props.insert(SHAPE_KEY.to_owned(), profile.to_text()?);
    Ok(Element {
        id: id.clone(),
        document: document.clone(),
        kind: KIND.to_owned(),
        name: name.to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: Recipe::construct(KIND, BTreeMap::new()),
        props,
        references: Vec::new(),
    })
}

/// Whether `element` is a profile's record.
#[must_use]
pub fn is_record(element: &Element) -> bool {
    element.kind == KIND
}

/// The profile a document's record holds. Strict: anything [`record`] would not write is refused.
///
/// # Errors
/// [`ProfileError::Malformed`] for a record that holds no profile text, or is not as [`record`]
/// writes it; any refusal of [`Profile::from_text`].
pub fn read_record(element: &Element) -> Result<Profile, ProfileError> {
    let named =
        |why: String| ProfileError::Malformed(format!("the profile record {}: {why}", element.id));
    let text = element
        .props
        .get(SHAPE_KEY)
        .ok_or_else(|| named(format!("it holds no {SHAPE_KEY}")))?;
    let profile = Profile::from_text(text).map_err(|e| named(e.to_string()))?;
    if record(&element.document, &element.id, &element.name, &profile)? != *element {
        return Err(named("it is not as it is written".to_owned()));
    }
    Ok(profile)
}

/// `recipe` handed `found`: each id to its profile's text, or `None` for one the document does not
/// hold, under [`PROFILES_ARG`]. With nothing found, `recipe` as it is.
#[must_use]
pub fn with_profiles(recipe: &Recipe, found: &BTreeMap<Id, Option<String>>) -> Recipe {
    if found.is_empty() {
        return recipe.clone();
    }
    let object = found
        .iter()
        .map(|(id, text)| {
            (
                id.as_str().to_owned(),
                text.as_ref()
                    .map_or(Json::Null, |t| Json::String(t.clone())),
            )
        })
        .collect();
    let mut out = recipe.clone();
    out.args
        .insert(PROFILES_ARG.to_owned(), Json::Object(object));
    out
}

/// The ids a recipe was handed under [`PROFILES_ARG`], each as written; none for a recipe handed
/// none.
#[must_use]
pub fn ids_in(recipe: &Recipe) -> Vec<String> {
    recipe
        .args
        .get(PROFILES_ARG)
        .and_then(Json::as_object)
        .map(|object| object.keys().cloned().collect())
        .unwrap_or_default()
}

/// The profile `id` a recipe was handed under [`PROFILES_ARG`].
///
/// # Errors
/// [`ProfileError::Missing`] for one it was not handed or handed as `null` (the document does not
/// hold it); [`ProfileError::Malformed`] for one handed as anything but text, and any refusal of
/// [`Profile::from_text`].
pub fn profile_in(recipe: &Recipe, id: &Id) -> Result<Profile, ProfileError> {
    let handed = recipe
        .args
        .get(PROFILES_ARG)
        .and_then(|found| found.get(id.as_str()));
    match handed {
        None | Some(Json::Null) => Err(ProfileError::Missing(id.clone())),
        Some(Json::String(text)) => Profile::from_text(text),
        Some(_) => Err(ProfileError::Malformed(format!(
            "the profile {id} is handed as something other than its text"
        ))),
    }
}
