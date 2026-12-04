//! The spots of one view (CON-A9-F1-P2, job 14.12): each spot elevation and spot coordinate with
//! what it reads worked out now, where the view draws it, and the document's survey point
//! ([`construct_api::cloud::spots::listing`]). The page draws them over the plan, section or
//! elevation, and changes them through the edit log (`spot.*`).
//!
//! What it promises: every spot of the view, by ID, read as of the log's head from its host's top
//! face, its level and the survey point as they are; nothing is stored but each spot's own inputs.
//! A host or a level that is gone, or a point no longer over the host, is a warning by name: an
//! elevation then has no value, and a coordinate keeps its north and east and carries the warning.
//! A view that cannot hold spots (a drafting view, a 3D view, a section off the grid's axes)
//! lists none and says why; a view that hides the spot dimensions category lists none, as it draws
//! no spot slope.
//!
//! Behind the same sign-in and the same `model.read` right as the view's dimensions and detail
//! items. Depends on [`crate::service`] and construct-api's spots. Not interim.

use crate::http::{ApiError, Me, Shared, id};
use crate::service::{Refusal, Service};
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use construct_api::cloud::Target;
use construct_api::cloud::spots::{SpotListing, listing};
use kit_core::Id;
use kit_store::{FileStore, Kv};

impl<K: Kv, F: FileStore> Service<K, F> {
    /// The spots of one view with what each reads now, and the document's survey point.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, the store fails or there is no such
    /// view; [`Refusal::Bad`] when a record cannot be read, saying why.
    pub async fn spots(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
        view: &Id,
    ) -> Result<SpotListing, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        let mut snapshot = self.regen.caught_up(project).await?;
        listing(&mut snapshot, project, model, view)
            .await?
            .map_err(Refusal::Bad)?
            .ok_or(Refusal::NotFound)
    }
}

async fn spots(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model, view)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .spots(&person, &id(&project)?, &id(&model)?, &id(&view)?)
            .await?,
    ))
}

/// This route, for the server to merge into its own.
pub fn routes() -> Router<Shared> {
    Router::new().route(
        "/api/projects/{project}/models/{model}/views/{view}/spots",
        get(spots),
    )
}
