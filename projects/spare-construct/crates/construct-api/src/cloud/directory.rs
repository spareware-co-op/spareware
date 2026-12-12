//! The directory commands that are Spare Construct's: hubs, projects and teams (CON-A25-F1). They
//! sit in the directory's log beside the kit's commands for people, and the server runs both from
//! one list, each behind Cedar. Every project's people come from its hub's users and external users.
//!
//! A project has a number when its firm gives it one, kept in a row of its own
//! ([`Place::ProjectNumber`]), and goes to the bin and back ([`Place::ProjectBinned`]): a project in
//! the bin opens for nobody, and nothing in it does (access.cedar), until it is restored.
//!
//! `project.create` makes a project with its number, its maker on it and its first team in one
//! entry, and `project.rename` and `project.restore` keep a hub's project names and numbers apart
//! ([`super::names`]), each checking everything before it writes anything, in the log's own order:
//! two asks at once can't both take one name, and a refused one leaves nothing behind.
//! `project.add` stays as it was, so the logs already written replay as they did.

use super::names;
use construct_model::keys::Place;
use construct_model::rows::{Binned, Hub, HubRole, Project, Team};
use kit_core::Id;
use kit_ops::Edit;
use kit_store::{Place as KitPlace, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Context, Outcome};
use serde::Deserialize;

/// Whether a command is one of these.
#[must_use]
pub fn handles(cmd: &str) -> bool {
    matches!(
        cmd,
        "hub.add"
            | "hub.user"
            | "hub.external"
            | "hub.join"
            | "hub.permit"
            | "project.add"
            | "project.create"
            | "project.rename"
            | "project.bin"
            | "project.restore"
            | "project.person"
            | "team.add"
            | "team.person"
    )
}

#[derive(Deserialize)]
struct AddHub {
    #[serde(with = "kit_ops::id")]
    id: Id,
    name: String,
}

#[derive(Deserialize)]
struct HubPerson {
    #[serde(with = "kit_ops::id")]
    hub: Id,
    #[serde(with = "kit_ops::id")]
    person: Id,
}

#[derive(Deserialize)]
struct HubJoin {
    #[serde(with = "kit_ops::id")]
    hub: Id,
    #[serde(with = "kit_ops::id")]
    person: Id,
    role: HubRole,
}

#[derive(Deserialize)]
struct PermitBridge {
    #[serde(with = "kit_ops::id")]
    hub: Id,
    #[serde(with = "kit_ops::id")]
    other: Id,
}

#[derive(Deserialize)]
struct AddProject {
    #[serde(with = "kit_ops::id")]
    id: Id,
    name: String,
    #[serde(with = "kit_ops::id")]
    hub: Id,
    /// Its number; none, or empty text, is none.
    #[serde(default)]
    number: String,
}

#[derive(Deserialize)]
struct CreateProject {
    #[serde(with = "kit_ops::id")]
    id: Id,
    #[serde(with = "kit_ops::id")]
    hub: Id,
    name: String,
    /// Its number; none, or empty text, is none.
    #[serde(default)]
    number: String,
    /// Who joins it at once, and its first team; none is nobody.
    #[serde(default, with = "kit_ops::id::option")]
    maker: Option<Id>,
    /// Its first team; none is none.
    #[serde(default)]
    team: Option<FirstTeam>,
}

#[derive(Deserialize)]
struct FirstTeam {
    #[serde(with = "kit_ops::id")]
    id: Id,
    name: String,
}

#[derive(Deserialize)]
struct RenameProject {
    #[serde(with = "kit_ops::id")]
    project: Id,
    name: String,
    /// Its number; empty text takes it away.
    number: String,
}

#[derive(Deserialize)]
struct OneProject {
    #[serde(with = "kit_ops::id")]
    project: Id,
}

#[derive(Deserialize)]
struct ProjectPerson {
    #[serde(with = "kit_ops::id")]
    project: Id,
    #[serde(with = "kit_ops::id")]
    person: Id,
}

#[derive(Deserialize)]
struct AddTeam {
    #[serde(with = "kit_ops::id")]
    project: Id,
    #[serde(with = "kit_ops::id")]
    id: Id,
    name: String,
}

#[derive(Deserialize)]
struct TeamPerson {
    #[serde(with = "kit_ops::id")]
    project: Id,
    #[serde(with = "kit_ops::id")]
    team: Id,
    #[serde(with = "kit_ops::id")]
    person: Id,
}

/// Reads a command's arguments, or turns the edit back saying why.
macro_rules! args {
    ($edit:expr, $kind:ty) => {
        match serde_json::from_value::<$kind>($edit.args.clone()) {
            Ok(args) => args,
            Err(e) => return Ok(Err(format!("That edit isn't valid: {e}"))),
        }
    };
}

/// A value the rules allow, or the edit turned back in the rules' words.
macro_rules! or_refuse {
    ($checked:expr) => {
        match $checked {
            Ok(value) => value,
            Err(why) => return Ok(Err(why)),
        }
    };
}

async fn put<T: Txn>(
    txn: &mut T,
    place: Place,
    row: &impl serde::Serialize,
) -> Result<(), StoreError> {
    txn.put(place.key(), to_row(row)?).await
}

async fn has<T: Txn>(txn: &mut T, place: Place) -> Result<bool, StoreError> {
    Ok(txn.get(&place.key()).await?.is_some())
}

async fn is_person<T: Txn>(txn: &mut T, person: &Id) -> Result<bool, StoreError> {
    Ok(txn
        .get(&KitPlace::Person(person.clone()).key())
        .await?
        .is_some())
}

async fn add_to_hub<T: Txn>(
    txn: &mut T,
    hub: &Id,
    person: &Id,
    role: HubRole,
) -> Result<(), StoreError> {
    put(
        txn,
        Place::MemberOfHub {
            person: person.clone(),
            hub: hub.clone(),
        },
        &role,
    )
    .await?;
    put(
        txn,
        Place::HubUser {
            hub: hub.clone(),
            person: person.clone(),
        },
        &role,
    )
    .await
}

/// Someone's first hub as one of its own people is their home.
async fn first_home<T: Txn>(txn: &mut T, person: &Id, hub: &Id) -> Result<(), StoreError> {
    let home = Place::Home(person.clone());
    if !has(txn, home.clone()).await? {
        put(txn, home, &hub.as_str()).await?;
    }
    Ok(())
}

/// Someone joins a hub once, in one place. `hub.user` and `hub.external` put them in whatever they
/// were, and stay so for the logs already written; this is checked here, in the log's own order, so
/// two asks at once can't both join, the second changing the first one's place. A change of place
/// is not a join.
async fn join_hub<T: Txn>(txn: &mut T, edit: &Edit) -> Result<Result<(), String>, StoreError> {
    let args = args!(edit, HubJoin);
    if !has(txn, Place::Hub(args.hub.clone())).await? {
        return Ok(Err("There's no such hub.".to_owned()));
    }
    if !is_person(txn, &args.person).await? {
        return Ok(Err("There's no such person.".to_owned()));
    }
    let member = Place::MemberOfHub {
        person: args.person.clone(),
        hub: args.hub.clone(),
    };
    if has(txn, member).await? {
        return Ok(Err("That person is already in this hub.".to_owned()));
    }
    add_to_hub(txn, &args.hub, &args.person, args.role).await?;
    if args.role == HubRole::User {
        first_home(txn, &args.person, &args.hub).await?;
    }
    Ok(Ok(()))
}

/// People are added to a project from its hub's users and external users, and no other way.
async fn add_to_project<T: Txn>(
    txn: &mut T,
    project: &Id,
    person: &Id,
) -> Result<Result<(), String>, StoreError> {
    let row: Option<Project> = read_row(txn, &Place::Project(project.clone()).key()).await?;
    let Some(row) = row else {
        return Ok(Err("There's no such project.".to_owned()));
    };
    let member = Place::MemberOfHub {
        person: person.clone(),
        hub: row.hub.clone(),
    };
    if !has(txn, member).await? {
        return Ok(Err(format!("{person} isn't in the project's hub.")));
    }
    let place = Place::MemberOfProject {
        person: person.clone(),
        project: project.clone(),
    };
    put(txn, place, &true).await?;
    Ok(Ok(()))
}

/// Writes a project's number, or takes it away when it is empty.
async fn put_number<T: Txn>(txn: &mut T, project: &Id, number: &str) -> Result<(), StoreError> {
    let place = Place::ProjectNumber(project.clone());
    if number.is_empty() {
        txn.delete(place.key()).await
    } else {
        put(txn, place, &number).await
    }
}

/// A new project with its number, its maker on it, and its first team with its maker on it, in one
/// entry. Everything is checked before anything is written, so a refused one leaves nothing.
async fn create_project<T: Txn>(
    txn: &mut T,
    edit: &Edit,
) -> Result<Result<(), String>, StoreError> {
    let args = args!(edit, CreateProject);
    let name = or_refuse!(names::name(&args.name, "project"));
    let number = or_refuse!(names::number(&args.number));
    let team = match &args.team {
        Some(team) => Some((team.id.clone(), or_refuse!(names::name(&team.name, "team")))),
        None => None,
    };
    if !has(txn, Place::Hub(args.hub.clone())).await? {
        return Ok(Err("There's no such hub.".to_owned()));
    }
    if has(txn, Place::Project(args.id.clone())).await? {
        return Ok(Err("That project is there already.".to_owned()));
    }
    if let Some(maker) = &args.maker {
        let member = Place::MemberOfHub {
            person: maker.clone(),
            hub: args.hub.clone(),
        };
        if !has(txn, member).await? {
            return Ok(Err(if *maker == edit.person {
                "You can make a project only in a hub you are in.".to_owned()
            } else {
                format!("{maker} isn't in the project's hub.")
            }));
        }
    }
    if let Some(why) = names::project_clash(txn, &args.hub, &name, &number, None).await? {
        return Ok(Err(why));
    }
    let project = args.id;
    let row = Project {
        id: project.clone(),
        name,
        hub: args.hub.clone(),
    };
    put(txn, Place::Project(project.clone()), &row).await?;
    put_number(txn, &project, &number).await?;
    let place = Place::HubProject {
        hub: args.hub,
        project: project.clone(),
    };
    put(txn, place, &true).await?;
    if let Some(maker) = &args.maker {
        let place = Place::MemberOfProject {
            person: maker.clone(),
            project: project.clone(),
        };
        put(txn, place, &true).await?;
    }
    if let Some((team, name)) = team {
        let row = Team {
            id: team.clone(),
            name,
        };
        let place = Place::Team {
            project: project.clone(),
            team: team.clone(),
        };
        put(txn, place, &row).await?;
        if let Some(maker) = args.maker {
            let place = Place::MemberOfTeam {
                person: maker,
                project,
                team,
            };
            put(txn, place, &true).await?;
        }
    }
    Ok(Ok(()))
}

/// Makes, renames or renumbers a project, or puts it in the bin or takes it out.
async fn change_project<T: Txn>(
    txn: &mut T,
    context: &Context<'_>,
    edit: &Edit,
) -> Result<Result<(), String>, StoreError> {
    match edit.cmd.as_str() {
        // As it always was, so the logs already written replay as they did: it checks no name.
        "project.add" => {
            let args = args!(edit, AddProject);
            if !has(txn, Place::Hub(args.hub.clone())).await? {
                return Ok(Err("There's no such hub.".to_owned()));
            }
            let row = Project {
                id: args.id.clone(),
                name: args.name,
                hub: args.hub.clone(),
            };
            put(txn, Place::Project(args.id.clone()), &row).await?;
            put_number(txn, &args.id, args.number.trim()).await?;
            let place = Place::HubProject {
                hub: args.hub,
                project: args.id,
            };
            put(txn, place, &true).await?;
        }
        "project.create" => return create_project(txn, edit).await,
        "project.rename" => {
            let args = args!(edit, RenameProject);
            let place = Place::Project(args.project.clone());
            let row: Option<Project> = read_row(txn, &place.key()).await?;
            let Some(mut row) = row else {
                return Ok(Err("There's no such project.".to_owned()));
            };
            let name = or_refuse!(names::name(&args.name, "project"));
            let number = or_refuse!(names::number(&args.number));
            let except = Some(&args.project);
            if let Some(why) = names::project_clash(txn, &row.hub, &name, &number, except).await? {
                return Ok(Err(why));
            }
            row.name = name;
            put(txn, place, &row).await?;
            put_number(txn, &args.project, &number).await?;
        }
        "project.bin" => {
            let args = args!(edit, OneProject);
            if !has(txn, Place::Project(args.project.clone())).await? {
                return Ok(Err("There's no such project.".to_owned()));
            }
            let place = Place::ProjectBinned(args.project);
            if has(txn, place.clone()).await? {
                return Ok(Err("That project is in the bin already.".to_owned()));
            }
            let row = Binned {
                by: edit.person.clone(),
                at_ms: context.now_ms,
            };
            put(txn, place, &row).await?;
        }
        // Projects made before the names were checked here may share one; the one taken out of
        // the bin waits until they don't.
        "project.restore" => {
            let args = args!(edit, OneProject);
            let place = Place::ProjectBinned(args.project.clone());
            if !has(txn, place.clone()).await? {
                return Ok(Err("That project isn't in the bin.".to_owned()));
            }
            let row: Option<Project> =
                read_row(txn, &Place::Project(args.project.clone()).key()).await?;
            if let Some(row) = row {
                let number = names::number_of(txn, &args.project).await?;
                let except = Some(&args.project);
                let clash = names::project_clash(txn, &row.hub, &row.name, &number, except).await?;
                if let Some(why) = clash {
                    return Ok(Err(format!(
                        "{why} Rename one of them, then restore this one."
                    )));
                }
            }
            txn.delete(place.key()).await?;
        }
        other => return Ok(Err(format!("Unknown command {other}."))),
    }
    Ok(Ok(()))
}

/// Runs one of these commands.
///
/// # Errors
///
/// A store error; a command that cannot be made is the outcome's error instead.
pub async fn apply<T: Txn>(
    txn: &mut T,
    context: &Context<'_>,
    edit: &Edit,
) -> Result<Outcome, StoreError> {
    match edit.cmd.as_str() {
        "hub.add" => {
            let args = args!(edit, AddHub);
            let row = Hub {
                id: args.id.clone(),
                name: args.name,
            };
            put(txn, Place::Hub(args.id), &row).await?;
        }
        // Someone's first hub is their home.
        "hub.user" => {
            let args = args!(edit, HubPerson);
            if !is_person(txn, &args.person).await? {
                return Ok(Err("There's no such person.".to_owned()));
            }
            if !has(txn, Place::Hub(args.hub.clone())).await? {
                return Ok(Err("There's no such hub.".to_owned()));
            }
            add_to_hub(txn, &args.hub, &args.person, HubRole::User).await?;
            first_home(txn, &args.person, &args.hub).await?;
        }
        "hub.external" => {
            let args = args!(edit, HubPerson);
            if !is_person(txn, &args.person).await? {
                return Ok(Err("There's no such person.".to_owned()));
            }
            add_to_hub(txn, &args.hub, &args.person, HubRole::External).await?;
        }
        "hub.join" => {
            if let Err(reason) = join_hub(txn, edit).await? {
                return Ok(Err(reason));
            }
        }
        "hub.permit" => {
            let args = args!(edit, PermitBridge);
            let place = Place::Bridge {
                hub: args.hub,
                other: args.other,
            };
            put(txn, place, &true).await?;
        }
        "project.add" | "project.create" | "project.rename" | "project.bin" | "project.restore" => {
            if let Err(reason) = change_project(txn, context, edit).await? {
                return Ok(Err(reason));
            }
        }
        "project.person" => {
            let args = args!(edit, ProjectPerson);
            if let Err(reason) = add_to_project(txn, &args.project, &args.person).await? {
                return Ok(Err(reason));
            }
        }
        "team.add" => {
            let args = args!(edit, AddTeam);
            let row = Team {
                id: args.id.clone(),
                name: args.name,
            };
            let place = Place::Team {
                project: args.project,
                team: args.id,
            };
            put(txn, place, &row).await?;
        }
        "team.person" => {
            let args = args!(edit, TeamPerson);
            if let Err(reason) = add_to_project(txn, &args.project, &args.person).await? {
                return Ok(Err(reason));
            }
            let place = Place::MemberOfTeam {
                person: args.person,
                project: args.project,
                team: args.team,
            };
            put(txn, place, &true).await?;
        }
        other => return Ok(Err(format!("Unknown command {other}."))),
    }
    Ok(Ok(Applied::default()))
}
