//! The directory as administrators keep it (plan job 22.2, piece A139, note
//! CON-A23-F2-P1-office-server): every hub, project and team, and who is in each, read whole for
//! the page's administration screens, and the directory's own commands to add them and their
//! people (`hub.add`, `hub.user`, `hub.external`, `project.add`, `project.person`, `team.add`,
//! `team.person`), each sent in the administrator's name through the directory's log.
//!
//! Only an administrator (Cedar's `directory.edit`) reads or changes anything here, and the
//! directory's commands check it again. A refusal is the command's own words, or these routes'
//! for what the commands leave to their callers: a name that is blank or too long, a team of a
//! project that isn't there, a person put in a hub or on a team that isn't there, someone put in a
//! hub they are in already (a change of role is not a join), and the server's own account put
//! anywhere. The commands keep their meaning, so existing logs replay as they did. Every route
//! refuses a request another site's page sent (`crate::http::from_here_only`) and one bigger than
//! a few KiB.
//!
//! Not here: bridges between hubs (`hub.permit`), and taking anyone off a hub, project or team,
//! which the directory has no command for yet.

use crate::http::{ApiError, Me, Shared, from_here_only, id};
use crate::local_accounts::administrator;
use crate::service::Refusal;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use construct_model::keys::{Place, list};
use construct_model::rows::{Hub, HubRole, Project, Team};
use kit_accounts::SYSTEM;
use kit_accounts::rows::Person;
use kit_core::Id;
use kit_store::key::list as kit_list;
use kit_store::{Kv, Reader, from_row, scan_rows};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The most a request here may carry: a name and an ID or two.
const LARGEST_ASK: usize = 8 * 1024;

/// The most characters a hub's, project's or team's name may have.
pub const LONGEST_NAME: usize = 200;

/// This part's routes. Each refuses a request another site's page sent, and one bigger than
/// [`LARGEST_ASK`], unread.
pub fn routes(app: &Shared) -> Router<Shared> {
    Router::new()
        .route("/api/directory", get(directory))
        .route("/api/directory/hubs", post(add_hub))
        .route("/api/directory/hubs/{hub}/people", post(hub_person))
        .route("/api/directory/projects", post(add_project))
        .route(
            "/api/directory/projects/{project}/people",
            post(project_person),
        )
        .route("/api/directory/projects/{project}/teams", post(add_team))
        .route(
            "/api/directory/projects/{project}/teams/{team}/people",
            post(team_person),
        )
        .route_layer(middleware::from_fn_with_state(app.clone(), from_here_only))
        .layer(DefaultBodyLimit::max(LARGEST_ASK))
}

/// What a member asking to read or change the directory is told.
pub(crate) const DIRECTORY_ONLY: &str =
    "Only an administrator can manage hubs, projects and teams.";

/// What putting the server's own account anywhere is told: it makes the directory's own edits and
/// is no one's colleague.
const NOT_SYSTEM: &str = "The server's own account can't be put in a hub, project or team.";

/// The person a request names, or why it can't name them: not an ID, or the server's own account.
fn person_of(asked: &str) -> Result<Id, ApiError> {
    let person = id(asked)?;
    if person.as_str() == SYSTEM {
        return Err(ApiError(Refusal::Bad(NOT_SYSTEM.to_owned())));
    }
    Ok(person)
}

/// A name as given, without the spaces around it, or why it can't be one.
pub(crate) fn name_of(text: &str, what: &str) -> Result<String, ApiError> {
    let name = text.trim();
    if name.is_empty() {
        return Err(ApiError(Refusal::Bad(format!("A {what} needs a name."))));
    }
    if name.chars().count() > LONGEST_NAME {
        return Err(ApiError(Refusal::Bad(format!(
            "A {what}'s name can have at most {LONGEST_NAME} characters."
        ))));
    }
    Ok(name.to_owned())
}

/// Sends one directory command in `me`'s name; a command turned back is its own words.
pub(crate) async fn edit(app: &Shared, me: &Id, cmd: &str, args: Value) -> Result<(), ApiError> {
    let said = app.service.accounts.try_directory(me, cmd, args).await?;
    said.map_err(|why| ApiError(Refusal::Bad(why)))
}

/// A new ID for a hub, project or team, as the server makes one for a person.
pub(crate) fn fresh_id(app: &Shared) -> Id {
    crate::shapes::fresh_client(app.service.clock.now_ms())
}

/// One person's place in a hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum HubPlace {
    /// One of the hub's own people.
    User,
    /// Someone from another firm, let in to particular projects.
    External,
}

/// Every hub, its people and projects, each project's people and teams, and each team's people;
/// and everyone who could be put on them. Each list is by name.
async fn directory(State(app): State<Shared>, Me(me): Me) -> Result<Json<Value>, ApiError> {
    administrator(&app, &me, DIRECTORY_ONLY).await?;
    Ok(Json(read_directory(&app.service.kv).await?))
}

/// The whole directory, as [`directory`] answers it.
async fn read_directory<K: Kv>(kv: &K) -> Result<Value, Refusal> {
    let mut snapshot = kv.snapshot().await?;
    let mut people: Vec<Person> = scan_rows(&mut snapshot, &kit_list::people()).await?;
    people.retain(|person| person.id.as_str() != SYSTEM);
    people.sort_by(|a, b| (&a.name, a.id.as_str()).cmp(&(&b.name, b.id.as_str())));
    let order: BTreeMap<String, usize> = people
        .iter()
        .enumerate()
        .map(|(at, person)| (person.id.as_str().to_owned(), at))
        .collect();
    let by_name = |ids: &mut Vec<Id>| ids.sort_by_key(|id| order.get(id.as_str()).copied());

    let mut in_hub: BTreeMap<Id, Vec<(Id, HubRole)>> = BTreeMap::new();
    let mut in_project: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    let mut in_team: BTreeMap<(Id, Id), Vec<Id>> = BTreeMap::new();
    for (key, value) in snapshot.scan(&list::all_memberships()).await? {
        match Place::parse(&key) {
            Some(Place::MemberOfHub { person, hub }) => {
                let role: HubRole = from_row(&value)?;
                in_hub.entry(hub).or_default().push((person, role));
            }
            Some(Place::MemberOfProject { person, project }) => {
                in_project.entry(project).or_default().push(person);
            }
            Some(Place::MemberOfTeam {
                person,
                project,
                team,
            }) => in_team.entry((project, team)).or_default().push(person),
            _ => {}
        }
    }

    let mut projects: Vec<Project> = scan_rows(&mut snapshot, &list::projects()).await?;
    projects.sort_by(|a, b| (&a.name, a.id.as_str()).cmp(&(&b.name, b.id.as_str())));
    let mut projects_of: BTreeMap<Id, Vec<Value>> = BTreeMap::new();
    for project in projects {
        let mut teams: Vec<Team> = scan_rows(&mut snapshot, &list::teams(&project.id)).await?;
        teams.sort_by(|a, b| (&a.name, a.id.as_str()).cmp(&(&b.name, b.id.as_str())));
        let teams: Vec<Value> = teams
            .into_iter()
            .map(|team| {
                let mut on = in_team
                    .remove(&(project.id.clone(), team.id.clone()))
                    .unwrap_or_default();
                by_name(&mut on);
                json!({ "id": team.id.as_str(), "name": team.name, "people": ids(&on) })
            })
            .collect();
        let mut on = in_project.remove(&project.id).unwrap_or_default();
        by_name(&mut on);
        projects_of
            .entry(project.hub.clone())
            .or_default()
            .push(json!({
                "id": project.id.as_str(), "name": project.name, "people": ids(&on), "teams": teams,
            }));
    }

    let mut rows: Vec<Hub> = Vec::new();
    for (key, value) in snapshot.scan(&list::hubs()).await? {
        if matches!(Place::parse(&key), Some(Place::Hub(_))) {
            rows.push(from_row(&value)?);
        }
    }
    rows.sort_by(|a, b| (&a.name, a.id.as_str()).cmp(&(&b.name, b.id.as_str())));
    let mut hubs = Vec::new();
    for hub in rows {
        let mut on = in_hub.remove(&hub.id).unwrap_or_default();
        on.sort_by_key(|(person, _)| order.get(person.as_str()).copied());
        let on: Vec<Value> = on
            .iter()
            .map(|(person, role)| json!({ "id": person.as_str(), "role": role }))
            .collect();
        let projects = projects_of.remove(&hub.id).unwrap_or_default();
        hubs.push(json!({
            "id": hub.id.as_str(), "name": hub.name, "people": on, "projects": projects,
        }));
    }
    let people: Vec<Value> = people
        .iter()
        .map(|person| json!({ "id": person.id.as_str(), "name": person.name }))
        .collect();
    Ok(json!({ "people": people, "hubs": hubs }))
}

fn ids(people: &[Id]) -> Vec<&str> {
    people.iter().map(Id::as_str).collect()
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

/// A new hub.
async fn add_hub(
    State(app): State<Shared>,
    Me(me): Me,
    Json(asked): Json<Named>,
) -> Result<Json<Value>, ApiError> {
    administrator(&app, &me, DIRECTORY_ONLY).await?;
    let name = name_of(&asked.name, "hub")?;
    let hub = fresh_id(&app);
    edit(
        &app,
        &me,
        "hub.add",
        json!({ "id": hub.as_str(), "name": name }),
    )
    .await?;
    Ok(Json(json!({ "id": hub.as_str() })))
}

#[derive(Deserialize)]
struct HubJoining {
    person: String,
    role: HubPlace,
}

/// Someone joins a hub, as one of its own people or an external one. The first hub a person
/// joins as one of its own is their home; joining as an external one gives no home. The hub must
/// be there: the directory's `hub.external` takes any hub's ID, and its meaning stays as it is so
/// that the logs already written replay the same. Someone in the hub already, in either place, is
/// refused: both commands would quietly change their place, and a change of role is not a join.
async fn hub_person(
    State(app): State<Shared>,
    Me(me): Me,
    Path(hub): Path<String>,
    Json(asked): Json<HubJoining>,
) -> Result<Json<Value>, ApiError> {
    administrator(&app, &me, DIRECTORY_ONLY).await?;
    let hub = id(&hub)?;
    let person = person_of(&asked.person)?;
    if !there(&app.service.kv, Place::Hub(hub.clone())).await? {
        return Err(ApiError(Refusal::Bad("There's no such hub.".to_owned())));
    }
    let member = Place::MemberOfHub {
        person: person.clone(),
        hub: hub.clone(),
    };
    if there(&app.service.kv, member).await? {
        return Err(ApiError(Refusal::Bad(
            "That person is already in this hub.".to_owned(),
        )));
    }
    let cmd = match asked.role {
        HubPlace::User => "hub.user",
        HubPlace::External => "hub.external",
    };
    let args = json!({ "hub": hub.as_str(), "person": person.as_str() });
    edit(&app, &me, cmd, args).await?;
    Ok(Json(json!({ "added": true })))
}

#[derive(Deserialize)]
struct NewProject {
    hub: String,
    name: String,
}

/// A new project in a hub.
async fn add_project(
    State(app): State<Shared>,
    Me(me): Me,
    Json(asked): Json<NewProject>,
) -> Result<Json<Value>, ApiError> {
    administrator(&app, &me, DIRECTORY_ONLY).await?;
    let name = name_of(&asked.name, "project")?;
    let hub = id(&asked.hub)?;
    let project = fresh_id(&app);
    let args = json!({ "id": project.as_str(), "name": name, "hub": hub.as_str() });
    edit(&app, &me, "project.add", args).await?;
    Ok(Json(json!({ "id": project.as_str() })))
}

#[derive(Deserialize)]
struct Joining {
    person: String,
}

/// Someone of the project's hub joins the project.
async fn project_person(
    State(app): State<Shared>,
    Me(me): Me,
    Path(project): Path<String>,
    Json(asked): Json<Joining>,
) -> Result<Json<Value>, ApiError> {
    administrator(&app, &me, DIRECTORY_ONLY).await?;
    let args =
        json!({ "project": id(&project)?.as_str(), "person": person_of(&asked.person)?.as_str() });
    edit(&app, &me, "project.person", args).await?;
    Ok(Json(json!({ "added": true })))
}

/// Whether `place` is in the store now.
pub(crate) async fn there<K: Kv>(kv: &K, place: Place) -> Result<bool, Refusal> {
    let mut snapshot = kv.snapshot().await?;
    Ok(snapshot.get(&place.key()).await?.is_some())
}

/// A new team in a project.
async fn add_team(
    State(app): State<Shared>,
    Me(me): Me,
    Path(project): Path<String>,
    Json(asked): Json<Named>,
) -> Result<Json<Value>, ApiError> {
    administrator(&app, &me, DIRECTORY_ONLY).await?;
    let name = name_of(&asked.name, "team")?;
    let project = id(&project)?;
    if !there(&app.service.kv, Place::Project(project.clone())).await? {
        return Err(ApiError(Refusal::Bad(
            "There's no such project.".to_owned(),
        )));
    }
    let team = fresh_id(&app);
    let args = json!({ "project": project.as_str(), "id": team.as_str(), "name": name });
    edit(&app, &me, "team.add", args).await?;
    Ok(Json(json!({ "id": team.as_str() })))
}

/// Someone of the project's hub joins one of its teams, and so the project.
async fn team_person(
    State(app): State<Shared>,
    Me(me): Me,
    Path((project, team)): Path<(String, String)>,
    Json(asked): Json<Joining>,
) -> Result<Json<Value>, ApiError> {
    administrator(&app, &me, DIRECTORY_ONLY).await?;
    let (project, team) = (id(&project)?, id(&team)?);
    let place = Place::Team {
        project: project.clone(),
        team: team.clone(),
    };
    if !there(&app.service.kv, place).await? {
        return Err(ApiError(Refusal::Bad("There's no such team.".to_owned())));
    }
    let args = json!({
        "project": project.as_str(), "team": team.as_str(), "person": person_of(&asked.person)?.as_str(),
    });
    edit(&app, &me, "team.person", args).await?;
    Ok(Json(json!({ "added": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_what_was_typed_without_its_spaces_and_not_blank_or_too_long() {
        let named = |text: &str| name_of(text, "team").ok();
        let refused = |text: &str| match name_of(text, "team") {
            Err(ApiError(Refusal::Bad(why))) => why,
            _ => String::new(),
        };
        assert_eq!(named("  Studio  ").as_deref(), Some("Studio"));
        assert_eq!(refused(" \t "), "A team needs a name.");
        let longest = "\u{e9}".repeat(LONGEST_NAME);
        assert_eq!(named(&longest), Some(longest.clone()));
        assert_eq!(
            refused(&format!("{longest}x")),
            "A team's name can have at most 200 characters."
        );
    }
}
