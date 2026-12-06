//! A survey file or drawing read for the page (plan job 14.16, piece A134, CON-A17-F1-P4): the
//! file is the request's body, the person's choices its query, and the answer what it holds and the
//! kept groups' points on the plan ([`construct_api::cloud::survey::read`]). The page makes the site
//! from them with `site.create` and `site.points`, through the edit log; this route writes nothing.
//!
//! What it promises: behind the same sign-in and the same `model.read` right as the model's other
//! reads; the points placed through the document's survey point as of the log's head; a file of up
//! to [`LARGEST_FILE`]. The file is read away from the server's request threads, and a reader that
//! stops partway on a damaged file is refused in words, never taking the server down.
//!
//! Depends on [`crate::service`] and construct-api's survey read. Not interim.

use crate::http::{ApiError, Me, Shared, id};
use crate::service::{Refusal, Service};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use construct_api::cloud::Target;
use construct_api::cloud::survey::{Choices, Reading, read, survey_point};
use kit_core::Id;
use kit_store::{FileStore, Kv};

/// The largest file read: a city's survey or a large drawing.
pub const LARGEST_FILE: usize = 256 * 1024 * 1024;

/// Why a file is refused when its reader stops partway.
const STOPPED: &str =
    "The file could not be read: its reader stopped partway, so it may be damaged.";

impl<K: Kv, F: FileStore> Service<K, F> {
    /// What the file `bytes` holds as `choices` read it, the kept groups placed through the
    /// document's survey point.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model or the store fails;
    /// [`Refusal::Bad`] when the file or a choice cannot be read, saying why.
    pub async fn survey(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
        bytes: Bytes,
        choices: Choices,
    ) -> Result<Reading, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        let mut snapshot = self.regen.caught_up(project).await?;
        let point = survey_point(&mut snapshot, project, model)
            .await?
            .map_err(Refusal::Bad)?;
        tokio::task::spawn_blocking(move || read(&bytes, &choices, point.as_ref()))
            .await
            .map_err(|_| Refusal::Bad(STOPPED.to_owned()))?
            .map_err(Refusal::Bad)
    }
}

async fn survey(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
    Query(choices): Query<Choices>,
    bytes: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .survey(&person, &id(&project)?, &id(&model)?, bytes, choices)
            .await?,
    ))
}

/// This route, for the server to merge into its own.
pub fn routes() -> Router<Shared> {
    Router::new()
        .route(
            "/api/projects/{project}/models/{model}/survey",
            post(survey),
        )
        .layer(DefaultBodyLimit::max(LARGEST_FILE))
}
