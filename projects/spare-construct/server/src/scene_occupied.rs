//! Which 5 m cells of a model have something in them, for the 3D view (piece A118, the whole
//! model in 3D): the question to ask before [`crate::scene_cells`], which answers for the cells a
//! caller names and cannot say where a model is.
//!
//! What it promises: every cell, on any level, that an element of the model touches, each once,
//! in order (by x, then y), with how far regeneration had got when they were read. One pass over
//! the model's own area index (the keys only; no element, record or display is read), so a model of
//! hundreds of thousands of elements costs one scan, and the answer is small: the airport rebuild
//! is 783 cells. A caller asks `/cells` for these in groups of at most [`crate::scene_cells::MOST_CELLS`].
//!
//! An element that is not built yet has its cells already (the index is written with the record),
//! and one the cells route then lists as nothing: the caller gets it from a later checkpoint.
//!
//! Behind the same sign-in and the same `model.read` right as `/cells` and `/area`.
//! Depends on [`crate::service`] and construct-model's keys. Not interim.

use crate::http::{ApiError, Me, Shared, id};
use crate::service::{Refusal, Service};
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use construct_api::cloud::Target;
use construct_model::keys::{Place, list};
use kit_core::Id;
use kit_store::{FileStore, Kv, Reader, read_row};
use serde::Serialize;
use std::collections::BTreeSet;

/// The cells a model occupies.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Occupied {
    /// How far regeneration had got when these were read, which may be behind the log.
    pub through: u64,
    /// Each cell as `[x, y]` in 5 m steps, in order, each once.
    pub cells: Vec<(i64, i64)>,
}

impl<K: Kv, F: FileStore> Service<K, F> {
    /// The cells of `model` that have an element in them, on any level.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, or the store fails.
    pub async fn scene_occupied(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
    ) -> Result<Occupied, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        let mut snapshot = self.kv.snapshot().await?;
        let mut cells = BTreeSet::new();
        for (key, _) in snapshot.scan(&list::area(project, model)).await? {
            if let Some(Place::Area { x, y, .. }) = Place::parse(&key) {
                cells.insert((x, y));
            }
        }
        let cursor = Place::Regenerated {
            project: project.clone(),
        };
        let through: u64 = read_row(&mut snapshot, &cursor.key()).await?.unwrap_or(0);
        Ok(Occupied {
            through,
            cells: cells.into_iter().collect(),
        })
    }
}

async fn occupied(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service
            .scene_occupied(&person, &id(&project)?, &id(&model)?)
            .await?,
    ))
}

/// This route, for the server to merge into its own.
pub fn routes() -> Router<Shared> {
    Router::new().route(
        "/api/projects/{project}/models/{model}/cells/occupied",
        get(occupied),
    )
}
