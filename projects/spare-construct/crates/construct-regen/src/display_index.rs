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
//!   is one small transaction that reads some built rows and writes their index rows (a pass that
//!   rewrites one of them meanwhile makes that chunk, and only it, start again), and a last small
//!   transaction reads the cursor and writes the marker. Between the two, index rows no built row
//!   stands behind are deleted, a chunk at a time. An element a pass rebuilds meanwhile has
//!   written its own rows already. A build never holds a project for long and never exceeds a
//!   store's transaction size, however big the project.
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

/// Tries `attempt` until it is not refused for a conflict, at most [`TRIES`] times.
async fn retried<T, Fut: std::future::Future<Output = Result<T, StoreError>>>(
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

/// The index rows of the current built rows under `keys`, written in `txn`. A row that is gone is
/// passed over.
async fn index_rows<T: Txn>(txn: &mut T, project: &Id, keys: &[Key]) -> Result<(), StoreError> {
    for key in keys {
        let Some(value) = txn.get(key).await? else {
            continue;
        };
        let Some(Place::Built {
            document, element, ..
        }) = Place::parse(key)
        else {
            return Err(StoreError::Damaged(format!("{key} is not a built row")));
        };
        let row: BuiltElement = from_row(&value)?;
        write(txn, project, &document, &element, &row).await?;
    }
    Ok(())
}

/// One chunk, in one transaction. A pass that rewrote one of its built rows since this
/// transaction began deleted or wrote the same index rows, so the commit conflicts.
async fn index_chunk<K: Kv>(kv: &K, project: &Id, keys: &[Key]) -> Result<(), StoreError> {
    let mut txn = kv.begin().await?;
    if let Err(e) = index_rows(&mut txn, project, keys).await {
        let _ = txn.rollback().await;
        return Err(e);
    }
    txn.commit().await
}

/// One chunk of index rows, in one transaction: each that no built row stands behind (its element
/// has no built row, or its row does not name the display) is deleted. Returns how many. A pass
/// that makes the row true meanwhile wrote the same key, so the commit conflicts.
async fn prune_chunk<K: Kv>(kv: &K, project: &Id, keys: &[Key]) -> Result<usize, StoreError> {
    let mut txn = kv.begin().await?;
    let mut deleted = 0_usize;
    for key in keys {
        let Some(Place::Shown {
            document,
            display,
            element,
            ..
        }) = Place::parse(key)
        else {
            let _ = txn.rollback().await;
            return Err(StoreError::Damaged(format!("{key} is not an index row")));
        };
        let built = Place::Built {
            project: project.clone(),
            document,
            element,
        };
        let named = match txn.get(&built.key()).await {
            Ok(Some(value)) => match from_row::<BuiltElement>(&value) {
                Ok(row) => shown(&row).contains(&display),
                Err(e) => {
                    let _ = txn.rollback().await;
                    return Err(e);
                }
            },
            Ok(None) => false,
            Err(e) => {
                let _ = txn.rollback().await;
                return Err(e);
            }
        };
        if !named {
            txn.delete(key.clone()).await?;
            deleted = deleted.saturating_add(1);
        }
    }
    txn.commit().await?;
    Ok(deleted)
}

/// The last transaction: marks the index complete at the cursor. The cursor is written back as it
/// was read, so a pass that commits first makes this commit conflict and run again.
async fn mark<K: Kv>(kv: &K, project: &Id) -> Result<(), StoreError> {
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
    txn.commit().await
}

/// Makes the index of `project` from its built rows, in chunks of `chunk` rows, unless it is
/// [`ready`]. Nothing when it was ready.
///
/// # Errors
///
/// A [`StoreError`] when the store fails or a built row cannot be read, or when passes of the
/// regenerator kept committing through every try at one chunk ([`StoreError::Unavailable`]).
/// What was indexed stays, and the marker is not written.
pub async fn build_with<K: Kv>(
    kv: &K,
    project: &Id,
    chunk: usize,
) -> Result<Option<Stats>, StoreError> {
    let mut snapshot = kv.snapshot().await?;
    if ready(&mut snapshot, project).await? {
        return Ok(None);
    }
    let keys: Vec<Key> = snapshot
        .scan(&list::built_all(project))
        .await?
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    drop(snapshot);
    let mut stats = Stats {
        rows: keys.len(),
        chunks: 0,
        stale: 0,
        retries: 0,
    };
    for part in keys.chunks(chunk.max(1)) {
        retried(&mut stats.retries, || index_chunk(kv, project, part)).await?;
        stats.chunks = stats.chunks.saturating_add(1);
    }
    // What the index holds that no built row stands behind (rows an older server left, a row of
    // an element it removed) goes, a chunk at a time, before the index is marked complete.
    let mut snapshot = kv.snapshot().await?;
    let held: Vec<Key> = snapshot
        .scan(&list::shown_all(project))
        .await?
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    drop(snapshot);
    for part in held.chunks(chunk.max(1)) {
        let deleted = retried(&mut stats.retries, || prune_chunk(kv, project, part)).await?;
        stats.stale = stats.stale.saturating_add(deleted);
    }
    retried(&mut stats.retries, || mark(kv, project)).await?;
    Ok(Some(stats))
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
/// [`FIRST_WAIT`], then twice as long each time, to [`LONGEST_WAIT`].
#[derive(Default)]
pub struct Sweeper {
    failing: BTreeMap<Id, Failing>,
}

impl Sweeper {
    /// One pass over every project at time `now` (any clock that only moves forward, as a
    /// duration since some start).
    ///
    /// # Errors
    ///
    /// A [`StoreError`] when the list of projects cannot be read.
    pub async fn sweep<K: Kv>(&mut self, kv: &K, now: Duration) -> Result<Vec<Change>, StoreError> {
        let mut snapshot = kv.snapshot().await?;
        let projects: Vec<Project> = scan_rows(&mut snapshot, &list::projects()).await?;
        drop(snapshot);
        let mut changes = Vec::new();
        for project in projects {
            let id = project.id;
            if self.failing.get(&id).is_some_and(|f| now < f.retry_at) {
                continue;
            }
            let held = self.failing.remove(&id);
            match build(kv, &id).await {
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
