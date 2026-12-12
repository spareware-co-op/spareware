//! Projects and models from the page's project browser (plan job 26.1), through the real web
//! server on the local store, with nothing seeded: an administrator makes a project with its number
//! and a first team, makes a model in it from a starter template, draws a wall and finds it again;
//! a project renamed, renumbered, put in the bin (where it opens for nobody) and restored; a team's
//! models renamed, put in the team's bin and restored by the team alone; what can't be done refused
//! in words, with nothing changed; and the pages told at once, by the project's socket and the
//! directory's.

// The server denies these outside tests (Cargo.toml). Tests may use them, as the geometry kernel's
// do: clippy.toml's allow-*-in-tests settings don't reach helpers outside `#[test]` functions, and
// a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    reason = "tests; the rules are for the server's own code"
)]

mod support;

use clap::Parser;
use construct_model::keys::Place;
use futures::{SinkExt, StreamExt};
use kit_accounts::SYSTEM;
use kit_core::Id;
use kit_store::key::list;
use kit_store::{Kv, Reader};
use reqwest::header::{COOKIE, ORIGIN};
use reqwest::{Client, RequestBuilder, StatusCode};
use serde_json::{Value, json};
use spare_server::administration::LONGEST_NAME;
use spare_server::http::{self, ApiError, App, Shared};
use spare_server::models::{self, Making};
use spare_server::projects::LONGEST_NUMBER;
use spare_server::service::Refusal;
use spare_server::settings::Settings;
use spare_server::store::Store;
use spare_server::templates;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

/// The server's settings, read from a command line as the program reads its own.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    settings: Settings,
}

const BOSS: &str = "boss@office.test";
const ANNA: &str = "anna@office.test";
const CARA: &str = "cara@office.test";
const GOOD: &str = "correct horse";
const HERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const ONLY: &str = "Only an administrator can manage hubs, projects and teams.";
const NO_ACCESS: &str = "You don't have access to this.";
/// A starter wall type of the Architectural template.
const PARTITION: &str = "wall-partition-stud-90";

/// A whole server, listening, on a local store in a folder of its own and nothing seeded: Boss, an
/// administrator, and Anna and Cara, members, each with a password and in no hub.
struct Office {
    base: String,
    app: Shared,
    /// The server's store, read directly.
    kv: Store,
    _folder: TempDir,
}

impl Office {
    async fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("store");
        let args = [
            "spare-server",
            "--local-store",
            path.to_str().unwrap(),
            "--sign-in",
            "password",
            "--oidc-issuer",
            "http://127.0.0.1:9",
        ];
        let settings = Cli::try_parse_from(args).unwrap().settings;
        let (kv, files) = Store::open(&settings).await.unwrap();
        let service = support::build(&kv, &files, construct_regen::geometry());
        service.accounts.start_directory().await.unwrap();
        let system = Id::parse(SYSTEM).unwrap();
        for (address, name) in [(BOSS, "Boss"), (ANNA, "Anna"), (CARA, "Cara")] {
            let accounts = &service.accounts;
            let person = accounts
                .add_account(&system, address, name, GOOD)
                .await
                .unwrap();
            if address == BOSS {
                accounts
                    .set_administrator(&system, &person, true)
                    .await
                    .unwrap();
            }
        }
        let app: Shared = Arc::new(App { service, settings });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(http::serve(listener, app.clone()));
        Self {
            base,
            app,
            kv,
            _folder: folder,
        }
    }

    async fn id(&self, address: &str) -> String {
        let person = self.app.service.accounts.person_of(address).await.unwrap();
        person.unwrap().as_str().to_owned()
    }

    async fn signed_in(&self, address: &str) -> Person {
        let accounts = &self.app.service.accounts;
        let token = accounts
            .sign_in_with_password(HERE, address, GOOD)
            .await
            .unwrap();
        Person {
            base: self.base.clone(),
            cookie: Some(format!("spare_session={token}")),
            http: Client::new(),
        }
    }

    fn stranger(&self) -> Person {
        Person {
            base: self.base.clone(),
            cookie: None,
            http: Client::new(),
        }
    }

    /// Boss's hub, Office, with Boss, Anna and Cara its users.
    async fn hub(&self, boss: &Person) -> String {
        let hub = boss
            .post("/api/directory/hubs", json!({ "name": "Office" }))
            .await
            .id();
        for address in [BOSS, ANNA, CARA] {
            let person = self.id(address).await;
            let path = format!("/api/directory/hubs/{hub}/people");
            boss.done(&path, json!({ "person": person, "role": "user" }))
                .await;
        }
        hub
    }
}

struct Person {
    base: String,
    cookie: Option<String>,
    http: Client,
}

struct Reply {
    status: StatusCode,
    body: Value,
}

impl Reply {
    fn error(&self) -> &str {
        self.body["error"].as_str().unwrap_or_default()
    }

    fn id(&self) -> String {
        assert_eq!(self.status, StatusCode::OK, "{}", self.body);
        self.body["id"].as_str().unwrap().to_owned()
    }

    /// That it was refused with this status and these words.
    fn refused(&self, status: StatusCode, words: &str) {
        assert_eq!(
            (self.status, self.error()),
            (status, words),
            "{}",
            self.body
        );
    }
}

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

impl Person {
    async fn send(&self, request: RequestBuilder) -> Reply {
        let request = match &self.cookie {
            Some(cookie) => request.header(COOKIE, cookie),
            None => request,
        };
        let response = request.send().await.unwrap();
        let status = response.status();
        let text = response.text().await.unwrap();
        let body = serde_json::from_str(&text).unwrap_or(Value::String(text));
        Reply { status, body }
    }

    async fn get(&self, path: &str) -> Reply {
        self.send(self.http.get(format!("{}{path}", self.base)))
            .await
    }

    /// A read that must be answered.
    async fn read(&self, path: &str) -> Value {
        let reply = self.get(path).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}: {}", reply.body);
        reply.body
    }

    async fn post(&self, path: &str, body: Value) -> Reply {
        let request = self.http.post(format!("{}{path}", self.base)).json(&body);
        self.send(request).await
    }

    /// A request that must be done; its answer.
    async fn done(&self, path: &str, body: Value) -> Value {
        let reply = self.post(path, body).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}: {}", reply.body);
        reply.body
    }

    /// The hub's projects this person may open, as the browser lists them, and its bin.
    async fn projects(&self, hub: &str) -> (Value, Value) {
        let listed = self.read(&format!("/api/hubs/{hub}")).await;
        (listed["projects"].clone(), listed["binned"].clone())
    }

    /// A team's folders as this person is shown them, by kind, with its models' names in order.
    async fn folders(&self, project: &str, team: &str) -> Vec<(String, Vec<String>)> {
        let listed = self.read(&format!("/api/projects/{project}")).await;
        team_of(&listed, team)["folders"]
            .as_array()
            .unwrap()
            .iter()
            .map(|folder| {
                let models = folder["models"].as_array().cloned().unwrap_or_default();
                let mut names: Vec<String> = models
                    .iter()
                    .map(|m| m["name"].as_str().unwrap().to_owned())
                    .collect();
                names.sort_unstable();
                (folder["kind"].as_str().unwrap().to_owned(), names)
            })
            .collect()
    }

    /// Opens a socket at `path`, from this server's own page unless `origin` says otherwise.
    async fn socket(&self, path: &str, origin: Option<&str>) -> Result<Socket, String> {
        let ws = self.base.replace("http://", "ws://");
        let mut request = format!("{ws}{path}").into_client_request().unwrap();
        if let Some(cookie) = &self.cookie {
            request
                .headers_mut()
                .insert("cookie", cookie.parse().unwrap());
        }
        if let Some(origin) = origin {
            request
                .headers_mut()
                .insert("origin", origin.parse().unwrap());
        }
        connect_async(request)
            .await
            .map(|(socket, _)| socket)
            .map_err(|e| e.to_string())
    }
}

/// The next message of kind `t` the socket says, skipping others; none within five seconds fails.
async fn next(socket: &mut Socket, t: &str) -> Value {
    let wait = async {
        loop {
            let Some(Ok(Message::Text(text))) = socket.next().await else {
                panic!("the socket closed while waiting for {t}");
            };
            let message: Value = serde_json::from_str(&text).unwrap();
            if message["t"] == t {
                return message;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .unwrap_or_else(|_| panic!("no {t} came"))
}

/// Whether the socket says a message of kind `t` within half a second.
async fn says(socket: &mut Socket, t: &str) -> bool {
    let wait = async {
        while let Some(Ok(message)) = socket.next().await {
            if let Message::Text(text) = message {
                let message: Value = serde_json::from_str(&text).unwrap();
                if message["t"] == t {
                    return true;
                }
            }
        }
        false
    };
    tokio::time::timeout(Duration::from_millis(500), wait)
        .await
        .unwrap_or(false)
}

/// Boss's new project in `hub`, which must be made: its ID and its first team's.
async fn new_project(boss: &Person, hub: &str, name: &str, number: &str) -> (String, String) {
    let body = json!({ "hub": hub, "name": name, "number": number, "team": "Architecture" });
    let made = boss.done("/api/projects", body).await;
    let team = made["team"].as_str().unwrap().to_owned();
    (made["id"].as_str().unwrap().to_owned(), team)
}

/// A new model, which must be made: its ID.
async fn new_model(who: &Person, project: &str, team: &str, name: &str, template: &str) -> String {
    let path = format!("/api/projects/{project}/teams/{team}/models");
    let body = json!({ "name": name, "package": format!("{name} package"), "template": template });
    let made = who.done(&path, body).await;
    assert_eq!(made["name"], name);
    made["id"].as_str().unwrap().to_owned()
}

/// The IDs of the library's template files, read from the folder itself, in their order, then by
/// ID: a template added is a file added, and no test changes for it.
fn templates_in_the_folder() -> Vec<String> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/templates");
    let mut found: Vec<(u64, String)> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .map(|path| {
            let template: Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let id = path.file_stem().unwrap().to_str().unwrap().to_owned();
            (template["order"].as_u64().unwrap(), id)
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, id)| id).collect()
}

/// Each project listed, as its number and name, in order of those.
fn names(listed: &Value) -> Vec<String> {
    let listed = listed.as_array().unwrap();
    let mut names: Vec<String> = listed
        .iter()
        .map(|p| {
            format!(
                "{} {}",
                p["number"].as_str().unwrap(),
                p["name"].as_str().unwrap()
            )
        })
        .collect();
    names.sort_unstable();
    names
}

/// A team of a project's listing.
fn team_of<'a>(listed: &'a Value, team: &str) -> &'a Value {
    let teams = listed["teams"].as_array().unwrap();
    teams.iter().find(|t| t["id"] == team).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_with_no_seed_data_makes_a_project_and_a_model_draws_a_wall_and_reopens_it() {
    let office = Office::new().await;
    let boss = office.signed_in(BOSS).await;
    let hub = office.hub(&boss).await;

    // The project, with its number and first team, both of which Boss joins at once.
    let body =
        json!({ "hub": hub, "name": "  Harbour ", "number": " 24-017 ", "team": " Architecture " });
    let made = boss.done("/api/projects", body).await;
    let (project, team) = (made["id"].as_str().unwrap(), made["team"].as_str().unwrap());
    let (projects, binned) = boss.projects(&hub).await;
    assert_eq!(
        projects,
        json!([{ "id": project, "name": "Harbour", "hub": hub, "number": "24-017" }])
    );
    assert_eq!(binned, json!([]));
    let opened = boss.read(&format!("/api/projects/{project}")).await;
    assert_eq!(opened["project"]["number"], "24-017");
    assert_eq!(opened["teams"][0]["name"], "Architecture");
    assert_eq!(opened["teams"][0]["member"], true);
    assert_eq!(
        boss.folders(project, team).await[0],
        ("wip".to_owned(), Vec::new())
    );

    // The starter templates, in their order.
    let templates = boss.read("/api/templates").await;
    let ids: Vec<&str> = templates
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, templates_in_the_folder());
    for id in ["architectural", "none"] {
        assert!(ids.contains(&id), "{id}: {ids:?}");
    }
    let architectural = templates
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "architectural")
        .unwrap();
    assert_eq!(architectural["name"], "Architectural");

    // A model from the Architectural template: its levels, views and wall types, and nothing of
    // them held, so anyone on the team can change them at once.
    let model = new_model(&boss, project, team, "Tower", "architectural").await;
    assert_eq!(
        boss.folders(project, team).await[0],
        ("wip".to_owned(), vec!["Tower".to_owned()])
    );
    let at = format!("/api/projects/{project}/models/{model}");
    let levels = boss.read(&format!("{at}/levels")).await;
    let levels: Vec<(&str, &str)> = levels
        .as_array()
        .unwrap()
        .iter()
        .map(|l| (l["name"].as_str().unwrap(), l["shown"].as_str().unwrap()))
        .collect();
    assert_eq!(levels, [("Level 1", "0 mm"), ("Level 2", "3000 mm")]);
    let views = boss.read(&format!("{at}/views")).await;
    let mut views: Vec<(&str, &str)> = views
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["kind"].as_str().unwrap(), v["name"].as_str().unwrap()))
        .collect();
    views.sort_unstable();
    assert_eq!(
        views,
        [
            ("ceiling_plan", "Level 1 ceiling plan"),
            ("ceiling_plan", "Level 2 ceiling plan"),
            ("floor_plan", "Level 1 plan"),
            ("floor_plan", "Level 2 plan"),
            ("three_d", "3D view"),
        ]
    );
    let types = boss.read(&format!("{at}/wall-types")).await;
    let starters = construct_api::cloud::walls::default_type_args().unwrap();
    assert_eq!(types["types"].as_array().unwrap().len(), starters.len());
    assert!(
        types["types"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == PARTITION)
    );
    assert_eq!(boss.read(&format!("{at}/claims")).await, json!({}));

    // A wall on Level 1, up to Level 2, as the page's wall tool draws it; read again afresh.
    let (me, p, m) = (
        Id::parse(&office.id(BOSS).await).unwrap(),
        Id::parse(project).unwrap(),
        Id::parse(&model).unwrap(),
    );
    let wall = json!({ "element": "W-1", "type": PARTITION, "start": ["0", "0"],
                       "end": ["4 m", "0"], "level": "1", "top": "2" });
    let service = &office.app.service;
    service.edit(&me, &p, &m, "wall.draw", wall).await.unwrap();
    service.regenerate(&p).await.unwrap();
    let walls = boss.read(&format!("{at}/kind/wall")).await;
    let built: Vec<&String> = walls["pieces"].as_object().unwrap().keys().collect();
    assert_eq!(built, ["W-1"]);
    let reopened = office.signed_in(BOSS).await;
    assert_eq!(
        reopened.folders(project, team).await[0],
        ("wip".to_owned(), vec!["Tower".to_owned()])
    );
    let walls = reopened.read(&format!("{at}/kind/wall")).await;
    assert!(walls["pieces"]["W-1"].is_string());

    // An empty model has nothing at all.
    let empty = new_model(&boss, project, team, "Empty", "none").await;
    let at = format!("/api/projects/{project}/models/{empty}");
    assert_eq!(boss.read(&format!("{at}/levels")).await, json!([]));
    assert_eq!(boss.read(&format!("{at}/views")).await, json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_new_project_cant_be_is_refused_in_words_and_nothing_is_made() {
    let office = Office::new().await;
    let boss = office.signed_in(BOSS).await;
    let hub = office.hub(&boss).await;
    new_project(&boss, &hub, "Harbour", "24-017").await;
    let annex = boss
        .post("/api/directory/hubs", json!({ "name": "Annex" }))
        .await
        .id();

    let ask = |name: &str, number: &str, hub: &str| json!({ "hub": hub, "name": name, "number": number, "team": "Architecture" });
    let too_long = "9".repeat(LONGEST_NUMBER + 1);
    for (body, words) in [
        (ask(" ", "1", &hub), "A project needs a name."),
        (
            ask("Pier", &too_long, &hub),
            "A project's number can have at most 50 characters.",
        ),
        (
            ask("HARBOUR", "1", &hub),
            "This hub has a project named Harbour already.",
        ),
        (
            ask("Pier", " 24-017", &hub),
            "This hub has a project numbered 24-017 already.",
        ),
        (ask("Pier", "1", "nowhere"), "There's no such hub."),
        (
            ask("Pier", "1", &annex),
            "You can make a project only in a hub you are in.",
        ),
        (json!({ "hub": hub, "name": "Pier", "team": " " }), ""),
    ] {
        let reply = boss.post("/api/projects", body.clone()).await;
        if words.is_empty() {
            // No first team is no team at all.
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
            assert_eq!(reply.body["team"], Value::Null);
            continue;
        }
        reply.refused(StatusCode::BAD_REQUEST, words);
    }
    // A member may not; nor another site's page; nor anyone not signed in.
    let anna = office.signed_in(ANNA).await;
    anna.post("/api/projects", ask("Quay", "", &hub))
        .await
        .refused(StatusCode::FORBIDDEN, ONLY);
    let request = boss.http.post(format!("{}/api/projects", boss.base));
    let elsewhere = request
        .header(ORIGIN, "https://elsewhere.test")
        .json(&ask("Quay", "", &hub));
    let reply = boss.send(elsewhere).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    let reply = office
        .stranger()
        .post("/api/projects", ask("Quay", "", &hub))
        .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let huge = ask(&"x".repeat(9 * 1024), "", &hub);
    assert_eq!(
        boss.post("/api/projects", huge).await.status,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    // An ask of a few KiB is still read: with more the route doesn't read, this one is refused in
    // words for its name.
    let mut roomy = ask("Harbour", "1", &hub);
    roomy["more"] = json!("x".repeat(6 * 1024));
    boss.post("/api/projects", roomy).await.refused(
        StatusCode::BAD_REQUEST,
        "This hub has a project named Harbour already.",
    );

    // Only Harbour and Pier were made.
    let (projects, _) = boss.projects(&hub).await;
    assert_eq!(names(&projects), [" Pier", "24-017 Harbour"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_is_renamed_and_renumbered_put_in_the_bin_for_everyone_and_restored() {
    let office = Office::new().await;
    let boss = office.signed_in(BOSS).await;
    let hub = office.hub(&boss).await;
    let (project, team) = new_project(&boss, &hub, "Harbour", "24-017").await;
    let (other, _) = new_project(&boss, &hub, "Quay", "24-018").await;
    let anna_id = office.id(ANNA).await;
    let path = format!("/api/directory/projects/{project}/teams/{team}/people");
    boss.done(&path, json!({ "person": anna_id })).await;
    let anna = office.signed_in(ANNA).await;
    let model = new_model(&anna, &project, &team, "Tower", "none").await;

    // Renamed and renumbered; another project's name or number is refused; an empty number is none.
    let rename = format!("/api/projects/{project}/rename");
    for (body, words) in [
        (
            json!({ "name": "quay", "number": "1" }),
            "This hub has a project named Quay already.",
        ),
        (
            json!({ "name": "Pier", "number": "24-018" }),
            "This hub has a project numbered 24-018 already.",
        ),
        (
            json!({ "name": "", "number": "1" }),
            "A project needs a name.",
        ),
    ] {
        boss.post(&rename, body)
            .await
            .refused(StatusCode::BAD_REQUEST, words);
    }
    let unknown = boss
        .post("/api/projects/nothing/rename", json!({ "name": "N" }))
        .await;
    unknown.refused(StatusCode::BAD_REQUEST, "There's no such project.");
    anna.post(&rename, json!({ "name": "Mine" }))
        .await
        .refused(StatusCode::FORBIDDEN, ONLY);
    assert_eq!(
        boss.done(&rename, json!({ "name": " Pier ", "number": " 24-017A " }))
            .await,
        json!({ "renamed": true })
    );
    let (projects, _) = anna.projects(&hub).await;
    assert_eq!(names(&projects), ["24-017A Pier"]);
    boss.done(&rename, json!({ "name": "Pier", "number": "" }))
        .await;
    let (projects, _) = anna.projects(&hub).await;
    assert_eq!(names(&projects), [" Pier"]);
    // Its own name and number again are no clash.
    boss.done(&rename, json!({ "name": "PIER", "number": "24-017" }))
        .await;

    // In the bin it opens for nobody, nor does anything in it; only an administrator sees it, with
    // who put it there and when.
    let bin = format!("/api/projects/{project}/bin");
    anna.post(&bin, json!({}))
        .await
        .refused(StatusCode::FORBIDDEN, ONLY);
    assert_eq!(boss.done(&bin, json!({})).await, json!({ "binned": true }));
    boss.post(&bin, json!({})).await.refused(
        StatusCode::BAD_REQUEST,
        "That project is in the bin already.",
    );
    let (projects, binned) = anna.projects(&hub).await;
    assert_eq!((projects, binned), (json!([]), json!([])));
    let (projects, binned) = boss.projects(&hub).await;
    assert_eq!(names(&projects), ["24-018 Quay"]);
    assert_eq!(names(&binned), ["24-017 PIER"]);
    assert_eq!(binned[0]["binned"]["by"], "Boss");
    assert!(binned[0]["binned"]["at_ms"].as_u64().unwrap() > 1_700_000_000_000);
    for who in [&anna, &boss] {
        let opened = who.get(&format!("/api/projects/{project}")).await;
        opened.refused(StatusCode::FORBIDDEN, NO_ACCESS);
        let read = who
            .get(&format!("/api/projects/{project}/models/{model}/levels"))
            .await;
        read.refused(StatusCode::FORBIDDEN, NO_ACCESS);
    }
    let path = format!("/api/projects/{project}/teams/{team}/models");
    let body = json!({ "name": "Annex", "package": "Annex package", "template": "none" });
    anna.post(&path, body)
        .await
        .refused(StatusCode::FORBIDDEN, NO_ACCESS);
    // Its name and number stay taken while it is in the bin.
    let body = json!({ "hub": hub, "name": "Pier", "number": "", "team": "" });
    boss.post("/api/projects", body).await.refused(
        StatusCode::BAD_REQUEST,
        "This hub has a project named PIER already.",
    );

    // Restored, it is as it was, and opens again.
    let restore = format!("/api/projects/{project}/restore");
    anna.post(&restore, json!({}))
        .await
        .refused(StatusCode::FORBIDDEN, ONLY);
    assert_eq!(
        boss.done(&restore, json!({})).await,
        json!({ "restored": true })
    );
    boss.post(&restore, json!({}))
        .await
        .refused(StatusCode::BAD_REQUEST, "That project isn't in the bin.");
    let (projects, binned) = anna.projects(&hub).await;
    assert_eq!(
        (names(&projects), binned),
        (vec!["24-017 PIER".to_owned()], json!([]))
    );
    assert_eq!(
        anna.folders(&project, &team).await[0],
        ("wip".to_owned(), vec!["Tower".to_owned()])
    );

    // The Office tab's own route holds a binned project's name too, so restoring it never makes two
    // (a restore refused for a name taken meanwhile, by a log written before, is construct-api's
    // tests/project_names.rs).
    boss.done(&format!("/api/projects/{other}/bin"), json!({}))
        .await;
    let body = json!({ "hub": hub, "name": "quay" });
    boss.post("/api/directory/projects", body).await.refused(
        StatusCode::BAD_REQUEST,
        "This hub has a project named Quay already.",
    );
    assert_eq!(
        boss.done(&format!("/api/projects/{other}/restore"), json!({}))
            .await,
        json!({ "restored": true })
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_teams_models_are_renamed_binned_and_restored_by_the_team_alone() {
    let office = Office::new().await;
    let boss = office.signed_in(BOSS).await;
    let hub = office.hub(&boss).await;
    let (project, team) = new_project(&boss, &hub, "Harbour", "").await;
    let anna_id = office.id(ANNA).await;
    let cara_id = office.id(CARA).await;
    let path = format!("/api/directory/projects/{project}/teams/{team}/people");
    boss.done(&path, json!({ "person": anna_id })).await;
    let other = boss
        .post(
            &format!("/api/directory/projects/{project}/teams"),
            json!({ "name": "Structure" }),
        )
        .await
        .id();
    let path = format!("/api/directory/projects/{project}/teams/{other}/people");
    boss.done(&path, json!({ "person": cara_id })).await;
    let (anna, cara) = (office.signed_in(ANNA).await, office.signed_in(CARA).await);
    let tower = new_model(&anna, &project, &team, "Tower", "none").await;

    // What a new model can't be.
    let models = format!("/api/projects/{project}/teams/{team}/models");
    let ask = |name: &str, package: &str, template: &str| json!({ "name": name, "package": package, "template": template });
    for (body, words) in [
        (ask(" ", "P", "none"), "A model needs a name."),
        (ask("N", " ", "none"), "A package needs a name."),
        (
            ask("N", "P", "nothing"),
            "There's no such starter template.",
        ),
        (
            ask("TOWER", "P", "none"),
            "This team's WIP folder has a model named Tower already.",
        ),
    ] {
        anna.post(&models, body)
            .await
            .refused(StatusCode::BAD_REQUEST, words);
    }
    // An ask of a few KiB is still read, and one bigger than the route takes is not.
    let mut roomy = ask(" ", "P", "none");
    roomy["more"] = json!("x".repeat(6 * 1024));
    anna.post(&models, roomy)
        .await
        .refused(StatusCode::BAD_REQUEST, "A model needs a name.");
    let huge = ask(&"x".repeat(9 * 1024), "P", "none");
    assert_eq!(
        anna.post(&models, huge).await.status,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    // Another team's member makes nothing in this team's WIP folder, and changes none of its models.
    cara.post(&models, ask("Mine", "P", "none"))
        .await
        .refused(StatusCode::FORBIDDEN, NO_ACCESS);
    let at = format!("/api/projects/{project}/models/{tower}");
    let renaming = json!({ "name": "Spire", "package": "Spire package" });
    for (path, body) in [
        (format!("{at}/rename"), renaming.clone()),
        (format!("{at}/delete"), json!({})),
        (format!("{at}/restore"), json!({})),
    ] {
        cara.post(&path, body)
            .await
            .refused(StatusCode::FORBIDDEN, NO_ACCESS);
    }

    // Renamed, with its packages' name.
    let second = new_model(&anna, &project, &team, "Annex", "none").await;
    anna.post(
        &format!("{at}/rename"),
        json!({ "name": "annex", "package": "P" }),
    )
    .await
    .refused(
        StatusCode::BAD_REQUEST,
        "This team's WIP folder has a model named Annex already.",
    );
    assert_eq!(
        anna.done(&format!("{at}/rename"), renaming).await,
        json!({ "renamed": true })
    );
    let listed = anna.read(&format!("/api/projects/{project}")).await;
    let wip = &team_of(&listed, &team)["folders"][0];
    assert_eq!(wip["kind"], "wip");
    let spire = wip["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == tower.as_str())
        .unwrap();
    assert_eq!(
        (&spire["name"], &spire["package"]),
        (&json!("Spire"), &json!("Spire package"))
    );

    // In the team's bin: out of its WIP folder, read, edited and linked by nobody, and shown to
    // the team alone, with who put it there.
    assert_eq!(
        anna.done(&format!("{at}/delete"), json!({})).await,
        json!({ "binned": true })
    );
    assert_eq!(
        anna.folders(&project, &team).await,
        [
            ("wip".to_owned(), vec!["Annex".to_owned()]),
            ("shared".to_owned(), Vec::new()),
            ("consumed".to_owned(), Vec::new()),
            ("bin".to_owned(), vec!["Spire".to_owned()]),
        ]
    );
    let listed = anna.read(&format!("/api/projects/{project}")).await;
    let bin = &team_of(&listed, &team)["folders"][3];
    assert_eq!(bin["models"][0]["binned"]["by"], "Anna");
    assert!(
        !cara
            .folders(&project, &team)
            .await
            .iter()
            .any(|(kind, _)| kind == "bin" || kind == "wip")
    );
    for path in [format!("{at}/levels"), format!("{at}/claims")] {
        anna.get(&path)
            .await
            .refused(StatusCode::FORBIDDEN, NO_ACCESS);
    }
    for (path, body) in [
        (
            format!("{at}/rename"),
            json!({ "name": "N", "package": "P" }),
        ),
        (format!("{at}/delete"), json!({})),
    ] {
        anna.post(&path, body)
            .await
            .refused(StatusCode::FORBIDDEN, NO_ACCESS);
    }
    let link = json!({ "kind": "live", "source": tower });
    let linked = anna
        .post(
            &format!("/api/projects/{project}/models/{second}/links"),
            link,
        )
        .await;
    assert_eq!(linked.status, StatusCode::FORBIDDEN, "{}", linked.body);

    // Its name is free in the WIP folder meanwhile, so restoring waits for a rename.
    let third = new_model(&anna, &project, &team, "Spire", "none").await;
    anna.post(&format!("{at}/restore"), json!({}))
        .await
        .refused(
            StatusCode::BAD_REQUEST,
            "This team's WIP folder has a model named Spire now. Rename one of them, then restore this one.",
        );
    let path = format!("/api/projects/{project}/models/{third}/rename");
    anna.done(&path, json!({ "name": "Spire 2", "package": "P" }))
        .await;
    assert_eq!(
        anna.done(&format!("{at}/restore"), json!({})).await,
        json!({ "restored": true })
    );
    let folders = anna.folders(&project, &team).await;
    assert_eq!(folders.len(), 3, "an empty bin isn't listed");
    assert_eq!(folders[0].1, ["Annex", "Spire", "Spire 2"]);
    assert!(anna.get(&format!("{at}/levels")).await.status.is_success());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pages_are_told_at_once_when_the_folders_or_the_directory_change() {
    let office = Office::new().await;
    let boss = office.signed_in(BOSS).await;
    let hub = office.hub(&boss).await;
    let (project, team) = new_project(&boss, &hub, "Harbour", "").await;
    let anna_id = office.id(ANNA).await;
    let path = format!("/api/directory/projects/{project}/teams/{team}/people");
    boss.done(&path, json!({ "person": anna_id })).await;
    let anna = office.signed_in(ANNA).await;

    // The project's socket: a model made, renamed, binned and restored is a `folders` notice.
    let mut live = anna.socket(&format!("/ws/{project}"), None).await.unwrap();
    let hello = json!({ "t": "hello", "client": "c1", "documents": [], "since": 0 });
    live.send(Message::text(hello.to_string())).await.unwrap();
    next(&mut live, "caught_up").await;
    let model = new_model(&boss, &project, &team, "Tower", "none").await;
    next(&mut live, "folders").await;
    let at = format!("/api/projects/{project}/models/{model}");
    boss.done(
        &format!("{at}/rename"),
        json!({ "name": "Spire", "package": "P" }),
    )
    .await;
    next(&mut live, "folders").await;
    boss.done(&format!("{at}/delete"), json!({})).await;
    next(&mut live, "folders").await;
    // A turned-back edit changes nothing, so says nothing.
    let me = Id::parse(&office.id(BOSS).await).unwrap();
    let (p, m) = (Id::parse(&project).unwrap(), Id::parse(&model).unwrap());
    let service = &office.app.service;
    let args = json!({ "name": " ", "package": "P" });
    assert!(
        service
            .edit(&me, &p, &m, "model.rename", args)
            .await
            .is_err()
    );
    assert!(!says(&mut live, "folders").await);
    boss.done(&format!("{at}/restore"), json!({})).await;
    next(&mut live, "folders").await;

    // The directory's socket: a project renamed or binned is a `directory` notice, to anyone
    // signed in; nobody else, and no other site's page, opens it.
    let mut directory = anna.socket("/ws/directory", None).await.unwrap();
    let rename = format!("/api/projects/{project}/rename");
    boss.done(&rename, json!({ "name": "Pier" })).await;
    assert_eq!(
        next(&mut directory, "directory").await,
        json!({ "t": "directory" })
    );
    boss.done(&format!("/api/projects/{project}/bin"), json!({}))
        .await;
    next(&mut directory, "directory").await;
    // A turned-back edit says nothing.
    boss.post(&format!("/api/projects/{project}/bin"), json!({}))
        .await
        .refused(
            StatusCode::BAD_REQUEST,
            "That project is in the bin already.",
        );
    assert!(!says(&mut directory, "directory").await);
    assert!(
        office
            .stranger()
            .socket("/ws/directory", None)
            .await
            .is_err()
    );
    let elsewhere = anna
        .socket("/ws/directory", Some("https://elsewhere.test"))
        .await;
    assert!(elsewhere.is_err());
}

/// The project's socket passes any command on, so the name rules are the commands' own: a model
/// renamed there with a name too long, or with another model's name, is turned back, and so is a
/// model made there with another's name; the folder keeps what it had.
#[tokio::test(flavor = "multi_thread")]
async fn a_model_named_over_the_projects_socket_meets_the_same_rules() {
    let office = Office::new().await;
    let boss = office.signed_in(BOSS).await;
    let hub = office.hub(&boss).await;
    let (project, team) = new_project(&boss, &hub, "Harbour", "").await;
    let tower = new_model(&boss, &project, &team, "Tower", "none").await;
    new_model(&boss, &project, &team, "Annex", "none").await;
    let mut live = boss.socket(&format!("/ws/{project}"), None).await.unwrap();
    let hello = json!({ "t": "hello", "client": "c1", "documents": [], "since": 0 });
    live.send(Message::text(hello.to_string())).await.unwrap();
    next(&mut live, "caught_up").await;
    let too_long = "x".repeat(LONGEST_NAME + 1);
    let asks = [
        (
            tower.as_str(),
            "model.rename",
            json!({ "name": too_long, "package": "P" }),
            "A model's name can have at most 200 characters.",
        ),
        (
            tower.as_str(),
            "model.rename",
            json!({ "name": "annex", "package": "P" }),
            "This team's WIP folder has a model named Annex already.",
        ),
        (
            "socket-model",
            "model.add",
            json!({ "team": team, "name": " TOWER ", "package": "P" }),
            "This team's WIP folder has a model named Tower already.",
        ),
    ];
    for (counter, (document, cmd, args, why)) in (1_u64..).zip(asks) {
        let op = json!({
            "t": "op", "counter": counter, "base": 0, "document": document, "cmd": cmd,
            "args": args, "author_ms": 0,
        });
        live.send(Message::text(op.to_string())).await.unwrap();
        let said = next(&mut live, "rejected").await;
        assert_eq!(said["counter"], counter, "{said}");
        assert_eq!(said["reason"], why, "{said}");
    }
    assert_eq!(
        boss.folders(&project, &team).await[0],
        (
            "wip".to_owned(),
            vec!["Annex".to_owned(), "Tower".to_owned()]
        )
    );
}

/// A model whose template is turned back part way: what its steps made is let go of, the
/// half-made model is in its team's bin, out of the WIP folder, the answer says which step stopped
/// and why, and making it again under its name works.
#[tokio::test(flavor = "multi_thread")]
async fn a_model_whose_template_stops_part_way_holds_nothing_goes_to_the_bin_and_is_made_again() {
    let office = Office::new().await;
    let boss = office.signed_in(BOSS).await;
    let hub = office.hub(&boss).await;
    let (project, team) = new_project(&boss, &hub, "Harbour", "").await;
    // Level 1, Level 2, then Level 1 again, which is turned back: it is there already.
    let mut edits = templates::edits("architectural").unwrap().unwrap();
    edits.truncate(2);
    edits.push(edits[0].clone());
    let half = Id::parse("half-made").unwrap();
    let making = Making {
        project: Id::parse(&project).unwrap(),
        team: Id::parse(&team).unwrap(),
        model: half.clone(),
        name: "Tower".to_owned(),
        package: "Tower package".to_owned(),
        edits,
    };
    let me = Id::parse(&office.id(BOSS).await).unwrap();
    let why = match models::make(office.app.clone(), me, making).await {
        Ok(made) => panic!("made: {made}"),
        Err(ApiError(Refusal::Bad(why))) => why,
        Err(ApiError(other)) => panic!("{other}"),
    };
    assert!(
        why.starts_with("Tower wasn't made: its template stopped at step 3 (level.create): "),
        "{why}"
    );
    assert!(
        why.ends_with("What was made of it is in the team's bin; make it again to start afresh."),
        "{why}"
    );
    let p = Id::parse(&project).unwrap();
    let mut snapshot = office.kv.snapshot().await.unwrap();
    let held = snapshot.scan(&list::claims(&p, &half)).await.unwrap();
    assert!(held.is_empty(), "{held:?}");
    let binned = Place::ModelBinned {
        project: p.clone(),
        model: half.clone(),
    };
    assert!(snapshot.get(&binned.key()).await.unwrap().is_some());
    assert_eq!(
        boss.folders(&project, &team).await[0],
        ("wip".to_owned(), Vec::new())
    );
    // Made again under its name, it is made whole.
    let tower = new_model(&boss, &project, &team, "Tower", "architectural").await;
    assert_ne!(tower, half.as_str());
    assert_eq!(
        boss.folders(&project, &team).await[0],
        ("wip".to_owned(), vec!["Tower".to_owned()])
    );
    let levels = boss
        .read(&format!("/api/projects/{project}/models/{tower}/levels"))
        .await;
    assert_eq!(levels.as_array().unwrap().len(), 2, "{levels}");
}
