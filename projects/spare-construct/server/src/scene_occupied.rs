//! Which 5 m cells of a model have something in them, for the 3D view (piece A118, the whole
//! model in 3D): the question to ask before [`crate::scene_cells`], which answers for the cells a
//! caller names and cannot say where a model is.
//!
//! What it promises: every cell, on any level the model lists, that an element of the model
//! touches, each once, in order (by x, then y), with how far regeneration had got when they were
//! read. Only the model's own area index is read (no element, record or display), so the answer is
//! small: the airport rebuild is 783 cells. A caller asks `/cells` for these in groups of at most
//! [`crate::scene_cells::MOST_CELLS`]. The levels are the ones `/cells` reads, so every cell given
//! here is one it can list.
//!
//! How much is held at once. The store's reader gives whole rows (key and value) for a range and
//! has no keys-only read and no limit, so the index is not read by one scan of the model, which
//! would hold a row for every element and cell of it at once (hundreds of thousands). It is read
//! in bands: for each level, one range for each first character of the x in the key (`-` and the
//! ten digits, [`BANDS`]). Each band's rows are reduced to their cell and let go before the next is
//! read, so what is held is one band of one level, and the answer's cells. A store that offered
//! keys-only, limited reads would make a band cheaper still; it does not today.
//!
//! An element that is not built yet has its cells already (the index is written with the record),
//! and one the cells route then lists as nothing: the caller gets it from a later checkpoint.
//!
//! Behind the same sign-in and the same `model.read` right as `/cells` and `/area`.
//! Depends on [`crate::service`], construct-regen's levels and construct-model's keys. Not interim.

use crate::http::{ApiError, Me, Shared, id};
use crate::service::{Refusal, Service};
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use construct_api::cloud::Target;
use construct_model::keys::{Place, list};
use construct_regen::levels;
use kit_core::Id;
use kit_store::{FileStore, Key, Kv, Reader, StoreError, read_row};
use serde::Serialize;
use std::collections::BTreeSet;

/// The first characters a cell's x can begin with in the index's keys: a minus sign and the digits.
pub const BANDS: &[u8] = b"-0123456789";

/// The cells a model occupies.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Occupied {
    /// How far regeneration had got when these were read, which may be behind the log.
    pub through: u64,
    /// Each cell as `[x, y]` in 5 m steps, in order, each once.
    pub cells: Vec<(i64, i64)>,
}

/// Adds to `into` the cells of the area index of each of `levels`, one band at a time (see the top
/// of this file): no read gives back more than one band of one level.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn read_cells<R: Reader>(
    reader: &mut R,
    project: &Id,
    model: &Id,
    levels: &[Id],
    into: &mut BTreeSet<(i64, i64)>,
) -> Result<(), StoreError> {
    for level in levels {
        let base = list::level_area(project, model, level);
        let edge = |band: u8| Key::from_stored(format!("{}{}", base.as_str(), char::from(band)));
        for &band in BANDS {
            let rows = reader
                .scan_between(&edge(band), &edge(band.saturating_add(1)))
                .await?;
            for (key, _) in rows {
                if let Some(Place::Area { x, y, .. }) = Place::parse(&key) {
                    into.insert((x, y));
                }
            }
        }
    }
    Ok(())
}

impl<K: Kv, F: FileStore> Service<K, F> {
    /// The cells of `model` that have an element in them, on any level.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, or the store fails;
    /// [`Refusal::Bad`] when a level cannot be read, saying why.
    pub async fn scene_occupied(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
    ) -> Result<Occupied, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        let mut snapshot = self.kv.snapshot().await?;
        let listed = levels::read_views(&mut snapshot, project, model)
            .await?
            .map_err(Refusal::Bad)?;
        let ids: Vec<Id> = listed
            .iter()
            .filter_map(|level| Id::parse(&level.id).ok())
            .collect();
        let mut cells = BTreeSet::new();
        read_cells(&mut snapshot, project, model, &ids, &mut cells).await?;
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
