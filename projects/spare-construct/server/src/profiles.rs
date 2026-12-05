//! A model's profiles, as the page's profile editor lists them (CON-A4-F6-P1, job 14.1d): the
//! kinds of profile there are, each with its sizes, and the document's profiles, each with its
//! shape as the profile commands take it and its outline to draw
//! ([`construct_api::cloud::profiles::read_profiles`]). The page lists them in its Profiles
//! dialog and makes and changes them through the edit log (`profile.*`).
//!
//! What it promises: every profile record of the document as of the log's head, by name then ID,
//! read as the builders read it, with what is made from it; a record that does not read is listed
//! with why. And `/profiles/length?typed=`, a length typed for a profile read as the profile
//! commands read a size ([`construct_api::cloud::profiles::read_length`]): its spelling and its
//! grid steps, or the reader's words; the page keeps a drawn outline's typed corners in that
//! spelling until it sends them. Nothing is stored or worked out here.
//!
//! Behind the same sign-in and the same `model.read` right as the model's types. Depends on
//! [`crate::service`] and construct-api's profiles. Not interim.

use crate::http::{ApiError, Me, Shared, id};
use crate::service::{Refusal, Service};
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use construct_api::cloud::Target;
use construct_api::cloud::profiles::{LengthView, ProfilesView, read_length, read_profiles};
use kit_core::Id;
use kit_store::{FileStore, Kv};
use serde::Deserialize;

impl<K: Kv, F: FileStore> Service<K, F> {
    /// The kinds of profile and a model's profiles, for the page's profile editor.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model or the store fails;
    /// [`Refusal::Bad`] when what may be made from a profile does not read, saying why.
    pub async fn profiles(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
    ) -> Result<ProfilesView, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        let mut snapshot = self.kv.snapshot().await?;
        read_profiles(&mut snapshot, project, model)
            .await?
            .map_err(Refusal::Bad)
    }

    /// A length typed for a profile of a model, read as the profile commands read a size, for the
    /// page's drafts.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model or the store fails;
    /// [`Refusal::Bad`] with the reader's words when the text is not a length.
    pub async fn profile_length(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
        typed: &str,
    ) -> Result<LengthView, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        read_length(typed).map_err(Refusal::Bad)
    }
}

/// What `/profiles/length` is asked: the text typed.
#[derive(Deserialize)]
struct Typed {
    typed: String,
}

async fn length(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
    Query(asked): Query<Typed>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .profile_length(&person, &id(&project)?, &id(&model)?, &asked.typed)
            .await?,
    ))
}

async fn profiles(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .profiles(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

/// These routes, for the server to merge into its own.
pub fn routes() -> Router<Shared> {
    Router::new()
        .route(
            "/api/projects/{project}/models/{model}/profiles",
            get(profiles),
        )
        .route(
            "/api/projects/{project}/models/{model}/profiles/length",
            get(length),
        )
}
