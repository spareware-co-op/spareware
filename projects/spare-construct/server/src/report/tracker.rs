//! Every report received, opened at once as an issue in the co-op's private tracker, and the
//! tracker's labels and closing read back as what the sender sees (piece A152, plan job 13.9b,
//! note A152-report-button.md).
//!
//! A report is kept first, always: [`Reports::send`](super::Reports::send) writes it and, in the
//! same transaction, a waiting row `rpt/waiting/<number>`. The tracker's task ([`run`]) is woken
//! by each report that arrives. For each waiting row whose time has come it attaches the report as
//! sent (`reports/<number>/report.json` in the tracker's repository) and its screenshot beside it,
//! then opens the issue ([`construct_report::tracker_issue`]) with their addresses, records the
//! issue on the report and the report under the issue (`rpt/issue/<issue>`), and drops the row. A
//! tracker that is down or refuses leaves the row, with the words it gave, and the row is tried
//! again after a wait that starts at a minute and doubles to an hour: nothing a person sent is
//! lost. An issue asked for whose answer never came is looked for, by its title, before it is
//! asked for again, so a lost answer never opens two.
//!
//! Every few minutes the task reads back the report issues changed since its last pass (and, at
//! its first, all of them), and each one's labels and whether it is closed become its report's
//! state ([`Stored::follow`]). The token is the server's own, read from the file the operator
//! names; it goes only to the tracker's address, never in a redirect, a log line or an answer to a
//! page.
//!
//! The tracker speaks the usual hosted-repository web API: `POST /repos/<owner>/<name>/issues`,
//! `GET` the same with `labels`, `state`, `since`, `sort`, `direction`, `per_page` and `page`, and
//! `PUT /repos/<owner>/<name>/contents/<path>` with the file as base64 (answered 422 when the file
//! is there already, which is then read for its address).

use super::{ROOT, Reports, TRIES, padded, report_key, shot_key};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use clap::Args;
use construct_report::{REPORT_LABEL, Screenshot, Stored, Tracked, labels, titled, tracker_issue};
use kit_store::{Key, Kv, StoreError, Txn, read_row, scan_rows, table, table_prefix, to_row};
use reqwest::header::{AUTHORIZATION, HeaderValue};
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;
use url::Url;

/// How long a report waits after its first failed try.
pub const FIRST_WAIT_MS: u64 = 60 * 1000;
/// The longest a report waits between tries.
pub const LONGEST_WAIT_MS: u64 = 60 * 60 * 1000;
/// How far before its last pass a pass reads the tracker back, for the two clocks' difference.
const MARGIN_MS: u64 = 10 * 60 * 1000;
/// Issues read in one page.
const PER_PAGE: usize = 100;
/// The most pages one pass reads: ten thousand issues.
const MOST_PAGES: usize = 100;
/// The longest one request to the tracker may take.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// The most of the tracker's own words a failure keeps.
const MOST_WORDS: usize = 300;

/// The tracker's settings: all three named, or none. With none, reports are kept and wait, and a
/// tracker named later opens them all.
#[derive(Args, Clone, Debug)]
pub struct TrackerSettings {
    /// The address of the co-op's issue tracker's web API, `https://` (or `http://` on this
    /// computer only).
    #[arg(long, env = "STACK_TRACKER_API")]
    pub tracker_api: Option<String>,
    /// The tracker's private repository the issues go in: `owner/name`.
    #[arg(long, env = "STACK_TRACKER_REPOSITORY")]
    pub tracker_repository: Option<String>,
    /// A file holding the server's own token for that repository, allowed to write its issues
    /// and its contents. Only this server reads it; it is never shown to a page.
    #[arg(long, env = "STACK_TRACKER_TOKEN_FILE")]
    pub tracker_token_file: Option<PathBuf>,
    /// How often the tracker's issues are read back for their labels and closing, in seconds:
    /// from 1 to 86400.
    #[arg(
        long,
        env = "STACK_TRACKER_EVERY_S",
        default_value_t = 300,
        value_parser = clap::value_parser!(u64).range(1..=86_400)
    )]
    pub tracker_every_s: u64,
}

/// A report still to be opened in the tracker: `rpt/waiting/<number>`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Waiting {
    /// The report's number.
    pub number: u64,
    /// How many tries have failed.
    pub tries: u32,
    /// Not tried again before this time, in milliseconds since 1970 by the server's clock.
    pub not_before_ms: u64,
    /// Why the last try failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
    /// When its issue was last asked for, so that a try after a lost answer looks for it first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked_ms: Option<u64>,
}

impl Waiting {
    /// Report `number`, just kept: due at once.
    #[must_use]
    pub fn new(number: u64) -> Self {
        Self {
            number,
            tries: 0,
            not_before_ms: 0,
            last: None,
            asked_ms: None,
        }
    }
}

pub(super) fn waiting_key(number: u64) -> Key {
    table(ROOT, "waiting", &[&padded(number)])
}

fn issue_key(issue: u64) -> Key {
    table(ROOT, "issue", &[&padded(issue)])
}

fn passed_key() -> Key {
    table(ROOT, "tracker", &[])
}

/// A time as the tracker reads it, to the second, in UTC: `2026-12-06T01:02:03Z`.
fn utc(ms: u64) -> Option<String> {
    let seconds = i64::try_from(Duration::from_millis(ms).as_secs()).ok()?;
    let at = time::OffsetDateTime::from_unix_timestamp(seconds).ok()?;
    Some(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    ))
}

/// At most [`MOST_WORDS`] characters of `text`, on one line.
fn short(text: &str) -> String {
    let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(MOST_WORDS).collect()
}

/// A failure of one try: the store's, which stops the pass, or the tracker's, which the report's
/// row keeps.
enum Fault {
    Store(StoreError),
    Tracker(String),
}

impl From<StoreError> for Fault {
    fn from(error: StoreError) -> Self {
        Fault::Store(error)
    }
}

/// An issue as the tracker lists it.
#[derive(Deserialize)]
struct Listed {
    number: u64,
    html_url: String,
    title: String,
    state: String,
    #[serde(default)]
    labels: Vec<Label>,
    /// Present on a change request, which the issue list also holds.
    #[serde(default)]
    pull_request: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Label {
    name: String,
}

/// A file in the repository, as the tracker answers a read of it.
#[derive(Deserialize)]
struct File {
    html_url: String,
}

/// The tracker's answer to a file put.
#[derive(Deserialize)]
struct Put {
    content: File,
}

/// The co-op's private issue tracker, as the server reaches it.
pub struct Tracker {
    http: reqwest::Client,
    issues: Url,
    contents: Url,
    token: HeaderValue,
    every: Duration,
    first_wait_ms: u64,
    longest_wait_ms: u64,
}

impl std::fmt::Debug for Tracker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tracker")
            .field("issues", &self.issues.as_str())
            .field("every", &self.every)
            .finish_non_exhaustive()
    }
}

/// Whether `part` is a repository's owner or name: letters, digits, `.`, `-` and `_`.
fn plain_part(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// `base` with `parts` added to its path.
fn under(base: &Url, parts: &[&str]) -> Result<Url, String> {
    let mut url = base.clone();
    url.path_segments_mut()
        .map_err(|()| "The tracker's address can't hold a path.".to_owned())?
        .pop_if_empty()
        .extend(parts);
    Ok(url)
}

impl Tracker {
    /// The tracker at `api`, holding issues in `repository` (`owner/name`), reached with `token`,
    /// read back every `every`.
    ///
    /// # Errors
    ///
    /// Why not, in words: an address that isn't `https://` (or `http://` to this computer), a
    /// repository that isn't `owner/name`, or an empty token.
    pub fn new(api: &str, repository: &str, token: &str, every: Duration) -> Result<Self, String> {
        let api = Url::parse(api.trim())
            .map_err(|e| format!("The tracker's address isn't a web address: {e}."))?;
        let here = api.host().is_some_and(|host| match host {
            url::Host::Domain(name) => name == "localhost",
            url::Host::Ipv4(ip) => ip.is_loopback(),
            url::Host::Ipv6(ip) => ip.is_loopback(),
        });
        let safe = api.scheme() == "https" || (api.scheme() == "http" && here);
        if !safe {
            return Err(
                "The tracker's address must start https:// (http:// only to this computer)."
                    .to_owned(),
            );
        }
        let parts: Vec<&str> = repository.trim().split('/').collect();
        let &[owner, name] = parts.as_slice() else {
            return Err("The tracker's repository is written owner/name.".to_owned());
        };
        if !plain_part(owner) || !plain_part(name) {
            return Err("The tracker's repository is written owner/name.".to_owned());
        }
        let token = token.trim();
        if token.is_empty() {
            return Err("The tracker's token is empty.".to_owned());
        }
        let mut token = HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| "The tracker's token isn't one line of plain text.".to_owned())?;
        token.set_sensitive(true);
        let http = reqwest::Client::builder()
            .user_agent(format!("spare-server/{}", super::version()))
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| format!("The tracker's client can't be made: {e}."))?;
        Ok(Self {
            http,
            issues: under(&api, &["repos", owner, name, "issues"])?,
            contents: under(&api, &["repos", owner, name, "contents"])?,
            token,
            every,
            first_wait_ms: FIRST_WAIT_MS,
            longest_wait_ms: LONGEST_WAIT_MS,
        })
    }

    /// This tracker with a report waiting `first` after its first failed try, doubling, at most
    /// `longest`, in place of [`FIRST_WAIT_MS`] and [`LONGEST_WAIT_MS`]: for tests, which can't wait
    /// a minute.
    #[must_use]
    pub fn with_waits(self, first: Duration, longest: Duration) -> Self {
        let ms = |wait: Duration| u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
        Self {
            first_wait_ms: ms(first),
            longest_wait_ms: ms(longest),
            ..self
        }
    }

    /// How long a report waits after its `tries`-th failed try: the first wait, doubling, at most
    /// the longest.
    #[must_use]
    pub fn wait_after(&self, tries: u32) -> u64 {
        let doublings = tries.saturating_sub(1).min(32);
        self.first_wait_ms
            .saturating_mul(2_u64.saturating_pow(doublings))
            .min(self.longest_wait_ms)
    }

    /// The tracker the settings name: none when none of the three is named.
    ///
    /// # Errors
    ///
    /// Why not, in words: one or two of the three named and not all, a token file that can't be
    /// read, or what [`Tracker::new`] refuses.
    pub fn from_settings(settings: &TrackerSettings) -> Result<Option<Self>, String> {
        let TrackerSettings {
            tracker_api,
            tracker_repository,
            tracker_token_file,
            tracker_every_s,
        } = settings;
        let (api, repository, file) = match (tracker_api, tracker_repository, tracker_token_file) {
            (None, None, None) => return Ok(None),
            (Some(api), Some(repository), Some(file)) => (api, repository, file),
            _ => {
                return Err(
                    "The tracker needs all three of its address, its repository and \
                            its token file, or none of them."
                        .to_owned(),
                );
            }
        };
        let token = std::fs::read_to_string(file).map_err(|e| {
            format!(
                "The tracker's token file {} can't be read: {e}.",
                file.display()
            )
        })?;
        let every = Duration::from_secs(*tracker_every_s);
        Self::new(api, repository, &token, every).map(Some)
    }

    /// Sends a request, with the token, and reads the answer as `T` when the tracker took it.
    async fn ask<T: DeserializeOwned>(
        &self,
        method: Method,
        url: Url,
        body: Option<&serde_json::Value>,
    ) -> Result<Answer<T>, String> {
        let mut request = self
            .http
            .request(method, url)
            .header(AUTHORIZATION, self.token.clone());
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request
            .send()
            .await
            .map_err(|e| format!("the tracker can't be reached: {e}"))?;
        let status = response.status();
        if !status.is_success() {
            let words = response.text().await.unwrap_or_default();
            return Ok(Answer::Refused(Refused(status, short(&words))));
        }
        response
            .json::<T>()
            .await
            .map(Answer::Took)
            .map_err(|e| format!("the tracker's answer isn't readable: {e}"))
    }

    /// Puts `content` at `reports/<number>/<name>` in the repository, or finds it there from an
    /// earlier try: its address.
    async fn attach(&self, number: u64, name: &str, content: String) -> Result<String, String> {
        let at = under(&self.contents, &["reports", &number.to_string(), name])?;
        let body = json!({ "message": format!("Report {number}: {name}"), "content": content });
        match self
            .ask::<Put>(Method::PUT, at.clone(), Some(&body))
            .await?
        {
            Answer::Took(put) => Ok(put.content.html_url),
            Answer::Refused(Refused(StatusCode::UNPROCESSABLE_ENTITY, _)) => {
                match self.ask::<File>(Method::GET, at, None).await? {
                    Answer::Took(file) => Ok(file.html_url),
                    Answer::Refused(refused) => Err(refused.words()),
                }
            }
            Answer::Refused(refused) => Err(refused.words()),
        }
    }

    /// Opens `stored` as an issue, with the addresses of its parts.
    async fn open(&self, stored: &Stored, parts: &[(&str, String)]) -> Result<Tracked, String> {
        let mut issue = tracker_issue(stored);
        if !parts.is_empty() {
            issue.body.push_str("\nAttached beside it:\n");
            for (what, at) in parts {
                // Writing to a String can't fail.
                let _ = writeln!(issue.body, "- {what}: <{at}>");
            }
        }
        let body = json!({ "title": issue.title, "body": issue.body, "labels": labels(stored) });
        match self
            .ask::<Listed>(Method::POST, self.issues.clone(), Some(&body))
            .await?
        {
            Answer::Took(opened) => Ok(Tracked {
                number: opened.number,
                address: opened.html_url,
            }),
            Answer::Refused(refused) => Err(refused.words()),
        }
    }

    /// One page of the report issues, by `query`.
    async fn page(&self, query: &[(&str, &str)]) -> Result<Vec<Listed>, String> {
        let mut url = self.issues.clone();
        url.query_pairs_mut()
            .append_pair("labels", REPORT_LABEL)
            .append_pair("state", "all")
            .append_pair("per_page", &PER_PAGE.to_string())
            .extend_pairs(query);
        match self.ask::<Vec<Listed>>(Method::GET, url, None).await? {
            Answer::Took(issues) => Ok(issues
                .into_iter()
                .filter(|issue| issue.pull_request.is_none())
                .collect()),
            Answer::Refused(refused) => Err(refused.words()),
        }
    }

    /// The issue opened for report `number` whose answer was lost, if it was opened: among the
    /// newest report issues, the one its title names.
    async fn find(&self, number: u64) -> Result<Option<Tracked>, String> {
        let newest = self
            .page(&[("sort", "created"), ("direction", "desc"), ("page", "1")])
            .await?;
        Ok(newest
            .into_iter()
            .find(|issue| titled(&issue.title) == Some(number))
            .map(|issue| Tracked {
                number: issue.number,
                address: issue.html_url,
            }))
    }
}

/// How the tracker answered a request.
enum Answer<T> {
    /// It took it, and answered this.
    Took(T),
    /// It refused.
    Refused(Refused),
}

/// A request the tracker refused: its status and its words.
struct Refused(StatusCode, String);

impl Refused {
    fn words(&self) -> String {
        format!("the tracker answered {}: {}", self.0, self.1)
    }
}

impl<K: Kv> Reports<K> {
    /// Opens every report still waiting whose time has come, at `now_ms`: each one opened is
    /// dropped from the waiting rows; each the tracker refuses, or could not be reached for, keeps
    /// its row, with the words and the time of its next try. When the next waiting one is due, if
    /// any is left.
    ///
    /// # Errors
    ///
    /// A [`StoreError`] when the store fails; the rows still waiting are tried again.
    pub async fn open_waiting(
        &self,
        tracker: &Tracker,
        now_ms: u64,
    ) -> Result<Option<u64>, StoreError> {
        let rows = self.waiting().await?;
        let mut next: Option<u64> = None;
        for mut row in rows {
            if row.not_before_ms > now_ms {
                next = Some(next.map_or(row.not_before_ms, |n| n.min(row.not_before_ms)));
                continue;
            }
            match self.open_one(tracker, &mut row, now_ms).await {
                Ok(()) => {}
                Err(Fault::Store(e)) => return Err(e),
                Err(Fault::Tracker(words)) => {
                    row.tries = row.tries.saturating_add(1);
                    row.not_before_ms = now_ms.saturating_add(tracker.wait_after(row.tries));
                    tracing::warn!(
                        number = row.number,
                        tries = row.tries,
                        "a report wasn't opened in the tracker: {words}"
                    );
                    row.last = Some(words);
                    self.put_waiting(&row).await?;
                    next = Some(next.map_or(row.not_before_ms, |n| n.min(row.not_before_ms)));
                }
            }
        }
        Ok(next)
    }

    /// The reports still waiting to be opened in the tracker, by number.
    ///
    /// # Errors
    ///
    /// A [`StoreError`] when the store fails.
    pub async fn waiting(&self) -> Result<Vec<Waiting>, StoreError> {
        let mut snapshot = self.kv.snapshot().await?;
        scan_rows(&mut snapshot, &table_prefix(ROOT, "waiting", &[])).await
    }

    async fn put_waiting(&self, row: &Waiting) -> Result<(), StoreError> {
        let mut txn = self.kv.begin().await?;
        txn.put(waiting_key(row.number), to_row(row)?).await?;
        txn.commit().await
    }

    /// One try at opening `row`'s report: its parts attached, then its issue, unless an earlier
    /// try opened it and its answer was lost.
    async fn open_one(
        &self,
        tracker: &Tracker,
        row: &mut Waiting,
        now_ms: u64,
    ) -> Result<(), Fault> {
        let stored = self.get(row.number).await?;
        let Some(stored) = stored.filter(|stored| stored.tracked.is_none()) else {
            // Opened already, or not there: nothing waits.
            let mut txn = self.kv.begin().await?;
            txn.delete(waiting_key(row.number)).await?;
            txn.commit().await?;
            return Ok(());
        };
        let parts = self.attach_parts(tracker, &stored).await?;
        let found = match row.asked_ms {
            Some(_) => tracker.find(row.number).await.map_err(Fault::Tracker)?,
            None => None,
        };
        let issue = if let Some(issue) = found {
            issue
        } else {
            row.asked_ms = Some(now_ms);
            self.put_waiting(row).await?;
            tracker
                .open(&stored, &parts)
                .await
                .map_err(Fault::Tracker)?
        };
        self.opened(row.number, &issue).await?;
        tracing::info!(
            number = row.number,
            issue = issue.number,
            "a report was opened in the tracker"
        );
        Ok(())
    }

    /// The report as sent and its screenshot, attached in the tracker's repository: what each is
    /// and its address.
    async fn attach_parts(
        &self,
        tracker: &Tracker,
        stored: &Stored,
    ) -> Result<Vec<(&'static str, String)>, Fault> {
        let number = stored.number;
        let sent = serde_json::to_vec_pretty(&stored.report)
            .map_err(|e| Fault::Store(StoreError::Damaged(e.to_string())))?;
        let at = tracker
            .attach(number, "report.json", STANDARD.encode(sent))
            .await
            .map_err(Fault::Tracker)?;
        let mut parts = vec![("The report as sent", at)];
        if stored.screenshot {
            let mut snapshot = self.kv.snapshot().await?;
            let shot: Option<Screenshot> = read_row(&mut snapshot, &shot_key(number)).await?;
            if let Some(shot) = shot {
                let name = if shot.media == "image/png" {
                    "screenshot.png"
                } else {
                    "screenshot.jpg"
                };
                let at = tracker
                    .attach(number, name, shot.data)
                    .await
                    .map_err(Fault::Tracker)?;
                parts.push(("The screenshot", at));
            }
        }
        Ok(parts)
    }

    /// Report `number` was opened as `tracked`: the report names it, it names the report, and the
    /// report waits no more, in one transaction.
    async fn opened(&self, number: u64, tracked: &Tracked) -> Result<(), StoreError> {
        for _ in 0..TRIES {
            let mut txn = self.kv.begin().await?;
            let stored: Option<Stored> = read_row(&mut txn, &report_key(number)).await?;
            if let Some(mut stored) = stored {
                stored.tracked = Some(tracked.clone());
                txn.put(report_key(number), to_row(&stored)?).await?;
            }
            txn.put(issue_key(tracked.number), to_row(&number)?).await?;
            txn.delete(waiting_key(number)).await?;
            match txn.commit().await {
                Ok(()) => return Ok(()),
                // The report changed meanwhile (a replay, an operator's mark): read it again.
                Err(StoreError::Conflict) => {}
                Err(e) => return Err(e),
            }
        }
        Err(StoreError::Unavailable(
            "a report kept changing while its issue was recorded".to_owned(),
        ))
    }

    /// Reads back the report issues changed since the last pass (at the first, all of them), at
    /// `now_ms`, and makes each one's labels and closing its report's state. How many reports
    /// changed.
    ///
    /// # Errors
    ///
    /// Why not, in words: the tracker's refusal, or the store's failure. The next pass reads
    /// from the same time again.
    pub async fn follow_tracker(&self, tracker: &Tracker, now_ms: u64) -> Result<usize, String> {
        let passed: Option<u64> = {
            let mut snapshot = self.kv.snapshot().await.map_err(|e| e.to_string())?;
            read_row(&mut snapshot, &passed_key())
                .await
                .map_err(|e| e.to_string())?
        };
        let since = passed.and_then(|ms| utc(ms.saturating_sub(MARGIN_MS)));
        let mut changed = 0_usize;
        for page in 1..=MOST_PAGES {
            let page = page.to_string();
            let mut query = vec![
                ("sort", "updated"),
                ("direction", "asc"),
                ("page", page.as_str()),
            ];
            if let Some(since) = &since {
                query.push(("since", since.as_str()));
            }
            let issues = tracker.page(&query).await?;
            let full = issues.len() >= PER_PAGE;
            for issue in issues {
                if self.follow_issue(&issue).await.map_err(|e| e.to_string())? {
                    changed = changed.saturating_add(1);
                }
            }
            if !full {
                break;
            }
        }
        let mut txn = self.kv.begin().await.map_err(|e| e.to_string())?;
        let row = to_row(&now_ms).map_err(|e| e.to_string())?;
        txn.put(passed_key(), row)
            .await
            .map_err(|e| e.to_string())?;
        txn.commit().await.map_err(|e| e.to_string())?;
        Ok(changed)
    }

    /// The report `issue` was opened for takes its labels and closing: whether its state changed.
    async fn follow_issue(&self, issue: &Listed) -> Result<bool, StoreError> {
        let number: Option<u64> = {
            let mut snapshot = self.kv.snapshot().await?;
            read_row(&mut snapshot, &issue_key(issue.number)).await?
        };
        let Some(number) = number else {
            return Ok(false);
        };
        let names: Vec<String> = issue.labels.iter().map(|l| l.name.clone()).collect();
        let closed = issue.state == "closed";
        for _ in 0..TRIES {
            let mut txn = self.kv.begin().await?;
            let stored: Option<Stored> = read_row(&mut txn, &report_key(number)).await?;
            let Some(mut stored) = stored else {
                return Ok(false);
            };
            if !stored.follow(&names, closed) {
                txn.rollback().await?;
                return Ok(false);
            }
            txn.put(report_key(number), to_row(&stored)?).await?;
            match txn.commit().await {
                Ok(()) => {
                    tracing::info!(number, state = %stored.state.words(), "a report follows its issue");
                    return Ok(true);
                }
                Err(StoreError::Conflict) => {}
                Err(e) => return Err(e),
            }
        }
        Err(StoreError::Unavailable(
            "a report kept changing while it followed its issue".to_owned(),
        ))
    }
}

/// `after` from now, or as far as the clock reaches.
fn later(after: Duration) -> tokio::time::Instant {
    let now = tokio::time::Instant::now();
    now.checked_add(after).unwrap_or(now)
}

/// The tracker's task, for as long as the server runs: opens each report as it arrives, tries
/// the waiting ones again when their time comes, and reads the tracker back every so often.
pub async fn run<K: Kv>(reports: &Reports<K>, tracker: &Tracker) {
    let mut follow_at = tokio::time::Instant::now();
    loop {
        let now_ms = reports.clock.now_ms();
        let due = match reports.open_waiting(tracker, now_ms).await {
            Ok(due) => due,
            Err(e) => {
                tracing::warn!("the reports waiting for the tracker weren't read: {e}");
                Some(now_ms.saturating_add(tracker.first_wait_ms))
            }
        };
        if tokio::time::Instant::now() >= follow_at {
            if let Err(e) = reports.follow_tracker(tracker, now_ms).await {
                tracing::warn!("the tracker wasn't read back: {e}");
            }
            follow_at = later(tracker.every);
        }
        let mut wake = follow_at;
        if let Some(due) = due {
            wake = wake.min(later(Duration::from_millis(
                due.saturating_sub(reports.clock.now_ms()),
            )));
        }
        tokio::select! {
            () = reports.arrived.notified() => {}
            () = tokio::time::sleep_until(wake) => {}
        }
    }
}
