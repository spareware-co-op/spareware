//! Access checks. Rows in the store say who belongs where; Cedar decides from them on every
//! request. Each check reads the rows fresh, so taking someone off a project works at once. A row
//! that isn't there means no: the answer to an outsider is never an error.
//!
//! A project in the bin is a project whose `binned` is true; a model in its team's bin sits in the
//! team's `bin` folder rather than its WIP folder. The policy says what each may do.
//!
//! This file knows hubs, teams and folders, and turns them into a question. The answer comes
//! through [`Decider`], which is Cedar on the server: `kit-accounts` holds it, because Cedar is too
//! heavy for the crates a browser builds.

use construct_model::keys::{Place, list};
use construct_model::rows::{Model, Project};
use kit_core::Id;
use kit_ops::{Decider, Question};
use kit_store::{Kv, Place as KitPlace, Reader, StoreError, read_row};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The rules of who may do what, in Cedar.
pub const POLICY: &str = include_str!("../../policy/access.cedar");
/// The Cedar schema of the people, places and actions [`POLICY`] talks about.
pub const SCHEMA: &str = include_str!("../../policy/access.cedarschema");

/// Who may do what: reads the entities a request needs from the store and asks the decider.
pub struct Access<K: Kv, D: Decider> {
    kv: K,
    decider: D,
}

/// What a request acts on.
#[derive(Clone, Copy, Debug)]
pub enum Target<'a> {
    /// The directory of hubs and people.
    Directory,
    /// A person.
    Person(&'a Id),
    /// A hub.
    Hub(&'a Id),
    /// A project.
    Project(&'a Id),
    /// A team: its project and the team.
    Team(&'a Id, &'a Id),
    /// A folder: its project, team and folder.
    Folder(&'a Id, &'a Id, &'a Id),
    /// A model: its project and the model.
    Model(&'a Id, &'a Id),
    /// A package: its project, team, folder and the package.
    Package(&'a Id, &'a Id, &'a Id, &'a Id),
}

fn fault(what: impl std::fmt::Display) -> StoreError {
    StoreError::Damaged(what.to_string())
}

fn kind_name(kind: &str) -> String {
    format!("Spare::{kind}")
}

fn uid(kind: &str, id: &str) -> Value {
    json!({ "type": kind_name(kind), "id": id })
}

fn entity_ref(kind: &str, id: &str) -> Value {
    json!({ "__entity": uid(kind, id) })
}

/// The entities one request needs, collected as Cedar's JSON.
#[derive(Default)]
struct Slice {
    entities: BTreeMap<(String, String), Value>,
}

impl Slice {
    fn add(&mut self, kind: &str, id: &str, attrs: Value, parents: Vec<Value>) {
        let mut entity = Map::new();
        entity.insert("uid".to_owned(), uid(kind, id));
        entity.insert("attrs".to_owned(), attrs);
        entity.insert("parents".to_owned(), Value::Array(parents));
        let entity = Value::Object(entity);
        self.entities
            .insert((kind.to_owned(), id.to_owned()), entity);
    }

    async fn add_person<R: Reader>(
        &mut self,
        reader: &mut R,
        person: &Id,
    ) -> Result<(), StoreError> {
        let mut parents = Vec::new();
        for (key, _) in reader.scan(&list::memberships(person)).await? {
            match Place::parse(&key) {
                Some(Place::MemberOfHub { hub, .. }) => parents.push(uid("Hub", hub.as_str())),
                Some(Place::MemberOfProject { project, .. }) => {
                    parents.push(uid("Project", project.as_str()));
                }
                Some(Place::MemberOfTeam { project, team, .. }) => {
                    parents.push(uid("Team", &format!("{project}/{team}")));
                }
                _ => return Err(fault(format!("{key} isn't an access row"))),
            }
        }
        let admin = reader
            .get(&KitPlace::Admin(person.clone()).key())
            .await?
            .is_some();
        self.add(
            "Person",
            person.as_str(),
            json!({ "admin": admin }),
            parents,
        );
        Ok(())
    }

    async fn add_hub<R: Reader>(&mut self, reader: &mut R, hub: &Id) -> Result<(), StoreError> {
        let mut permits = Vec::new();
        for (key, _) in reader.scan(&list::bridges(hub)).await? {
            match Place::parse(&key) {
                Some(Place::Bridge { other, .. }) => {
                    permits.push(entity_ref("Hub", other.as_str()));
                }
                _ => return Err(fault(format!("{key} isn't a bridge row"))),
            }
        }
        self.add("Hub", hub.as_str(), json!({ "permits": permits }), vec![]);
        Ok(())
    }

    async fn add_project<R: Reader>(
        &mut self,
        reader: &mut R,
        project: &Id,
    ) -> Result<bool, StoreError> {
        let row: Option<Project> = read_row(reader, &Place::Project(project.clone()).key()).await?;
        let Some(row) = row else { return Ok(false) };
        self.add_hub(reader, &row.hub).await?;
        let binned = reader
            .get(&Place::ProjectBinned(project.clone()).key())
            .await?
            .is_some();
        let attrs = json!({ "hub": entity_ref("Hub", row.hub.as_str()), "binned": binned });
        self.add("Project", project.as_str(), attrs, vec![]);
        Ok(true)
    }

    async fn add_team<R: Reader>(
        &mut self,
        reader: &mut R,
        project: &Id,
        team: &Id,
    ) -> Result<bool, StoreError> {
        if !self.add_project(reader, project).await? {
            return Ok(false);
        }
        let place = Place::Team {
            project: project.clone(),
            team: team.clone(),
        };
        if reader.get(&place.key()).await?.is_none() {
            return Ok(false);
        }
        let attrs = json!({ "project": entity_ref("Project", project.as_str()) });
        self.add("Team", &format!("{project}/{team}"), attrs, vec![]);
        Ok(true)
    }

    async fn add_folder<R: Reader>(
        &mut self,
        reader: &mut R,
        project: &Id,
        team: &Id,
        kind: &Id,
    ) -> Result<bool, StoreError> {
        if !self.add_team(reader, project, team).await? {
            return Ok(false);
        }
        let team_id = format!("{project}/{team}");
        let attrs = json!({ "team": entity_ref("Team", &team_id), "kind": kind.as_str() });
        self.add("Folder", &format!("{team_id}/{kind}"), attrs, vec![]);
        Ok(true)
    }
}

impl<K: Kv, D: Decider> Access<K, D> {
    /// Access over this store, with this decider.
    pub fn new(kv: K, decider: D) -> Self {
        Self { kv, decider }
    }

    /// Asks the decider.
    ///
    /// # Errors
    ///
    /// A store error while reading the entities the request needs.
    pub async fn allowed(
        &self,
        person: &Id,
        action: &str,
        target: Target<'_>,
        to_hub: Option<&Id>,
    ) -> Result<bool, StoreError> {
        let mut snapshot = self.kv.snapshot().await?;
        let reader = &mut snapshot;
        let mut slice = Slice::default();
        slice.add_person(reader, person).await?;

        let (kind, id, found) = match target {
            Target::Directory => {
                slice.add("Directory", "all", json!({}), vec![]);
                ("Directory", "all".to_owned(), true)
            }
            Target::Person(other) => {
                slice.add_person(reader, other).await?;
                ("Person", other.to_string(), true)
            }
            Target::Hub(hub) => {
                slice.add_hub(reader, hub).await?;
                ("Hub", hub.to_string(), true)
            }
            Target::Project(project) => {
                let found = slice.add_project(reader, project).await?;
                ("Project", project.to_string(), found)
            }
            Target::Team(project, team) => {
                let found = slice.add_team(reader, project, team).await?;
                ("Team", format!("{project}/{team}"), found)
            }
            Target::Folder(project, team, folder) => {
                let found = slice.add_folder(reader, project, team, folder).await?;
                ("Folder", format!("{project}/{team}/{folder}"), found)
            }
            Target::Model(project, model) => {
                let place = Place::Model {
                    project: project.clone(),
                    model: model.clone(),
                };
                let row: Option<Model> = read_row(reader, &place.key()).await?;
                let id = format!("{project}/{model}");
                match row {
                    Some(row) => {
                        let binned = Place::ModelBinned {
                            project: project.clone(),
                            model: model.clone(),
                        };
                        let kind = if reader.get(&binned.key()).await?.is_some() {
                            "bin"
                        } else {
                            "wip"
                        };
                        let kind = Id::parse(kind).map_err(fault)?;
                        let found = slice.add_folder(reader, project, &row.team, &kind).await?;
                        let folder = format!("{project}/{}/{kind}", row.team);
                        let attrs = json!({ "folder": entity_ref("Folder", &folder) });
                        slice.add("Model", &id, attrs, vec![]);
                        ("Model", id, found)
                    }
                    None => ("Model", id, false),
                }
            }
            Target::Package(project, team, folder, item) => {
                let found = slice.add_folder(reader, project, team, folder).await?;
                let place = Place::Item {
                    project: project.clone(),
                    team: team.clone(),
                    folder: folder.clone(),
                    item: item.clone(),
                };
                let exists = reader.get(&place.key()).await?.is_some();
                let id = format!("{project}/{team}/{folder}/{item}");
                let folder_id = format!("{project}/{team}/{folder}");
                let attrs = json!({ "folder": entity_ref("Folder", &folder_id) });
                slice.add("Package", &id, attrs, vec![]);
                ("Package", id, found && exists)
            }
        };
        if !found {
            return Ok(false);
        }

        let mut context = json!({});
        if let Some(hub) = to_hub {
            slice.add_hub(reader, hub).await?;
            context = json!({ "to_hub": entity_ref("Hub", hub.as_str()) });
        }

        let question = Question {
            principal: (kind_name("Person"), person.to_string()),
            action: format!("{}::\"{action}\"", kind_name("Action")),
            resource: (kind_name(kind), id),
            context,
            entities: Value::Array(slice.entities.into_values().collect()),
        };
        self.decider.decide(&question).map_err(fault)
    }
}
