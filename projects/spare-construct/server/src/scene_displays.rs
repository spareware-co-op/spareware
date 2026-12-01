//! Several displays by their content hashes in one request, for the 3D view of a whole model
//! (piece A118): the batch form of [`crate::scene_display`].
//!
//! Why. A display is served only to a reader of a model whose own built rows name its hash, and
//! that check reads the model's built rows (one scan). Asked for one display at a time, a whole
//! model of thousands of displays costs thousands of scans of thousands of rows: on a busy
//! machine that, not the displays, was what the airport rebuild waited for. This route does one
//! scan for up to [`MOST_DISPLAYS`] displays, and is one request where the other was that many.
//!
//! What it promises: `GET .../displays?hashes=h1,h2,...` answers one JSON object, each hash
//! (as asked, once) with its display's bytes exactly as [`crate::scene_display`] serves them,
//! checked against the hash on the way out. A hash that no built row of the model names, or that
//! has nothing stored, is [`Refusal::NotFound`] for the whole request, with nothing of the others
//! (the same words for a hash of another model as for one never stored); more than
//! [`MOST_DISPLAYS`] hashes, or one that is not a hash, is [`Refusal::Bad`]. The answer for a
//! set of hashes never changes, so a browser may keep it for ever. Behind the same sign-in and
//! the same `model.read` right as the single route.
//!
//! Depends on [`crate::service`], [`crate::scene_display`] and construct-model's rows. Not interim.

use crate::http::{ApiError, Me, Shared, id};
use crate::scene_display::kept_for_ever;
use crate::service::{Refusal, Service};
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::response::Response;
use axum::routing::get;
use construct_api::cloud::Target;
use construct_model::keys::{Place, list};
use construct_model::rows::{BuiltElement, BuiltResult, Stored};
use kit_core::Id;
use kit_store::{FileStore, Kv, read_row, scan_rows};
use serde::Deserialize;
use std::collections::BTreeSet;

/// How many displays one request may name.
pub const MOST_DISPLAYS: usize = 64;

/// Reads the hashes of a request: ids separated by commas, each once, in order.
///
/// # Errors
///
/// [`Refusal::Bad`] when one is not an id, or there are more than [`MOST_DISPLAYS`].
pub fn parse_hashes(text: &str) -> Result<Vec<Id>, Refusal> {
    let mut found = BTreeSet::new();
    for word in text.split(',').filter(|word| !word.is_empty()) {
        let hash = Id::parse(word)
            .map_err(|_| Refusal::Bad(format!("'{word}' is not a display's hash.")))?;
        found.insert(hash);
        if found.len() > MOST_DISPLAYS {
            return Err(Refusal::Bad(format!(
                "That asks for more than {MOST_DISPLAYS} displays."
            )));
        }
    }
    Ok(found.into_iter().collect())
}

impl<K: Kv, F: FileStore> Service<K, F> {
    /// The bytes of each of the displays named by `hashes`, in the order given.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, or the store fails or the bytes do
    /// not match their hash; [`Refusal::NotFound`] when no built row of this model refers to one
    /// of `hashes`, or none is stored under it.
    pub async fn scene_displays(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
        hashes: &[Id],
    ) -> Result<Vec<(Id, Vec<u8>)>, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        let mut snapshot = self.kv.snapshot().await?;
        // One pass over the model's built rows names every display it may serve.
        let built: Vec<BuiltElement> =
            scan_rows(&mut snapshot, &list::built(project, model)).await?;
        let named: BTreeSet<&Id> = built
            .iter()
            .filter_map(|row| match &row.result {
                BuiltResult::Shape { displays, .. } => Some(displays),
                BuiltResult::Failed { .. } => None,
            })
            .flatten()
            .map(|display| &display.id)
            .collect();
        let mut found = Vec::with_capacity(hashes.len());
        for hash in hashes {
            if !named.contains(hash) {
                return Err(Refusal::NotFound);
            }
            let place = Place::Display {
                project: project.clone(),
                id: hash.clone(),
            };
            let stored: Option<Stored> = read_row(&mut snapshot, &place.key()).await?;
            let stored = stored.ok_or(Refusal::NotFound)?;
            found.push((hash.clone(), self.regen.read_bytes(&stored, hash).await?));
        }
        Ok(found)
    }
}

/// The answer as one JSON object, each display's own bytes under its hash (they are JSON, and were
/// checked against their hash, so they are joined as they are).
#[must_use]
pub fn joined(displays: &[(Id, Vec<u8>)]) -> Vec<u8> {
    let room = displays.iter().fold(2_usize, |sum, (_, bytes)| {
        sum.saturating_add(bytes.len()).saturating_add(72)
    });
    let mut out = Vec::with_capacity(room);
    out.push(b'{');
    for (n, (hash, bytes)) in displays.iter().enumerate() {
        if n > 0 {
            out.push(b',');
        }
        out.push(b'"');
        out.extend_from_slice(hash.as_str().as_bytes());
        out.extend_from_slice(b"\":");
        out.extend_from_slice(bytes);
    }
    out.push(b'}');
    out
}

#[derive(Deserialize)]
struct DisplaysQuery {
    hashes: String,
}

async fn displays(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
    Query(q): Query<DisplaysQuery>,
) -> Result<Response, ApiError> {
    let wanted = parse_hashes(&q.hashes)?;
    let found = app
        .service
        .scene_displays(&person, &id(&project)?, &id(&model)?, &wanted)
        .await?;
    Ok(kept_for_ever(joined(&found)))
}

/// This route, for the server to merge into its own.
pub fn routes() -> Router<Shared> {
    Router::new().route(
        "/api/projects/{project}/models/{model}/displays",
        get(displays),
    )
}
