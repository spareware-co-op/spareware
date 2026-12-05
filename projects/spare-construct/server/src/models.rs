//! A team's models from the page's project browser (plan job 26.1, note
//! CON-A26-F2-P1-new-project-and-model): a new model in a team's WIP folder from a starter
//! template (`crate::templates`), a model renamed, a model put in its team's bin and restored.
//! Each is the model's own command (`model.add`, then the template's edits, `model.rename`,
//! `model.delete`, `model.restore`) sent through the project's log in the person's name, so Cedar
//! answers for each (access.cedar: the team's say) and the log says who did what.
//!
//! These routes ask Cedar first, then refuse in words what the commands leave to their callers: a
//! name that is blank or too long, a name another model in the team's WIP folder has, a template
//! there isn't, and restoring a model whose name another has taken meanwhile. Every route refuses
//! a request another site's page sent (`crate::http::from_here_only`) and one bigger than a few
//! KiB.

use crate::administration::{fresh_id, name_of};
use crate::http::{ApiError, Me, Shared, from_here_only, id};
use crate::listing;
use crate::service::Refusal;
use crate::templates;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use construct_api::cloud::Target;
use construct_model::keys::{Place, list};
use construct_model::rows::Model;
use kit_core::Id;
use kit_store::{Kv, read_row, scan_rows};
use serde::Deserialize;
use serde_json::{Value, json};

/// The most a request here may carry: two names and a template's ID.
const LARGEST_ASK: usize = 8 * 1024;

/// This part's routes. Each refuses a request another site's page sent, and one bigger than
/// [`LARGEST_ASK`], unread.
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

/// The starter templates, as the page lists them. Anyone signed in may read them.
async fn listed(Me(_): Me) -> Result<Json<Value>, ApiError> {
    Ok(Json(templates::listed().map_err(bad)?))
}

/// The model of `team`'s WIP folder (in the bin it is in no folder) other than `except` that is
/// called `name`, compared without regard to case, if any.
async fn named_in_wip<K: Kv>(
    kv: &K,
    project: &Id,
    team: &Id,
    name: &str,
    except: &Id,
) -> Result<Option<Model>, Refusal> {
    let mut snapshot = kv.snapshot().await?;
    let models: Vec<Model> = scan_rows(&mut snapshot, &list::models(project)).await?;
    let in_bin = listing::models_in_bin(&mut snapshot, project).await?;
    let name = name.to_lowercase();
    Ok(models.into_iter().find(|model| {
        model.team == *team
            && model.id != *except
            && !in_bin.contains_key(&model.id)
            && model.name.to_lowercase() == name
    }))
}

/// Refuses a name another model of the team's WIP folder has.
async fn no_clash<K: Kv>(
    kv: &K,
    project: &Id,
    team: &Id,
    name: &str,
    except: &Id,
) -> Result<(), ApiError> {
    match named_in_wip(kv, project, team, name, except).await? {
        Some(other) => Err(bad(format!(
            "This team's WIP folder has a model named {} already.",
            other.name
        ))),
        None => Ok(()),
    }
}

/// A model's header.
async fn header<K: Kv>(kv: &K, project: &Id, model: &Id) -> Result<Model, ApiError> {
    let mut snapshot = kv.snapshot().await.map_err(Refusal::from)?;
    let place = Place::Model {
        project: project.clone(),
        model: model.clone(),
    };
    let row: Option<Model> = read_row(&mut snapshot, &place.key())
        .await
        .map_err(Refusal::from)?;
    row.ok_or(ApiError(Refusal::NotFound))
}

#[derive(Deserialize)]
struct NewModel {
    name: String,
    package: String,
    template: String,
}

/// A new model in a team's WIP folder, from a starter template: `model.add`, then each of the
/// template's edits, then letting go of what they claimed, all in the maker's name. Answers the
/// model's header.
async fn add(
    State(app): State<Shared>,
    Me(me): Me,
    Path((project, team)): Path<(String, String)>,
    Json(asked): Json<NewModel>,
) -> Result<Json<Value>, ApiError> {
    let (project, team) = (id(&project)?, id(&team)?);
    let service = &app.service;
    service
        .require(&me, "model.add", Target::Team(&project, &team))
        .await?;
    let name = name_of(&asked.name, "model")?;
    let package = name_of(&asked.package, "package")?;
    let edits = templates::edits(&asked.template)
        .map_err(bad)?
        .ok_or_else(|| bad("There's no such starter template."))?;
    let model = fresh_id(&app);
    no_clash(&service.kv, &project, &team, &name, &model).await?;
    let args = json!({ "team": team.as_str(), "name": name, "package": package });
    service
        .edit(&me, &project, &model, "model.add", args)
        .await?;
    for (step, (cmd, args)) in (1_usize..).zip(&edits) {
        if let Err(refusal) = service.edit(&me, &project, &model, cmd, args.clone()).await {
            return Err(bad(format!(
                "The model is made, but its template stopped at step {step} ({cmd}): {refusal}"
            )));
        }
    }
    for piece in templates::claimed(&edits) {
        let args = json!({ "element": piece });
        service
            .edit(&me, &project, &model, "element.release", args)
            .await?;
    }
    Ok(Json(json!({
        "id": model.as_str(), "name": name, "team": team.as_str(), "package": package,
    })))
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
    let name = name_of(&asked.name, "model")?;
    let package = name_of(&asked.package, "package")?;
    let row = header(&service.kv, &project, &model).await?;
    no_clash(&service.kv, &project, &row.team, &name, &model).await?;
    let args = json!({ "name": name, "package": package });
    service
        .edit(&me, &project, &model, "model.rename", args)
        .await?;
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
    let row = header(&service.kv, &project, &model).await?;
    if let Some(other) = named_in_wip(&service.kv, &project, &row.team, &row.name, &model).await? {
        return Err(bad(format!(
            "This team's WIP folder has a model named {} now. Rename one of them, then restore this one.",
            other.name
        )));
    }
    service
        .edit(&me, &project, &model, "model.restore", json!({}))
        .await?;
    Ok(Json(json!({ "restored": true })))
}
