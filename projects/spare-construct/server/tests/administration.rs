//! The directory as an office's administrators keep it from the page (piece A139, plan job 22.2),
//! through the real web server on the local store: only an administrator reads or changes it; hubs,
//! projects and teams added, and people put in each, read back whole and by name; what can't be put
//! in refused in words, with nothing changed; someone put in a hub twice at once put in once; a
//! request from another site's page, or bigger than a few KiB, refused; `/api/me` saying whether
//! the person is an administrator and whether the server keeps passwords, which the page's Office
//! tab and Your account follow; and the seed keeping no administrator: the browser test makes its
//! own, in no hub, with the operator's command (`server/scripts/browser-administrator.sh`).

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
use kit_accounts::SYSTEM;
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use reqwest::header::{COOKIE, ORIGIN};
use reqwest::{Client, RequestBuilder, StatusCode};
use serde_json::{Value, json};
use spare_server::administration::LONGEST_NAME;
use spare_server::http::{self, App, Shared};
use spare_server::seed::seed;
use spare_server::settings::Settings;
use spare_server::store::Store;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use tempfile::TempDir;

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
/// Where every request of these tests comes from, as the server sees it.
const HERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const ONLY: &str = "Only an administrator can manage hubs, projects and teams.";

/// A whole server, listening, on a local store in a folder of its own, with Boss, an
/// administrator, and Anna and Cara, members; each has a password and is in no hub.
struct Office {
    base: String,
    app: Shared,
    _folder: TempDir,
}

impl Office {
    async fn staffed(sign_in: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("store");
        let args = [
            "spare-server",
            "--local-store",
            path.to_str().unwrap(),
            "--sign-in",
            sign_in,
            "--oidc-issuer",
            "http://127.0.0.1:9",
        ];
        let settings = Cli::try_parse_from(args).unwrap().settings;
        let (kv, files) = Store::open(&settings).await.unwrap();
        let service = support::build(&kv, &files, construct_regen::geometry());
        service.accounts.start_directory().await.unwrap();
        let system = Id::parse(SYSTEM).unwrap();
        for (address, name, administrator) in [
            (BOSS, "Boss", true),
            (ANNA, "Anna", false),
            (CARA, "Cara", false),
        ] {
            let accounts = &service.accounts;
            let person = accounts
                .add_account(&system, address, name, GOOD)
                .await
                .unwrap();
            if administrator {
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
            _folder: folder,
        }
    }

    /// The ID of the person with this address.
    async fn id(&self, address: &str) -> String {
        let person = self.app.service.accounts.person_of(address).await.unwrap();
        person.unwrap().as_str().to_owned()
    }

    /// The person with this address, signed in: with a session the accounts make directly, as on
    /// a server that signs people in through its provider.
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

    /// Someone not signed in.
    fn stranger(&self) -> Person {
        Person {
            base: self.base.clone(),
            cookie: None,
            http: Client::new(),
        }
    }
}

/// Someone at the server, signed in or not.
struct Person {
    base: String,
    cookie: Option<String>,
    http: Client,
}

/// A reply: its status and its body.
struct Reply {
    status: StatusCode,
    body: Value,
}

impl Reply {
    fn error(&self) -> &str {
        self.body["error"].as_str().unwrap_or_default()
    }

    /// The ID a request that made something answered with.
    fn id(&self) -> String {
        assert_eq!(self.status, StatusCode::OK, "{}", self.body);
        self.body["id"].as_str().unwrap().to_owned()
    }
}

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

    async fn post(&self, path: &str, body: Value) -> Reply {
        let request = self.http.post(format!("{}{path}", self.base)).json(&body);
        self.send(request).await
    }

    async fn post_from(&self, origin: &str, path: &str, body: Value) -> Reply {
        let request = self.http.post(format!("{}{path}", self.base));
        self.send(request.header(ORIGIN, origin).json(&body)).await
    }

    /// The directory as this person is answered it, which must be whole.
    async fn directory(&self) -> Value {
        let reply = self.get("/api/directory").await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn hub(&self, name: &str) -> String {
        self.post("/api/directory/hubs", json!({ "name": name }))
            .await
            .id()
    }

    async fn project(&self, hub: &str, name: &str) -> String {
        let body = json!({ "hub": hub, "name": name });
        self.post("/api/directory/projects", body).await.id()
    }

    async fn team(&self, project: &str, name: &str) -> String {
        let path = format!("/api/directory/projects/{project}/teams");
        self.post(&path, json!({ "name": name })).await.id()
    }

    /// Puts someone somewhere (`path`), which must be done.
    async fn put(&self, path: &str, body: Value) {
        let reply = self.post(path, body).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}: {}", reply.body);
        assert_eq!(reply.body, json!({ "added": true }), "{path}");
    }
}

#[tokio::test]
async fn an_administrator_puts_hubs_projects_teams_and_people_in_and_reads_them_whole_by_name() {
    let office = Office::staffed("password").await;
    let boss = office.signed_in(BOSS).await;
    let (anna, boss_id, cara) = (
        office.id(ANNA).await,
        office.id(BOSS).await,
        office.id(CARA).await,
    );
    let people = json!([
        { "id": anna, "name": "Anna" },
        { "id": boss_id, "name": "Boss" },
        { "id": cara, "name": "Cara" },
    ]);
    // Everyone who could be put somewhere, by name, and the server's own account not among them.
    let empty = boss.directory().await;
    assert_eq!(empty, json!({ "people": people, "hubs": [] }));

    // The name is what was typed, without the spaces around it.
    let office_hub = boss.hub("  Office ").await;
    let annex = boss.hub("Annex").await;
    let at = |hub: &str| format!("/api/directory/hubs/{hub}/people");
    boss.put(
        &at(&office_hub),
        json!({ "person": cara, "role": "external" }),
    )
    .await;
    boss.put(
        &at(&office_hub),
        json!({ "person": boss_id, "role": "user" }),
    )
    .await;
    boss.put(&at(&office_hub), json!({ "person": anna, "role": "user" }))
        .await;
    let house = boss.project(&office_hub, "House").await;
    let barn = boss.project(&office_hub, "Barn").await;
    boss.put(
        &format!("/api/directory/projects/{house}/people"),
        json!({ "person": boss_id }),
    )
    .await;
    let site = boss.team(&house, "Site").await;
    let design = boss.team(&house, "Design").await;
    // On a team is on its project too.
    for person in [&cara, &anna] {
        let path = format!("/api/directory/projects/{house}/teams/{design}/people");
        boss.put(&path, json!({ "person": person })).await;
    }

    let whole = boss.directory().await;
    let expected = json!({
        "people": people,
        "hubs": [
            { "id": annex, "name": "Annex", "people": [], "projects": [] },
            {
                "id": office_hub,
                "name": "Office",
                "people": [
                    { "id": anna, "role": "user" },
                    { "id": boss_id, "role": "user" },
                    { "id": cara, "role": "external" },
                ],
                "projects": [
                    { "id": barn, "name": "Barn", "people": [], "teams": [] },
                    {
                        "id": house,
                        "name": "House",
                        "people": [anna, boss_id, cara],
                        "teams": [
                            { "id": design, "name": "Design", "people": [anna, cara] },
                            { "id": site, "name": "Site", "people": [] },
                        ],
                    },
                ],
            },
        ],
    });
    assert_eq!(whole, expected);

    // Anna's first hub is her home, and she now opens it and the project.
    let anna_in = office.signed_in(ANNA).await;
    let me = anna_in.get("/api/me").await;
    assert_eq!(
        me.body["person"]["home_hub"],
        json!(office_hub),
        "{}",
        me.body
    );
    let hubs: Vec<&str> = me.body["hubs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hub| hub["id"].as_str().unwrap())
        .collect();
    assert_eq!(hubs, [office_hub.as_str()]);
    let opened = anna_in.get(&format!("/api/projects/{house}")).await;
    assert_eq!(opened.status, StatusCode::OK, "{}", opened.body);
}

#[tokio::test]
async fn only_an_administrator_reads_or_changes_the_directory() {
    let office = Office::staffed("password").await;
    let boss = office.signed_in(BOSS).await;
    let anna_id = office.id(ANNA).await;
    let hub = boss.hub("Office").await;
    boss.put(
        &format!("/api/directory/hubs/{hub}/people"),
        json!({ "person": anna_id, "role": "user" }),
    )
    .await;
    let project = boss.project(&hub, "House").await;
    let team = boss.team(&project, "Design").await;
    let before = boss.directory().await;

    let me = json!({ "person": anna_id });
    let asks = [
        ("/api/directory/hubs".to_owned(), json!({ "name": "Mine" })),
        (
            format!("/api/directory/hubs/{hub}/people"),
            json!({ "person": anna_id, "role": "external" }),
        ),
        (
            "/api/directory/projects".to_owned(),
            json!({ "hub": hub, "name": "Mine" }),
        ),
        (
            format!("/api/directory/projects/{project}/people"),
            me.clone(),
        ),
        (
            format!("/api/directory/projects/{project}/teams"),
            json!({ "name": "Mine" }),
        ),
        (
            format!("/api/directory/projects/{project}/teams/{team}/people"),
            me,
        ),
    ];
    // A member, even one in the hub, is refused in words.
    let anna = office.signed_in(ANNA).await;
    let read = anna.get("/api/directory").await;
    assert_eq!(read.status, StatusCode::FORBIDDEN);
    assert_eq!(read.error(), ONLY);
    for (path, body) in &asks {
        let reply = anna.post(path, body.clone()).await;
        assert_eq!(
            reply.status,
            StatusCode::FORBIDDEN,
            "{path}: {}",
            reply.body
        );
        assert_eq!(reply.error(), ONLY, "{path}");
    }
    // Nobody signed in is asked to sign in first.
    let stranger = office.stranger();
    assert_eq!(
        stranger.get("/api/directory").await.status,
        StatusCode::UNAUTHORIZED
    );
    for (path, body) in &asks {
        let reply = stranger.post(path, body.clone()).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{path}");
    }
    assert_eq!(boss.directory().await, before);
}

#[tokio::test]
async fn what_cant_be_put_in_the_directory_is_refused_in_words_and_changes_nothing() {
    let office = Office::staffed("password").await;
    let boss = office.signed_in(BOSS).await;
    let (anna, cara) = (office.id(ANNA).await, office.id(CARA).await);
    let hub = boss.hub("Office").await;
    boss.put(
        &format!("/api/directory/hubs/{hub}/people"),
        json!({ "person": anna, "role": "user" }),
    )
    .await;
    let project = boss.project(&hub, "House").await;
    // The longest name, counted in characters rather than bytes, is a name.
    let longest = "\u{e9}".repeat(LONGEST_NAME);
    boss.team(&project, &longest).await;
    let before = boss.directory().await;

    let too_long = "x".repeat(LONGEST_NAME + 1);
    let hub_people = format!("/api/directory/hubs/{hub}/people");
    let cases = [
        (
            "/api/directory/hubs".to_owned(),
            json!({ "name": " \t " }),
            "A hub needs a name.".to_owned(),
        ),
        (
            "/api/directory/hubs".to_owned(),
            json!({ "name": too_long }),
            format!("A hub's name can have at most {LONGEST_NAME} characters."),
        ),
        (
            "/api/directory/projects".to_owned(),
            json!({ "hub": hub, "name": "" }),
            "A project needs a name.".to_owned(),
        ),
        (
            "/api/directory/projects".to_owned(),
            json!({ "hub": "nowhere", "name": "Barn" }),
            "There's no such hub.".to_owned(),
        ),
        (
            format!("/api/directory/projects/{project}/teams"),
            json!({ "name": "   " }),
            "A team needs a name.".to_owned(),
        ),
        (
            "/api/directory/projects/nowhere/teams".to_owned(),
            json!({ "name": "Design" }),
            "There's no such project.".to_owned(),
        ),
        (
            "/api/directory/hubs/nowhere/people".to_owned(),
            json!({ "person": cara, "role": "external" }),
            "There's no such hub.".to_owned(),
        ),
        (
            "/api/directory/hubs/nowhere/people".to_owned(),
            json!({ "person": cara, "role": "user" }),
            "There's no such hub.".to_owned(),
        ),
        (
            hub_people.clone(),
            json!({ "person": "nobody", "role": "user" }),
            "There's no such person.".to_owned(),
        ),
        (
            format!("/api/directory/projects/{project}/people"),
            json!({ "person": cara }),
            format!("{cara} isn't in the project's hub."),
        ),
        (
            format!("/api/directory/projects/{project}/teams/nowhere/people"),
            json!({ "person": anna }),
            "There's no such team.".to_owned(),
        ),
    ];
    for (path, body, words) in &cases {
        let reply = boss.post(path, body.clone()).await;
        assert_eq!(
            reply.status,
            StatusCode::BAD_REQUEST,
            "{path} {body}: {}",
            reply.body
        );
        assert_eq!(reply.error(), words, "{path} {body}");
    }
    // A place in a hub that is neither of the two is not understood.
    let reply = boss
        .post(&hub_people, json!({ "person": cara, "role": "owner" }))
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(boss.directory().await, before);
}

#[tokio::test]
async fn the_directory_refuses_another_sites_page_and_a_big_ask() {
    let office = Office::staffed("password").await;
    let boss = office.signed_in(BOSS).await;
    let made = boss
        .post_from(
            "http://elsewhere.test",
            "/api/directory/hubs",
            json!({ "name": "Theirs" }),
        )
        .await;
    assert_eq!(made.status, StatusCode::FORBIDDEN, "{}", made.body);
    assert_eq!(
        made.error(),
        "This came from another site, so it was refused."
    );
    let big = "x".repeat(16 * 1024);
    let made = boss
        .post("/api/directory/hubs", json!({ "name": big }))
        .await;
    assert_eq!(made.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(boss.directory().await["hubs"], json!([]));
    // An ask of a few KiB is still read: the longest name in characters that take the most room,
    // with more the route doesn't read.
    let roomy = json!({
        "name": "\u{1F3E0}".repeat(LONGEST_NAME),
        "more": "x".repeat(6 * 1024),
    });
    boss.post("/api/directory/hubs", roomy).await.id();
    // From the server's own page it is made.
    let made = boss
        .post_from(
            &office.base,
            "/api/directory/hubs",
            json!({ "name": "Ours" }),
        )
        .await;
    made.id();
}

#[tokio::test]
async fn me_says_who_is_an_administrator_and_whether_the_server_keeps_passwords() {
    let keeping = Office::staffed("password").await;
    for (address, administrator) in [(BOSS, true), (ANNA, false)] {
        let me = keeping.signed_in(address).await.get("/api/me").await;
        assert_eq!(me.status, StatusCode::OK, "{}", me.body);
        assert_eq!(me.body["administrator"], json!(administrator), "{address}");
        assert_eq!(me.body["passwords"], json!(true), "{address}");
    }
    let provided = Office::staffed("openid").await;
    let me = provided.signed_in(BOSS).await.get("/api/me").await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.body);
    assert_eq!(me.body["administrator"], json!(true));
    assert_eq!(me.body["passwords"], json!(false));
}

#[tokio::test]
async fn someone_in_a_hub_already_is_refused_in_words_whatever_place_is_asked() {
    let office = Office::staffed("password").await;
    let boss = office.signed_in(BOSS).await;
    let (anna, cara) = (office.id(ANNA).await, office.id(CARA).await);
    let hub = boss.hub("Office").await;
    let at = format!("/api/directory/hubs/{hub}/people");
    boss.put(&at, json!({ "person": anna, "role": "user" }))
        .await;
    boss.put(&at, json!({ "person": cara, "role": "external" }))
        .await;
    let before = boss.directory().await;
    // Asked again in the same place or the other, each is turned back: the commands would quietly
    // change their place, and a change of role is not a join.
    for (person, role) in [
        (&anna, "user"),
        (&anna, "external"),
        (&cara, "external"),
        (&cara, "user"),
    ] {
        let reply = boss
            .post(&at, json!({ "person": person, "role": role }))
            .await;
        assert_eq!(
            reply.status,
            StatusCode::BAD_REQUEST,
            "{person} {role}: {}",
            reply.body
        );
        assert_eq!(
            reply.error(),
            "That person is already in this hub.",
            "{person} {role}"
        );
    }
    assert_eq!(boss.directory().await, before);
    // In another hub they join as before.
    let annex = boss.hub("Annex").await;
    let there = format!("/api/directory/hubs/{annex}/people");
    boss.put(&there, json!({ "person": anna, "role": "external" }))
        .await;
}

/// One person put in a hub twice at once, in each place: exactly one ask is done and the other is
/// told the person is in the hub already, whichever the log ordered first, and the person is in the
/// hub once, in the place of the ask that was done. Two people at once, so the asks overlap.
#[tokio::test]
async fn someone_put_in_a_hub_twice_at_once_is_put_in_once() {
    let office = Office::staffed("password").await;
    let boss = office.signed_in(BOSS).await;
    let hub = boss.hub("Office").await;
    let at = format!("/api/directory/hubs/{hub}/people");
    let people = [office.id(ANNA).await, office.id(CARA).await];
    let roles = ["user", "external"];
    let asks = people.iter().flat_map(|person| {
        roles.map(|role| boss.post(&at, json!({ "person": person, "role": role })))
    });
    let replies = futures::future::join_all(asks).await;
    let mut placed = Vec::new();
    for (person, pair) in people.iter().zip(replies.chunks(2)) {
        let bodies: Vec<&Value> = pair.iter().map(|reply| &reply.body).collect();
        let done: Vec<&str> = roles
            .iter()
            .zip(pair)
            .filter(|(_, reply)| reply.status == StatusCode::OK)
            .map(|(role, _)| *role)
            .collect();
        assert_eq!(done.len(), 1, "{person}: {bodies:?}");
        for reply in pair.iter().filter(|reply| reply.status != StatusCode::OK) {
            assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{bodies:?}");
            assert_eq!(reply.error(), "That person is already in this hub.");
        }
        placed.push(json!({ "id": person, "role": done[0] }));
    }
    let whole = boss.directory().await;
    assert_eq!(whole["hubs"][0]["people"], json!(placed), "{whole}");
}

#[tokio::test]
async fn the_servers_own_account_is_put_nowhere() {
    let office = Office::staffed("password").await;
    let boss = office.signed_in(BOSS).await;
    let boss_id = office.id(BOSS).await;
    let hub = boss.hub("Office").await;
    boss.put(
        &format!("/api/directory/hubs/{hub}/people"),
        json!({ "person": boss_id, "role": "user" }),
    )
    .await;
    let project = boss.project(&hub, "House").await;
    let team = boss.team(&project, "Design").await;
    let before = boss.directory().await;
    let system = json!(SYSTEM);
    let asks = [
        (
            format!("/api/directory/hubs/{hub}/people"),
            json!({ "person": system, "role": "user" }),
        ),
        (
            format!("/api/directory/hubs/{hub}/people"),
            json!({ "person": system, "role": "external" }),
        ),
        (
            format!("/api/directory/projects/{project}/people"),
            json!({ "person": system }),
        ),
        (
            format!("/api/directory/projects/{project}/teams/{team}/people"),
            json!({ "person": system }),
        ),
    ];
    for (path, body) in &asks {
        let reply = boss.post(path, body.clone()).await;
        assert_eq!(
            reply.status,
            StatusCode::BAD_REQUEST,
            "{path} {body}: {}",
            reply.body
        );
        assert_eq!(
            reply.error(),
            "The server's own account can't be put in a hub, project or team.",
            "{path} {body}"
        );
    }
    assert_eq!(boss.directory().await, before);
}

#[tokio::test]
async fn the_seed_keeps_no_administrator() {
    let store = Memory::new();
    let files = MemoryFiles::default();
    let service = support::build(&store, &files, construct_regen::geometry());
    seed(&store, &service).await.unwrap();
    let accounts = service.accounts.accounts().await.unwrap();
    let names: Vec<&str> = accounts
        .iter()
        .map(|account| account.name.as_str())
        .collect();
    assert_eq!(names, ["Anna", "Ben", "Cara", "Dan", "Eve"]);
    let administrators: Vec<&str> = accounts
        .iter()
        .filter(|account| account.administrator)
        .map(|account| account.name.as_str())
        .collect();
    assert!(administrators.is_empty(), "{administrators:?}");
    for person in ["anna", "ben", "cara", "dan", "eve"] {
        let me = service.me(&Id::parse(person).unwrap()).await.unwrap();
        assert_eq!(me["administrator"], json!(false), "{person}");
    }
}
