//! A model as of one point of its project's log, rebuilt by the regenerator the server already has.
//!
//! The log is the truth and is never erased (note K08), so a point of it is a point a model can be
//! built at again: the records every entry names are kept under their hashes, and the pieces at a
//! point are what the entries up to it left. [`AsOf::build`] takes the model's entries through the
//! point out of the project's own store, with the records they name and the model's own row, folds
//! the pieces as `kit_sync::verify_log` does, and writes all of it into a store of its own
//! ([`crate::scratch`]). Then the same [`Regenerator`] that keeps the project's shapes up to date
//! rebuilds every shape in it from that log, with the same geometry. There is no second rebuilder
//! here: this is the regenerator's own pass over a log that ends at the point.
//!
//! What a rebuild costs follows the project's log, and then the model: the log is kept by number
//! and nothing else (the kit's `scope.log(seq)` keys), so there is no way to read only a model's
//! entries. Every entry of the project through the point is read, in chunks, and decoded to see
//! whose it is; only the model's are kept, because a model's shapes are built from its own
//! document. After that the work is the model's: its records and every shape it has. That work
//! never waits for anything (the scratch store answers at once), so it would hold a worker of the
//! server's runtime from start to end: it runs on a thread of its own ([`off_workers`]), at most
//! [`BUILDS_AT_ONCE`] of them at a time on the whole server, with [`BUILDS_WAITING`] more waiting
//! their turn and the rest turned back, and the same point asked for twice at once is built once
//! ([`Cache::get_or_build`]).
//!
//! The project's own store is only read. What is built is in the scratch store, which is thrown
//! away with the [`AsOf`] (a few are kept, [`Cache`], within a count and a size: a point of the log
//! never changes, so what is built at one never goes stale).
//!
//! What it reads of a version is what the page needs to show one: the model as a package file
//! holds it ([`AsOf::package`], the very function a publish reads the live model with) and an
//! element's parameters ([`AsOf::element`], the very function a person's request for the live
//! element uses). Both read the rebuilt store, on a thread of their own for the same reason.
//!
//! The model's own row (the edition its shapes are built with) is not in the log: `model.add`
//! writes it beside the log and the entry does not carry it, and the row changes only through an
//! ordered upgrade. So what the log says of the edition at a point is nothing, and the live row
//! is the best there is. A rebuild is turned back, in words, when the live row's edition is not the
//! one this server builds with, because every shape would then be left unbuilt, or built by an
//! edition the model did not have then. Keeping the edition in the log is issue #1479; when it
//! is done, the rebuild reads the edition at the point and the refusal goes.
//!
//! Depends on the regenerator, the kit's log reader and the scratch store. Nothing here is
//! interim.

use crate::scratch::{Scratch, ScratchFiles};
use crate::service::{PackageFile, Refusal, element_view, package_of};
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::Model;
use construct_regen::parameters::ElementView;
use construct_regen::regenerator::Regenerator;
use kit_core::Id;
use kit_store::{Key, Kv, Place as KitPlace, Reader, Scope, StoreError, Txn, from_row, to_row};
use kit_sync::read_log;
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tokio::runtime::Handle;
use tokio::sync::{OnceCell, Semaphore};

/// Entries of the log read in one step.
const CHUNK: u64 = 1_024;
/// How many rebuilt points are kept, at most.
pub const KEEP: usize = 4;
/// The most the kept points hold together, in bytes of rebuilt store. A point larger than this
/// by itself is opened and not kept.
pub const KEEP_BYTES: usize = 256 * 1024 * 1024;
/// How many rebuilds run at once on one server. A rebuild uses a thread and a model's worth of
/// memory; the rest wait their turn.
pub const BUILDS_AT_ONCE: usize = 2;
/// How many more may wait for their turn when [`BUILDS_AT_ONCE`] are running: a rebuild asked for past that
/// is turned back in words, so that one person asking for every version of a model cannot queue up
/// more work than the server can do.
pub const BUILDS_WAITING: usize = 8;

/// Runs `work` on a thread of the blocking pool and waits for it, so that work which never waits
/// (a store in memory answers at once) does not hold a worker of the async runtime.
///
/// # Errors
///
/// What `work` gives, or a [`Refusal`] when the thread was lost.
pub async fn off_workers<T, Fut>(work: impl FnOnce() -> Fut + Send + 'static) -> Result<T, Refusal>
where
    T: Send + 'static,
    Fut: Future<Output = Result<T, Refusal>>,
{
    let handle = Handle::current();
    tokio::task::spawn_blocking(move || handle.block_on(work()))
        .await
        .map_err(|e| {
            Refusal::Failed(StoreError::Unavailable(format!(
                "the work on a version stopped: {e}"
            )))
        })?
}

/// A model rebuilt at one point of its project's log.
pub struct AsOf {
    regen: Regenerator<Scratch, ScratchFiles>,
    scratch: Scratch,
    files: ScratchFiles,
    project: Id,
    model: Id,
}

impl AsOf {
    /// The model `model` of `project` as its log stood through entry `seq`, read from `kv` and built
    /// with `geometry`.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when the store fails, when `seq` is past the end of the log, when a record an
    /// entry names is not there, or when the model's edition is not the one `geometry` builds.
    pub async fn build<K: Kv>(
        kv: &K,
        geometry: Arc<dyn Geometry>,
        project: &Id,
        model: &Id,
        seq: u64,
    ) -> Result<Self, Refusal> {
        let mut real = kv.snapshot().await?;
        let scope = Scope::Project(project.clone());
        let head: u64 = kit_store::read_row(&mut real, &scope.head())
            .await?
            .unwrap_or(0);
        if seq > head {
            return Err(Refusal::Failed(StoreError::Damaged(format!(
                "the log has {head} entries, and there is no point {seq} in it"
            ))));
        }
        let scratch = Scratch::new();
        let mut pieces: BTreeMap<(Id, Id), Id> = BTreeMap::new();
        let mut records: BTreeSet<Id> = BTreeSet::new();
        let mut from = 0_u64;
        while from < seq {
            let to = seq.min(from.saturating_add(CHUNK));
            let mut txn = scratch.begin().await?;
            for entry in read_log(&mut real, &scope, from, to).await? {
                // Another model's entries change nothing this model is built from.
                if entry.target != *model {
                    continue;
                }
                txn.put(scope.log(entry.seq), entry.encode()).await?;
                for change in &entry.changes {
                    records.extend(change.before.iter().chain(&change.after).cloned());
                    let key = (entry.target.clone(), change.piece.clone());
                    match &change.after {
                        Some(hash) => pieces.insert(key, hash.clone()),
                        None => pieces.remove(&key),
                    };
                }
            }
            txn.commit().await?;
            from = to;
        }
        let mut txn = scratch.begin().await?;
        for hash in records {
            let key = KitPlace::Record {
                project: project.clone(),
                hash: hash.clone(),
            }
            .key();
            let bytes = real
                .get(&key)
                .await?
                .ok_or_else(|| StoreError::Damaged(format!("the record {hash} is missing")))?;
            txn.put(key, bytes).await?;
        }
        // A model is a row of its own beside the log (the edition it builds with). The log does
        // not hold it (see the header, issue #1479), so it is the live row, and it must be the
        // edition this server builds: any other would leave every shape unbuilt.
        let key: Key = Place::Model {
            project: project.clone(),
            model: model.clone(),
        }
        .key();
        if let Some(row) = real.get(&key).await? {
            let live: Model = from_row(&row)?;
            let builds = geometry.edition();
            if live.edition != builds {
                return Err(Refusal::Bad(format!(
                    "This model is on {} {} and this server builds {} {}, and the log does not keep which edition a model had at an earlier point, so a version of it can't be opened exactly.",
                    live.edition.engine, live.edition.version, builds.engine, builds.version
                )));
            }
            txn.put(key, row).await?;
        }
        for ((document, piece), hash) in pieces {
            let key = KitPlace::Piece {
                project: project.clone(),
                document,
                piece,
            }
            .key();
            txn.put(key, to_row(&hash.as_str().to_owned())?).await?;
        }
        txn.put(scope.head(), to_row(&seq)?).await?;
        txn.commit().await?;
        let files = ScratchFiles::default();
        let regen = Regenerator::new(scratch.clone(), files.clone(), geometry)
            .with_bounds(construct_api::cloud::Tools::bounds());
        regen.catch_up_to_head(project).await?;
        Ok(Self {
            regen,
            scratch,
            files,
            project: project.clone(),
            model: model.clone(),
        })
    }

    /// As [`AsOf::build`], on a thread of its own ([`off_workers`]): a rebuild holds its thread
    /// from start to end, so it must not be a worker of the runtime.
    ///
    /// # Errors
    ///
    /// As [`AsOf::build`].
    pub async fn build_off_workers<K: Kv>(
        kv: K,
        geometry: Arc<dyn Geometry>,
        project: Id,
        model: Id,
        seq: u64,
    ) -> Result<Self, Refusal> {
        off_workers(move || async move { Self::build(&kv, geometry, &project, &model, seq).await })
            .await
    }

    /// What this point holds, in bytes: the rows of its store and the files beside them. The
    /// cache keeps points within a size ([`KEEP_BYTES`]).
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.scratch.bytes().saturating_add(self.files.bytes())
    }

    /// The model as a package file holds it at this point: what a publish reads the live model
    /// with, read from the rebuilt store.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when the store fails, or the model is not in the project at this point.
    pub async fn package(self: &Arc<Self>) -> Result<PackageFile, Refusal> {
        let this = self.clone();
        off_workers(
            move || async move { package_of(&this.regen, &this.project, &this.model).await },
        )
        .await
    }

    /// An element's category, type and parameters at this point: what a request for the live
    /// element reads, read from the rebuilt store.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when the store fails or there is no such element at this point;
    /// [`Refusal::Bad`] when its stored values cannot be read, saying why.
    pub async fn element(self: &Arc<Self>, element: &Id) -> Result<ElementView, Refusal> {
        let (this, element) = (self.clone(), element.clone());
        off_workers(move || async move {
            let mut snapshot = this.regen.caught_up(&this.project).await?;
            element_view(&mut snapshot, &this.project, &this.model, &element).await
        })
        .await
    }
}

/// What a kept point says of its size.
pub trait Weighed {
    /// How many bytes it holds.
    fn bytes(&self) -> usize;
}

impl Weighed for AsOf {
    fn bytes(&self) -> usize {
        AsOf::bytes(self)
    }
}

/// Which point of the log: a project, a model, a log number.
#[derive(Clone, PartialEq, Eq)]
struct Point {
    project: Id,
    model: Id,
    seq: u64,
}

/// A place among the builds that run and wait, given back when it is dropped.
struct Queued<'a>(&'a AtomicUsize);

impl<'a> Queued<'a> {
    /// A place, or none when `most` builds already run or wait.
    fn take(counter: &'a AtomicUsize, most: usize) -> Option<Self> {
        if counter.fetch_add(1, Ordering::SeqCst) >= most {
            counter.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(Self(counter))
    }
}

impl Drop for Queued<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A point asked for: the answer once it is made, and what it weighs once it is.
struct Slot<V> {
    point: Point,
    cell: Arc<OnceCell<Arc<V>>>,
    bytes: Option<usize>,
}

/// The rebuilt points, newest use last. A point of the log never changes, so one is never stale.
/// What the cache holds is bounded two ways, a count ([`KEEP`]) and a size ([`KEEP_BYTES`]); the
/// rebuilds that run at once are bounded too ([`BUILDS_AT_ONCE`]); and a point asked for while it
/// is being built waits for that build rather than starting another.
pub struct Cache<V = AsOf> {
    slots: Mutex<Vec<Slot<V>>>,
    builds: Semaphore,
    /// Builds running or waiting for their turn, and the most there may be.
    queued: AtomicUsize,
    most_queued: usize,
    keep: usize,
    keep_bytes: usize,
    rebuilt: AtomicUsize,
}

impl<V> Default for Cache<V> {
    fn default() -> Self {
        Self::with_limits(KEEP, KEEP_BYTES, BUILDS_AT_ONCE, BUILDS_WAITING)
    }
}

impl<V> Cache<V> {
    /// A cache that keeps at most `keep` points within `keep_bytes`, runs `at_once` builds (at
    /// least one) at a time, and lets `waiting` more wait their turn.
    #[must_use]
    pub fn with_limits(keep: usize, keep_bytes: usize, at_once: usize, waiting: usize) -> Self {
        let at_once = at_once.max(1);
        Self {
            slots: Mutex::new(Vec::new()),
            builds: Semaphore::new(at_once),
            queued: AtomicUsize::new(0),
            most_queued: at_once.saturating_add(waiting),
            keep,
            keep_bytes,
            rebuilt: AtomicUsize::new(0),
        }
    }

    /// How many builds have finished here, kept or not: a point asked for twice at once is one.
    #[must_use]
    pub fn rebuilds(&self) -> usize {
        self.rebuilt.load(Ordering::SeqCst)
    }

    /// How many points are kept, and how many bytes they hold.
    #[cfg(test)]
    #[must_use]
    fn held(&self) -> (usize, usize) {
        let slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
        let built = slots.iter().filter_map(|slot| slot.bytes);
        (built.clone().count(), built.fold(0, usize::saturating_add))
    }

    /// The cell of a point, made if there is none, and the point moved to the newest use.
    fn cell(&self, point: &Point) -> Arc<OnceCell<Arc<V>>> {
        let mut slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = slots.iter().position(|slot| slot.point == *point) {
            let slot = slots.remove(at);
            let cell = slot.cell.clone();
            slots.push(slot);
            return cell;
        }
        let cell = Arc::new(OnceCell::new());
        slots.push(Slot {
            point: point.clone(),
            cell: cell.clone(),
            bytes: None,
        });
        cell
    }

    /// Lets go of a point whose build failed, if its cell is still the one in the list.
    fn forget(&self, cell: &Arc<OnceCell<Arc<V>>>) {
        let mut slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
        slots.retain(|slot| !Arc::ptr_eq(&slot.cell, cell) || slot.cell.initialized());
    }

    /// Records what a built point weighs, and lets the oldest built points go while there are more
    /// than `keep` or they hold more than `keep_bytes`. A point still being built is never let go
    /// of here.
    fn weigh(&self, cell: &Arc<OnceCell<Arc<V>>>, bytes: usize) {
        let mut slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(slot) = slots.iter_mut().find(|slot| Arc::ptr_eq(&slot.cell, cell)) {
            slot.bytes = Some(bytes);
        }
        loop {
            let built = slots.iter().filter_map(|slot| slot.bytes);
            let (count, held) = (built.clone().count(), built.fold(0, usize::saturating_add));
            if count <= self.keep && held <= self.keep_bytes {
                return;
            }
            match slots.iter().position(|slot| slot.bytes.is_some()) {
                Some(oldest) => {
                    slots.remove(oldest);
                }
                None => return,
            }
        }
    }
}

impl<V: Weighed> Cache<V> {
    /// The point, as it is kept, or built by `build`. Asked for again while it is being built, a
    /// point waits for that build (one build, whoever asks); and only [`BUILDS_AT_ONCE`] builds
    /// of different points run at a time, the rest waiting their turn. A build that fails is not
    /// kept: the next to ask builds again.
    ///
    /// # Errors
    ///
    /// What `build` gives when it fails.
    pub async fn get_or_build<F, Fut>(
        &self,
        project: &Id,
        model: &Id,
        seq: u64,
        build: F,
    ) -> Result<Arc<V>, Refusal>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<V, Refusal>>,
    {
        let point = Point {
            project: project.clone(),
            model: model.clone(),
            seq,
        };
        let cell = self.cell(&point);
        let made = cell
            .get_or_try_init(|| async {
                // Past the builds that run and wait, a build is turned back, not queued.
                let _queued = Queued::take(&self.queued, self.most_queued).ok_or_else(|| {
                    Refusal::Bad(
                        "The server is building other versions just now: try again in a moment."
                            .to_owned(),
                    )
                })?;
                let _turn = self.builds.acquire().await.map_err(|_| {
                    Refusal::Failed(StoreError::Unavailable("rebuilds have stopped".to_owned()))
                })?;
                let fresh = build().await?;
                self.rebuilt.fetch_add(1, Ordering::SeqCst);
                Ok::<_, Refusal>(Arc::new(fresh))
            })
            .await;
        match made {
            Ok(value) => {
                let value = value.clone();
                self.weigh(&cell, value.bytes());
                Ok(value)
            }
            Err(e) => {
                self.forget(&cell);
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cache, Refusal, Weighed};
    use kit_core::Id;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[derive(Debug)]
    struct Fake(usize);

    impl Weighed for Fake {
        fn bytes(&self) -> usize {
            self.0
        }
    }

    fn id(text: &str) -> Id {
        Id::parse(text).unwrap()
    }

    /// The same point asked for by many at once is built once, and every one of them gets that
    /// one build.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_point_asked_for_at_once_is_built_once() {
        let cache: Arc<Cache<Fake>> = Arc::new(Cache::default());
        let started = Arc::new(AtomicUsize::new(0));
        let mut asking = Vec::new();
        for _ in 0..8 {
            let (cache, started) = (cache.clone(), started.clone());
            asking.push(tokio::spawn(async move {
                cache
                    .get_or_build(&id("p"), &id("m"), 7, || async {
                        started.fetch_add(1, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        Ok(Fake(10))
                    })
                    .await
                    .unwrap()
            }));
        }
        let mut got = Vec::new();
        for task in asking {
            got.push(task.await.unwrap());
        }
        assert_eq!(started.load(Ordering::SeqCst), 1, "one build was started");
        assert_eq!(cache.rebuilds(), 1);
        assert!(got.iter().all(|one| Arc::ptr_eq(one, &got[0])));
        // And asked for later, it is kept: no build at all.
        cache
            .get_or_build(&id("p"), &id("m"), 7, || async {
                started.fetch_add(1, Ordering::SeqCst);
                Ok(Fake(10))
            })
            .await
            .unwrap();
        assert_eq!(started.load(Ordering::SeqCst), 1);
    }

    /// Different points asked for at once are built `at_once` at a time and no more.
    #[tokio::test(flavor = "multi_thread")]
    async fn only_so_many_builds_run_at_once() {
        let cache: Arc<Cache<Fake>> = Arc::new(Cache::with_limits(100, usize::MAX, 2, 100));
        let (running, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let mut asking = Vec::new();
        for seq in 0..8_u64 {
            let (cache, running, most) = (cache.clone(), running.clone(), most.clone());
            asking.push(tokio::spawn(async move {
                cache
                    .get_or_build(&id("p"), &id("m"), seq, || async {
                        let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(now, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        running.fetch_sub(1, Ordering::SeqCst);
                        Ok(Fake(1))
                    })
                    .await
                    .unwrap();
            }));
        }
        for task in asking {
            task.await.unwrap();
        }
        assert_eq!(cache.rebuilds(), 8, "every point was built");
        assert_eq!(
            most.load(Ordering::SeqCst),
            2,
            "two at a time: the limit was reached and never passed"
        );
    }

    /// What is kept is bounded by size as well as by count: the oldest go until the rest fit, and a
    /// point too big for the whole cache is given out and not kept.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_cache_keeps_within_a_size_and_not_only_a_count() {
        let cache: Cache<Fake> = Cache::with_limits(10, 250, 2, 100);
        let make = |seq: u64, bytes: usize| {
            let cache = &cache;
            async move {
                cache
                    .get_or_build(&id("p"), &id("m"), seq, || async move { Ok(Fake(bytes)) })
                    .await
                    .unwrap()
            }
        };
        for seq in 0..4 {
            make(seq, 100).await;
        }
        assert_eq!(cache.held(), (2, 200), "the two newest fit in 250 bytes");
        let big = make(9, 1_000).await;
        assert_eq!(big.0, 1_000, "it is given out");
        assert_eq!(
            cache.held(),
            (0, 0),
            "and nothing, itself included, is kept"
        );
        // The count still bounds what the size alone would allow.
        let few: Cache<Fake> = Cache::with_limits(2, usize::MAX, 2, 100);
        for seq in 0..5 {
            few.get_or_build(&id("p"), &id("m"), seq, || async { Ok(Fake(1)) })
                .await
                .unwrap();
        }
        assert_eq!(few.held(), (2, 2));
        // A point kept is not built again; one that was let go is.
        let before = few.rebuilds();
        few.get_or_build(&id("p"), &id("m"), 4, || async { Ok(Fake(1)) })
            .await
            .unwrap();
        assert_eq!(few.rebuilds(), before);
        few.get_or_build(&id("p"), &id("m"), 0, || async { Ok(Fake(1)) })
            .await
            .unwrap();
        assert_eq!(few.rebuilds(), before + 1);
    }

    /// Builds past the ones that run and the ones that wait are turned back in words, and what was
    /// turned back leaves no place taken.
    #[tokio::test(flavor = "multi_thread")]
    async fn builds_past_those_that_run_and_wait_are_turned_back() {
        let cache: Arc<Cache<Fake>> = Arc::new(Cache::with_limits(100, usize::MAX, 1, 1));
        let mut asking = Vec::new();
        for seq in 0..5_u64 {
            let cache = cache.clone();
            asking.push(tokio::spawn(async move {
                cache
                    .get_or_build(&id("p"), &id("m"), seq, || async {
                        tokio::time::sleep(Duration::from_millis(150)).await;
                        Ok(Fake(1))
                    })
                    .await
            }));
        }
        let (mut built, mut turned_back) = (0, 0);
        for task in asking {
            match task.await.unwrap() {
                Ok(_) => built += 1,
                Err(Refusal::Bad(words)) => {
                    assert_eq!(
                        words,
                        "The server is building other versions just now: try again in a moment."
                    );
                    turned_back += 1;
                }
                Err(other) => panic!("{other:?}"),
            }
        }
        assert_eq!(
            (built, turned_back),
            (2, 3),
            "one runs, one waits, the rest are turned back"
        );
        // The places were given back: the next to ask is built.
        cache
            .get_or_build(&id("p"), &id("m"), 9, || async { Ok(Fake(1)) })
            .await
            .unwrap();
        assert_eq!(cache.rebuilds(), 3);
    }

    /// A build that fails is not kept, and the next to ask builds again.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_build_that_fails_is_not_kept() {
        let cache: Cache<Fake> = Cache::default();
        let failed = cache
            .get_or_build(&id("p"), &id("m"), 1, || async {
                Err(Refusal::Bad("no".to_owned()))
            })
            .await;
        assert!(matches!(failed, Err(Refusal::Bad(_))));
        assert_eq!(cache.held(), (0, 0));
        let made = cache
            .get_or_build(&id("p"), &id("m"), 1, || async { Ok(Fake(5)) })
            .await
            .unwrap();
        assert_eq!(made.0, 5);
        assert_eq!(cache.rebuilds(), 1, "only the build that finished counts");
    }
}
