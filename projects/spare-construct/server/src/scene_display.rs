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
//! once for the whole project, by the hash of its bytes, so the display row itself names no model.
//! The route therefore answers only a hash that one of the named model's own built rows refers to
//! (the same rule as `/record/<hash>`, which refuses another model's record, and `/shape/<id>`,
//! which is by element): a reader of one model who names a display of another model, or a hash
//! nothing is stored under, gets the same [`Refusal::NotFound`].
//!
//! It asks the display index (piece A119, [`construct_regen::display_index`]), which the
//! regenerator keeps with the built rows in the same transaction, so it reads the rows of that
//! display alone and never the model's built rows: a request costs as many small rows as there are
//! elements sharing the display, and a browser's requests for a whole model cost one read of each
//! element's displays between them, where scanning the built rows made each request cost the whole
//! model. A project built before the index existed has none: `spare-server regenerate` makes it.
//!
//! Depends on [`crate::service`] and construct-regen's display index. Not interim.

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
use construct_regen::display_index;
use kit_core::Id;
use kit_store::{FileStore, Kv, read_row};

impl<K: Kv, F: FileStore> Service<K, F> {
    /// The bytes of the display named `hash`.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, or the store fails or the bytes do
    /// not match their hash; [`Refusal::NotFound`] when the display index lists no element of this
    /// model for `hash` (whether the hash is stored for another model or for none), or no display
    /// is stored under it.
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
        // A reader of one model must not reach another model's displays by naming a hash.
        if !display_index::names(&mut snapshot, project, model, hash).await? {
            return Err(Refusal::NotFound);
        }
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
