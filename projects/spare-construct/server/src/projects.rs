//! Projects from the page's project browser (plan job 26.1, note CON-A26-F2-P1-new-project-and-model):
//! a new project in a hub, with its number and a first team, that its maker joins at once; a
//! project renamed or renumbered; a project put in the bin and restored. Each is the directory's
//! own command (`project.create`, `project.rename`, `project.bin`, `project.restore`) sent through
//! its log in the administrator's name, so Cedar answers for each (`directory.edit`) and the log
//! says who did what. `project.create` writes the project, its number, its maker on it and its
//! first team in one entry, so a refused one leaves nothing behind.
//!
//! The commands themselves refuse, in their own transaction and in words, a name that is blank or
//! too long, a number that is too long, a name or a number another project of the hub has (in the
//! bin too, so restoring one never makes two), a hub that isn't there or that its maker isn't in,
//! and restoring a project whose name or number another has taken meanwhile
//! (`construct_api::cloud::names`): two administrators at once can't both take one name. Every
//! route refuses a request another site's page sent (`crate::http::from_here_only`) and one bigger
//! than a few KiB.

use crate::administration::{DIRECTORY_ONLY, edit, fresh_id};
use crate::http::{ApiError, Me, Shared, from_here_only, id};
use crate::local_accounts::administrator;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::routing::post;
use axum::{Json, Router, middleware};
use serde::Deserialize;
use serde_json::{Value, json};

pub use construct_api::cloud::names::LONGEST_NUMBER;

/// The most a request here may carry: a name, a number and an ID or two.
const LARGEST_ASK: usize = 8 * 1024;

/// This part's routes. Each refuses a request another site's page sent, and one bigger than
/// `LARGEST_ASK`, unread.
pub fn routes(app: &Shared) -> Router<Shared> {
    Router::new()
        .route("/api/projects", post(add))
        .route("/api/projects/{project}/rename", post(rename))
        .route("/api/projects/{project}/bin", post(bin))
        .route("/api/projects/{project}/restore", post(restore))
        .route_layer(middleware::from_fn_with_state(app.clone(), from_here_only))
        .layer(DefaultBodyLimit::max(LARGEST_ASK))
}

#[derive(Deserialize)]
struct NewProject {
    hub: String,
    name: String,
    #[serde(default)]
    number: String,
    /// The first team's name; none, or empty text, makes no team.
    #[serde(default)]
    team: String,
}

/// A new project in a hub its maker is in, with its number, which its maker joins at once; and,
/// when a first team is named, that team, which its maker joins too, so a model can be made in it
/// next. Answers the project's ID and the team's, or `null`.
async fn add(
    State(app): State<Shared>,
    Me(me): Me,
    Json(asked): Json<NewProject>,
) -> Result<Json<Value>, ApiError> {
    administrator(&app, &me, DIRECTORY_ONLY).await?;
    let hub = id(&asked.hub)?;
    let project = fresh_id(&app);
    let team = if asked.team.trim().is_empty() {
        None
    } else {
        Some(fresh_id(&app))
    };
    let first_team = team
        .as_ref()
        .map(|team| json!({ "id": team.as_str(), "name": asked.team }));
    let args = json!({
        "id": project.as_str(), "hub": hub.as_str(), "name": asked.name, "number": asked.number,
        "maker": me.as_str(), "team": first_team,
    });
    edit(&app, &me, "project.create", args).await?;
    let team = team.map(|team| team.as_str().to_owned());
    Ok(Json(json!({ "id": project.as_str(), "team": team })))
}

#[derive(Deserialize)]
struct Renaming {
    name: String,
    #[serde(default)]
    number: String,
}

/// A project's new name and number; an empty number takes it away.
async fn rename(
    State(app): State<Shared>,
    Me(me): Me,
    Path(project): Path<String>,
    Json(asked): Json<Renaming>,
) -> Result<Json<Value>, ApiError> {
    administrator(&app, &me, DIRECTORY_ONLY).await?;
    let project = id(&project)?;
    let args = json!({ "project": project.as_str(), "name": asked.name, "number": asked.number });
    edit(&app, &me, "project.rename", args).await?;
    Ok(Json(json!({ "renamed": true })))
}

/// A project put in the bin: it opens for nobody until it is restored.
async fn bin(
    State(app): State<Shared>,
    Me(me): Me,
    Path(project): Path<String>,
) -> Result<Json<Value>, ApiError> {
    administrator(&app, &me, DIRECTORY_ONLY).await?;
    let project = id(&project)?;
    edit(
        &app,
        &me,
        "project.bin",
        json!({ "project": project.as_str() }),
    )
    .await?;
    Ok(Json(json!({ "binned": true })))
}

/// A project taken out of the bin, unless another project has its name or number now.
async fn restore(
    State(app): State<Shared>,
    Me(me): Me,
    Path(project): Path<String>,
) -> Result<Json<Value>, ApiError> {
    administrator(&app, &me, DIRECTORY_ONLY).await?;
    let project = id(&project)?;
    edit(
        &app,
        &me,
        "project.restore",
        json!({ "project": project.as_str() }),
    )
    .await?;
    Ok(Json(json!({ "restored": true })))
}
