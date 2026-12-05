//! A team's models from the page's project browser (plan job 26.1, note
//! CON-A26-F2-P1-new-project-and-model): a new model in a team's WIP folder from a starter
//! template (`crate::templates`), a model renamed, a model put in its team's bin and restored.
//! Each is the model's own command (`model.add`, then the template's edits, `model.rename`,
//! `model.delete`, `model.restore`) sent through the project's log in the person's name, so Cedar
//! answers for each (access.cedar: the team's say) and the log says who did what.
//!
//! These routes ask Cedar first. The commands themselves refuse a name that is blank or too long,
//! a name another model in the team's WIP folder has, and restoring a model whose name another has
//! taken meanwhile, in their own transaction (`construct_api::cloud::names`), so two people at
//! once, or an edit sent over the project's socket, meet the same rules; a refusal is the
//! command's words. A template there isn't is refused here. A new model is made in a task of its
//! own ([`make`]), which a page closed part way doesn't stop. Every route refuses a request another
//! site's page sent (`crate::http::from_here_only`) and one bigger than a few KiB.

use crate::administration::{fresh_id, name_of};
use crate::http::{ApiError, Me, Shared, from_here_only, id};
use crate::service::Refusal;
use crate::templates;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use construct_api::cloud::Target;
use kit_core::Id;
use kit_store::StoreError;
use serde::Deserialize;
use serde_json::{Value, json};

/// The most a request here may carry: two names and a template's ID.
const LARGEST_ASK: usize = 8 * 1024;

/// This part's routes. Each refuses a request another site's page sent, and one bigger than
/// `LARGEST_ASK`, unread.
pub fn routes(app: &Shared) -> Router<Shared> {
    Router::new()
        .route("/api/templates", get(listed))
        .route("/api/projects/{project}/teams/{team}/models", post(add))
        .route(
            "/api/projects/{project}/models/{model}/rename",
            post(rename),
        )
        .route(
            "/api/projects/{project}/models/{model}/delete",
            post(delete),
        )
        .route(
            "/api/projects/{project}/models/{model}/restore",
            post(restore),
        )
        .route_layer(middleware::from_fn_with_state(app.clone(), from_here_only))
        .layer(DefaultBodyLimit::max(LARGEST_ASK))
}

/// A refusal in words.
fn bad(why: impl Into<String>) -> ApiError {
    ApiError(Refusal::Bad(why.into()))
}

/// A command turned back, as a refusal of the request in the command's words.
fn said(refusal: Refusal) -> ApiError {
    match refusal {
        Refusal::Refused(why) => bad(why),
        other => ApiError(other),
    }
}

/// The starter templates, as the page lists them. Anyone signed in may read them.
async fn listed(Me(_): Me) -> Result<Json<Value>, ApiError> {
    Ok(Json(templates::listed().map_err(bad)?))
}

#[derive(Deserialize)]
struct NewModel {
    name: String,
    package: String,
    template: String,
}

/// A new model in a team's WIP folder, from a starter template, made by [`make`] in a task of its
/// own: a page closed or a connection dropped part way doesn't stop it half made. Answers the
/// model's header, which the page opens.
async fn add(
    State(app): State<Shared>,
    Me(me): Me,
    Path((project, team)): Path<(String, String)>,
    Json(asked): Json<NewModel>,
) -> Result<Json<Value>, ApiError> {
    let (project, team) = (id(&project)?, id(&team)?);
    app.service
        .require(&me, "model.add", Target::Team(&project, &team))
        .await?;
    let name = name_of(&asked.name, "model")?;
    let package = name_of(&asked.package, "package")?;
    let edits = templates::edits(&asked.template)
        .map_err(bad)?
        .ok_or_else(|| bad("There's no such starter template."))?;
    let making = Making {
        model: fresh_id(&app),
        project,
        team,
        name,
        package,
        edits,
    };
    let made = tokio::spawn(make(app, me, making)).await.map_err(|e| {
        let why = format!("The model's making stopped: {e}");
        ApiError(Refusal::Failed(StoreError::Unavailable(why)))
    })?;
    Ok(Json(made?))
}

/// A model to make: its project, team and ID, its names, and its template's edits.
pub struct Making {
    /// The project it is made in.
    pub project: Id,
    /// The team whose WIP folder it goes in.
    pub team: Id,
    /// Its ID, a new one.
    pub model: Id,
    /// Its name.
    pub name: String,
    /// The name of the packages it makes.
    pub package: String,
    /// The edits it starts with, each a command and its arguments, in order.
    pub edits: Vec<(String, Value)>,
}

/// Makes a model in `me`'s name: `model.add`, then each of its template's edits, then letting go
/// of what the edits claimed, so a teammate isn't turned back by them. A step turned back, or one
/// that fails, stops it: what the steps made so far is let go of all the same, and the half-made
/// model goes to its team's bin, where it is in no folder and its name is free, so asking again
/// works. Answers the model's header.
///
/// # Errors
///
/// `model.add` turned back, in its words, with nothing made; a step turned back or failed, saying
/// which step and why, and that the model is in the bin; letting go or binning failed.
pub async fn make(app: Shared, me: Id, making: Making) -> Result<Value, ApiError> {
    let service = &app.service;
    let Making {
        project,
        team,
        model,
        name,
        package,
        edits,
    } = making;
    let args = json!({ "team": team.as_str(), "name": name, "package": package });
    service
        .edit(&me, &project, &model, "model.add", args)
        .await
        .map_err(said)?;
    for (done, (cmd, args)) in edits.iter().enumerate() {
        if let Err(refusal) = service.edit(&me, &project, &model, cmd, args.clone()).await {
            let made = edits.get(..done).unwrap_or_default();
            let released = let_go(&app, &me, &project, &model, made).await;
            let binned = service
                .edit(&me, &project, &model, "model.delete", json!({}))
                .await;
            released?;
            binned?;
            let step = done.saturating_add(1);
            return Err(bad(format!(
                "{name} wasn't made: its template stopped at step {step} ({cmd}): {refusal} What \
                 was made of it is in the team's bin; make it again to start afresh."
            )));
        }
    }
    let_go(&app, &me, &project, &model, &edits).await?;
    Ok(json!({
        "id": model.as_str(), "name": name, "team": team.as_str(), "package": package,
    }))
}

/// Lets go of what `edits` claimed ([`templates::claimed`]).
async fn let_go(
    app: &Shared,
    me: &Id,
    project: &Id,
    model: &Id,
    edits: &[(String, Value)],
) -> Result<(), ApiError> {
    for piece in templates::claimed(edits) {
        let args = json!({ "element": piece });
        app.service
            .edit(me, project, model, "element.release", args)
            .await?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct Renaming {
    name: String,
    package: String,
}

/// A model's new name, and the name of the packages it makes.
async fn rename(
    State(app): State<Shared>,
    Me(me): Me,
    Path((project, model)): Path<(String, String)>,
    Json(asked): Json<Renaming>,
) -> Result<Json<Value>, ApiError> {
    let (project, model) = (id(&project)?, id(&model)?);
    let service = &app.service;
    service
        .require(&me, "model.edit", Target::Model(&project, &model))
        .await?;
    let args = json!({ "name": asked.name, "package": asked.package });
    service
        .edit(&me, &project, &model, "model.rename", args)
        .await
        .map_err(said)?;
    Ok(Json(json!({ "renamed": true })))
}

/// A model put in its team's bin: nobody reads, edits or links it until it is restored.
async fn delete(
    State(app): State<Shared>,
    Me(me): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let (project, model) = (id(&project)?, id(&model)?);
    let service = &app.service;
    service
        .require(&me, "model.delete", Target::Model(&project, &model))
        .await?;
    service
        .edit(&me, &project, &model, "model.delete", json!({}))
        .await?;
    Ok(Json(json!({ "binned": true })))
}

/// A model taken out of its team's bin, unless another model of the WIP folder has its name now.
async fn restore(
    State(app): State<Shared>,
    Me(me): Me,
    Path((project, model)): Path<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let (project, model) = (id(&project)?, id(&model)?);
    let service = &app.service;
    service
        .require(&me, "model.restore", Target::Model(&project, &model))
        .await?;
    service
        .edit(&me, &project, &model, "model.restore", json!({}))
        .await
        .map_err(said)?;
    Ok(Json(json!({ "restored": true })))
}
