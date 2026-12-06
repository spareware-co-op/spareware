//! Every report received, opened as an issue in the co-op's private tracker (piece A152, plan job
//! 13.9b), against a stand-in tracker on this computer that answers as the hosted one does: every
//! part reaches it, with the token and nowhere else; a tracker that is down or refuses keeps the
//! report and it is tried again; an answer lost is never a second issue; the issue's labels and
//! closing reach what the sender sees; and no answer to a page holds the token or the issue.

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

use axum::extract::{Path, Query, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use clap::Parser;
use construct_report::{Failure, Kind, Report, Screenshot, State as Stands, Topic, Tracked};
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use kit_sync::{Clock, SystemClock};
use serde_json::{Value, json};
use spare_server::report::tracker::{self, Tracker, TrackerSettings};
use spare_server::service::Service;
use spare_server::settings::Settings;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const TOKEN: &str = "token-of-the-server-only";
const REPOSITORY: &str = "co-op/reports";
const SITE: &str = "https://tracker.test";

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// An issue the stand-in holds.
#[derive(Clone)]
struct Held {
    number: u64,
    title: String,
    body: String,
    labels: Vec<String>,
    closed: bool,
    updated: u64,
    change_request: bool,
}

impl Held {
    fn listed(&self) -> Value {
        let mut issue = json!({
            "number": self.number,
            "html_url": format!("{SITE}/{REPOSITORY}/issues/{}", self.number),
            "title": self.title,
            "state": if self.closed { "closed" } else { "open" },
            "labels": self.labels.iter().map(|name| json!({ "name": name })).collect::<Vec<_>>(),
            "updated_at": at(self.updated),
        });
        if self.change_request {
            issue["pull_request"] = json!({});
        }
        issue
    }
}

/// A time of the stand-in's, as the tracker writes them.
fn at(tick: u64) -> String {
    format!("2030-01-01T00:{:02}:{:02}Z", tick / 60, tick % 60)
}

/// What the stand-in tracker holds and has been asked.
#[derive(Default)]
struct Tracking {
    issues: Vec<Held>,
    files: BTreeMap<String, String>,
    /// Every request's authorization, in order.
    tokens: Vec<String>,
    /// Every list's query, in order.
    queries: Vec<String>,
    /// Answer every request with this.
    refuse: Option<StatusCode>,
    /// Open the next issue asked for, but answer as if it failed.
    lose_next: bool,
    tick: u64,
}

type Stand = Arc<Mutex<Tracking>>;

fn seen(stand: &Stand, headers: &HeaderMap) -> Option<Response> {
    let mut held = stand.lock().unwrap();
    let token = headers
        .get("authorization")
        .map(|v| v.to_str().unwrap().to_owned());
    held.tokens.push(token.unwrap_or_default());
    held.refuse
        .map(|status| (status, "the stand-in refuses").into_response())
}

async fn open(
    State(stand): State<Stand>,
    headers: HeaderMap,
    Json(asked): Json<Value>,
) -> Response {
    if let Some(refused) = seen(&stand, &headers) {
        return refused;
    }
    let mut held = stand.lock().unwrap();
    held.tick += 1;
    let issue = Held {
        number: u64::try_from(held.issues.len()).unwrap() + 1,
        title: asked["title"].as_str().unwrap().to_owned(),
        body: asked["body"].as_str().unwrap().to_owned(),
        labels: asked["labels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap().to_owned())
            .collect(),
        closed: false,
        updated: held.tick,
        change_request: false,
    };
    held.issues.push(issue.clone());
    if held.lose_next {
        held.lose_next = false;
        return (StatusCode::BAD_GATEWAY, "the answer was lost").into_response();
    }
    (StatusCode::CREATED, Json(issue.listed())).into_response()
}

async fn list(
    State(stand): State<Stand>,
    headers: HeaderMap,
    RawQuery(raw): RawQuery,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Some(refused) = seen(&stand, &headers) {
        return refused;
    }
    let mut held = stand.lock().unwrap();
    held.queries.push(raw.unwrap_or_default());
    let mut issues: Vec<Held> = held
        .issues
        .iter()
        .filter(|issue| issue.labels.iter().any(|l| Some(l) == query.get("labels")))
        .filter(|issue| {
            query
                .get("since")
                .is_none_or(|since| at(issue.updated) >= *since)
        })
        .cloned()
        .collect();
    match (query["sort"].as_str(), query["direction"].as_str()) {
        ("created", "desc") => issues.sort_by_key(|issue| std::cmp::Reverse(issue.number)),
        ("updated", "asc") => issues.sort_by_key(|issue| (issue.updated, issue.number)),
        other => panic!("the server asked for issues by {other:?}"),
    }
    let per_page: usize = query["per_page"].parse().unwrap();
    let page: usize = query["page"].parse().unwrap();
    let listed: Vec<Value> = issues
        .iter()
        .skip((page - 1) * per_page)
        .take(per_page)
        .map(Held::listed)
        .collect();
    Json(listed).into_response()
}

async fn put_file(
    State(stand): State<Stand>,
    headers: HeaderMap,
    Path((owner, name, path)): Path<(String, String, String)>,
    Json(asked): Json<Value>,
) -> Response {
    if let Some(refused) = seen(&stand, &headers) {
        return refused;
    }
    let mut held = stand.lock().unwrap();
    if held.files.contains_key(&path) {
        let words = json!({ "message": "Invalid request. \"sha\" wasn't supplied." });
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(words)).into_response();
    }
    let content = asked["content"].as_str().unwrap().to_owned();
    held.files.insert(path.clone(), content);
    let address = format!("{SITE}/{owner}/{name}/blob/main/{path}");
    (
        StatusCode::CREATED,
        Json(json!({ "content": { "html_url": address } })),
    )
        .into_response()
}

async fn get_file(
    State(stand): State<Stand>,
    headers: HeaderMap,
    Path((owner, name, path)): Path<(String, String, String)>,
) -> Response {
    if let Some(refused) = seen(&stand, &headers) {
        return refused;
    }
    if stand.lock().unwrap().files.contains_key(&path) {
        let address = format!("{SITE}/{owner}/{name}/blob/main/{path}");
        Json(json!({ "html_url": address })).into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

/// The stand-in tracker, listening on this computer: its API's address and what it holds.
async fn stand_in() -> (String, Stand) {
    let stand = Stand::default();
    let router = Router::new()
        .route("/api/repos/{owner}/{name}/issues", post(open).get(list))
        .route(
            "/api/repos/{owner}/{name}/contents/{*path}",
            get(get_file).put(put_file),
        )
        .with_state(stand.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (format!("http://{address}/api/"), stand)
}

/// An address on this computer where nothing listens.
async fn nowhere() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{address}/api")
}

fn tracker_at(api: &str) -> Tracker {
    Tracker::new(api, REPOSITORY, TOKEN, Duration::from_secs(300)).unwrap()
}

fn service() -> Service<Memory, MemoryFiles> {
    support::build(
        &Memory::new(),
        &MemoryFiles::default(),
        construct_regen::geometry(),
    )
}

fn now() -> u64 {
    SystemClock.now_ms()
}

/// A problem whose words would mention someone and link somewhere, with a screenshot.
fn problem(shot: &[u8]) -> Report {
    Report {
        format: 1,
        kind: Kind::Problem,
        summary: "The door won't take a sill height".to_owned(),
        words: "@everyone see [this](https://example.com)".to_owned(),
        topic: None,
        failure: Some(Failure::refused(
            "element.param",
            "Sill height takes a length, such as 900 mm.",
        )),
        place: None,
        elements: Vec::new(),
        edits: Vec::new(),
        program: None,
        browser: Some("A browser".to_owned()),
        page_errors: Vec::new(),
        server_log: Vec::new(),
        screenshot: Some(Screenshot {
            media: "image/png".to_owned(),
            data: STANDARD.encode(shot),
        }),
    }
}

fn idea(summary: &str) -> Report {
    Report {
        kind: Kind::Feedback,
        topic: Some(Topic::Views),
        failure: None,
        screenshot: None,
        summary: summary.to_owned(),
        ..problem(b"")
    }
}

/// A PNG's first bytes, and some more.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really a picture";

/// Waits for `done`, for up to ten seconds.
async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..500 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{what} didn't happen");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_report_is_opened_with_every_part_and_the_token_goes_only_there() {
    let s = service();
    let anna = i("anna");
    let (api, stand) = stand_in().await;
    let tracker = tracker_at(&api);
    let sent = problem(PNG);
    let listed = s.reports.send(&anna, sent.clone()).await.unwrap();
    assert_eq!(listed.number, 1);
    assert_eq!(s.reports.waiting().await.unwrap().len(), 1);

    assert_eq!(s.reports.open_waiting(&tracker, now()).await.unwrap(), None);
    let kept = s.reports.get(1).await.unwrap().unwrap();
    {
        let held = stand.lock().unwrap();
        // The report as kept, and its screenshot as sent, beside the issue.
        let as_sent: Report = serde_json::from_slice(
            &STANDARD
                .decode(&held.files["reports/1/report.json"])
                .unwrap(),
        )
        .unwrap();
        assert_eq!(as_sent, kept.report);
        assert_eq!(as_sent.screenshot, None);
        assert_eq!(
            STANDARD
                .decode(&held.files["reports/1/screenshot.png"])
                .unwrap(),
            PNG
        );
        assert_eq!(held.files.len(), 2);
        // The issue: its title, its labels, the words as text only, and where its parts are.
        assert_eq!(held.issues.len(), 1);
        let issue = &held.issues[0];
        assert_eq!(issue.title, "Report 1: The door won't take a sill height");
        assert_eq!(issue.labels, ["report", "problem"]);
        let words = "```text\n@everyone see [this](https://example.com)\n```";
        assert!(issue.body.contains(words), "{}", issue.body);
        assert!(issue.body.ends_with(&format!(
            "\nAttached beside it:\n\
         - The report as sent: <{SITE}/{REPOSITORY}/blob/main/reports/1/report.json>\n\
         - The screenshot: <{SITE}/{REPOSITORY}/blob/main/reports/1/screenshot.png>\n"
        )));
        // Every request carried the server's token.
        assert_eq!(held.tokens, vec![format!("Bearer {TOKEN}"); 3]);
    }
    // The report names its issue, and waits no more.
    let address = format!("{SITE}/{REPOSITORY}/issues/1");
    assert_eq!(
        kept.tracked,
        Some(Tracked {
            number: 1,
            address: address.clone()
        })
    );
    assert_eq!(s.reports.waiting().await.unwrap().len(), 0);
    // A second pass opens nothing more.
    assert_eq!(s.reports.open_waiting(&tracker, now()).await.unwrap(), None);
    assert_eq!(stand.lock().unwrap().issues.len(), 1);

    // What the sender's page is answered holds neither the token nor the co-op's issue.
    let mine = serde_json::to_string(&s.reports.mine(&anna).await.unwrap()).unwrap();
    let one = s.reports.one(&anna, 1).await.unwrap();
    assert_eq!(one.tracked, None);
    let one = serde_json::to_string(&one).unwrap();
    for answer in [mine, one] {
        assert!(
            !answer.contains(TOKEN) && !answer.contains(SITE),
            "{answer}"
        );
    }
    assert!(!format!("{tracker:?}").contains(TOKEN));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_report_without_a_screenshot_attaches_itself_alone() {
    let s = service();
    let (api, stand) = stand_in().await;
    s.reports
        .send(&i("anna"), idea("Plans on tabs"))
        .await
        .unwrap();
    let jpeg = Report {
        screenshot: Some(Screenshot {
            media: "image/jpeg".to_owned(),
            data: STANDARD.encode(b"\xFF\xD8\xFFrest"),
        }),
        ..idea("A JPEG")
    };
    s.reports.send(&i("anna"), jpeg).await.unwrap();
    s.reports
        .open_waiting(&tracker_at(&api), now())
        .await
        .unwrap();
    let held = stand.lock().unwrap();
    let files: Vec<&str> = held.files.keys().map(String::as_str).collect();
    assert_eq!(
        files,
        [
            "reports/1/report.json",
            "reports/2/report.json",
            "reports/2/screenshot.jpg"
        ]
    );
    assert_eq!(held.issues[0].labels, ["report", "feedback"]);
    assert!(held.issues[0].body.ends_with(&format!(
        "\nAttached beside it:\n- The report as sent: <{SITE}/{REPOSITORY}/blob/main/reports/1/report.json>\n"
    )));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tracker_down_or_refusing_keeps_the_report_and_it_is_tried_again() {
    let s = service();
    let anna = i("anna");
    s.reports.send(&anna, problem(PNG)).await.unwrap();
    let t0 = now();

    // Down: kept, tried again after a minute.
    let down = tracker_at(&nowhere().await);
    assert_eq!(
        s.reports.open_waiting(&down, t0).await.unwrap(),
        Some(t0 + 60_000)
    );
    let row = &s.reports.waiting().await.unwrap()[0];
    assert_eq!(
        (row.number, row.tries, row.not_before_ms),
        (1, 1, t0 + 60_000)
    );
    assert!(
        row.last
            .as_ref()
            .unwrap()
            .starts_with("the tracker can't be reached")
    );
    // Not before its time.
    let (api, stand) = stand_in().await;
    let up = tracker_at(&api);
    assert_eq!(
        s.reports.open_waiting(&up, t0 + 59_999).await.unwrap(),
        Some(t0 + 60_000)
    );
    assert_eq!(stand.lock().unwrap().tokens.len(), 0);

    // Refusing: kept, and the wait doubles.
    stand.lock().unwrap().refuse = Some(StatusCode::SERVICE_UNAVAILABLE);
    let t1 = t0 + 60_000;
    assert_eq!(
        s.reports.open_waiting(&up, t1).await.unwrap(),
        Some(t1 + 120_000)
    );
    let row = &s.reports.waiting().await.unwrap()[0];
    assert_eq!(row.tries, 2);
    assert_eq!(
        row.last.as_deref(),
        Some("the tracker answered 503 Service Unavailable: the stand-in refuses")
    );
    assert_eq!(s.reports.get(1).await.unwrap().unwrap().tracked, None);

    // Taken at the next try.
    stand.lock().unwrap().refuse = None;
    assert_eq!(
        s.reports.open_waiting(&up, t1 + 120_000).await.unwrap(),
        None
    );
    assert_eq!(s.reports.waiting().await.unwrap().len(), 0);
    assert_eq!(
        s.reports
            .get(1)
            .await
            .unwrap()
            .unwrap()
            .tracked
            .unwrap()
            .number,
        1
    );
}

#[test]
fn the_wait_starts_at_a_minute_and_doubles_to_an_hour() {
    let tracker = tracker_at("https://tracker.test/api");
    let waits: Vec<u64> = [0, 1, 2, 3, 6, 7, 8, u32::MAX]
        .into_iter()
        .map(|tries| tracker.wait_after(tries))
        .collect();
    assert_eq!(
        waits,
        [
            60_000, 60_000, 120_000, 240_000, 1_920_000, 3_600_000, 3_600_000, 3_600_000
        ]
    );
    assert_eq!(
        (tracker::FIRST_WAIT_MS, tracker::LONGEST_WAIT_MS),
        (60_000, 3_600_000)
    );
    let quick = tracker.with_waits(Duration::from_millis(10), Duration::from_millis(25));
    assert_eq!([1, 2, 3].map(|tries| quick.wait_after(tries)), [10, 20, 25]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_issue_whose_answer_was_lost_is_found_and_not_opened_twice() {
    let s = service();
    s.reports.send(&i("anna"), problem(PNG)).await.unwrap();
    let (api, stand) = stand_in().await;
    let tracker = tracker_at(&api);
    stand.lock().unwrap().lose_next = true;
    let t0 = now();
    assert_eq!(
        s.reports.open_waiting(&tracker, t0).await.unwrap(),
        Some(t0 + 60_000)
    );
    let row = &s.reports.waiting().await.unwrap()[0];
    assert_eq!(row.asked_ms, Some(t0));
    // Meanwhile a change request whose title names the report is newer than the issue.
    {
        let mut held = stand.lock().unwrap();
        held.issues.push(Held {
            number: 2,
            title: "Report 1: a fix".to_owned(),
            body: String::new(),
            labels: vec!["report".to_owned()],
            closed: false,
            updated: 99,
            change_request: true,
        });
    }
    assert_eq!(
        s.reports.open_waiting(&tracker, t0 + 60_000).await.unwrap(),
        None
    );
    assert_eq!(
        s.reports
            .get(1)
            .await
            .unwrap()
            .unwrap()
            .tracked
            .unwrap()
            .number,
        1
    );
    let held = stand.lock().unwrap();
    assert_eq!(held.issues.len(), 2);
    // The newest report issues were read, not opened again.
    assert_eq!(
        held.queries,
        ["labels=report&state=all&per_page=100&sort=created&direction=desc&page=1"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_issues_labels_and_closing_reach_what_the_sender_sees() {
    let s = service();
    let anna = i("anna");
    s.reports.send(&anna, problem(PNG)).await.unwrap();
    s.reports.send(&anna, idea("Plans on tabs")).await.unwrap();
    let (api, stand) = stand_in().await;
    let tracker = tracker_at(&api);
    s.reports.open_waiting(&tracker, now()).await.unwrap();
    let (reports, who) = (&s.reports, &anna);
    let shown = |number: u64| async move { reports.one(who, number).await.unwrap().state };
    let label = |number: usize, labels: &[&str], closed: bool| {
        let mut held = stand.lock().unwrap();
        held.tick += 1;
        let tick = held.tick;
        let issue = &mut held.issues[number - 1];
        issue.labels = labels.iter().map(|&l| l.to_owned()).collect();
        issue.closed = closed;
        issue.updated = tick;
    };

    // Its first pass reads every report issue, and nothing has changed.
    let t0 = 1_700_000_600_000;
    assert_eq!(s.reports.follow_tracker(&tracker, t0).await.unwrap(), 0);
    label(1, &["report", "problem", "reproduced"], false);
    label(2, &["report", "feedback"], true);
    assert_eq!(
        s.reports
            .follow_tracker(&tracker, t0 + 1_000)
            .await
            .unwrap(),
        2
    );
    assert_eq!(shown(1).await, Stands::Reproduced);
    assert_eq!(shown(2).await, Stands::Closed);
    label(1, &["report", "Fixed in 1.4.2"], true);
    // An issue the server didn't open, and a change request, change nothing.
    {
        let mut held = stand.lock().unwrap();
        for (number, change_request) in [(3, false), (4, true)] {
            held.issues.push(Held {
                number,
                title: "Report 2".to_owned(),
                body: String::new(),
                labels: vec!["report".to_owned(), "fixed in 9".to_owned()],
                closed: false,
                updated: 50,
                change_request,
            });
        }
    }
    assert_eq!(
        s.reports
            .follow_tracker(&tracker, t0 + 2_000)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        shown(1).await,
        Stands::Fixed {
            version: "1.4.2".to_owned()
        }
    );
    assert_eq!(shown(2).await, Stands::Closed);
    assert_eq!(
        s.reports.mine(&anna).await.unwrap()[0].shown,
        "Fixed in version 1.4.2"
    );
    // Each pass after the first reads from ten minutes before the last.
    let queries = stand.lock().unwrap().queries.clone();
    assert_eq!(
        queries,
        [
            "labels=report&state=all&per_page=100&sort=updated&direction=asc&page=1",
            "labels=report&state=all&per_page=100&sort=updated&direction=asc&page=1&since=2023-11-14T22%3A13%3A20Z",
            "labels=report&state=all&per_page=100&sort=updated&direction=asc&page=1&since=2023-11-14T22%3A13%3A21Z",
        ]
    );
    // A tracker that refuses leaves the last pass's time as it was.
    stand.lock().unwrap().refuse = Some(StatusCode::FORBIDDEN);
    let refused = s.reports.follow_tracker(&tracker, t0 + 3_000).await;
    assert_eq!(
        refused,
        Err("the tracker answered 403 Forbidden: the stand-in refuses".to_owned())
    );
    stand.lock().unwrap().refuse = None;
    s.reports
        .follow_tracker(&tracker, t0 + 4_000)
        .await
        .unwrap();
    let queries = stand.lock().unwrap().queries.clone();
    assert!(
        queries
            .last()
            .unwrap()
            .ends_with("since=2023-11-14T22%3A13%3A22Z")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pass_reads_every_page() {
    let s = service();
    let anna = i("anna");
    let (api, stand) = stand_in().await;
    let tracker = tracker_at(&api);
    for n in 0..101 {
        s.reports
            .send(&anna, idea(&format!("Idea {n}")))
            .await
            .unwrap();
    }
    s.reports.open_waiting(&tracker, now()).await.unwrap();
    {
        let mut held = stand.lock().unwrap();
        // The last issue opened is the last read.
        held.issues[100].closed = true;
        held.issues[100].updated = 1_000;
    }
    assert_eq!(s.reports.follow_tracker(&tracker, now()).await.unwrap(), 1);
    assert_eq!(
        s.reports.one(&anna, 101).await.unwrap().state,
        Stands::Closed
    );
    let pages: Vec<String> = stand.lock().unwrap().queries.clone();
    assert!(pages[0].ends_with("&page=1") && pages[1].ends_with("&page=2"));
    assert_eq!(pages.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_task_opens_a_report_as_it_arrives_and_again_when_its_time_comes() {
    let s = service();
    let anna = i("anna");
    let (api, stand) = stand_in().await;
    let tracker = tracker_at(&api).with_waits(Duration::from_millis(200), Duration::from_secs(1));
    let task = tracker::run(&s.reports, &tracker);
    let check = async {
        // At its start it reads the tracker back once, and then waits.
        until("the first pass", || {
            stand.lock().unwrap().queries.len() == 1
        })
        .await;
        s.reports.send(&anna, idea("One")).await.unwrap();
        until("the first issue", || {
            stand.lock().unwrap().issues.len() == 1
        })
        .await;
        // Refused, the next is opened when its wait is over, with nothing else arriving.
        stand.lock().unwrap().refuse = Some(StatusCode::SERVICE_UNAVAILABLE);
        s.reports.send(&anna, idea("Two")).await.unwrap();
        until("a refusal", || stand.lock().unwrap().tokens.len() >= 6).await;
        stand.lock().unwrap().refuse = None;
        until("the second issue", || {
            stand.lock().unwrap().issues.len() == 2
        })
        .await;
        assert_eq!(stand.lock().unwrap().queries.len(), 1);
    };
    tokio::select! {
        () = task => panic!("the task ends only with the server"),
        () = check => {}
    }
}

/// The settings as the server reads them.
#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    settings: Settings,
}

fn tracker_settings(args: &[&str]) -> Result<TrackerSettings, String> {
    Cli::try_parse_from(std::iter::once("spare-server").chain(args.iter().copied()))
        .map(|cli| cli.settings.tracker)
        .map_err(|e| e.to_string())
}

#[test]
fn a_tracker_is_named_whole_or_not_at_all() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("token");
    std::fs::write(&file, format!("{TOKEN}\n")).unwrap();
    let file = file.to_str().unwrap();
    let none = tracker_settings(&[]).unwrap();
    assert_eq!(none.tracker_every_s, 300);
    assert!(Tracker::from_settings(&none).unwrap().is_none());
    let whole = [
        "--tracker-api",
        "https://tracker.test/api",
        "--tracker-repository",
        "co-op/reports",
        "--tracker-token-file",
        file,
    ];
    let tracker = Tracker::from_settings(&tracker_settings(&whole).unwrap()).unwrap();
    assert!(tracker.is_some());
    let part = "The tracker needs all three of its address, its repository and its token file, \
                or none of them.";
    for (from, to) in [(0, 2), (2, 4), (4, 6), (0, 4), (2, 6)] {
        let settings = tracker_settings(&whole[from..to]).unwrap();
        assert_eq!(Tracker::from_settings(&settings).unwrap_err(), part);
    }
    let missing = folder.path().join("none");
    let mut unread = tracker_settings(&whole).unwrap();
    unread.tracker_token_file = Some(missing.clone());
    let why = Tracker::from_settings(&unread).unwrap_err();
    assert!(why.starts_with(&format!(
        "The tracker's token file {} can't be read: ",
        missing.display()
    )));
    let mut every = whole.to_vec();
    every.extend(["--tracker-every-s", "0"]);
    assert!(tracker_settings(&every).is_err());
}

#[test]
fn a_tracker_is_reached_safely_or_refused_in_words() {
    let every = Duration::from_secs(300);
    let refused = |api: &str, repository: &str, token: &str| {
        Tracker::new(api, repository, token, every).unwrap_err()
    };
    for api in [
        "https://tracker.test/api",
        "http://127.0.0.1:9/api",
        "http://localhost:9",
        "http://[::1]:9/",
    ] {
        assert!(Tracker::new(api, "o/n", "t", every).is_ok(), "{api}");
    }
    let unsafe_address =
        "The tracker's address must start https:// (http:// only to this computer).";
    for api in [
        "http://tracker.test/api",
        "ftp://127.0.0.1/",
        "data:text/plain,x",
    ] {
        assert_eq!(refused(api, "o/n", "t"), unsafe_address, "{api}");
    }
    assert!(
        refused("tracker", "o/n", "t").starts_with("The tracker's address isn't a web address")
    );
    let owner_name = "The tracker's repository is written owner/name.";
    for repository in ["o", "o/n/x", "o/", "/n", "o/..", "./n", "o/n n", "o/\u{f1}"] {
        assert_eq!(
            refused("https://t.test", repository, "t"),
            owner_name,
            "{repository}"
        );
    }
    for repository in ["co-op/reports", "A.b_c/D-1"] {
        assert!(Tracker::new("https://t.test", repository, "t", every).is_ok());
    }
    assert_eq!(
        refused("https://t.test", "o/n", " \n"),
        "The tracker's token is empty."
    );
    assert_eq!(
        refused("https://t.test", "o/n", "a\nb"),
        "The tracker's token isn't one line of plain text."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tracker_under_a_path_is_asked_under_it() {
    // The address may end with or without its slash.
    let s = service();
    s.reports
        .send(&i("anna"), idea("Plans on tabs"))
        .await
        .unwrap();
    let (api, stand) = stand_in().await;
    let without = api.trim_end_matches('/');
    s.reports
        .open_waiting(&tracker_at(without), now())
        .await
        .unwrap();
    assert_eq!(stand.lock().unwrap().issues.len(), 1);
}

/// A tracker's debug text names where it opens issues and how often it reads them back, and never
/// the token: a token in a log line is a leak.
#[test]
fn a_trackers_debug_text_shows_where_and_how_often_and_never_the_token() {
    let said = format!("{:?}", tracker_at("https://tracker.example/api"));
    assert!(said.starts_with("Tracker {"), "{said}");
    assert!(said.contains("tracker.example/api"), "{said}");
    assert!(said.contains("300s"), "{said}");
    assert!(!said.contains(TOKEN), "{said}");
}
