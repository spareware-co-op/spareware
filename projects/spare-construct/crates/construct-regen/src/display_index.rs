//! The display index (piece A119): which elements of a document name a display, kept with their
//! built rows so the server can say whether a model uses a display without reading the model.
//!
//! What it promises:
//! - [`write`] puts one row for each distinct display a built row names, and [`clear`] deletes
//!   exactly the rows a built row's displays would have written. The regenerator calls them in the
//!   transaction that writes or replaces the built row and in the one that deletes it, so a row
//!   the regenerator wrote is never without its index rows: either both are committed or neither
//!   is. A failed build names no display and writes none; a rebuild of a project clears the
//!   table with the other derived tables ([`construct_model::keys::list::derived`]).
//! - The index is complete only for built rows that were written with it, and only a server that
//!   writes it can say so. So a project's [`Place::ShownVersion`] row holds the version of the
//!   index's rows and how far regeneration had got ([`Marker`]), and [`advance`] moves it with the
//!   regeneration cursor in the same transaction. [`ready`] trusts the index only while the row
//!   has this [`VERSION`] and the cursor is where the row says. Otherwise [`named`] answers from
//!   the built rows, as it did before the index: slowly, and right.
//! - [`build`] makes the index of a project whose rows were made before it, in chunks: each chunk
//!   is one small transaction that reads a page of built rows and writes their index rows and a
//!   build row that only builds and a rebuild of the project write (a pass that rewrites one of
//!   the rows, or a rebuild, meanwhile makes that chunk, and only it, start again), and a last small
//!   transaction reads the cursor and writes the marker. Between the two, index rows no built row
//!   stands behind are deleted, a chunk at a time. An element a pass rebuilds meanwhile has
//!   written its own rows already. A build never holds a project for long, never exceeds a
//!   store's transaction size and holds a page of rows, not the project's, however big it is. Every
//!   call to the store is under a [`Limit`].
//! - [`Sweeper`] is what a server runs, one at a time, in the background: it builds the index of
//!   each project that lacks one, makes a project that fails wait longer each time (doubling, to
//!   an hour) and says what changed for a project, once, never what stayed the same.
//! - [`check`] compares the index with the built rows, pair by pair and record by record, for
//!   `Regenerator::verify`.
//! - [`names`] answers whether any built row of a document names a display, from the rows of that
//!   display alone. What it reads is as many small rows as there are elements sharing the display
//!   (every door of one type), not every built row of the document. The store's [`Reader`] has no
//!   read that stops after the first row (only whole ranges), so a display shared by many
//!   elements reads them all; each is a key and a record hash, and a browser asks once for each
//!   display, so what a whole model costs is its elements' displays read once between them.
//!
//! A row is `<document>/<display>/<element>`, valued with the record hash the element was built
//! from, as an area row is, so a reader of the store can see which record it came from.
//!
//! Rows an older server left (it rebuilds a project from nothing and knows nothing of this table)
//! are not found by anything here: after any rollback, a roll forward runs `spare-server
//! regenerate`, which clears them (FORMAT.md).
//!
//! Depends on construct-model's rows and keys and kit-store. Nothing here is interim.

use construct_model::keys::{Place, list};
use construct_model::rows::{BuiltElement, BuiltResult, Project};
use kit_core::Id;
use kit_store::{Key, Kv, Reader, StoreError, Txn, from_row, read_row, scan_rows, to_row};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::time::Duration;

/// The version of the index's rows. A marker of another version is not trusted.
pub const VERSION: u32 = 1;

/// How many built rows one chunk of a build reads and indexes.
pub const CHUNK: usize = 500;

/// The most tries at one chunk, or at the last transaction, while passes keep committing.
const TRIES: usize = 8;

/// How long a project that failed waits before it is tried again, the first time, and the most
/// that doubling takes it to.
const FIRST_WAIT: Duration = Duration::from_secs(30);
const LONGEST_WAIT: Duration = Duration::from_secs(3600);

/// What a project's [`Place::ShownVersion`] row holds: the version of the index's rows, and the
/// regeneration cursor they were complete at.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marker {
    /// The version of the index's rows ([`VERSION`]).
    pub version: u32,
    /// How far through the project's log regeneration had got, which the index was complete at.
    pub through: u64,
}

/// The displays a built row names, each once (two levels of detail may share one).
fn shown(row: &BuiltElement) -> BTreeSet<&Id> {
    match &row.result {
        BuiltResult::Shape { displays, .. } => displays.iter().map(|display| &display.id).collect(),
        BuiltResult::Failed { .. } => BTreeSet::new(),
    }
}

fn place(project: &Id, document: &Id, display: &Id, element: &Id) -> Place {
    Place::Shown {
        project: project.clone(),
        document: document.clone(),
        display: display.clone(),
        element: element.clone(),
    }
}

fn marker_key(project: &Id) -> Key {
    Place::ShownVersion {
        project: project.clone(),
    }
    .key()
}

fn build_key(project: &Id) -> Key {
    Place::ShownBuild {
        project: project.clone(),
    }
    .key()
}

fn cursor_key(project: &Id) -> Key {
    Place::Regenerated {
        project: project.clone(),
    }
    .key()
}

/// Deletes the index rows of the built row `old` of `element`, before it is replaced or deleted.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn clear<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    element: &Id,
    old: &BuiltElement,
) -> Result<(), StoreError> {
    for display in shown(old) {
        txn.delete(place(project, document, display, element).key())
            .await?;
    }
    Ok(())
}

/// Writes the index rows of the built row `row` of `element`, as it is written.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn write<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    element: &Id,
    row: &BuiltElement,
) -> Result<(), StoreError> {
    for display in shown(row) {
        let key = place(project, document, display, element).key();
        txn.put(key, to_row(&row.input.as_str())?).await?;
    }
    Ok(())
}

/// Moves the project's [`Marker`] from where the cursor was (`through`) to where this transaction
/// moves it (`to`), when the index was complete at `through`: from the start of the log (every
/// built row from there on is written with its index rows) or with a marker that says so. Else it
/// leaves the marker as it is, which no longer matches the cursor.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn advance<T: Txn>(
    txn: &mut T,
    project: &Id,
    through: u64,
    to: u64,
) -> Result<(), StoreError> {
    let held: Option<Marker> = read_row(txn, &marker_key(project)).await?;
    let complete = through == 0
        || held
            == Some(Marker {
                version: VERSION,
                through,
            });
    if complete {
        let marker = Marker {
            version: VERSION,
            through: to,
        };
        txn.put(marker_key(project), to_row(&marker)?).await?;
    }
    Ok(())
}

/// Whether the index of `project` can be trusted: its marker has this [`VERSION`] and says the
/// index was complete where the cursor is now, or regeneration has not begun, so no built row
/// exists for it to lack.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn ready<R: Reader>(reader: &mut R, project: &Id) -> Result<bool, StoreError> {
    let through: u64 = read_row(reader, &cursor_key(project)).await?.unwrap_or(0);
    if through == 0 {
        return Ok(true);
    }
    let held: Option<Marker> = read_row(reader, &marker_key(project)).await?;
    Ok(held
        == Some(Marker {
            version: VERSION,
            through,
        }))
}

/// Whether any built row of `document` names `display`, from the index of the project when it is
/// [`ready`], and else from the built rows themselves, as it was answered before the index: every
/// built row of the document is read, so it is slow, and it is right. It starts no build.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn named<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    display: &Id,
) -> Result<bool, StoreError> {
    if ready(reader, project).await? {
        return names(reader, project, document, display).await;
    }
    let built: Vec<BuiltElement> = scan_rows(reader, &list::built(project, document)).await?;
    Ok(built.iter().any(|row| shown(row).contains(display)))
}

/// Whether any built row of `document` names `display`, from the index alone.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn names<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    display: &Id,
) -> Result<bool, StoreError> {
    Ok(!reader
        .scan(&list::shown(project, document, display))
        .await?
        .is_empty())
}

/// What a build did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    /// How many built rows it found.
    pub rows: usize,
    /// How many chunks it indexed.
    pub chunks: usize,
    /// How many index rows it deleted because no built row names their display any more.
    pub stale: usize,
    /// How many times a chunk, or the last transaction, was refused for a conflict and run again.
    pub retries: usize,
}

/// A time limit on one call to the store, so that a call that never returns cannot hold a build
/// for ever: a call that is over its time is dropped (a transaction dropped without a commit
/// leaves nothing behind) and is an error like any other store failure. The runtime's timer is
/// the server's, so a server hands one in ([`Unlimited`] is none).
pub trait Limit: Send + Sync {
    /// Runs `call`, or gives up on it and says so.
    fn call<T: Send, Fut>(&self, call: Fut) -> impl Future<Output = Result<T, StoreError>> + Send
    where
        Fut: Future<Output = Result<T, StoreError>> + Send;
}

/// No time limit.
#[derive(Clone, Copy, Default)]
pub struct Unlimited;

impl Limit for Unlimited {
    fn call<T: Send, Fut>(&self, call: Fut) -> impl Future<Output = Result<T, StoreError>> + Send
    where
        Fut: Future<Output = Result<T, StoreError>> + Send,
    {
        call
    }
}

/// Where a build is, told to a [`Between`] at each point: the places an edit or a rebuild can land
/// between one step of a build and the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Inside chunk `n` (counting from 1; again at each try): its rows are read and its index
    /// rows written in the transaction, which has not committed.
    ChunkRead(usize),
    /// Chunk `n` has committed.
    ChunkDone(usize),
    /// Every chunk has committed; the stale rows are not yet looked for.
    Chunked,
    /// The stale rows are deleted; the marker is not yet written.
    Pruned,
    /// Inside the last transaction: the cursor is read, nothing is committed.
    MarkRead,
}

/// Something that runs at each [`Phase`] of a build. A server's build runs nothing (`()`); a test
/// lands an edit or a rebuild at an exact point to see that the build still ends whole.
pub trait Between: Sync {
    /// Called at `phase`.
    fn at(&self, phase: Phase) -> impl Future<Output = ()> + Send;
}

impl Between for () {
    async fn at(&self, _phase: Phase) {}
}

/// Tries `attempt` until it is not refused for a conflict, at most [`TRIES`] times.
async fn retried<T, Fut: Future<Output = Result<T, StoreError>>>(
    retries: &mut usize,
    mut attempt: impl FnMut() -> Fut,
) -> Result<T, StoreError> {
    for _ in 0..TRIES {
        match attempt().await {
            Err(StoreError::Conflict) => *retries = retries.saturating_add(1),
            done => return done,
        }
    }
    Err(StoreError::Unavailable(
        "this project is being regenerated too often to index its displays".to_owned(),
    ))
}

/// A page of a range of keys, read in a transaction.
struct Page {
    /// How many rows it held.
    count: usize,
    /// Where the next page starts, when this one was full.
    next: Option<Key>,
}

/// The key after `key` (itself and a zero byte), where the next page of a range starts.
fn after(key: &Key) -> Key {
    Key::from_stored(format!("{}\0", key.as_str()))
}

/// The bounds of a prefix, as keys.
fn bounds_of(prefix: &kit_store::Prefix) -> (Key, Key) {
    let (from, to) = prefix.bounds();
    (
        Key::from_stored(String::from_utf8_lossy(&from).into_owned()),
        Key::from_stored(String::from_utf8_lossy(&to).into_owned()),
    )
}

/// The current built rows of one page from `from` to `to`, and their index rows, in one
/// transaction, which also writes the project's [`Place::ShownBuild`] row. A pass that rewrote one
/// of the rows since the transaction began deleted or wrote the same index rows, and a rebuild of
/// the project deleted the build row, so the commit conflicts.
async fn index_page<K: Kv, B: Between>(
    kv: &K,
    project: &Id,
    (from, to): (&Key, &Key),
    chunk: usize,
    n: usize,
    between: &B,
) -> Result<Page, StoreError> {
    let mut txn = kv.begin().await?;
    let rows = match txn.scan_page(from, to, chunk).await {
        Ok(rows) => rows,
        Err(e) => {
            let _ = txn.rollback().await;
            return Err(e);
        }
    };
    if rows.is_empty() {
        let _ = txn.rollback().await;
        return Ok(Page {
            count: 0,
            next: None,
        });
    }
    for (key, value) in &rows {
        let Some(Place::Built {
            document, element, ..
        }) = Place::parse(key)
        else {
            let _ = txn.rollback().await;
            return Err(StoreError::Damaged(format!("{key} is not a built row")));
        };
        let row: BuiltElement = match from_row(value) {
            Ok(row) => row,
            Err(e) => {
                let _ = txn.rollback().await;
                return Err(e);
            }
        };
        write(&mut txn, project, &document, &element, &row).await?;
    }
    txn.put(build_key(project), to_row(&1_u8)?).await?;
    between.at(Phase::ChunkRead(n)).await;
    txn.commit().await?;
    let next = (rows.len() >= chunk)
        .then(|| rows.last().map(|(key, _)| after(key)))
        .flatten();
    Ok(Page {
        count: rows.len(),
        next,
    })
}

/// One page of index rows from `from` to `to`, in one transaction: each that no built row stands
/// behind (its element has no built row, or its row does not name the display) is deleted. A pass
/// that makes the row true meanwhile wrote the same key, so the commit conflicts.
async fn prune_page<K: Kv>(
    kv: &K,
    project: &Id,
    (from, to): (&Key, &Key),
    chunk: usize,
) -> Result<(Page, usize), StoreError> {
    let mut txn = kv.begin().await?;
    let done = async {
        let rows = txn.scan_page(from, to, chunk).await?;
        let mut deleted = 0_usize;
        for (key, _) in &rows {
            let Some(Place::Shown {
                document,
                display,
                element,
                ..
            }) = Place::parse(key)
            else {
                return Err(StoreError::Damaged(format!("{key} is not an index row")));
            };
            let built = Place::Built {
                project: project.clone(),
                document,
                element,
            };
            let named = match txn.get(&built.key()).await? {
                Some(value) => shown(&from_row::<BuiltElement>(&value)?).contains(&display),
                None => false,
            };
            if !named {
                txn.delete(key.clone()).await?;
                deleted = deleted.saturating_add(1);
            }
        }
        let next = (rows.len() >= chunk)
            .then(|| rows.last().map(|(key, _)| after(key)))
            .flatten();
        Ok((
            Page {
                count: rows.len(),
                next,
            },
            deleted,
        ))
    }
    .await;
    match done {
        Ok(found) => {
            txn.commit().await?;
            Ok(found)
        }
        Err(e) => {
            let _ = txn.rollback().await;
            Err(e)
        }
    }
}

/// The last transaction: marks the index complete at the cursor. The cursor is written back as it
/// was read, so a pass that commits first makes this commit conflict and run again.
async fn mark<K: Kv, B: Between>(kv: &K, project: &Id, between: &B) -> Result<(), StoreError> {
    let mut txn = kv.begin().await?;
    let cursor = cursor_key(project);
    let held = txn.get(&cursor).await?;
    let through: u64 = match &held {
        Some(bytes) => from_row(bytes)?,
        None => 0,
    };
    let marker = Marker {
        version: VERSION,
        through,
    };
    txn.put(marker_key(project), to_row(&marker)?).await?;
    if let Some(held) = held {
        txn.put(cursor, held).await?;
    }
    between.at(Phase::MarkRead).await;
    txn.commit().await
}

/// Makes the index of `project` from its built rows, in chunks of `chunk` rows read a page at a
/// time (so memory does not grow with the project), unless it is [`ready`]. Nothing when it was
/// ready. Every call to the store is under `limit`; `between` is told where the build is.
///
/// # Errors
///
/// A [`StoreError`] when the store fails or a built row cannot be read, or when passes of the
/// regenerator kept committing through every try at one chunk ([`StoreError::Unavailable`]).
/// What was indexed stays, and the marker is not written.
pub async fn build_between<K: Kv, L: Limit, B: Between>(
    kv: &K,
    project: &Id,
    chunk: usize,
    limit: &L,
    between: &B,
) -> Result<Option<Stats>, StoreError> {
    let is_ready = limit
        .call(async {
            let mut snapshot = kv.snapshot().await?;
            ready(&mut snapshot, project).await
        })
        .await?;
    if is_ready {
        return Ok(None);
    }
    let chunk = chunk.max(1);
    let mut stats = Stats {
        rows: 0,
        chunks: 0,
        stale: 0,
        retries: 0,
    };
    let (start, end) = bounds_of(&list::built_all(project));
    let mut from = start;
    loop {
        let n = stats.chunks.saturating_add(1);
        let page = retried(&mut stats.retries, || {
            limit.call(index_page(kv, project, (&from, &end), chunk, n, between))
        })
        .await?;
        if page.count > 0 {
            stats.chunks = n;
            stats.rows = stats.rows.saturating_add(page.count);
            between.at(Phase::ChunkDone(n)).await;
        }
        match page.next {
            Some(next) => from = next,
            None => break,
        }
    }
    between.at(Phase::Chunked).await;
    // What the index holds that no built row stands behind (rows an older server left, a row of
    // an element it removed) goes, a page at a time, before the index is marked complete.
    let (start, end) = bounds_of(&list::shown_all(project));
    let mut from = start;
    loop {
        let (page, deleted) = retried(&mut stats.retries, || {
            limit.call(prune_page(kv, project, (&from, &end), chunk))
        })
        .await?;
        stats.stale = stats.stale.saturating_add(deleted);
        match page.next {
            Some(next) => from = next,
            None => break,
        }
    }
    between.at(Phase::Pruned).await;
    retried(&mut stats.retries, || {
        limit.call(mark(kv, project, between))
    })
    .await?;
    Ok(Some(stats))
}

/// [`build_between`] with no time limit and nothing between the steps.
///
/// # Errors
///
/// As [`build_between`].
pub async fn build_with<K: Kv>(
    kv: &K,
    project: &Id,
    chunk: usize,
) -> Result<Option<Stats>, StoreError> {
    build_between(kv, project, chunk, &Unlimited, &()).await
}

/// [`build_with`] in chunks of [`CHUNK`].
///
/// # Errors
///
/// As [`build_with`].
pub async fn build<K: Kv>(kv: &K, project: &Id) -> Result<Option<Stats>, StoreError> {
    build_with(kv, project, CHUNK).await
}

/// What changed for a project in one [`Sweeper::sweep`]. Only changes are reported.
#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    /// The project has an index it did not have (built here, or by another server).
    Built(Id),
    /// The project could not be built, and this is why (not reported again while it is the same).
    Failing(Id, String),
}

/// What one project that failed is waiting for.
struct Failing {
    message: String,
    wait: Duration,
    retry_at: Duration,
    attempts: u32,
}

/// What a server runs in the background, one at a time: each sweep builds the index of every
/// project that lacks one, except those still waiting after a failure. A project that fails waits
/// [`FIRST_WAIT`], then twice as long each time, to [`LONGEST_WAIT`]. Every call to the store is
/// under the sweeper's [`Limit`].
#[derive(Default)]
pub struct Sweeper<L = Unlimited> {
    failing: BTreeMap<Id, Failing>,
    limit: L,
}

impl Sweeper<Unlimited> {
    /// A sweeper whose calls to the store have no time limit.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl<L: Limit> Sweeper<L> {
    /// A sweeper whose calls to the store are under `limit`.
    #[must_use]
    pub fn with_limit(limit: L) -> Self {
        Self {
            failing: BTreeMap::new(),
            limit,
        }
    }

    /// One pass over every project at time `now` (any clock that only moves forward, as a
    /// duration since some start).
    ///
    /// # Errors
    ///
    /// A [`StoreError`] when the list of projects cannot be read.
    pub async fn sweep<K: Kv>(&mut self, kv: &K, now: Duration) -> Result<Vec<Change>, StoreError> {
        let projects: Vec<Project> = self
            .limit
            .call(async {
                let mut snapshot = kv.snapshot().await?;
                scan_rows(&mut snapshot, &list::projects()).await
            })
            .await?;
        let mut changes = Vec::new();
        for project in projects {
            let id = project.id;
            if self.failing.get(&id).is_some_and(|f| now < f.retry_at) {
                continue;
            }
            let held = self.failing.remove(&id);
            match build_between(kv, &id, CHUNK, &self.limit, &()).await {
                Ok(built) => {
                    if built.is_some() || held.is_some() {
                        changes.push(Change::Built(id));
                    }
                }
                Err(e) => {
                    let message = e.to_string();
                    let (wait, attempts, told) = match &held {
                        Some(f) => (
                            f.wait.saturating_mul(2).min(LONGEST_WAIT),
                            f.attempts.saturating_add(1),
                            f.message == message,
                        ),
                        None => (FIRST_WAIT, 1, false),
                    };
                    if !told {
                        changes.push(Change::Failing(id.clone(), message.clone()));
                    }
                    self.failing.insert(
                        id,
                        Failing {
                            message,
                            wait,
                            retry_at: now.saturating_add(wait),
                            attempts,
                        },
                    );
                }
            }
        }
        Ok(changes)
    }

    /// How long `project` waits after its last failure before it is tried again; none when it is
    /// not failing.
    #[must_use]
    pub fn wait_of(&self, project: &Id) -> Option<Duration> {
        self.failing.get(project).map(|f| f.wait)
    }

    /// How many times in a row `project` has failed to build; 0 when it is not failing.
    #[must_use]
    pub fn attempts_of(&self, project: &Id) -> u32 {
        self.failing.get(project).map_or(0, |f| f.attempts)
    }
}

/// Whether the index of `project` is exactly what its built rows give: marked, one row for each
/// display each built row names and no other, each valued with the record the element was built
/// from. For `Regenerator::verify`.
///
/// # Errors
///
/// What differs, or could not be read, in words.
pub async fn check<R: Reader>(reader: &mut R, project: &Id) -> Result<(), String> {
    let fault = |e: StoreError| e.to_string();
    if !ready(reader, project).await.map_err(fault)? {
        return Err(
            "the display index is not built (spare-server regenerate makes it, and \
                    the server makes it in the background)"
                .to_owned(),
        );
    }
    let mut wanted = BTreeMap::new();
    for (key, value) in reader
        .scan(&list::built_all(project))
        .await
        .map_err(fault)?
    {
        let Some(Place::Built {
            document, element, ..
        }) = Place::parse(&key)
        else {
            return Err(format!("{key} is not a built row"));
        };
        let row: BuiltElement = from_row(&value).map_err(fault)?;
        for display in shown(&row) {
            let at = place(project, &document, display, &element).key();
            let record = to_row(&row.input.as_str()).map_err(fault)?;
            wanted.insert(at.as_str().to_owned(), record);
        }
    }
    let mut held = BTreeMap::new();
    for (key, value) in reader
        .scan(&list::shown_all(project))
        .await
        .map_err(fault)?
    {
        held.insert(key.as_str().to_owned(), value);
    }
    if let Some(key) = wanted.keys().find(|key| !held.contains_key(*key)) {
        return Err(format!("{key}: the display index lacks it"));
    }
    if let Some(key) = held.keys().find(|key| !wanted.contains_key(*key)) {
        return Err(format!("{key}: no built row names it"));
    }
    if let Some(key) = wanted.keys().find(|key| wanted.get(*key) != held.get(*key)) {
        return Err(format!("{key}: it names another record than its built row"));
    }
    Ok(())
}
