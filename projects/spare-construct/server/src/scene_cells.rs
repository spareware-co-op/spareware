//! The model by cell, for the 3D view (piece A112, piece 3 of the 3D design): one route that
//! answers, for a list of 5 m cells over every level of a model, each built element in them.
//!
//! What it promises: for each element, its ID, its kind, its level and that level's height, where
//! its shape sits (the placement regeneration seated it at, kept in its built row), its body, its
//! box, and its displays by content hash with how far each strays from the body. Nothing is built
//! or read from a file: it reads the rows the server already keeps (the area index, the built
//! row, the record's kind), so a view of a whole model costs one pass over its cells. The
//! displays themselves come from [`crate::scene_display`], by hash, which a browser keeps.
//!
//! An element that did not build has no shape and no cells, so it is never listed. A row written
//! before the seat was kept has none: its element is listed at its record's own placement, with
//! `seated` false, which is right for everything not hosted on another element. An element
//! standing in several of the cells asked for is listed once. The list is in element ID order, so
//! one request always gives the same bytes.
//!
//! Behind the same sign-in and the same `model.read` right as `/area` and `/shape/<id>`.
//! Depends on [`crate::service`] and construct-model's rows. Not interim.

use crate::http::{ApiError, Me, Shared, id};
use crate::service::{Refusal, Service};
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use construct_api::cloud::Target;
use construct_model::element::{Element, Placement};
use construct_model::geometry::Bounds;
use construct_model::keys::{Place, list};
use construct_model::rows::{BuiltElement, BuiltResult, DisplayRef};
use construct_regen::levels;
use kit_core::Id;
use kit_store::{FileStore, Kv, Place as KitPlace, Reader, StoreError, read_row};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// How many cells one request may name: 256 cells of 5 m cover 80 m by 80 m on every level.
pub const MOST_CELLS: usize = 256;

/// One built element, as the 3D view needs it.
#[derive(Serialize, Debug, PartialEq)]
pub struct SceneElement {
    /// Its permanent ID.
    pub id: String,
    /// What it is, such as `wall` or `door`.
    pub kind: String,
    /// The ID of the level its cells are under.
    pub level: Option<String>,
    /// How high its base sits above the project's zero, in construct-params' stored length text:
    /// its level's height plus its offset.
    pub elevation: Option<String>,
    /// Where its shape's origin sits, in whole millimetres, up from its level.
    pub placement: Placement,
    /// Whether `placement` is the one regeneration seated it at. False for a row written before
    /// that was kept, which then holds the record's own placement.
    pub seated: bool,
    /// Its body, by content ID.
    pub body: String,
    /// A box around the body.
    pub bounds: Bounds,
    /// Its levels of detail by content ID, finest first: fetch each from the displays route.
    pub displays: Vec<DisplayRef>,
}

/// The elements in the cells asked for.
#[derive(Serialize, Debug, PartialEq)]
pub struct CellsView {
    /// How far regeneration had got when these were read, which may be behind the log.
    pub through: u64,
    /// The elements, in ID order, each once.
    pub elements: Vec<SceneElement>,
}

/// Reads the cells of a request: `x:y` pairs separated by commas, in 5 m steps, each once.
///
/// # Errors
///
/// [`Refusal::Bad`] when a pair is not two whole numbers, or there are more than [`MOST_CELLS`].
pub fn parse_cells(text: &str) -> Result<Vec<(i64, i64)>, Refusal> {
    let mut cells = BTreeSet::new();
    for pair in text.split(',').filter(|pair| !pair.is_empty()) {
        let cell = pair
            .split_once(':')
            .and_then(|(x, y)| Some((x.parse::<i64>().ok()?, y.parse::<i64>().ok()?)));
        let Some(cell) = cell else {
            return Err(Refusal::Bad(format!("'{pair}' is not a cell, as x:y.")));
        };
        cells.insert(cell);
        if cells.len() > MOST_CELLS {
            return Err(Refusal::Bad(format!(
                "That asks for more than {MOST_CELLS} cells."
            )));
        }
    }
    Ok(cells.into_iter().collect())
}

impl<K: Kv, F: FileStore> Service<K, F> {
    /// The built elements in `cells` (5 m steps) on every level of a model.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when this person may not read the model, or the store fails;
    /// [`Refusal::Bad`] when a level cannot be read, saying why.
    pub async fn scene_cells(
        &self,
        person: &Id,
        project: &Id,
        model: &Id,
        cells: &[(i64, i64)],
    ) -> Result<CellsView, Refusal> {
        self.require(person, "model.read", Target::Model(project, model))
            .await?;
        let mut snapshot = self.kv.snapshot().await?;
        let levels = levels::read_views(&mut snapshot, project, model)
            .await?
            .map_err(Refusal::Bad)?;
        let mut found = BTreeMap::new();
        for level in &levels {
            let Ok(level) = Id::parse(&level.id) else {
                continue;
            };
            for &(x, y) in cells {
                for (key, _) in snapshot
                    .scan(&list::cell(project, model, &level, x, y))
                    .await?
                {
                    if let Some(Place::Area { element, .. }) = Place::parse(&key) {
                        found.insert(element.to_string(), element);
                    }
                }
            }
        }
        let mut elements = Vec::new();
        for element in found.into_values() {
            if let Some(listed) = listed(&mut snapshot, project, model, &element).await? {
                elements.push(listed);
            }
        }
        let cursor = Place::Regenerated {
            project: project.clone(),
        };
        let through: u64 = read_row(&mut snapshot, &cursor.key()).await?.unwrap_or(0);
        Ok(CellsView { through, elements })
    }
}

/// One element as listed, or `None` when it has no built shape (it was changed since the index
/// was read, or it did not build).
async fn listed<R: Reader>(
    reader: &mut R,
    project: &Id,
    model: &Id,
    element: &Id,
) -> Result<Option<SceneElement>, StoreError> {
    let place = Place::Built {
        project: project.clone(),
        document: model.clone(),
        element: element.clone(),
    };
    let built: Option<BuiltElement> = read_row(reader, &place.key()).await?;
    let Some(built) = built else { return Ok(None) };
    let BuiltResult::Shape {
        body,
        bounds,
        displays,
        ..
    } = built.result
    else {
        return Ok(None);
    };
    let at = KitPlace::Record {
        project: project.clone(),
        hash: built.input,
    };
    let record: Option<Element> = read_row(reader, &at.key()).await?;
    let record =
        record.ok_or_else(|| StoreError::Damaged("an element's record is missing".into()))?;
    Ok(Some(SceneElement {
        id: element.to_string(),
        kind: record.kind,
        level: built.level.map(|level| level.to_string()),
        elevation: built.elevation,
        placement: built.placement.unwrap_or(record.placement),
        seated: built.placement.is_some(),
        body: body.to_string(),
        bounds,
        displays,
    }))
}

#[derive(Deserialize)]
struct CellsQuery {
    cells: String,
}

async fn cells(
    State(app): State<Shared>,
    Me(person): Me,
    Path((project, model)): Path<(String, String)>,
    Query(q): Query<CellsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let wanted = parse_cells(&q.cells)?;
    Ok(Json(
        app.service
            .scene_cells(&person, &id(&project)?, &id(&model)?, &wanted)
            .await?,
    ))
}

/// This route, for the server to merge into its own.
pub fn routes() -> Router<Shared> {
    Router::new().route("/api/projects/{project}/models/{model}/cells", get(cells))
}
