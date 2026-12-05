//! Projects from the page's project browser (plan job 26.1, note CON-A26-F2-P1-new-project-and-model):
//! a new project in a hub, with its number and a first team, that its maker joins at once; a
//! project renamed or renumbered; a project put in the bin and restored. Each is the directory's
//! own command (`project.add`, `project.person`, `team.add`, `team.person`, `project.rename`,
//! `project.bin`, `project.restore`) sent through its log in the administrator's name, so Cedar
//! answers for each (`directory.edit`) and the log says who did what.
//!
//! These routes refuse first, in words, what the commands leave to their callers: a name that is
//! blank or too long, a number that is too long, a name or a number another project of the hub
//! has (in the bin too, so restoring one never makes two), a hub that isn't there or that its maker
//! isn't in, and restoring a project whose name or number another has taken meanwhile. Every route
//! refuses a request another site's page sent (`crate::http::from_here_only`) and one bigger than a
//! few KiB.

use crate::administration::{DIRECTORY_ONLY, edit, fresh_id, name_of, there};
use crate::http::{ApiError, Me, Shared, from_here_only, id};
use crate::listing;
use crate::local_accounts::administrator;
use crate::service::Refusal;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::routing::post;
use axum::{Json, Router, middleware};
use construct_model::keys::{Place, list};
use construct_model::rows::Project;
use kit_core::Id;
use kit_store::{Kv, Reader, read_row};
use serde::Deserialize;
use serde_json::{Value, json};

/// The most a request here may carry: a name, a number and an ID or two.
const LARGEST_ASK: usize = 8 * 1024;

/// The most characters a project's number may have.
pub const LONGEST_NUMBER: usize = 50;

/// This part's routes. Each refuses a request another site's page sent, and one bigger than
/// [`LARGEST_ASK`], unread.
pub fn routes(app: &Shared) -> Router<Shared> {
    Router::new()
        .route("/api/projects", post(add))
        .route("/api/projects/{project}/rename", post(rename))
        .route("/api/projects/{project}/bin", post(bin))
        .route("/api/projects/{project}/restore", post(restore))
        .route_layer(middleware::from_fn_with_state(app.clone(), from_here_only))
        .layer(DefaultBodyLimit::max(LARGEST_ASK))
}

/// A number as given, without the spaces around it (empty text is none), or why it can't be one.
fn number_of(text: &str) -> Result<String, ApiError> {
    let number = text.trim();
    if number.chars().count() > LONGEST_NUMBER {
        return Err(ApiError(Refusal::Bad(format!(
            "A project's number can have at most {LONGEST_NUMBER} characters."
        ))));
    }
    Ok(number.to_owned())
}

/// Why another project of `hub` (other than `except`), in the bin or not, stops one being called
/// `name` or numbered `number`: the words to refuse with, or `None`. Names are compared without
/// regard to case; an empty number clashes with nothing.
async fn clash<K: Kv>(
    kv: &K,
    hub: &Id,
    name: &str,
    number: &str,
    except: Option<&Id>,
) -> Result<Option<String>, Refusal> {
    let mut snapshot = kv.snapshot().await?;
    for (key, _) in snapshot.scan(&list::hub_projects(hub)).await? {
        let Some(Place::HubProject { project, .. }) = Place::parse(&key) else {
            continue;
        };
        if except == Some(&project) {
            continue;
        }
        let row: Option<Project> =
            read_row(&mut snapshot, &Place::Project(project.clone()).key()).await?;
        let Some(row) = row else { continue };
        if row.name.to_lowercase() == name.to_lowercase() {
            return Ok(Some(format!(
                "This hub has a project named {} already.",
                row.name
            )));
        }
        if !number.is_empty() && listing::number(&mut snapshot, &project).await? == number {
            return Ok(Some(format!(
                "This hub has a project numbered {number} already."
            )));
        }
    }
    Ok(None)
}

/// Refuses with [`clash`]'s words, if any.
async fn no_clash<K: Kv>(
    kv: &K,
    hub: &Id,
    name: &str,
    number: &str,
    except: Option<&Id>,
) -> Result<(), ApiError> {
    match clash(kv, hub, name, number, except).await? {
        Some(why) => Err(ApiError(Refusal::Bad(why))),
        None => Ok(()),
    }
}

/// A project's row, or that there's no such project.
async fn project_row<K: Kv>(kv: &K, project: &Id) -> Result<Project, ApiError> {
    let mut snapshot = kv.snapshot().await.map_err(Refusal::from)?;
    let row: Option<Project> = read_row(&mut snapshot, &Place::Project(project.clone()).key())
        .await
        .map_err(Refusal::from)?;
    row.ok_or_else(|| ApiError(Refusal::Bad("There's no such project.".to_owned())))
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
    let name = name_of(&asked.name, "project")?;
    let number = number_of(&asked.number)?;
    let team_name = if asked.team.trim().is_empty() {
        None
    } else {
        Some(name_of(&asked.team, "team")?)
    };
    let hub = id(&asked.hub)?;
    let kv = &app.service.kv;
    if !there(kv, Place::Hub(hub.clone())).await? {
        return Err(ApiError(Refusal::Bad("There's no such hub.".to_owned())));
    }
    let member = Place::MemberOfHub {
        person: me.clone(),
        hub: hub.clone(),
    };
    if !there(kv, member).await? {
        return Err(ApiError(Refusal::Bad(
            "You can make a project only in a hub you are in.".to_owned(),
        )));
    }
    no_clash(kv, &hub, &name, &number, None).await?;
    let project = fresh_id(&app);
    let args =
        json!({ "id": project.as_str(), "name": name, "hub": hub.as_str(), "number": number });
    edit(&app, &me, "project.add", args).await?;
    let joining = json!({ "project": project.as_str(), "person": me.as_str() });
    edit(&app, &me, "project.person", joining).await?;
    let mut team = Value::Null;
    if let Some(team_name) = team_name {
        let made = fresh_id(&app);
        let args = json!({ "project": project.as_str(), "id": made.as_str(), "name": team_name });
        edit(&app, &me, "team.add", args).await?;
        let joining = json!({
            "project": project.as_str(), "team": made.as_str(), "person": me.as_str(),
        });
        edit(&app, &me, "team.person", joining).await?;
        team = json!(made.as_str());
    }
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
    let name = name_of(&asked.name, "project")?;
    let number = number_of(&asked.number)?;
    let row = project_row(&app.service.kv, &project).await?;
    no_clash(&app.service.kv, &row.hub, &name, &number, Some(&project)).await?;
    let args = json!({ "project": project.as_str(), "name": name, "number": number });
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
    let row = project_row(&app.service.kv, &project).await?;
    let mut snapshot = app.service.kv.snapshot().await.map_err(Refusal::from)?;
    let number = listing::number(&mut snapshot, &project)
        .await
        .map_err(Refusal::from)?;
    if let Some(why) = clash(
        &app.service.kv,
        &row.hub,
        &row.name,
        &number,
        Some(&project),
    )
    .await?
    {
        return Err(ApiError(Refusal::Bad(format!(
            "{why} Rename one of them, then restore this one."
        ))));
    }
    edit(
        &app,
        &me,
        "project.restore",
        json!({ "project": project.as_str() }),
    )
    .await?;
    Ok(Json(json!({ "restored": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_what_was_typed_without_its_spaces_and_not_too_long() {
        let numbered = |text: &str| number_of(text).ok();
        assert_eq!(numbered("  24-017 ").as_deref(), Some("24-017"));
        assert_eq!(numbered(" \t ").as_deref(), Some(""));
        let longest = "\u{e9}".repeat(LONGEST_NUMBER);
        assert_eq!(numbered(&longest), Some(longest.clone()));
        match number_of(&format!("{longest}7")) {
            Err(ApiError(Refusal::Bad(why))) => {
                assert_eq!(why, "A project's number can have at most 50 characters.");
            }
            _ => panic!("a number one too long was taken"),
        }
    }
}
