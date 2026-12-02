//! Versions of a model, through the edit log (job 19.1, piece A123, CON-A12 history): the two
//! commands, and the index that lists a model's versions.
//!
//! A version is a point in the project's log: the model as every entry up to and including its
//! number made it. Nothing of the model is copied. What is stored is only the list of marked
//! points, beside the log, and the log is never erased, so a point can always be built again.
//!
//! | Command | Arguments | What it does |
//! | --- | --- | --- |
//! | `version.save` | `comment` | Names the model as it stands: the entry is the version, by its author at its time with the comment; the command only checks the comment and writes no row of its own |
//! | `version.settings` | `gap_minutes`, `count` | Sets the two rules for the automatic versions of the model it targets (0 turns a rule off); read out of the log in order, so it never moves a version already marked |
//!
//! Both go through the same log with the same access check as any edit of the model
//! (`model.edit`), and neither is a step a person can undo: a saved version stays saved, and the
//! way back from a mistake is a later version, not an undo. Neither changes a record, so neither
//! changes the model or any shape. The settings are the targeted model's own, so the access check
//! is the right one: a person who may edit one model can change when that model's versions are
//! made and no other's (a rule for the whole project would need a permission of the whole
//! project, which the access rules do not have).
//!
//! Every version, named or automatic, is found by [`construct_versions::Fold`] over the log's
//! entries in order, so the versions are a function of the log and nothing else: a log replayed
//! gives them all back, named ones with their person, time and comment included.
//!
//! The rows, all under the project (`FORMAT.md` of construct-versions has them), are only what
//! the fold has made of the log so far, kept so that a list does not read the whole log:
//!
//! | Key | Value |
//! | --- | --- |
//! | `versionpoint/<model>/<seq, 20 digits>` | the [`Version`], as JSON; the keys sort by log number |
//! | `versionindex` | `{ through, fold }`: how far the log has been read, and the fold's state |
//!
//! **Reading writes nothing.** [`list`] and [`find`] read the rows, fold the entries after
//! `through` (the ones nothing has written down yet) in memory, and answer from both, so a reader
//! never writes to the project and the list is never behind the log. The rows are written by
//! [`catch_up`], which the server's shape keeper runs after the entries of a project are
//! ordered; two servers running it at once write the same rows, and a project that has lost them
//! (or has had none written) still lists every version, folded from the log on each read, but a read
//! folds at most [`MAX_UNWRITTEN`] entries that nothing has written down: past that it is turned
//! back in words ([`ReadError::NotWrittenYet`]), so that no reader can be made to read a whole long
//! log on every request, and the keeper's writing makes it answer. Derived rows that cannot be read
//! are ignored, and a list says how many it skipped ([`Listing::skipped`]), because the log still
//! holds the truth.
//!
//! A list is a page, newest first ([`Page`]). The written rows are read from the newest back, in
//! windows of log numbers that double ([`Reach`]), until the page is full, so a model with many
//! versions is not read whole to list the newest few.
//!
//! Refused, in words: a comment that is empty, long, or holds a control, separator or format
//! character; settings out of range or of the wrong shape; a model that is not there. Nothing
//! here reads a clock: a version's time is the log entry's, set by the orderer.

use crate::cloud::tool::Tool;
use construct_model::keys::Place;
use construct_model::rows::Model;
use construct_versions::{Fold, SAVE_COMMAND, SETTINGS_COMMAND, Settings, Version, clean_comment};
use kit_core::Id;
use kit_ops::Edit;
use kit_store::{Key, Kv, Prefix, Reader, Scope, StoreError, Txn, from_row, read_row, to_row};
use kit_sync::{Applied, Context, Outcome, read_log};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Entries the index reads in one transaction.
pub const BATCH: u64 = 512;
/// Times a catch-up starts again after another writer got there first.
const TRIES: usize = 20;
/// How many versions a list answers with when it is not asked for another number.
pub const DEFAULT_PAGE: usize = 50;
/// The most versions one list answers with, whatever it is asked for.
pub const MAX_PAGE: usize = 200;
/// The most entries of the log a read folds in memory that nothing has written down; past it the read is
/// turned back until the keeper has written some (the keeper writes them as the entries are ordered).
pub const MAX_UNWRITTEN: u64 = 5_000;
/// How many log numbers the first window of rows a list scans spans; each window after it is twice as wide.
const WINDOW: u64 = 1_024;

const POINT: &str = "versionpoint";
const INDEX: &str = "versionindex";

/// The versions tool ([`Tool`]): saving a version and setting the automatic ones.
pub struct VersionTool;

impl Tool for VersionTool {
    const NAME: &'static str = "version";
    const COMMANDS: &'static [&'static str] = &[SAVE_COMMAND, SETTINGS_COMMAND];
    /// A saved version stays saved: neither command is a step of undo.
    const STEPS: &'static [&'static str] = &[];

    async fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        _context: &Context<'_>,
        edit: &Edit,
        _claim_ms: u64,
    ) -> Result<Outcome, StoreError> {
        match edit.cmd.as_str() {
            SAVE_COMMAND => save(txn, project, edit).await,
            SETTINGS_COMMAND => Ok(settings(&edit.args)),
            other => Ok(Err(format!("Unknown command {other}."))),
        }
    }
}

/// Where a model's version at log number `seq` is kept.
#[must_use]
pub fn point_key(project: &Id, model: &Id, seq: u64) -> Key {
    Scope::Project(project.clone()).table(POINT, &[model.as_str(), &format!("{seq:020}")])
}

/// Every version row of a model, by log number.
#[must_use]
pub fn points(project: &Id, model: &Id) -> Prefix {
    Scope::Project(project.clone()).table_prefix(POINT, &[model.as_str()])
}

/// Where the index of a project keeps how far it has read the log.
#[must_use]
pub fn index_key(project: &Id) -> Key {
    Scope::Project(project.clone()).table(INDEX, &[])
}

/// The arguments of `version.save`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    comment: String,
}

/// `version.save`: checks the comment and that the model is there, and writes nothing. The entry
/// this command becomes is the version: the fold reads its author, time and comment out of the
/// log, the same entry a replay reads.
async fn save<T: Txn>(txn: &mut T, project: &Id, edit: &Edit) -> Result<Outcome, StoreError> {
    let args: Save = match serde_json::from_value(edit.args.clone()) {
        Ok(args) => args,
        Err(_) => {
            return Ok(Err(
                "A version is saved with a comment: the words that say what it is for.".to_owned(),
            ));
        }
    };
    if let Err(words) = clean_comment(&args.comment) {
        return Ok(Err(words));
    }
    let place = Place::Model {
        project: project.clone(),
        model: edit.target.clone(),
    };
    let model: Option<Model> = read_row(txn, &place.key()).await?;
    if model.is_none() {
        return Ok(Err(
            "There is no such model to save a version of.".to_owned()
        ));
    }
    Ok(Ok(Applied::default()))
}

/// `version.settings`: checked here, against today's ranges, so that a refusal is in the entry;
/// read out of the log by the fold as it was written, whatever the ranges are later.
fn settings(args: &serde_json::Value) -> Outcome {
    Settings::from_args(args).map(|_| Applied::default())
}

/// How far the log has been read for versions, and the fold's state there.
#[derive(Serialize, Deserialize)]
struct Index {
    through: u64,
    fold: Fold,
}

impl Index {
    /// An index that has read nothing: what a project has until something has been written.
    fn empty() -> Self {
        Self {
            through: 0,
            fold: Fold::new(),
        }
    }
}

/// The stored index. One that is not there, or cannot be read, is an index that has read
/// nothing: everything in it is made of the log, and is made again from it.
async fn read_index<R: Reader>(reader: &mut R, project: &Id) -> Result<Index, StoreError> {
    let bytes = reader.get(&index_key(project)).await?;
    Ok(bytes
        .and_then(|bytes| from_row::<Index>(&bytes).ok())
        .unwrap_or_else(Index::empty))
}

/// Feeds the fold up to `batch` entries of the log it has not seen, and gives the versions they
/// make; `None` when it has seen the whole log.
async fn feed<R: Reader>(
    reader: &mut R,
    project: &Id,
    index: &mut Index,
    batch: u64,
) -> Result<Option<Vec<Version>>, StoreError> {
    let scope = Scope::Project(project.clone());
    let head: u64 = read_row(reader, &scope.head()).await?.unwrap_or(0);
    if index.through >= head {
        return Ok(None);
    }
    let to = head.min(index.through.saturating_add(batch));
    let mut made = Vec::new();
    for entry in read_log(reader, &scope, index.through, to).await? {
        made.extend(index.fold.see(&entry));
    }
    index.through = to;
    Ok(Some(made))
}

/// Reads one batch of the log the index has not seen, and writes the versions it makes and the
/// index; whether there was one.
async fn step<T: Txn>(txn: &mut T, project: &Id, batch: u64) -> Result<bool, StoreError> {
    let mut index = read_index(txn, project).await?;
    let Some(made) = feed(txn, project, &mut index, batch).await? else {
        return Ok(false);
    };
    for version in made {
        let model = Id::parse(&version.model)
            .map_err(|e| StoreError::Damaged(format!("a model's ID in the log: {e}")))?;
        txn.put(point_key(project, &model, version.seq), to_row(&version)?)
            .await?;
    }
    txn.put(index_key(project), to_row(&index)?).await?;
    Ok(true)
}

/// Brings a project's rows of versions up to the end of its log, so that every version the log
/// makes is written down. This is the writing side: the server's shape keeper runs it as entries
/// are ordered; a read never does ([`list`], [`find`]).
///
/// # Errors
///
/// A [`StoreError`] when the store fails, or when other writers kept winning every try.
pub async fn catch_up<K: Kv>(kv: &K, project: &Id) -> Result<(), StoreError> {
    catch_up_by(kv, project, BATCH).await
}

/// [`catch_up`] reading `batch` entries of the log in each transaction (the tests read few, to
/// cross the batches of a small log).
///
/// # Errors
///
/// As [`catch_up`].
pub async fn catch_up_by<K: Kv>(kv: &K, project: &Id, batch: u64) -> Result<(), StoreError> {
    catch_up_within(kv, project, batch, usize::MAX)
        .await
        .map(|_| ())
}

/// [`catch_up`] for at most `batches` transactions (at least one) of `batch` entries each: a
/// project whose log has none of its versions written yet (every project that was in use before
/// versions) is brought up a part at a time, so whoever calls it can do its other work between
/// the parts. Whether the rows are now up to the end of the log; `false` is not that they are
/// not (there may be nothing more), only that it stopped at its bound: ask again.
///
/// # Errors
///
/// As [`catch_up`].
pub async fn catch_up_within<K: Kv>(
    kv: &K,
    project: &Id,
    batch: u64,
    batches: usize,
) -> Result<bool, StoreError> {
    let (mut failures, mut written) = (0_usize, 0_usize);
    loop {
        if written >= batches.max(1) {
            return Ok(false);
        }
        let mut txn = kv.begin().await?;
        let more = match step(&mut txn, project, batch.max(1)).await {
            Ok(more) => more,
            Err(e) => {
                let _ = txn.rollback().await;
                return Err(e);
            }
        };
        if !more {
            let _ = txn.rollback().await;
            return Ok(true);
        }
        match txn.commit().await {
            Ok(()) => {
                failures = 0;
                written = written.saturating_add(1);
            }
            // Another server read the same entries, or the answer to a commit that landed was
            // lost: the rows are the same either way, so look again from what is stored.
            Err(e @ (StoreError::Conflict | StoreError::Undetermined(_))) => {
                failures = failures.saturating_add(1);
                if failures >= TRIES {
                    return Err(e);
                }
            }
            Err(e) => return Err(e),
        }
    }
}

/// Which versions a list is asked for: the newest `limit` older than `before`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    /// Only versions with a log number below this; none for the newest.
    pub before: Option<u64>,
    /// At most this many (at least 1, at most [`MAX_PAGE`]).
    pub limit: usize,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            before: None,
            limit: DEFAULT_PAGE,
        }
    }
}

impl Page {
    /// The widest page there is.
    #[must_use]
    pub const fn widest() -> Self {
        Self {
            before: None,
            limit: MAX_PAGE,
        }
    }
}

/// How far one read reaches: how many entries it may fold that nothing has written down, and how
/// many log numbers the first window of rows it scans spans. The two numbers a server uses are
/// [`Reach::DEFAULT`]; the tests use small ones, to cross the edges of a small log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    /// Entries a read will fold in memory that no row accounts for; a read that would have to fold
    /// more is turned back ([`ReadError::NotWrittenYet`]).
    pub unwritten: u64,
    /// Log numbers the first window of rows spans; each window after it is twice as wide.
    pub window: u64,
}

impl Reach {
    /// What a server reads with.
    pub const DEFAULT: Self = Self {
        unwritten: MAX_UNWRITTEN,
        window: WINDOW,
    };
}

/// Why a read of the versions did not answer.
#[derive(Debug, PartialEq, Eq)]
pub enum ReadError {
    /// The store failed, or the log or a row could not be read.
    Store(StoreError),
    /// More of the log is not written down than a read will fold on the spot: the keeper writes
    /// it as the project's entries are ordered, and a read that comes after that answers.
    NotWrittenYet {
        /// How many entries the index is behind the log.
        entries: u64,
    },
}

impl From<StoreError> for ReadError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(error) => write!(f, "{error}"),
            Self::NotWrittenYet { entries } => write!(
                f,
                "The versions of this project have not been written down yet ({entries} entries of its log to go), and the log is too long to read them out of on the spot. They are written while a model of the project is open: try again in a moment."
            ),
        }
    }
}

impl std::error::Error for ReadError {}

/// One answer of a list.
#[derive(Debug, PartialEq, Eq)]
pub struct Listing {
    /// The model's settings for automatic versions, as the log last set them (the defaults until
    /// it has set them).
    pub settings: Settings,
    /// The versions of the page, newest first.
    pub versions: Vec<Version>,
    /// Rows of this page's range that could not be read as a version of this model, and so are not
    /// in the list: damaged, from a program that writes what this one does not read, another
    /// model's, or under a key that is not their own number. The range is the log numbers from
    /// `before` down to the page's oldest version, and to the start of the log when the page is
    /// the last: a damaged row older than the page is counted by the page it belongs to.
    pub skipped: usize,
    /// When there are older versions than the page holds, the number to ask `before` for the next
    /// page.
    pub next: Option<u64>,
}

/// The index as it stands, the end of the log, and the versions of `model` that the entries after
/// the index make: what has not been written down yet, folded in memory. Writes nothing.
async fn unwritten<R: Reader>(
    reader: &mut R,
    project: &Id,
    model: &Id,
    cap: u64,
) -> Result<(Index, u64, Vec<Version>), ReadError> {
    let mut index = read_index(reader, project).await?;
    let head: u64 = read_row(reader, &Scope::Project(project.clone()).head())
        .await?
        .unwrap_or(0);
    let behind = head.saturating_sub(index.through);
    if behind > cap {
        return Err(ReadError::NotWrittenYet { entries: behind });
    }
    let mut mine = Vec::new();
    while let Some(made) = feed(reader, project, &mut index, BATCH).await? {
        mine.extend(made.into_iter().filter(|v| v.model == model.as_str()));
    }
    Ok((index, head, mine))
}

/// Reads the rows of a model's versions in windows of log numbers, newest first, each window twice
/// as wide as the one before, until `fresh` (the versions the log has that no row has) and what
/// the windows hold between them hold `want` versions below `before` that no unread row can pass.
/// Gives them by log number, and the keys of the rows that were not versions. Reads only what that
/// needs: a model with many versions is not read whole to list the newest few, so the rows it met
/// that are older than the page are not the page's to count (the caller keeps those in its range).
async fn windows<R: Reader>(
    reader: &mut R,
    project: &Id,
    model: &Id,
    before: u64,
    window: u64,
    fresh: &[Version],
    want: usize,
) -> Result<(BTreeMap<u64, Version>, Vec<Key>), StoreError> {
    let mut found: BTreeMap<u64, Version> = fresh
        .iter()
        .filter(|v| v.seq < before)
        .map(|v| (v.seq, v.clone()))
        .collect();
    let mut skipped = Vec::new();
    let mut top = before;
    let mut width = window.max(1);
    while top > 0 {
        let bottom = top.saturating_sub(width);
        let rows = reader
            .scan_between(
                &point_key(project, model, bottom),
                &point_key(project, model, top),
            )
            .await?;
        for (key, bytes) in rows {
            match from_row::<Version>(&bytes) {
                Ok(version)
                    if version.model == model.as_str()
                        && key == point_key(project, model, version.seq) =>
                {
                    // What the log says now stands over what an older row says.
                    found.entry(version.seq).or_insert(version);
                }
                _ => skipped.push(key),
            }
        }
        // Every row from `bottom` up has been read: when the versions from there up already make a
        // page and one more, nothing below can be in the page.
        if found.range(bottom..).count() > want {
            break;
        }
        top = bottom;
        width = width.saturating_mul(2);
    }
    Ok((found, skipped))
}

/// A model's versions, newest first, a page of them, and the project's settings. The versions are
/// the written rows and what the log holds that is not written yet, so the list is never behind
/// the log, and nothing is written to the project. Reads with [`Reach::DEFAULT`].
///
/// # Errors
///
/// A [`ReadError`] when the store fails, the log cannot be read, or too much of the log is not
/// written down to be read on the spot.
pub async fn list<K: Kv>(
    kv: &K,
    project: &Id,
    model: &Id,
    page: Page,
) -> Result<Listing, ReadError> {
    list_within(kv, project, model, page, Reach::DEFAULT).await
}

/// [`list`] reaching only `reach` far (the tests reach little, to cross the edges of a small log).
///
/// # Errors
///
/// As [`list`].
pub async fn list_within<K: Kv>(
    kv: &K,
    project: &Id,
    model: &Id,
    page: Page,
    reach: Reach,
) -> Result<Listing, ReadError> {
    let mut snapshot = kv.snapshot().await?;
    let (index, head, fresh) = unwritten(&mut snapshot, project, model, reach.unwritten).await?;
    let limit = page.limit.clamp(1, MAX_PAGE);
    let before = page
        .before
        .map_or(head.saturating_add(1), |b| b.min(head.saturating_add(1)));
    let (found, skipped) = windows(
        &mut snapshot,
        project,
        model,
        before,
        reach.window,
        &fresh,
        limit,
    )
    .await?;
    let mut older: Vec<Version> = found.into_values().rev().collect();
    let more = older.len() > limit;
    older.truncate(limit);
    let next = if more {
        older.last().map(|v| v.seq)
    } else {
        None
    };
    // The page's range runs down to its oldest version when there are older ones, and to the start
    // of the log when there are not. A damaged row below that was met only because its window
    // reached past the page: the page that holds it counts it.
    let range_ends = next.map(|oldest| point_key(project, model, oldest));
    let skipped = skipped
        .into_iter()
        .filter(|key| range_ends.as_ref().is_none_or(|end| key >= end))
        .count();
    Ok(Listing {
        settings: index.fold.settings(model.as_str()),
        versions: older,
        skipped,
        next,
    })
}

/// The version of a model at log number `seq`, if it is one: written, or made by entries not
/// written down yet. Writes nothing. Reads with [`Reach::DEFAULT`].
///
/// # Errors
///
/// As [`list`].
pub async fn find<K: Kv>(
    kv: &K,
    project: &Id,
    model: &Id,
    seq: u64,
) -> Result<Option<Version>, ReadError> {
    find_within(kv, project, model, seq, Reach::DEFAULT).await
}

/// [`find`] reaching only `reach` far.
///
/// # Errors
///
/// As [`list`].
pub async fn find_within<K: Kv>(
    kv: &K,
    project: &Id,
    model: &Id,
    seq: u64,
    reach: Reach,
) -> Result<Option<Version>, ReadError> {
    let mut snapshot = kv.snapshot().await?;
    let (_, _, fresh) = unwritten(&mut snapshot, project, model, reach.unwritten).await?;
    if let Some(version) = fresh.into_iter().find(|v| v.seq == seq) {
        return Ok(Some(version));
    }
    let bytes = snapshot.get(&point_key(project, model, seq)).await?;
    Ok(bytes
        .and_then(|bytes| from_row::<Version>(&bytes).ok())
        .filter(|v| v.model == model.as_str() && v.seq == seq))
}
