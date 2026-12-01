//! The routes of a model's versions (job 19.1, piece A123): its own file, merged into the server's
//! routes by one line in [`crate::http`]. Each is one call on the service, which holds every rule.
//!
//! | Route | Answer |
//! | --- | --- |
//! | `GET /api/projects/{project}/models/{model}/versions` | the settings and every version, newest first |
//! | `GET .../versions/{seq}/file` | the model as it stood, as a package file, and which version it is |
//! | `GET .../versions/{seq}/parameters/{element}` | an element's parameters as they were |
//!
//! Saving a version and setting the automatic ones are edits (`version.save`, `version.settings`)
//! sent over the live channel like any edit of the model.

use crate::http::{ApiError, Me, Shared, id};
use crate::service::Refusal;
use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::routing::get;

/// Every route of the versions.
pub fn routes() -> Router<Shared> {
    Router::new()
        .route(
            "/api/projects/{project}/models/{model}/versions",
            get(versions),
        )
        .route(
            "/api/projects/{project}/models/{model}/versions/{seq}/file",
            get(file),
        )
        .route(
            "/api/projects/{project}/models/{model}/versions/{seq}/parameters/{element}",
            get(parameters),
        )
}

/// A log number from a web address: anything else names no version, so it isn't found.
fn number(text: &str) -> Result<u64, ApiError> {
    text.parse().map_err(|_| ApiError(Refusal::NotFound))
}

async fn versions(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .versions(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

async fn file(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, seq)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .version_file(&person, &id(&project)?, &id(&model)?, number(&seq)?)
            .await?,
    ))
}

async fn parameters(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, seq, element)): Path<(String, String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .version_parameters(
                &person,
                &id(&project)?,
                &id(&model)?,
                number(&seq)?,
                &id(&element)?,
            )
            .await?,
    ))
}
