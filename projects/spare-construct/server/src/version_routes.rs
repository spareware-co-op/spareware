//! The routes of a model's versions (job 19.1, piece A123): its own file, merged into the server's
//! routes by one line in [`crate::http`]. Each is one call on the service, which holds every rule.
//!
//! | Route | Answer |
//! | --- | --- |
//! | `GET /api/projects/{project}/models/{model}/versions?before=&limit=` | the settings and a page of versions, newest first (`next` is the `before` for the page after it; `skipped` counts rows left out) |
//! | `GET .../versions/{seq}/file` | the model as it stood, as a package file, and which version it is |
//! | `GET .../versions/{seq}/parameters/{element}` | an element's parameters as they were |
//!
//! Saving a version and setting the automatic ones are edits (`version.save`, `version.settings`)
//! sent over the live channel like any edit of the model.
//!
//! The routes are written over any app that has a service ([`Served`]), so that a test mounts them
//! on a service over the in-memory store and asks them over a socket, with no TiKV.

use crate::http::{ApiError, Served, Who, id};
use crate::service::Refusal;
use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::routing::get;
use construct_api::cloud::versions::{DEFAULT_PAGE, Page};
use serde::Deserialize;

/// Every route of the versions.
pub fn routes<S: Served>() -> Router<S> {
    Router::new()
        .route(
            "/api/projects/{project}/models/{model}/versions",
            get(versions::<S>),
        )
        .route(
            "/api/projects/{project}/models/{model}/versions/{seq}/file",
            get(file::<S>),
        )
        .route(
            "/api/projects/{project}/models/{model}/versions/{seq}/parameters/{element}",
            get(parameters::<S>),
        )
}

/// A log number from a web address: anything else names no version, so it isn't found.
fn number(text: &str) -> Result<u64, ApiError> {
    text.parse().map_err(|_| ApiError(Refusal::NotFound))
}

/// Which page of the list: the versions older than `before`, at most `limit` of them.
#[derive(Deserialize)]
struct PageQuery {
    before: Option<u64>,
    limit: Option<usize>,
}

impl PageQuery {
    /// The page asked for: the newest [`DEFAULT_PAGE`] when it says no more.
    fn page(&self) -> Page {
        Page {
            before: self.before,
            limit: self.limit.unwrap_or(DEFAULT_PAGE),
        }
    }
}

async fn versions<S: Served>(
    State(app): State<S>,
    Who(person): Who,
    Path((project, model)): Path<(String, String)>,
    Query(asked): Query<PageQuery>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service()
            .versions(&person, &id(&project)?, &id(&model)?, asked.page())
            .await?,
    ))
}

async fn file<S: Served>(
    State(app): State<S>,
    Who(person): Who,
    Path((project, model, seq)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service()
            .version_file(&person, &id(&project)?, &id(&model)?, number(&seq)?)
            .await?,
    ))
}

async fn parameters<S: Served>(
    State(app): State<S>,
    Who(person): Who,
    Path((project, model, seq, element)): Path<(String, String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        app.service()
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

#[cfg(test)]
mod tests {
    use super::{PageQuery, number};
    use crate::service::Refusal;
    use construct_api::cloud::versions::DEFAULT_PAGE;

    #[test]
    fn a_log_number_is_a_whole_number_and_nothing_else_names_a_version() {
        assert!(matches!(number("0"), Ok(0)));
        assert!(matches!(number("42"), Ok(42)));
        assert!(matches!(number("18446744073709551615"), Ok(u64::MAX)));
        for bad in [
            "",
            "-1",
            "1.5",
            "x",
            "1 ",
            " 1",
            "18446744073709551616",
            "0x10",
        ] {
            assert!(
                matches!(number(bad), Err(error) if matches!(error.0, Refusal::NotFound)),
                "{bad:?} is not found"
            );
        }
    }

    #[test]
    fn a_page_asked_for_with_no_limit_is_the_default_one_and_what_is_asked_is_kept() {
        let asked = PageQuery {
            before: None,
            limit: None,
        };
        let page = asked.page();
        assert_eq!((page.before, page.limit), (None, DEFAULT_PAGE));
        let asked = PageQuery {
            before: Some(9),
            limit: Some(3),
        };
        let page = asked.page();
        assert_eq!((page.before, page.limit), (Some(9), 3));
    }
}
