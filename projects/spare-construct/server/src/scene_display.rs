//! A display by its content hash, for the 3D view (piece A112, piece 3 of the 3D design): the
//! other half of [`crate::scene_cells`], which names each element's displays by hash.
//!
//! What it promises: the bytes of one stored display, exactly as the regenerator wrote them
//! (JSON: the triangles, the outline, the parts), checked against the hash on the way out, with
//! headers that let a browser keep them for ever. A hash names its bytes and nothing else ever
//! lives under it, so they never change; many elements share one display (every door of one
//! type), so the browser fetches it once. An error is never cached.
//!
//! Behind the same sign-in and the same `model.read` right as `/shape/<id>`. A display is stored
//! once for the whole project, by the hash of its bytes, so unlike a record it has no model to
//! check it against: a person reaches one only by knowing its 256-bit hash, which the cells route
//! gives for a model they may read, and which nobody can guess.
//!
//! Depends on [`crate::service`] and construct-model's rows. Not interim.

use crate::http::{ApiError, FOREVER, Me, Shared, id};
use crate::service::{Refusal, Service};
use axum::Router;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use construct_api::cloud::Target;
use construct_model::keys::Place;
use construct_model::rows::Stored;
use kit_core::Id;
use kit_store::{FileStore, Kv, read_row};

impl<K: Kv, F: FileStore> Service<K, F> {
    /// The bytes of the display named `hash`.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, or the store fails or the bytes do
    /// not match their hash; [`Refusal::NotFound`] when no display is stored under `hash`.
    pub async fn scene_display(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
        hash: &Id,
    ) -> Result<Vec<u8>, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        let mut snapshot = self.kv.snapshot().await?;
        let place = Place::Display {
            project: project.clone(),
            id: hash.clone(),
        };
        let stored: Option<Stored> = read_row(&mut snapshot, &place.key()).await?;
        let stored = stored.ok_or(Refusal::NotFound)?;
        Ok(self.regen.read_bytes(&stored, hash).await?)
    }
}

/// What a browser is sent for a display: its bytes as JSON, to keep for ever.
#[must_use]
pub fn kept_for_ever(bytes: Vec<u8>) -> Response {
    ([(header::CONTENT_TYPE, "application/json"), FOREVER], bytes).into_response()
}

async fn display(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, hash)): Path<(String, String, String)>,
) -> Result<Response, ApiError> {
    let bytes = app
        .service
        .scene_display(&person, &id(&project)?, &id(&model)?, &id(&hash)?)
        .await?;
    Ok(kept_for_ever(bytes))
}

/// This route, for the server to merge into its own.
pub fn routes() -> Router<Shared> {
    Router::new().route(
        "/api/projects/{project}/models/{model}/displays/{hash}",
        get(display),
    )
}
