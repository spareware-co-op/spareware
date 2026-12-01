//! Several displays by their content hashes in one request, for the 3D view of a whole model
//! (piece A118): the batch form of [`crate::scene_display`].
//!
//! Why. A display is served only to a reader of a model whose own built rows name its hash, and
//! that check reads the model's built rows (one scan). Asked for one display at a time, a whole
//! model of thousands of displays costs thousands of scans of thousands of rows: on a busy
//! machine that, not the displays, was what the airport rebuild waited for. This route does one
//! scan for up to [`MOST_DISPLAYS`] displays, and is one request where the other was that many.
//!
//! What it promises: `GET .../displays?hashes=h1,h2,...` answers one JSON object,
//! `{"found": {hash: display, ...}, "missing": [hash, ...]}`. Each hash asked for (once, in the
//! order it first appears) is in one of the two: `found`, with its display's bytes exactly as
//! [`crate::scene_display`] serves them, checked against the hash on the way out; or `missing`,
//! when no built row of the model names it or nothing is stored under it (the same words for a
//! hash of another model as for one never stored). A hash the model no longer names, as after a
//! rebuild between the page's cells answer and its displays answer, therefore costs the page that
//! one display and not the whole batch; the page asks again for the elements it belonged to. More
//! than [`MOST_DISPLAYS`] hashes, or one that is not a hash, is [`Refusal::Bad`] (400) for the
//! whole request. An answer with nothing missing never changes, so a browser may keep it for ever;
//! one with something missing is not kept (the next ask may find it). Behind the same sign-in and
//! the same `model.read` right as the single route.
//!
//! Depends on [`crate::service`], [`crate::scene_display`] and construct-model's rows. Not interim.

use crate::http::{ApiError, Me, Shared, id};
use crate::scene_display::kept_for_ever;
use crate::service::{Refusal, Service};
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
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

/// Reads the hashes of a request: ids separated by commas, each once, in the order each first
/// appears.
///
/// # Errors
///
/// [`Refusal::Bad`] when one is not an id, or there are more than [`MOST_DISPLAYS`].
pub fn parse_hashes(text: &str) -> Result<Vec<Id>, Refusal> {
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for word in text.split(',').filter(|word| !word.is_empty()) {
        let hash = Id::parse(word)
            .map_err(|_| Refusal::Bad(format!("'{word}' is not a display's hash.")))?;
        if seen.insert(hash.clone()) {
            found.push(hash);
        }
        if found.len() > MOST_DISPLAYS {
            return Err(Refusal::Bad(format!(
                "That asks for more than {MOST_DISPLAYS} displays."
            )));
        }
    }
    Ok(found)
}

/// What a batch found: each display's bytes with its hash, in the order asked, and the hashes the
/// model does not name (or has nothing stored for), in the order asked.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Displayed {
    /// The displays that were found.
    pub found: Vec<(Id, Vec<u8>)>,
    /// The hashes that were not.
    pub missing: Vec<Id>,
}

impl<K: Kv, F: FileStore> Service<K, F> {
    /// The bytes of each of the displays named by `hashes`, in the order given, and the hashes
    /// there is none for.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, or the store fails or the bytes do
    /// not match their hash. A hash no built row of this model refers to, or none is stored
    /// under, is not an error: it is in [`Displayed::missing`].
    pub async fn scene_displays(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
        hashes: &[Id],
    ) -> Result<Displayed, Refusal> {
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
        let mut out = Displayed::default();
        for hash in hashes {
            if !named.contains(hash) {
                out.missing.push(hash.clone());
                continue;
            }
            let place = Place::Display {
                project: project.clone(),
                id: hash.clone(),
            };
            let stored: Option<Stored> = read_row(&mut snapshot, &place.key()).await?;
            let Some(stored) = stored else {
                out.missing.push(hash.clone());
                continue;
            };
            out.found
                .push((hash.clone(), self.regen.read_bytes(&stored, hash).await?));
        }
        Ok(out)
    }
}

/// The answer as one JSON object, each display's own bytes under its hash in `found` (they are
/// JSON, and were checked against their hash, so they are joined as they are) and the hashes not
/// found in `missing`.
#[must_use]
pub fn joined(displayed: &Displayed) -> Vec<u8> {
    let room = displayed.found.iter().fold(48_usize, |sum, (_, bytes)| {
        sum.saturating_add(bytes.len()).saturating_add(72)
    });
    let room = room.saturating_add(displayed.missing.len().saturating_mul(70));
    let mut out = Vec::with_capacity(room);
    out.extend_from_slice(b"{\"found\":{");
    for (n, (hash, bytes)) in displayed.found.iter().enumerate() {
        if n > 0 {
            out.push(b',');
        }
        out.push(b'"');
        out.extend_from_slice(hash.as_str().as_bytes());
        out.extend_from_slice(b"\":");
        out.extend_from_slice(bytes);
    }
    out.extend_from_slice(b"},\"missing\":[");
    for (n, hash) in displayed.missing.iter().enumerate() {
        if n > 0 {
            out.push(b',');
        }
        out.push(b'"');
        out.extend_from_slice(hash.as_str().as_bytes());
        out.push(b'"');
    }
    out.extend_from_slice(b"]}");
    out
}

/// The route's whole work, apart from who is asking: the hashes read from the request's text, the
/// displays found, and the response (kept for ever only when nothing is missing).
///
/// # Errors
///
/// An [`ApiError`] of the [`Refusal`] that [`parse_hashes`] or [`Service::scene_displays`] gave.
pub async fn answer<K: Kv, F: FileStore>(
    service: &Service<K, F>,
    person: &Id,
    project: &Id,
    model: &Id,
    hashes: &str,
) -> Result<Response, ApiError> {
    let wanted = parse_hashes(hashes)?;
    let displayed = service
        .scene_displays(person, project, model, &wanted)
        .await?;
    if displayed.missing.is_empty() {
        return Ok(kept_for_ever(joined(&displayed)));
    }
    Ok((
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        joined(&displayed),
    )
        .into_response())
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
    answer(
        &app.service,
        &person,
        &id(&project)?,
        &id(&model)?,
        &q.hashes,
    )
    .await
}

/// This route, for the server to merge into its own.
pub fn routes() -> Router<Shared> {
    Router::new().route(
        "/api/projects/{project}/models/{model}/displays",
        get(displays),
    )
}
