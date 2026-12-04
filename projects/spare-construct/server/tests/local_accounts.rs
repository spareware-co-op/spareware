//! The accounts an office's server keeps itself (piece A130, plan job 22.2), through the real web
//! server on the local store: its own sign-in page, which asks nobody outside; one answer for a
//! wrong password and an unknown address; tries rationed per computer, through the proxy in front
//! too, and per address; nothing taken from another site's page, or bigger than a few KiB; administrators, and only they,
//! managing others' accounts; a person changing their own password; common passwords refused; and
//! the operator's `account` command, which makes the first administrator of a new server. A server
//! signing people in through its provider keeps no passwords.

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
use kit_accounts::password::{CLIENT_TRIES, LONGEST, MISMATCH, TOO_MANY, TRIES};
use kit_core::Id;
use reqwest::header::{
    CONNECTION, CONTENT_SECURITY_POLICY, CONTENT_TYPE, HeaderName, LOCATION, ORIGIN,
    SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION, SET_COOKIE, UPGRADE,
};
use reqwest::{Client, StatusCode, redirect};
use serde_json::{Value, json};
use spare_server::http::{self, App, Shared};
use spare_server::settings::{LOCAL_URL, Settings};
use spare_server::store::Store;
use std::io::Write as _;
use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use tempfile::TempDir;

/// The server's settings, read from a command line as the program reads its own.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    settings: Settings,
}

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

const BOSS: &str = "boss@office.test";
const ANNA: &str = "anna@office.test";
const GOOD: &str = "correct horse";
/// Where every request of these tests comes from, as the server sees it.
const HERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// The header in which a proxy names the computer it passes a request on for.
fn forwarded_for() -> HeaderName {
    HeaderName::from_static("x-forwarded-for")
}

/// A whole server, listening, on a local store in a folder of its own. Its sign-in provider is an
/// address nothing answers at, so anything that asked it would fail.
struct Office {
    base: String,
    app: Shared,
    _folder: TempDir,
}

impl Office {
    /// An office whose server has the `more` settings besides.
    async fn with(sign_in: &str, more: &[&str]) -> Self {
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
        let settings = Cli::try_parse_from(args.iter().chain(more))
            .unwrap()
            .settings;
        let (kv, files) = Store::open(&settings).await.unwrap();
        let service = support::build(&kv, &files, construct_regen::geometry());
        service.accounts.start_directory().await.unwrap();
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

    /// An office with Boss, an administrator, and Anna, a member, each with a password.
    async fn staffed(sign_in: &str) -> Self {
        Self::staffed_with(sign_in, &[]).await
    }

    /// A staffed office whose server has the `more` settings besides.
    async fn staffed_with(sign_in: &str, more: &[&str]) -> Self {
        let office = Self::with(sign_in, more).await;
        let accounts = &office.app.service.accounts;
        let system = i(SYSTEM);
        let boss = accounts
            .add_account(&system, BOSS, "Boss", GOOD)
            .await
            .unwrap();
        accounts
            .set_administrator(&system, &boss, true)
            .await
            .unwrap();
        accounts
            .add_account(&system, ANNA, "Anna", GOOD)
            .await
            .unwrap();
        office
    }

    async fn person(&self, address: &str) -> Id {
        self.app
            .service
            .accounts
            .person_of(address)
            .await
            .unwrap()
            .unwrap()
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }
}

/// One person in one browser, which keeps its cookies and doesn't follow redirects, so a test
/// sees each answer as it was given.
struct Browser {
    http: Client,
}

/// A reply: its status, its headers and its body as text.
struct Reply {
    status: StatusCode,
    headers: reqwest::header::HeaderMap,
    text: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::String(self.text.clone()))
    }

    fn error(&self) -> String {
        self.json()["error"].as_str().unwrap_or_default().to_owned()
    }
}

impl Browser {
    fn new() -> Self {
        let http = Client::builder()
            .cookie_store(true)
            .redirect(redirect::Policy::none())
            .build()
            .unwrap();
        Self { http }
    }

    async fn reply(response: reqwest::Response) -> Reply {
        Reply {
            status: response.status(),
            headers: response.headers().clone(),
            text: response.text().await.unwrap(),
        }
    }

    async fn get(&self, url: String) -> Reply {
        Self::reply(self.http.get(url).send().await.unwrap()).await
    }

    async fn post(&self, url: String, body: Value) -> Reply {
        Self::reply(self.http.post(url).json(&body).send().await.unwrap()).await
    }

    /// Fills in the sign-in form and sends it, as a browser does.
    async fn sign_in(&self, office: &Office, address: &str, password: &str) -> Reply {
        self.sign_in_from(office, None, address, password).await
    }

    /// Sends the sign-in form from a page of `origin`, when there is one.
    async fn sign_in_from(
        &self,
        office: &Office,
        origin: Option<&str>,
        address: &str,
        password: &str,
    ) -> Reply {
        let origin = origin.map(|origin| (ORIGIN, origin));
        self.sign_in_with(office, origin.as_slice(), address, password)
            .await
    }

    /// Sends the sign-in form through a proxy that names `client` as the computer it came from.
    async fn sign_in_for(
        &self,
        office: &Office,
        client: &str,
        address: &str,
        password: &str,
    ) -> Reply {
        self.sign_in_with(office, &[(forwarded_for(), client)], address, password)
            .await
    }

    /// Sends the sign-in form with `headers` besides.
    async fn sign_in_with(
        &self,
        office: &Office,
        headers: &[(HeaderName, &str)],
        address: &str,
        password: &str,
    ) -> Reply {
        let form = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("address", address)
            .append_pair("password", password)
            .finish();
        let mut request = self
            .http
            .post(office.url("/auth/password"))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form);
        for (name, value) in headers {
            request = request.header(name, *value);
        }
        Self::reply(request.send().await.unwrap()).await
    }

    /// Posts `body` to `path` from a page of `origin`.
    async fn post_from(&self, office: &Office, origin: &str, path: &str, body: Value) -> Reply {
        let request = self.http.post(office.url(path)).header(ORIGIN, origin);
        Self::reply(request.json(&body).send().await.unwrap()).await
    }

    /// Asks to open a project's socket from a page of `origin`.
    async fn socket_from(&self, office: &Office, origin: &str) -> Reply {
        let request = self
            .http
            .get(office.url("/ws/nowhere"))
            .header(ORIGIN, origin)
            .header(CONNECTION, "upgrade")
            .header(UPGRADE, "websocket")
            .header(SEC_WEBSOCKET_VERSION, "13")
            .header(SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ==");
        Self::reply(request.send().await.unwrap()).await
    }

    /// A browser signed in as the owner of `address`.
    async fn signed_in(office: &Office, address: &str, password: &str) -> Self {
        let browser = Self::new();
        let reply = browser.sign_in(office, address, password).await;
        assert_eq!(
            reply.status,
            StatusCode::SEE_OTHER,
            "{address}: {}",
            reply.text
        );
        browser
    }

    /// Who this browser is signed in as, or the status that says it isn't.
    async fn who(&self, office: &Office) -> Result<String, StatusCode> {
        let reply = self.get(office.url("/api/me")).await;
        if reply.status == StatusCode::OK {
            Ok(reply.json()["person"]["name"].as_str().unwrap().to_owned())
        } else {
            Err(reply.status)
        }
    }
}

#[tokio::test]
async fn an_office_server_signs_people_in_on_its_own_page_and_asks_nobody_outside() {
    let office = Office::staffed("password").await;
    let browser = Browser::new();
    let page = browser.get(office.url("/auth/login")).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert!(
        page.headers[CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    let policy = page.headers[CONTENT_SECURITY_POLICY].to_str().unwrap();
    assert!(policy.starts_with("default-src 'none';"), "{policy}");
    assert!(
        page.text
            .contains(r#"<form method="post" action="/auth/password">"#)
    );
    assert!(page.text.contains(r#"name="address""#) && page.text.contains(r#"name="password""#));
    for outside in ["http:", "https:", "//", "<script", "<link", "url("] {
        assert!(!page.text.contains(outside), "{outside}");
    }
    assert!(
        !page.text.contains("role=\"alert\""),
        "no note before anyone tries"
    );
    assert_eq!(browser.who(&office).await, Err(StatusCode::UNAUTHORIZED));
    let signed = browser.sign_in(&office, " Anna@Office.test", GOOD).await;
    assert_eq!(signed.status, StatusCode::SEE_OTHER, "{}", signed.text);
    assert_eq!(signed.headers[LOCATION], "/");
    let cookie = signed.headers[SET_COOKIE].to_str().unwrap();
    assert!(
        cookie.starts_with("spare_session=") && cookie.contains("HttpOnly"),
        "{cookie}"
    );
    assert_eq!(browser.who(&office).await, Ok("Anna".to_owned()));
}

#[tokio::test]
async fn a_wrong_password_and_an_unknown_address_get_the_same_page_and_no_session() {
    let office = Office::staffed("password").await;
    let wrong = Browser::new();
    let wrong_said = wrong.sign_in(&office, ANNA, "not the password").await;
    let unknown = Browser::new();
    let unknown_said = unknown.sign_in(&office, "nobody@office.test", GOOD).await;
    for (browser, said) in [(&wrong, &wrong_said), (&unknown, &unknown_said)] {
        assert_eq!(said.status, StatusCode::UNAUTHORIZED);
        assert!(said.headers.get(SET_COOKIE).is_none());
        assert!(said.text.contains(MISMATCH), "{}", said.text);
        assert!(said.text.contains(r#"action="/auth/password""#));
        assert_eq!(browser.who(&office).await, Err(StatusCode::UNAUTHORIZED));
    }
    assert_eq!(wrong_said.text, unknown_said.text);
    // What was typed is never written back into the page.
    let typed = Browser::new()
        .sign_in(&office, "<b>x</b>@office.test", "<i>typed</i>")
        .await;
    assert!(!typed.text.contains("<b>x</b>") && !typed.text.contains("typed"));
}

#[tokio::test]
async fn tries_at_one_address_are_rationed_on_the_page() {
    let office = Office::staffed("password").await;
    let browser = Browser::new();
    for _ in 0..TRIES.get() {
        let said = browser.sign_in(&office, ANNA, "wrong").await;
        assert_eq!(said.status, StatusCode::UNAUTHORIZED);
    }
    let said = browser.sign_in(&office, ANNA, GOOD).await;
    assert_eq!(said.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(said.text.contains(TOO_MANY), "{}", said.text);
    assert!(said.headers.get(SET_COOKIE).is_none());
    // Boss's own address is untouched, and one computer can't lock Anna out: from another,
    // through the proxy in front, she signs in.
    Browser::signed_in(&office, BOSS, GOOD).await;
    let elsewhere = Browser::new();
    let said = elsewhere.sign_in_for(&office, "10.0.0.2", ANNA, GOOD).await;
    assert_eq!(said.status, StatusCode::SEE_OTHER, "{}", said.text);
    assert_eq!(elsewhere.who(&office).await, Ok("Anna".to_owned()));
}

#[tokio::test]
async fn one_computer_trying_many_addresses_is_turned_away() {
    let office = Office::staffed("password").await;
    let browser = Browser::new();
    // Every try here comes from this one computer, each at an address of its own, all at once: a
    // try is taken as it comes, so the time the checks take gives none back.
    let addresses: Vec<String> = (0..=CLIENT_TRIES.get())
        .map(|n| format!("someone{n}@office.test"))
        .collect();
    let tries = addresses
        .iter()
        .map(|address| browser.sign_in(&office, address, GOOD));
    let said = futures::future::join_all(tries).await;
    let unmatched = said
        .iter()
        .filter(|reply| reply.status == StatusCode::UNAUTHORIZED)
        .count();
    assert_eq!(unmatched, usize::try_from(CLIENT_TRIES.get()).unwrap());
    let turned_away: Vec<&Reply> = said
        .iter()
        .filter(|reply| reply.status == StatusCode::TOO_MANY_REQUESTS)
        .collect();
    assert_eq!(turned_away.len(), 1);
    assert!(
        turned_away[0].text.contains(TOO_MANY),
        "{}",
        turned_away[0].text
    );
    assert!(turned_away[0].headers.get(SET_COOKIE).is_none());
}

/// Sends one more than a computer's tries at once, each at an address of its own, with `client` of
/// each naming the computer the proxy says it came from; answers how many were turned away.
async fn turned_away(office: &Office, client: impl Fn(u32) -> String) -> usize {
    let browser = Browser::new();
    let tries = (0..=CLIENT_TRIES.get()).map(|n| {
        let address = format!("someone{n}@office.test");
        let client = client(n);
        let browser = &browser;
        async move {
            browser
                .sign_in_for(office, &client, &address, GOOD)
                .await
                .status
        }
    });
    let said = futures::future::join_all(tries).await;
    for status in &said {
        assert!(
            [StatusCode::UNAUTHORIZED, StatusCode::TOO_MANY_REQUESTS].contains(status),
            "{status}"
        );
    }
    said.iter()
        .filter(|status| **status == StatusCode::TOO_MANY_REQUESTS)
        .count()
}

#[tokio::test]
async fn behind_the_trusted_proxy_each_computer_it_names_has_tries_of_its_own() {
    // The shipped layout's own proxy, on this computer, is trusted unless others are named: every
    // computer it names has its tries, and the office doesn't share one computer's.
    let office = Office::staffed("password").await;
    assert_eq!(turned_away(&office, |n| format!("10.0.2.{n}")).await, 0);
    // An IPv6 computer is its /64, which one computer has to itself: those are one computer.
    let one_64 = |n: u32| format!("2001:db8:0:1::{n:x}");
    assert_eq!(turned_away(&office, one_64).await, 1);
    // Named otherwise, this computer is not a proxy, and what it says is not believed.
    let office = Office::staffed_with("password", &["--trusted-proxies", "10.9.9.9"]).await;
    assert_eq!(turned_away(&office, |n| format!("10.0.2.{n}")).await, 1);
}

#[tokio::test]
async fn with_the_address_people_type_named_only_its_pages_may_sign_in() {
    // The office's name, which a proxy in front answers at, whatever Host it passes on.
    let named = "http://construct.office.test";
    let office = Office::staffed_with("password", &["--public-url", named]).await;
    let browser = Browser::new();
    // A page on another name made to lead here names this server as reached, and is refused.
    let said = browser
        .sign_in_from(&office, Some(&office.base), ANNA, GOOD)
        .await;
    assert_eq!(said.status, StatusCode::FORBIDDEN, "{}", said.text);
    let said = browser.sign_in_from(&office, Some(named), ANNA, GOOD).await;
    assert_eq!(said.status, StatusCode::SEE_OTHER, "{}", said.text);
    assert_eq!(browser.who(&office).await, Ok("Anna".to_owned()));
    let out = browser
        .post_from(&office, &office.base, "/auth/logout", json!({}))
        .await;
    assert_eq!(out.status, StatusCode::FORBIDDEN, "{}", out.text);
    let out = browser
        .post_from(&office, named, "/auth/logout", json!({}))
        .await;
    assert_eq!(out.status, StatusCode::SEE_OTHER, "{}", out.text);
    assert_eq!(browser.who(&office).await, Err(StatusCode::UNAUTHORIZED));
}

#[tokio::test]
async fn a_socket_opens_only_from_a_page_of_the_address_people_type() {
    let office = Office::staffed("password").await;
    let anna = Browser::signed_in(&office, ANNA, GOOD).await;
    let elsewhere = anna.socket_from(&office, "http://elsewhere.test").await;
    assert_eq!(
        elsewhere.status,
        StatusCode::FORBIDDEN,
        "{}",
        elsewhere.text
    );
    assert_eq!(elsewhere.error(), "Wrong site.");
    // From the address people type, unnamed here, it goes on, and finds no such project.
    let here = anna.socket_from(&office, LOCAL_URL).await;
    assert!(here.status.is_client_error(), "{}", here.text);
    assert_ne!(here.error(), "Wrong site.");
}

#[tokio::test]
async fn a_sign_in_a_sign_out_or_a_change_sent_from_another_sites_page_is_refused() {
    let office = Office::staffed("password").await;
    let browser = Browser::new();
    let elsewhere = "http://elsewhere.test";
    // The same computer by another name is another site too.
    let by_another_name = office.base.replace("127.0.0.1", "localhost");
    for origin in [elsewhere, "null", &by_another_name] {
        let said = browser
            .sign_in_from(&office, Some(origin), ANNA, GOOD)
            .await;
        assert_eq!(
            said.status,
            StatusCode::FORBIDDEN,
            "{origin}: {}",
            said.text
        );
        assert!(said.headers.get(SET_COOKIE).is_none(), "{origin}");
    }
    assert_eq!(browser.who(&office).await, Err(StatusCode::UNAUTHORIZED));
    // From the server's own page it signs in, as it does with no origin at all.
    let said = browser
        .sign_in_from(&office, Some(&office.base), ANNA, GOOD)
        .await;
    assert_eq!(said.status, StatusCode::SEE_OTHER, "{}", said.text);
    // Another site can't change the password or sign the browser out.
    let body = json!({ "current": GOOD, "password": "a new one!" });
    let changed = browser
        .post_from(&office, elsewhere, "/api/me/password", body)
        .await;
    assert_eq!(changed.status, StatusCode::FORBIDDEN, "{}", changed.text);
    let out = browser
        .post_from(&office, elsewhere, "/auth/logout", json!({}))
        .await;
    assert_eq!(out.status, StatusCode::FORBIDDEN, "{}", out.text);
    assert_eq!(browser.who(&office).await, Ok("Anna".to_owned()));
    // The server's own page can.
    let out = browser
        .post_from(&office, &office.base, "/auth/logout", json!({}))
        .await;
    assert_eq!(out.status, StatusCode::SEE_OTHER, "{}", out.text);
    assert_eq!(browser.who(&office).await, Err(StatusCode::UNAUTHORIZED));
    Browser::signed_in(&office, ANNA, GOOD).await;
}

#[tokio::test]
async fn an_ask_bigger_than_a_few_kib_is_refused_unread() {
    let office = Office::staffed("password").await;
    let browser = Browser::new();
    let big = "x".repeat(16 * 1024);
    let said = browser.sign_in(&office, ANNA, &big).await;
    assert_eq!(said.status, StatusCode::PAYLOAD_TOO_LARGE);
    let boss = Browser::signed_in(&office, BOSS, GOOD).await;
    let body =
        json!({ "address": "x@office.test", "name": big, "password": GOOD, "role": "member" });
    let said = boss.post(office.url("/api/accounts"), body).await;
    assert_eq!(said.status, StatusCode::PAYLOAD_TOO_LARGE);
    // The longest password, in characters that take the most room in a form, still fits.
    let longest = "\u{1F511}".repeat(LONGEST);
    let said = browser.sign_in(&office, ANNA, &longest).await;
    assert_eq!(said.status, StatusCode::UNAUTHORIZED, "{}", said.text);
}

#[tokio::test]
async fn only_an_administrator_manages_accounts() {
    let office = Office::staffed("password").await;
    let anna = Browser::signed_in(&office, ANNA, GOOD).await;
    let boss_id = office.person(BOSS).await;
    let refused = "Only an administrator can manage accounts.";
    let asks = [
        ("GET", "/api/accounts".to_owned(), Value::Null),
        (
            "POST",
            "/api/accounts".to_owned(),
            json!({ "address": "x@office.test", "name": "X", "password": GOOD, "role": "member" }),
        ),
        (
            "POST",
            format!("/api/accounts/{boss_id}/password"),
            json!({ "password": "taken over!" }),
        ),
        (
            "POST",
            format!("/api/accounts/{boss_id}/role"),
            json!({ "role": "member" }),
        ),
        ("POST", format!("/api/accounts/{boss_id}/off"), json!({})),
    ];
    for (method, path, body) in &asks {
        let reply = if *method == "GET" {
            anna.get(office.url(path)).await
        } else {
            anna.post(office.url(path), body.clone()).await
        };
        assert_eq!(
            reply.status,
            StatusCode::FORBIDDEN,
            "{path}: {}",
            reply.text
        );
        assert_eq!(reply.error(), refused, "{path}");
    }
    // Nobody signed in is asked to sign in first.
    let stranger = Browser::new();
    for (method, path, body) in &asks {
        let reply = if *method == "GET" {
            stranger.get(office.url(path)).await
        } else {
            stranger.post(office.url(path), body.clone()).await
        };
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{path}");
    }
    // Nothing changed: Boss still signs in with the password and is still an administrator.
    let boss = Browser::signed_in(&office, BOSS, GOOD).await;
    let listed = boss.get(office.url("/api/accounts")).await;
    assert_eq!(listed.status, StatusCode::OK);
    assert_eq!(listed.json()["accounts"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn an_administrator_adds_lists_resets_and_turns_off_accounts() {
    let office = Office::staffed("password").await;
    let boss = Browser::signed_in(&office, BOSS, GOOD).await;
    let accounts = office.url("/api/accounts");
    let added = boss
        .post(
            accounts.clone(),
            json!({ "address": "cara@office.test", "name": "Cara", "password": GOOD, "role": "member" }),
        )
        .await;
    assert_eq!(added.status, StatusCode::OK, "{}", added.text);
    let cara_id = added.json()["id"].as_str().unwrap().to_owned();
    assert_eq!(office.person("cara@office.test").await.as_str(), cara_id);
    let added = boss
        .post(
            accounts.clone(),
            json!({ "address": "dan@office.test", "name": "Dan", "password": GOOD, "role": "administrator" }),
        )
        .await;
    assert_eq!(added.status, StatusCode::OK, "{}", added.text);
    let listed = boss.get(accounts.clone()).await.json();
    let seen: Vec<(String, bool, bool)> = listed["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["name"].as_str().unwrap().to_owned(),
                a["administrator"].as_bool().unwrap(),
                a["password"].as_bool().unwrap(),
            )
        })
        .collect();
    let seen: Vec<(&str, bool, bool)> = seen.iter().map(|(n, a, p)| (n.as_str(), *a, *p)).collect();
    assert_eq!(
        seen,
        [
            ("Anna", false, true),
            ("Boss", true, true),
            ("Cara", false, true),
            ("Dan", true, true)
        ]
    );

    // A new password signs out whoever had the old one.
    let cara = Browser::signed_in(&office, "cara@office.test", GOOD).await;
    let reset = boss
        .post(
            office.url(&format!("/api/accounts/{cara_id}/password")),
            json!({ "password": "a new one!" }),
        )
        .await;
    assert_eq!(reset.status, StatusCode::OK, "{}", reset.text);
    assert_eq!(cara.who(&office).await, Err(StatusCode::UNAUTHORIZED));
    let old = Browser::new()
        .sign_in(&office, "cara@office.test", GOOD)
        .await;
    assert_eq!(old.status, StatusCode::UNAUTHORIZED);
    let cara = Browser::signed_in(&office, "cara@office.test", "a new one!").await;

    // A member made an administrator can manage accounts.
    let made = boss
        .post(
            office.url(&format!("/api/accounts/{cara_id}/role")),
            json!({ "role": "administrator" }),
        )
        .await;
    assert_eq!(made.status, StatusCode::OK, "{}", made.text);
    assert_eq!(cara.get(accounts.clone()).await.status, StatusCode::OK);

    // An account turned off is signed out and can't sign in.
    let off = boss
        .post(
            office.url(&format!("/api/accounts/{cara_id}/off")),
            json!({}),
        )
        .await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.text);
    assert_eq!(cara.who(&office).await, Err(StatusCode::UNAUTHORIZED));
    let after = Browser::new()
        .sign_in(&office, "cara@office.test", "a new one!")
        .await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED);
    // Boss's own session lived through all of it.
    assert_eq!(boss.who(&office).await, Ok("Boss".to_owned()));
}

#[tokio::test]
async fn an_administrator_is_refused_in_words_what_would_lock_the_office_out_or_wont_do() {
    let office = Office::staffed("password").await;
    let boss = Browser::signed_in(&office, BOSS, GOOD).await;
    let boss_id = office.person(BOSS).await;
    let anna_id = office.person(ANNA).await;
    let cases = [
        // A session taken over can't take its administrator's account over.
        (
            format!("/api/accounts/{boss_id}/password"),
            json!({ "password": "a long one!" }),
            StatusCode::FORBIDDEN,
            "Change your own password with your current one",
        ),
        (
            format!("/api/accounts/{anna_id}/password"),
            json!({ "password": "Password1" }),
            StatusCode::BAD_REQUEST,
            "too easy to guess",
        ),
        (
            "/api/accounts".to_owned(),
            json!({ "address": "new@office.test", "name": "New", "password": "Password1", "role": "member" }),
            StatusCode::BAD_REQUEST,
            "too easy to guess",
        ),
        (
            format!("/api/accounts/{boss_id}/role"),
            json!({ "role": "member" }),
            StatusCode::BAD_REQUEST,
            "your own administrator role",
        ),
        (
            format!("/api/accounts/{boss_id}/off"),
            json!({}),
            StatusCode::FORBIDDEN,
            "You can't turn off your own account.",
        ),
        (
            format!("/api/accounts/{SYSTEM}/role"),
            json!({ "role": "member" }),
            StatusCode::BAD_REQUEST,
            "The server's own account keeps its role.",
        ),
        (
            format!("/api/accounts/{SYSTEM}/password"),
            json!({ "password": "a long one!" }),
            StatusCode::BAD_REQUEST,
            "There's no such person.",
        ),
        (
            "/api/accounts/nobody/off".to_owned(),
            json!({}),
            StatusCode::BAD_REQUEST,
            "There's no such person.",
        ),
        (
            "/api/accounts/nobody/password".to_owned(),
            json!({ "password": "a long one!" }),
            StatusCode::BAD_REQUEST,
            "There's no such person.",
        ),
        (
            "/api/accounts".to_owned(),
            json!({ "address": ANNA, "name": "Anna again", "password": GOOD, "role": "member" }),
            StatusCode::BAD_REQUEST,
            "someone's address already",
        ),
        (
            "/api/accounts".to_owned(),
            json!({ "address": "new@office.test", "name": "New", "password": "short", "role": "member" }),
            StatusCode::BAD_REQUEST,
            "at least 8 characters",
        ),
        (
            "/api/accounts".to_owned(),
            json!({ "address": "not an address", "name": "New", "password": GOOD, "role": "member" }),
            StatusCode::BAD_REQUEST,
            "isn't an email address",
        ),
        (
            "/api/accounts/not!an!id/password".to_owned(),
            json!({ "password": "a long one!" }),
            StatusCode::NOT_FOUND,
            "Not found.",
        ),
    ];
    for (path, body, status, words) in cases {
        let reply = boss.post(office.url(&path), body).await;
        assert_eq!(reply.status, status, "{path}: {}", reply.text);
        assert!(reply.error().contains(words), "{path}: {}", reply.text);
    }
    // Boss is still an administrator, signed in, and nobody new was added; every password is the
    // one it was.
    let listed = boss.get(office.url("/api/accounts")).await;
    assert_eq!(listed.status, StatusCode::OK);
    assert_eq!(listed.json()["accounts"].as_array().unwrap().len(), 2);
    Browser::signed_in(&office, BOSS, GOOD).await;
    Browser::signed_in(&office, ANNA, GOOD).await;
}

#[tokio::test]
async fn a_person_changes_their_own_password_with_the_current_one() {
    let office = Office::staffed("password").await;
    let here = Browser::signed_in(&office, ANNA, GOOD).await;
    let there = Browser::signed_in(&office, ANNA, GOOD).await;
    let change = office.url("/api/me/password");
    let wrong = here
        .post(
            change.clone(),
            json!({ "current": "not it", "password": "a new one!" }),
        )
        .await;
    assert_eq!(wrong.status, StatusCode::FORBIDDEN);
    assert_eq!(wrong.error(), "That isn't your current password.");
    let short = here
        .post(
            change.clone(),
            json!({ "current": GOOD, "password": "short" }),
        )
        .await;
    assert_eq!(short.status, StatusCode::BAD_REQUEST);
    assert!(short.error().contains("at least 8 characters"));
    let easy = here
        .post(
            change.clone(),
            json!({ "current": GOOD, "password": "Password1" }),
        )
        .await;
    assert_eq!(easy.status, StatusCode::BAD_REQUEST);
    assert!(easy.error().contains("too easy to guess"), "{}", easy.text);
    assert_eq!(there.who(&office).await, Ok("Anna".to_owned()));
    let changed = here
        .post(
            change.clone(),
            json!({ "current": GOOD, "password": "a new one!" }),
        )
        .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    assert_eq!(here.who(&office).await, Ok("Anna".to_owned()));
    assert_eq!(there.who(&office).await, Err(StatusCode::UNAUTHORIZED));
    Browser::signed_in(&office, ANNA, "a new one!").await;
    // The tries at one's own password are rationed too: four are taken above (a wrong one, one
    // too short, one too easy, the change), so one more wrong one uses the rest, and the next is
    // refused even with the right password.
    for _ in 0..TRIES.get() - 4 {
        let reply = here
            .post(
                change.clone(),
                json!({ "current": "not it", "password": "another!" }),
            )
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
    }
    let reply = here
        .post(
            change,
            json!({ "current": "a new one!", "password": "another!" }),
        )
        .await;
    assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(reply.error(), TOO_MANY);
}

#[tokio::test]
async fn a_server_signing_in_through_its_provider_keeps_no_passwords() {
    let office = Office::staffed("openid").await;
    let form = Browser::new().sign_in(&office, ANNA, GOOD).await;
    assert_eq!(form.status, StatusCode::NOT_FOUND);
    assert!(form.headers.get(SET_COOKIE).is_none());
    // An administrator signed in some other way (here, a session made by the accounts directly)
    // still lists accounts and sets roles, but adds, resets and turns off none.
    let token = office
        .app
        .service
        .accounts
        .sign_in_with_password(HERE, BOSS, GOOD)
        .await
        .unwrap();
    let boss = Client::builder().build().unwrap();
    let cookie = format!("spare_session={token}");
    let anna_id = office.person(ANNA).await;
    let ask = |path: String, body: Option<Value>| {
        let request = match body {
            Some(body) => boss.post(office.url(&path)).json(&body),
            None => boss.get(office.url(&path)),
        };
        let cookie = cookie.clone();
        async move { Browser::reply(request.header("cookie", cookie).send().await.unwrap()).await }
    };
    let listed = ask("/api/accounts".to_owned(), None).await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
    let role = ask(
        format!("/api/accounts/{anna_id}/role"),
        Some(json!({ "role": "administrator" })),
    )
    .await;
    assert_eq!(role.status, StatusCode::OK, "{}", role.text);
    for (path, body) in [
        (
            "/api/accounts".to_owned(),
            json!({ "address": "x@office.test", "name": "X", "password": GOOD, "role": "member" }),
        ),
        (
            format!("/api/accounts/{anna_id}/password"),
            json!({ "password": "a new one!" }),
        ),
        (format!("/api/accounts/{anna_id}/off"), json!({})),
        (
            "/api/me/password".to_owned(),
            json!({ "current": GOOD, "password": "a new one!" }),
        ),
    ] {
        let reply = ask(path.clone(), Some(body)).await;
        assert_eq!(
            reply.status,
            StatusCode::BAD_REQUEST,
            "{path}: {}",
            reply.text
        );
        assert!(reply.error().contains("keeps no passwords"), "{path}");
    }
}

/// Runs the program on the store at `path`, with `input` on its standard input.
fn program(path: &Path, sign_in: &str, command: &[&str], input: &str) -> (bool, String, String) {
    let backups = path.with_extension("backups");
    std::fs::create_dir_all(&backups).unwrap();
    let backups = format!("file://{}", backups.to_str().unwrap());
    let mut child = Command::new(env!("CARGO_BIN_EXE_spare-server"))
        .args(["--local-store", path.to_str().unwrap()])
        .args(["--pd", "no.such.host:1", "--backup-url", &backups])
        .args(["--sign-in", sign_in])
        .args(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A command refused before it reads may be gone before the input is written.
    if let Err(e) = child.stdin.take().unwrap().write_all(input.as_bytes()) {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{e}");
    }
    let output = child.wait_with_output().unwrap();
    (
        output.status.success(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// A runtime of its own, so that when it goes the store's file is let go and can be opened anew.
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn the_operator_makes_the_first_administrator_of_a_new_server_and_manages_accounts() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("store");
    let run = |command: &[&str], input: &str| {
        let (ok, printed, said) = program(&path, "password", command, input);
        assert!(ok, "{command:?}: {printed}{said}");
        printed
    };
    let added = run(
        &[
            "account",
            "add",
            BOSS,
            "--name",
            "Boss",
            "--role",
            "administrator",
        ],
        "first password\nnot read\n",
    );
    let boss = added.trim().strip_prefix("added ").unwrap().to_owned();
    run(
        &["account", "add", ANNA, "--name", "Anna"],
        "annas password\r\n",
    );
    let listed = run(&["account", "list"], "");
    assert_eq!(
        listed,
        format!(
            "{}\tAnna\tmember\tpassword\n{boss}\tBoss\tadministrator\tpassword\n",
            listed.split('\t').next().unwrap()
        )
    );
    run(
        &["account", "password", " Anna@Office.test "],
        "second password\n",
    );
    run(&["account", "role", ANNA, "administrator"], "");
    run(&["account", "role", BOSS, "member"], "");
    let listed = run(&["account", "list"], "");
    assert!(
        listed.contains("\tAnna\tadministrator\tpassword\n"),
        "{listed}"
    );
    assert!(listed.contains("\tBoss\tmember\tpassword\n"), "{listed}");
    run(&["account", "off", BOSS], "");
    assert!(run(&["account", "list"], "").contains("\tBoss\tmember\tno password\n"));
    // The store the program wrote signs Anna in with the password it was given last, and the
    // first line of the input only: Boss's first password is gone with the account turned off.
    runtime().block_on(async {
        let settings =
            Cli::try_parse_from(["spare-server", "--local-store", path.to_str().unwrap()])
                .unwrap()
                .settings;
        let (kv, files) = Store::open(&settings).await.unwrap();
        let service = support::build(&kv, &files, construct_regen::geometry());
        let accounts = &service.accounts;
        assert!(
            accounts
                .sign_in_with_password(HERE, ANNA, "second password")
                .await
                .is_ok()
        );
        assert!(
            accounts
                .sign_in_with_password(HERE, ANNA, "annas password")
                .await
                .is_err()
        );
        assert!(
            accounts
                .sign_in_with_password(HERE, BOSS, "first password")
                .await
                .is_err()
        );
    });
}

#[test]
fn the_account_command_refuses_in_words() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("store");
    let (ok, _, said) = program(
        &path,
        "openid",
        &["account", "add", BOSS, "--name", "Boss"],
        "first password\n",
    );
    assert!(!ok);
    assert!(said.contains("keeps no passwords"), "{said}");
    let (ok, printed, said) = program(&path, "openid", &["account", "list"], "");
    assert!(ok, "{said}");
    assert_eq!(printed, "");
    for command in [
        &["account", "password", "nobody@office.test"][..],
        &["account", "role", "nobody@office.test", "member"],
        &["account", "off", "nobody@office.test"],
    ] {
        let (ok, _, said) = program(&path, "password", command, "a long password\n");
        assert!(!ok, "{command:?}");
        assert!(
            said.contains("No account has the address nobody@office.test."),
            "{command:?}: {said}"
        );
    }
    let (ok, _, said) = program(
        &path,
        "password",
        &["account", "add", BOSS, "--name", "Boss"],
        "short\n",
    );
    assert!(!ok);
    assert!(said.contains("at least 8 characters"), "{said}");
    let (ok, _, said) = program(
        &path,
        "password",
        &["account", "add", BOSS, "--name", "Boss"],
        "Password1\n",
    );
    assert!(!ok);
    assert!(said.contains("too easy to guess"), "{said}");
    // A new password made of the account's address, which the command has in hand.
    let made_up = "xavrelquintasz@office.test";
    let add = ["account", "add", made_up, "--name", "Xan"];
    let (ok, _, said) = program(&path, "password", &add, "first password\n");
    assert!(ok, "{said}");
    let (ok, _, said) = program(
        &path,
        "password",
        &["account", "password", made_up],
        "xavrelquintasz\n",
    );
    assert!(!ok);
    assert!(said.contains("too easy to guess"), "{said}");
}

#[tokio::test]
async fn the_account_command_is_refused_while_a_server_holds_the_file() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("store");
    let settings = Cli::try_parse_from(["spare-server", "--local-store", path.to_str().unwrap()])
        .unwrap()
        .settings;
    let server = Store::open(&settings).await.unwrap();
    let (ok, _, said) = program(&path, "password", &["account", "list"], "");
    assert!(!ok);
    assert!(said.contains("is open in another program"), "{said}");
    drop(server);
    let (ok, _, said) = program(&path, "password", &["account", "list"], "");
    assert!(ok, "{said}");
}

/// A server the test started, stopped when the test ends however it ends.
struct Running(std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
async fn the_program_serves_an_offices_own_sign_in() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("store");
    let (ok, printed, said) = program(
        &path,
        "password",
        &["account", "add", ANNA, "--name", "Anna"],
        &format!("{GOOD}\n"),
    );
    assert!(ok, "{printed}{said}");
    // A port the system has just found free.
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let bind = free.local_addr().unwrap().to_string();
    drop(free);
    let _server = Running(
        Command::new(env!("CARGO_BIN_EXE_spare-server"))
            .args(["--local-store", path.to_str().unwrap()])
            .args(["--pd", "no.such.host:1", "--sign-in", "password"])
            .args(["--bind", &bind, "serve"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let base = format!("http://{bind}");
    let browser = Browser::new();
    let mut started = false;
    for _ in 0..1200 {
        if let Ok(reply) = browser.http.get(format!("{base}/health")).send().await {
            started = reply.status().is_success();
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(started, "the server did not start");
    // The program's own server signs Anna in on its page, knowing the computer she is at.
    let form = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("address", ANNA)
        .append_pair("password", GOOD)
        .finish();
    let signed = browser
        .http
        .post(format!("{base}/auth/password"))
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(form)
        .send()
        .await
        .unwrap();
    assert_eq!(signed.status(), StatusCode::SEE_OTHER);
    let me = browser
        .http
        .get(format!("{base}/api/me"))
        .send()
        .await
        .unwrap();
    assert_eq!(me.status(), StatusCode::OK);
}
