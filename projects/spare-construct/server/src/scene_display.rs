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
//! model.
//!
//! The index is trusted only while its marker says it was complete where regeneration stands
//! ([`display_index::ready`]). A project that has built rows and no such marker (a store made
//! before the index, a backup taken before, a pass run by a server that does not keep it) is
//! answered with a [`StoreError::Unavailable`] that says the index is not built, for every hash,
//! never [`Refusal::NotFound`]; its own route only, the others answer as ever. The server builds
//! such an index in the background, never in the way of starting or of another project: once the
//! listener is bound ([`Service::keep_display_indexes`], again after a pause for any project that
//! failed), and for a project the first time a request finds it missing
//! ([`Service::index_displays`], one build at a time for each). A build that fails is logged and
//! tried again later; it never stops the server. `spare-server regenerate` makes it too, and
//! `verify` checks the index against the built rows.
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
use construct_regen::regenerator::Regenerator;
use kit_core::Id;
use kit_store::{FileStore, Kv, StoreError, read_row};
use std::time::Duration;

/// What a reader is told while a project has built rows and no usable display index: not "not
/// found".
pub const NOT_BUILT: &str = "this project's display index is not built yet: the server is building it, or run `spare-server regenerate`";

/// How long the server waits before it tries again the projects it could not build an index for.
const TRY_AGAIN: Duration = Duration::from_secs(30);

impl<K: Kv, F: FileStore> Service<K, F> {
    /// The bytes of the display named `hash`.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, or the store fails or the bytes do
    /// not match their hash, or the project's display index is not built yet;
    /// [`Refusal::NotFound`] when the display index lists no element of this model for `hash` (whether the hash is stored for another model or for none), or no display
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
        // An index that is missing or old would answer "not found" for a display that is there:
        // say it is not built instead.
        if !display_index::ready(&mut snapshot, project).await? {
            return Err(Refusal::Failed(StoreError::Unavailable(
                NOT_BUILT.to_owned(),
            )));
        }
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

    /// Builds the display index of `project` in the background, unless it is being built now.
    /// True when it started one. Failures are logged and left to the next request or sweep.
    pub fn index_displays(&self, project: &Id) -> bool {
        let Some(busy) = self.regen.indexing().begin(project) else {
            return false;
        };
        let (kv, project) = (self.kv.clone(), project.clone());
        tokio::spawn(async move {
            let _busy = busy;
            match display_index::build(&kv, &project).await {
                Ok(true) => tracing::info!("{project}: display index built"),
                Ok(false) => {}
                Err(e) => tracing::warn!("{project}: display index not built: {e}"),
            }
        });
        true
    }

    /// Builds the display index of every project that lacks one, one project at a time, logging
    /// each that fails. True when some project still lacks one (it failed, or is being built by
    /// someone else), so that the caller tries again later.
    pub async fn build_display_indexes(&self) -> bool {
        sweep(&self.kv, &self.regen).await
    }

    /// Starts, in the background, building the display index of every project that lacks one, and
    /// again every so often while some still do. Returns at once: a server that starts with a
    /// big store, a busy project or a damaged row answers as soon as it is listening.
    pub fn keep_display_indexes(&self) {
        let (kv, regen) = (self.kv.clone(), self.regen.clone());
        tokio::spawn(async move {
            while sweep(&kv, &regen).await {
                tokio::time::sleep(TRY_AGAIN).await;
            }
        });
    }
}

/// One pass over every project ([`Service::build_display_indexes`]).
async fn sweep<K: Kv, F: FileStore>(kv: &K, regen: &Regenerator<K, F>) -> bool {
    let made = match display_index::build_missing(kv, regen.indexing()).await {
        Ok(made) => made,
        Err(e) => {
            tracing::warn!("display indexes: the projects cannot be listed: {e}");
            return true;
        }
    };
    let mut left = false;
    for (project, did) in made {
        match did {
            display_index::Made::Built => tracing::info!("{project}: display index built"),
            display_index::Made::AlreadyBuilt => {}
            display_index::Made::InFlight => left = true,
            display_index::Made::Failed(e) => {
                tracing::warn!("{project}: display index not built: {e}");
                left = true;
            }
        }
    }
    left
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
    let project = id(&project)?;
    let asked = app
        .service
        .scene_display(&person, &project, &id(&model)?, &id(&hash)?)
        .await;
    // A project found without a usable index gets one built, once, as this is found.
    if let Err(Refusal::Failed(StoreError::Unavailable(why))) = &asked
        && why == NOT_BUILT
    {
        app.service.index_displays(&project);
    }
    Ok(kept_for_ever(asked?))
}

/// This route, for the server to merge into its own.
pub fn routes() -> Router<Shared> {
    Router::new().route(
        "/api/projects/{project}/models/{model}/displays/{hash}",
        get(display),
    )
}
