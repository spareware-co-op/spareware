//! A display by its content hash, for the 3D view (piece A112, piece 3 of the 3D design): the
//! other half of [`crate::scene_cells`], which names each element's displays by hash.
//!
//! What it promises: the bytes of one stored display, exactly as the regenerator wrote them
//! (JSON: the triangles, the outline, the parts), checked against the hash on the way out, with
//! headers that let a browser keep them for ever. A hash names its bytes and nothing else ever
//! lives under it, so they never change; many elements share one display (every door of one
//! type), so the browser fetches it once. An error is never cached.
//!
//! The whole model's 3D view asks for many at once through [`crate::scene_displays`], which does
//! this route's check once for all of them.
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
//! While a project's index is not ready (a store made before the index, a backup taken before, a
//! pass by a server that does not keep it) the route answers as it did before the index, from the
//! built rows: slowly, and right, with the same answers and the same status as the index gives.
//! No request starts a build. One background task of the server, supervised and started once
//! ([`Service::keep_display_indexes`]),
//! started once the listener is bound, builds the index of each project that lacks one, in small
//! chunks, a project at a time; a project that fails waits longer each time and is logged when its
//! state changes, never for each try, and nothing it does reaches a request or stops the server.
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
use construct_regen::display_index::{self, Change};
use kit_core::Id;
use kit_store::{FileStore, Kv, StoreError, read_row};
use std::future::Future;
use std::time::Duration;
use tokio_util::task::AbortOnDropHandle;

/// How often the background task looks again at every project, once all have an index: a project
/// that has lost its index (a server that does not keep it ran) is found then.
const LOOK_AGAIN: Duration = Duration::from_secs(60);

impl<K: Kv, F: FileStore> Service<K, F> {
    /// The bytes of the display named `hash`.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, or the store fails or the bytes do
    /// not match their hash; [`Refusal::NotFound`] when no built row of this model names `hash`
    /// (whether the hash is stored for another model or for none), or no display is stored under
    /// it.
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
        // A reader of one model must not reach another model's displays by naming a hash. The
        // index answers when it can be trusted, the built rows when it cannot.
        if !display_index::named(&mut snapshot, project, model, hash).await? {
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

    /// Starts, in the background, this server's one task that builds the display index of every
    /// project that lacks one: a project at a time, in small chunks, looking again every so often,
    /// every call to the store under a time limit. It is supervised: if it panics, or ends, it
    /// starts again after a wait that doubles. It returns at once, so a server with a big store, a
    /// busy project or a damaged row answers as soon as it is listening, and false when this
    /// server's task is already running (a second call starts no second one). What changes for a
    /// project is logged once.
    pub fn keep_display_indexes(&self) -> bool {
        if !self.regen.claim_indexer() {
            return false;
        }
        let kv = self.kv.clone();
        tokio::spawn(supervise(
            move || sweep_forever(kv.clone()),
            Waits {
                first: Duration::from_secs(30),
                longest: Duration::from_secs(3600),
            },
            |how| tracing::error!("the display index builder {how}; starting it again"),
        ));
        true
    }
}

/// One call to the store, no longer than this, in the background builder.
const CALL_LIMIT: Duration = Duration::from_secs(120);

/// A time limit on each call to the store ([`display_index::Limit`]), by the runtime's timer.
#[derive(Clone, Copy)]
pub struct Within(pub Duration);

impl display_index::Limit for Within {
    fn call<T: Send, Fut>(&self, call: Fut) -> impl Future<Output = Result<T, StoreError>> + Send
    where
        Fut: Future<Output = Result<T, StoreError>> + Send,
    {
        let limit = self.0;
        async move {
            match tokio::time::timeout(limit, call).await {
                Ok(done) => done,
                Err(_) => Err(StoreError::Unavailable(
                    "the store did not answer in time".to_owned(),
                )),
            }
        }
    }
}

/// How long [`supervise`] waits before it starts its work again, the first time, and the most that
/// doubling takes it to.
#[derive(Clone, Copy)]
pub struct Waits {
    /// The first wait.
    pub first: Duration,
    /// The longest wait.
    pub longest: Duration,
}

/// Runs the task `work` makes, and when it panics, is cancelled or ends, says so (`told`) and
/// starts it again after a wait that doubles (and starts from the first again once a run has
/// lasted longer than the longest wait). Never returns: it is a task of its own, and aborting it
/// (or dropping it) aborts the task it is running too, so nothing is left running with no one to
/// start it again.
pub async fn supervise<W, Fut>(mut work: W, waits: Waits, mut told: impl FnMut(&str))
where
    W: FnMut() -> Fut,
    Fut: Future<Output = ()> + Send + 'static,
{
    let mut wait = waits.first;
    loop {
        let began = tokio::time::Instant::now();
        let how = match AbortOnDropHandle::new(tokio::spawn(work())).await {
            Ok(()) => "ended",
            Err(e) if e.is_panic() => "panicked",
            Err(_) => "was cancelled",
        };
        told(how);
        if began.elapsed() > waits.longest {
            wait = waits.first;
        }
        tokio::time::sleep(wait).await;
        wait = wait.saturating_mul(2).min(waits.longest);
    }
}

/// The background builder's work: sweep every project, then look again after a while, for ever.
async fn sweep_forever<K: Kv>(kv: K) {
    let started = tokio::time::Instant::now();
    let mut sweeper = display_index::Sweeper::with_limit(Within(CALL_LIMIT));
    let mut unlisted: Option<String> = None;
    loop {
        match sweeper.sweep(&kv, started.elapsed()).await {
            Ok(changes) => {
                if unlisted.take().is_some() {
                    tracing::info!("display indexes: the projects can be listed again");
                }
                for change in changes {
                    match change {
                        Change::Built(project) => {
                            tracing::info!("{project}: display index built");
                        }
                        Change::Failing(project, why) => {
                            tracing::warn!(
                                "{project}: display index not built, trying again later: {why}"
                            );
                        }
                    }
                }
            }
            Err(e) => {
                let why = e.to_string();
                if unlisted.as_deref() != Some(why.as_str()) {
                    tracing::warn!("display indexes: the projects cannot be listed: {why}");
                    unlisted = Some(why);
                }
            }
        }
        tokio::time::sleep(LOOK_AGAIN).await;
    }
}

/// What a browser is sent for a display: its bytes as JSON, to keep for ever.
#[must_use]
pub fn kept_for_ever(bytes: Vec<u8>) -> Response {
    ([(header::CONTENT_TYPE, "application/json"), FOREVER], bytes).into_response()
}

/// The route's whole answer, as the handler gives it (the sign-in is the handler's).
///
/// # Errors
///
/// An [`ApiError`] for the [`Refusal`] [`Service::scene_display`] gives.
pub async fn display_response<K: Kv, F: FileStore>(
    service: &Service<K, F>,
    person: &Id,
    project: &Id,
    model: &Id,
    hash: &Id,
) -> Result<Response, ApiError> {
    let bytes = service.scene_display(person, project, model, hash).await?;
    Ok(kept_for_ever(bytes))
}

async fn display(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, hash)): Path<(String, String, String)>,
) -> Result<Response, ApiError> {
    display_response(
        &app.service,
        &person,
        &id(&project)?,
        &id(&model)?,
        &id(&hash)?,
    )
    .await
}

/// This route, for the server to merge into its own.
pub fn routes() -> Router<Shared> {
    Router::new().route(
        "/api/projects/{project}/models/{model}/displays/{hash}",
        get(display),
    )
}
