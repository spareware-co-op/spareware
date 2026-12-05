//! Spare Construct's tables in the store, on top of the kit's key layout. FORMAT.md describes them
//! for people; this is the reference for code. Published: a key written here stays readable
//! forever. [`Place`] is the one list: every key is built from a place, and parsing a key gives
//! that place back or nothing. The fuzz target holds the two together.

use kit_core::Id;
use kit_store::{Key, Prefix, Scope, table, table_prefix};

/// Everything Spare Construct stores outside the kit's own tables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A built body, by content ID. Derived.
    Body {
        /// The project.
        project: Id,
        /// The body's content ID.
        id: Id,
    },
    /// A display record, by content ID. Derived.
    Display {
        /// The project.
        project: Id,
        /// The display's content ID.
        id: Id,
    },
    /// What regeneration made of an element. Derived.
    Built {
        /// The project.
        project: Id,
        /// The document the element is in.
        document: Id,
        /// The element.
        element: Id,
    },
    /// How far regeneration has got through a project's log. Derived.
    Regenerated {
        /// The project.
        project: Id,
    },
    /// The version of the display index (`Shown`) a project's rows were last written complete
    /// under, a whole number. A project whose regeneration has begun and which has no such row,
    /// or an older one, has rows that may name displays the index lacks. Derived.
    ShownVersion {
        /// The project.
        project: Id,
    },
    /// A row every chunk of a build of a project's display index writes and a rebuild of the
    /// project clears (and nothing else touches), so that the two cannot both commit having read
    /// the same built rows: the store sees two writes of one key. Derived.
    ShownBuild {
        /// The project.
        project: Id,
    },
    /// Which elements touch a 5 m cell of a level, so a browser loads only what is in view. Derived.
    Area {
        /// The project.
        project: Id,
        /// The document the element is in.
        document: Id,
        /// The level, by its permanent ID. A key written when levels were integers holds the
        /// integer's decimal text, which is the ID of the level it implies (construct-levels).
        level: Id,
        /// The cell's column, counted in 5 m steps.
        x: i64,
        /// The cell's row, counted in 5 m steps.
        y: i64,
        /// The element that touches it.
        element: Id,
    },
    /// Which elements of a document name a display in their built row, so the display route
    /// answers a hash from the rows of that display alone and not from a scan of the whole model.
    /// Derived: written and deleted in the transaction that writes and deletes the built row.
    Shown {
        /// The project.
        project: Id,
        /// The document the element is in.
        document: Id,
        /// The display, by content ID.
        display: Id,
        /// The element whose built row names it.
        element: Id,
    },
    /// Which elements of a document are of a kind, whether or not they have a shape, so a page
    /// that works on one kind (Workshop's parts) finds them without a place in the plan. Derived.
    Kind {
        /// The project.
        project: Id,
        /// The document the element is in.
        document: Id,
        /// The element's kind.
        kind: Id,
        /// The element.
        element: Id,
    },
    /// Which elements of a document build their shape from another record (parameter values, a
    /// type, a level), so a change to that record rebuilds them. Derived.
    Reads {
        /// The project.
        project: Id,
        /// The document the element is in.
        document: Id,
        /// The element.
        element: Id,
    },
    /// A model's header in a team's WIP folder.
    Model {
        /// The project.
        project: Id,
        /// The model.
        model: Id,
    },
    /// A team of a project.
    Team {
        /// The project.
        project: Id,
        /// The team.
        team: Id,
    },
    /// A package in a team's Shared or Consumed folder.
    Item {
        /// The project.
        project: Id,
        /// The team whose folder it is.
        team: Id,
        /// The folder.
        folder: Id,
        /// The package.
        item: Id,
    },
    /// The last package number of a model.
    Version {
        /// The project.
        project: Id,
        /// The model.
        model: Id,
    },
    /// A package bridged in and waiting for the team to take it.
    Incoming {
        /// The project.
        project: Id,
        /// The waiting package.
        id: Id,
    },
    /// A link from a model.
    Link {
        /// The project.
        project: Id,
        /// The model that links.
        model: Id,
        /// The link.
        link: Id,
    },
    /// A model in its team's bin: out of the WIP folder, kept until someone restores it.
    ModelBinned {
        /// The project.
        project: Id,
        /// The model.
        model: Id,
    },
    /// A hub.
    Hub(Id),
    /// A project of a hub.
    HubProject {
        /// The hub.
        hub: Id,
        /// The project.
        project: Id,
    },
    /// A project.
    Project(Id),
    /// A project's number, as its firm numbers its jobs: text, kept apart from the project's row.
    ProjectNumber(Id),
    /// A project in the bin: closed to everyone until an administrator restores it.
    ProjectBinned(Id),
    /// A person's home hub.
    Home(Id),
    /// A person belongs to a hub.
    MemberOfHub {
        /// The person.
        person: Id,
        /// The hub.
        hub: Id,
    },
    /// A person belongs to a project.
    MemberOfProject {
        /// The person.
        person: Id,
        /// The project.
        project: Id,
    },
    /// A person belongs to a team of a project.
    MemberOfTeam {
        /// The person.
        person: Id,
        /// The project.
        project: Id,
        /// The team.
        team: Id,
    },
    /// The same hub membership looked up from the hub's side.
    HubUser {
        /// The hub.
        hub: Id,
        /// The person.
        person: Id,
    },
    /// `hub` permits bridges with `other`. A bridge needs this row from both sides.
    Bridge {
        /// The hub that permits.
        hub: Id,
        /// The hub it permits bridges with.
        other: Id,
    },
}

fn in_project(project: &Id) -> Scope {
    Scope::Project(project.clone())
}

fn id(text: &str) -> Option<Id> {
    Id::parse(text).ok()
}

/// A number, only in the one way this layout writes it: no `+`, no leading zeros, no `-0`.
fn number<T: std::str::FromStr + ToString>(text: &str) -> Option<T> {
    let value = text.parse::<T>().ok()?;
    (value.to_string() == text).then_some(value)
}

/// The key of a project's table that holds one row a model.
fn of_model(project: &Id, name: &str, model: &Id) -> Key {
    in_project(project).table(name, &[model.as_str()])
}

impl Place {
    /// The key of this place.
    #[must_use]
    pub fn key(&self) -> Key {
        match self {
            Self::Body { project, id } => in_project(project).table("body", &[id.as_str()]),
            Self::Display { project, id } => in_project(project).table("display", &[id.as_str()]),
            Self::Built {
                project,
                document,
                element,
            } => in_project(project).table("built", &[document.as_str(), element.as_str()]),
            Self::Regenerated { project } => in_project(project).table("regenerated", &[]),
            Self::ShownVersion { project } => in_project(project).table("shownversion", &[]),
            Self::ShownBuild { project } => in_project(project).table("shownbuild", &[]),
            Self::Area {
                project,
                document,
                level,
                x,
                y,
                element,
            } => {
                let (x, y) = (x.to_string(), y.to_string());
                let parts = [document.as_str(), level.as_str(), &x, &y, element.as_str()];
                in_project(project).table("area", &parts)
            }
            Self::Shown {
                project,
                document,
                display,
                element,
            } => {
                let parts = [document.as_str(), display.as_str(), element.as_str()];
                in_project(project).table("shown", &parts)
            }
            Self::Kind {
                project,
                document,
                kind,
                element,
            } => {
                let parts = [document.as_str(), kind.as_str(), element.as_str()];
                in_project(project).table("kind", &parts)
            }
            Self::Reads {
                project,
                document,
                element,
            } => in_project(project).table("reads", &[document.as_str(), element.as_str()]),
            Self::Model { project, model } => in_project(project).table("model", &[model.as_str()]),
            Self::Team { project, team } => in_project(project).table("team", &[team.as_str()]),
            Self::Item {
                project,
                team,
                folder,
                item,
            } => {
                let parts = [team.as_str(), folder.as_str(), item.as_str()];
                in_project(project).table("item", &parts)
            }
            Self::Version { project, model } => {
                in_project(project).table("version", &[model.as_str()])
            }
            Self::Incoming { project, id } => in_project(project).table("incoming", &[id.as_str()]),
            Self::Link {
                project,
                model,
                link,
            } => in_project(project).table("link", &[model.as_str(), link.as_str()]),
            Self::ModelBinned { project, model } => of_model(project, "bin", model),
            Self::Hub(id) => table("dir", "hub", &[id.as_str()]),
            Self::HubProject { hub, project } => {
                table("dir", "hub", &[hub.as_str(), "project", project.as_str()])
            }
            Self::Project(id) => table("dir", "project", &[id.as_str()]),
            Self::ProjectNumber(id) => table("dir", "number", &[id.as_str()]),
            Self::ProjectBinned(id) => table("dir", "bin", &[id.as_str()]),
            Self::Home(person) => table("dir", "home", &[person.as_str()]),
            Self::MemberOfHub { person, hub } => {
                table("acl", "person", &[person.as_str(), "hub", hub.as_str()])
            }
            Self::MemberOfProject { person, project } => table(
                "acl",
                "person",
                &[person.as_str(), "project", project.as_str()],
            ),
            Self::MemberOfTeam {
                person,
                project,
                team,
            } => table(
                "acl",
                "person",
                &[person.as_str(), "team", project.as_str(), team.as_str()],
            ),
            Self::HubUser { hub, person } => {
                table("acl", "hub", &[hub.as_str(), "user", person.as_str()])
            }
            Self::Bridge { hub, other } => {
                table("acl", "hub", &[hub.as_str(), "bridge", other.as_str()])
            }
        }
    }

    /// Reads a key back. `None` for anything that isn't Spare Construct's, never a panic.
    #[must_use]
    pub fn parse(key: &Key) -> Option<Self> {
        let parts: Vec<&str> = key.as_str().split('/').collect();
        Some(match parts.as_slice() {
            ["dir", "hub", hub] => Self::Hub(id(hub)?),
            ["dir", "hub", hub, "project", project] => Self::HubProject {
                hub: id(hub)?,
                project: id(project)?,
            },
            ["dir", "project", project] => Self::Project(id(project)?),
            ["dir", "number", project] => Self::ProjectNumber(id(project)?),
            ["dir", "bin", project] => Self::ProjectBinned(id(project)?),
            ["dir", "home", person] => Self::Home(id(person)?),
            ["acl", "person", person, "hub", hub] => Self::MemberOfHub {
                person: id(person)?,
                hub: id(hub)?,
            },
            ["acl", "person", person, "project", project] => Self::MemberOfProject {
                person: id(person)?,
                project: id(project)?,
            },
            ["acl", "person", person, "team", project, team] => Self::MemberOfTeam {
                person: id(person)?,
                project: id(project)?,
                team: id(team)?,
            },
            ["acl", "hub", hub, "user", person] => Self::HubUser {
                hub: id(hub)?,
                person: id(person)?,
            },
            ["acl", "hub", hub, "bridge", other] => Self::Bridge {
                hub: id(hub)?,
                other: id(other)?,
            },
            [scope, rest @ ..] => return Self::parse_project(id(scope.strip_prefix("p:")?)?, rest),
            [] => return None,
        })
    }

    fn parse_project(project: Id, parts: &[&str]) -> Option<Self> {
        Some(match parts {
            ["body", hash] => Self::Body {
                project,
                id: id(hash)?,
            },
            ["display", hash] => Self::Display {
                project,
                id: id(hash)?,
            },
            ["built", document, element] => Self::Built {
                project,
                document: id(document)?,
                element: id(element)?,
            },
            ["regenerated"] => Self::Regenerated { project },
            ["shownversion"] => Self::ShownVersion { project },
            ["shownbuild"] => Self::ShownBuild { project },
            ["area", document, level, x, y, element] => Self::Area {
                project,
                document: id(document)?,
                level: id(level)?,
                x: number(x)?,
                y: number(y)?,
                element: id(element)?,
            },
            ["shown", document, display, element] => Self::Shown {
                project,
                document: id(document)?,
                display: id(display)?,
                element: id(element)?,
            },
            ["kind", document, kind, element] => Self::Kind {
                project,
                document: id(document)?,
                kind: id(kind)?,
                element: id(element)?,
            },
            ["reads", document, element] => Self::Reads {
                project,
                document: id(document)?,
                element: id(element)?,
            },
            ["model", model] => Self::Model {
                project,
                model: id(model)?,
            },
            ["team", team] => Self::Team {
                project,
                team: id(team)?,
            },
            ["item", team, folder, item] => Self::Item {
                project,
                team: id(team)?,
                folder: id(folder)?,
                item: id(item)?,
            },
            ["version", model] => Self::Version {
                project,
                model: id(model)?,
            },
            ["incoming", incoming] => Self::Incoming {
                project,
                id: id(incoming)?,
            },
            ["link", model, link] => Self::Link {
                project,
                model: id(model)?,
                link: id(link)?,
            },
            ["bin", model] => Self::ModelBinned {
                project,
                model: id(model)?,
            },
            _ => return None,
        })
    }
}

/// The ranges scanned for lists. Each ends in `/`, so no prefix runs into a longer name.
pub mod list {
    use super::{Id, Prefix, in_project, table_prefix};

    /// The elements that touch one 5 m cell of a level of a document.
    #[must_use]
    pub fn cell(project: &Id, document: &Id, level: &Id, x: i64, y: i64) -> Prefix {
        let (x, y) = (x.to_string(), y.to_string());
        in_project(project).table_prefix("area", &[document.as_str(), level.as_str(), &x, &y])
    }
    /// Every 5 m cell of one level of a document that has an element in it (one row for each
    /// element and cell, so a scan of it names each occupied cell as often as it holds elements).
    #[must_use]
    pub fn level_area(project: &Id, document: &Id, level: &Id) -> Prefix {
        in_project(project).table_prefix("area", &[document.as_str(), level.as_str()])
    }
    /// What regeneration made of every element of a document.
    #[must_use]
    pub fn built(project: &Id, document: &Id) -> Prefix {
        in_project(project).table_prefix("built", &[document.as_str()])
    }
    /// What regeneration made of every element of a project, in every document.
    #[must_use]
    pub fn built_all(project: &Id) -> Prefix {
        in_project(project).table_prefix("built", &[])
    }
    /// Every display index row of a project, in every document.
    #[must_use]
    pub fn shown_all(project: &Id) -> Prefix {
        in_project(project).table_prefix("shown", &[])
    }
    /// The elements of a document whose built rows name one display.
    #[must_use]
    pub fn shown(project: &Id, document: &Id, display: &Id) -> Prefix {
        in_project(project).table_prefix("shown", &[document.as_str(), display.as_str()])
    }
    /// Every display index row of a document: one for each element and display its built row
    /// names.
    #[must_use]
    pub fn shown_in(project: &Id, document: &Id) -> Prefix {
        in_project(project).table_prefix("shown", &[document.as_str()])
    }
    /// The elements of a document of one kind.
    #[must_use]
    pub fn kind(project: &Id, document: &Id, kind: &Id) -> Prefix {
        in_project(project).table_prefix("kind", &[document.as_str(), kind.as_str()])
    }
    /// The elements of a document whose shape reads another record: parameter values, a type, a
    /// level.
    #[must_use]
    pub fn reads(project: &Id, document: &Id) -> Prefix {
        in_project(project).table_prefix("reads", &[document.as_str()])
    }
    /// Every derived table of a project.
    #[must_use]
    pub fn derived(project: &Id) -> [Prefix; 7] {
        ["body", "display", "built", "area", "shown", "kind", "reads"]
            .map(|name| in_project(project).table_prefix(name, &[]))
    }
    /// Every model of a project.
    #[must_use]
    pub fn models(project: &Id) -> Prefix {
        in_project(project).table_prefix("model", &[])
    }
    /// Every team of a project.
    #[must_use]
    pub fn teams(project: &Id) -> Prefix {
        in_project(project).table_prefix("team", &[])
    }
    /// Every package in one folder of a team.
    #[must_use]
    pub fn items(project: &Id, team: &Id, folder: &Id) -> Prefix {
        in_project(project).table_prefix("item", &[team.as_str(), folder.as_str()])
    }
    /// Every package bridged into a project and waiting.
    #[must_use]
    pub fn incoming(project: &Id) -> Prefix {
        in_project(project).table_prefix("incoming", &[])
    }
    /// Every link from a model.
    #[must_use]
    pub fn links(project: &Id, model: &Id) -> Prefix {
        in_project(project).table_prefix("link", &[model.as_str()])
    }
    /// Every model of a project in its team's bin.
    #[must_use]
    pub fn binned_models(project: &Id) -> Prefix {
        in_project(project).table_prefix("bin", &[])
    }
    /// Every project.
    #[must_use]
    pub fn projects() -> Prefix {
        table_prefix("dir", "project", &[])
    }
    /// Every project in the bin.
    #[must_use]
    pub fn binned_projects() -> Prefix {
        table_prefix("dir", "bin", &[])
    }
    /// Every project of a hub.
    #[must_use]
    pub fn hub_projects(hub: &Id) -> Prefix {
        table_prefix("dir", "hub", &[hub.as_str(), "project"])
    }
    /// Every hub, each followed by its projects' rows
    /// ([`Place::HubProject`](super::Place::HubProject)).
    #[must_use]
    pub fn hubs() -> Prefix {
        table_prefix("dir", "hub", &[])
    }
    /// What everyone belongs to: every person's hubs, projects and teams.
    #[must_use]
    pub fn all_memberships() -> Prefix {
        table_prefix("acl", "person", &[])
    }
    /// Everything a person belongs to.
    #[must_use]
    pub fn memberships(person: &Id) -> Prefix {
        table_prefix("acl", "person", &[person.as_str()])
    }
    /// Every hub a person belongs to.
    #[must_use]
    pub fn hubs_of(person: &Id) -> Prefix {
        table_prefix("acl", "person", &[person.as_str(), "hub"])
    }
    /// Every team of a project a person belongs to.
    #[must_use]
    pub fn teams_of(person: &Id, project: &Id) -> Prefix {
        table_prefix(
            "acl",
            "person",
            &[person.as_str(), "team", project.as_str()],
        )
    }
    /// Every person who belongs to a hub.
    #[must_use]
    pub fn hub_users(hub: &Id) -> Prefix {
        table_prefix("acl", "hub", &[hub.as_str(), "user"])
    }
    /// Every hub a hub permits bridges with.
    #[must_use]
    pub fn bridges(hub: &Id) -> Prefix {
        table_prefix("acl", "hub", &[hub.as_str(), "bridge"])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> Key {
        Key::from_stored(text.to_owned())
    }

    #[test]
    fn numbers_are_read_in_one_spelling_only() {
        for bad in [
            "p:x/area/m/1/007/0/e",
            "p:x/area/m/1/+7/0/e",
            "p:x/area/m/-0/7/0/e",
        ] {
            assert_eq!(Place::parse(&key(bad)), None, "{bad}");
        }
        let negative = Place::parse(&key("p:x/area/m/m1/-7/0/e"));
        assert!(matches!(negative, Some(Place::Area { x: -7, .. })));
        // A level is named by its ID: a key of the old negative integer names no level.
        assert_eq!(Place::parse(&key("p:x/area/m/-1/-7/0/e")), None);
        let old = Place::parse(&key("p:x/area/m/1/0/0/e"));
        assert!(matches!(old, Some(Place::Area { level, .. }) if level.as_str() == "1"));
    }

    #[test]
    fn a_display_index_row_lists_under_its_display_and_its_document() {
        let i = |text: &str| Id::parse(text).unwrap();
        let place = Place::Shown {
            project: i("p"),
            document: i("m"),
            display: i("d1"),
            element: i("W-1"),
        };
        assert_eq!(place.key().as_str(), "p:p/shown/m/d1/W-1");
        assert_eq!(Place::parse(&place.key()), Some(place.clone()));
        let within = |(start, end): (Vec<u8>, Vec<u8>)| {
            place.key().as_bytes() >= &start[..] && place.key().as_bytes() < &end[..]
        };
        assert!(within(list::shown(&i("p"), &i("m"), &i("d1")).bounds()));
        assert!(within(list::shown_in(&i("p"), &i("m")).bounds()));
        // Another display, even one whose name runs on from this one's, and another document are
        // other lists.
        assert!(!within(list::shown(&i("p"), &i("m"), &i("d")).bounds()));
        assert!(!within(list::shown(&i("p"), &i("m"), &i("d10")).bounds()));
        assert!(!within(list::shown_in(&i("p"), &i("m2")).bounds()));
        assert!(within(list::shown_all(&i("p")).bounds()));
        // The version row is a row of its own, in no list of the index, and a built row is in
        // the list of every built row.
        let chunks = Place::ShownBuild { project: i("p") };
        assert_eq!(chunks.key().as_str(), "p:p/shownbuild");
        assert_eq!(Place::parse(&chunks.key()), Some(chunks));
        let version = Place::ShownVersion { project: i("p") };
        assert_eq!(version.key().as_str(), "p:p/shownversion");
        assert_eq!(Place::parse(&version.key()), Some(version.clone()));
        let (start, end) = list::shown_all(&i("p")).bounds();
        assert!(!(version.key().as_bytes() >= &start[..] && version.key().as_bytes() < &end[..]));
        let built = Place::Built {
            project: i("p"),
            document: i("m"),
            element: i("W-1"),
        };
        let (start, end) = list::built_all(&i("p")).bounds();
        assert!(built.key().as_bytes() >= &start[..] && built.key().as_bytes() < &end[..]);
        // The table is one of the derived ones, so a rebuild clears it.
        let (start, end) = list::derived(&i("p"))
            .into_iter()
            .map(|prefix| prefix.bounds())
            .find(|(start, _)| start.starts_with(b"p:p/shown/"))
            .expect("shown is derived");
        assert!(place.key().as_bytes() >= &start[..] && place.key().as_bytes() < &end[..]);
    }

    #[test]
    fn the_kits_own_keys_arent_read_as_constructs() {
        for kit in [
            "p:x/head",
            "p:x/piece/m/e",
            "dir/person/anna",
            "meta/format",
        ] {
            assert_eq!(Place::parse(&key(kit)), None, "{kit}");
        }
    }

    #[test]
    fn a_list_holds_the_keys_it_should() {
        let i = |text: &str| Id::parse(text).unwrap();
        let place = Place::MemberOfTeam {
            person: i("a"),
            project: i("p"),
            team: i("t"),
        };
        let (start, end) = list::teams_of(&i("a"), &i("p")).bounds();
        assert!(place.key().as_bytes() >= &start[..] && place.key().as_bytes() < &end[..]);
        let place = Place::HubProject {
            hub: i("h"),
            project: i("p"),
        };
        let (start, end) = list::hub_projects(&i("h")).bounds();
        assert!(place.key().as_bytes() >= &start[..] && place.key().as_bytes() < &end[..]);
        let place = Place::Kind {
            project: i("p"),
            document: i("m"),
            kind: i("workshop.part"),
            element: i("WP-1"),
        };
        let (start, end) = list::kind(&i("p"), &i("m"), &i("workshop.part")).bounds();
        assert!(place.key().as_bytes() >= &start[..] && place.key().as_bytes() < &end[..]);
        // A kind whose name runs on from another's is a different list.
        let (start, end) = list::kind(&i("p"), &i("m"), &i("workshop")).bounds();
        assert!(!(place.key().as_bytes() >= &start[..] && place.key().as_bytes() < &end[..]));
        let place = Place::Reads {
            project: i("p"),
            document: i("m"),
            element: i("D-1"),
        };
        assert_eq!(Place::parse(&place.key()), Some(place.clone()));
        let (start, end) = list::reads(&i("p"), &i("m")).bounds();
        assert!(place.key().as_bytes() >= &start[..] && place.key().as_bytes() < &end[..]);
        let (start, end) = list::reads(&i("p"), &i("mm")).bounds();
        assert!(!(place.key().as_bytes() >= &start[..] && place.key().as_bytes() < &end[..]));
    }

    #[test]
    fn the_whole_directorys_lists_hold_every_hub_and_every_membership_and_nothing_else() {
        let i = |text: &str| Id::parse(text).unwrap();
        let within = |place: &Place, prefix: Prefix| {
            let (start, end) = prefix.bounds();
            place.key().as_bytes() >= &start[..] && place.key().as_bytes() < &end[..]
        };
        // Every hub, with its projects' rows among them; no project's own row, nor a hub's people.
        for place in [
            Place::Hub(i("h")),
            Place::Hub(i("other")),
            Place::HubProject {
                hub: i("h"),
                project: i("p"),
            },
        ] {
            assert!(within(&place, list::hubs()), "{place:?}");
        }
        for place in [
            Place::Project(i("p")),
            Place::HubUser {
                hub: i("h"),
                person: i("a"),
            },
        ] {
            assert!(!within(&place, list::hubs()), "{place:?}");
        }
        // Everyone's hubs, projects and teams; not the hubs' own lists of their people.
        for place in [
            Place::MemberOfHub {
                person: i("a"),
                hub: i("h"),
            },
            Place::MemberOfProject {
                person: i("b"),
                project: i("p"),
            },
            Place::MemberOfTeam {
                person: i("a"),
                project: i("p"),
                team: i("t"),
            },
        ] {
            assert!(within(&place, list::all_memberships()), "{place:?}");
        }
        let users = Place::HubUser {
            hub: i("h"),
            person: i("a"),
        };
        assert!(!within(&users, list::all_memberships()));
        assert!(!within(&Place::Hub(i("h")), list::all_memberships()));
    }

    #[test]
    fn a_projects_number_and_the_bins_read_back_and_only_their_own_lists_hold_them() {
        let i = |text: &str| Id::parse(text).unwrap();
        let within = |place: &Place, prefix: Prefix| {
            let (start, end) = prefix.bounds();
            place.key().as_bytes() >= &start[..] && place.key().as_bytes() < &end[..]
        };
        let number = Place::ProjectNumber(i("p"));
        let binned = Place::ProjectBinned(i("p"));
        let model = Place::ModelBinned {
            project: i("p"),
            model: i("m"),
        };
        for (place, key) in [
            (&number, "dir/number/p"),
            (&binned, "dir/bin/p"),
            (&model, "p:p/bin/m"),
        ] {
            assert_eq!(place.key().as_str(), key);
            assert_eq!(Place::parse(&place.key()).as_ref(), Some(place));
        }
        assert!(within(&binned, list::binned_projects()));
        assert!(within(
            &Place::ProjectBinned(i("other")),
            list::binned_projects()
        ));
        for place in [&number, &Place::Project(i("p")), &Place::Hub(i("p"))] {
            assert!(!within(place, list::binned_projects()), "{place:?}");
        }
        assert!(!within(&number, list::projects()));
        assert!(!within(&binned, list::projects()));
        assert!(within(&model, list::binned_models(&i("p"))));
        let elsewhere = Place::ModelBinned {
            project: i("q"),
            model: i("m"),
        };
        assert!(!within(&elsewhere, list::binned_models(&i("p"))));
        let header = Place::Model {
            project: i("p"),
            model: i("m"),
        };
        assert!(!within(&header, list::binned_models(&i("p"))));
        assert!(!within(&model, list::models(&i("p"))));
    }
}
