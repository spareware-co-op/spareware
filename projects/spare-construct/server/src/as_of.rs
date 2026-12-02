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
//! server's runtime from start to end: it runs on a thread of its own ([`off_workers`]).
//!
//! A build belongs to the server and not to the request that asked for it ([`Cache`]): it is a task
//! of its own that holds the places the limits give (at most [`BUILDS_AT_ONCE`] run on the whole
//! server, with [`BUILDS_WAITING`] more waiting their turn and the rest turned back) from its start
//! to its end, and it keeps its result when it ends. A request that is dropped while it waits (a page
//! that went away) leaves the build to finish, so a place is never free while its thread still runs,
//! and the work is not thrown away for the next to ask. The same point asked for twice at once is
//! built once.
//!
//! The project's own store is only read. What is built is in the scratch store, which is thrown
//! away with the [`AsOf`] (a few are kept, [`Cache`], within a count and a size: a point of the log
//! never changes, so what is built at one never goes stale). What an [`AsOf`] holds is counted
//! once, when it is built ([`AsOf::bytes`]), on the thread that built it.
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
//! edition the model did not have then; the row is read before the log, so that a turned-back
//! rebuild costs no read of the log. Keeping the edition in the log is issue #1479; when it is
//! done, the rebuild reads the edition at the point and the refusal goes.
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
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::runtime::Handle;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};

/// Entries of the log read in one step.
const CHUNK: u64 = 1_024;
/// How many rebuilt points are kept, at most.
pub const KEEP: usize = 4;
/// The most the kept points hold together, in bytes of rebuilt store ([`AsOf::bytes`]). The point
/// built last is always kept, however large it is, and the older ones go to make room for it.
pub const KEEP_BYTES: usize = 256 * 1024 * 1024;
/// How many rebuilds run at once on one server. A rebuild uses a thread and a model's worth of
/// memory; the rest wait their turn.
pub const BUILDS_AT_ONCE: usize = 2;
/// How many more may wait for their turn when [`BUILDS_AT_ONCE`] are running: a rebuild asked for past that
/// is turned back in words, so that one person asking for every version of a model cannot queue up
/// more work than the server can do.
pub const BUILDS_WAITING: usize = 8;
/// What a person is told when a rebuild is turned back for want of a place.
pub const BUSY: &str = "The server is building other versions just now: try again in a moment.";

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
        .map_err(|e| stopped(&e.to_string()))?
}

/// The refusal for work that was lost before it ended.
fn stopped(why: &str) -> Refusal {
    Refusal::Failed(StoreError::Unavailable(format!(
        "the work on a version stopped: {why}"
    )))
}

/// A model rebuilt at one point of its project's log.
pub struct AsOf {
    regen: Regenerator<Scratch, ScratchFiles>,
    project: Id,
    model: Id,
    /// What the point holds, counted once when it was built.
    bytes: usize,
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
        // A model is a row of its own beside the log (the edition it builds with). The log does
        // not hold it (see the header, issue #1479), so it is the live row, and it must be the
        // edition this server builds: any other would leave every shape unbuilt. It is read before
        // the log, so a refusal costs one row and not the whole log.
        let key: Key = Place::Model {
            project: project.clone(),
            model: model.clone(),
        }
        .key();
        let row = real.get(&key).await?;
        if let Some(row) = &row {
            let live: Model = from_row(row)?;
            let builds = geometry.edition();
            if live.edition != builds {
                return Err(Refusal::Bad(format!(
                    "This model is on {} {} and this server builds {} {}, and the log does not keep which edition a model had at an earlier point, so a version of it can't be opened exactly.",
                    live.edition.engine, live.edition.version, builds.engine, builds.version
                )));
            }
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
        if let Some(row) = row {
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
        // The pass that builds the shapes keeps the walls it built for the next pass, and there is
        // none: so it is a regenerator of its own, let go of when it has done, and what is kept
        // for reading is a second one that holds nothing but the stores.
        let builder = Regenerator::new(scratch.clone(), files.clone(), geometry.clone())
            .with_bounds(construct_api::cloud::Tools::bounds());
        builder.catch_up_to_head(project).await?;
        drop(builder);
        let regen = Regenerator::new(scratch.clone(), files.clone(), geometry)
            .with_bounds(construct_api::cloud::Tools::bounds());
        Ok(Self {
            regen,
            project: project.clone(),
            model: model.clone(),
            bytes: scratch.bytes().saturating_add(files.bytes()),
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

    /// What this point holds, in bytes: the rows of its store and the files beside them, with
    /// what each costs besides its key and value ([`crate::scratch::ENTRY_COST`]). The cache keeps
    /// points within a size ([`KEEP_BYTES`]). Counted when it was built, so asking costs nothing.
    #[must_use]
    pub const fn bytes(&self) -> usize {
        self.bytes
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
        Self::bytes(self)
    }
}

/// Which point of the log: a project, a model, a log number.
#[derive(Clone, PartialEq, Eq)]
struct Point {
    project: Id,
    model: Id,
    seq: u64,
}

/// What a build gave: the point, or why not. Everyone who asked for it is given it.
type Outcome<V> = Result<Arc<V>, Refusal>;

/// What a build that failed said, said again to each who waited for it.
fn again(refusal: &Refusal) -> Refusal {
    match refusal {
        Refusal::SignIn => Refusal::SignIn,
        Refusal::Refused(words) => Refusal::Refused(words.clone()),
        Refusal::NotFound => Refusal::NotFound,
        Refusal::Bad(words) => Refusal::Bad(words.clone()),
        Refusal::Failed(failure) => Refusal::Failed(failure.clone()),
    }
}

/// A point asked for: what its build gave once it has ended, and what it weighs once it has.
struct Slot<V> {
    point: Point,
    done: watch::Receiver<Option<Outcome<V>>>,
    bytes: Option<usize>,
}

/// What the cache is, and what its builds hold on to.
struct Inner<V> {
    /// The points, newest use last. One that is still being built is in it too (no `bytes` yet), and
    /// stays until its build ends: only a build that failed, or was lost, takes its own out.
    slots: Mutex<Vec<Slot<V>>>,
    /// The builds that run: one place each.
    builds: Arc<Semaphore>,
    /// The builds that run or wait: one place each, taken when a build is asked for and given back
    /// when it ends, so a build asked for past them is turned back and not queued.
    places: Arc<Semaphore>,
    keep: usize,
    keep_bytes: usize,
    rebuilt: AtomicUsize,
}

impl<V> Inner<V> {
    fn slots(&self) -> MutexGuard<'_, Vec<Slot<V>>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets go of a point whose build failed or was lost.
    fn forget(&self, point: &Point) {
        self.slots().retain(|slot| slot.point != *point);
    }

    /// Records what a built point weighs, and lets the oldest built points go while there are more
    /// than `keep` or they hold more than `keep_bytes`. A point still being built is never let go
    /// of here, and neither is the one just built, however large: it is the one in use.
    fn settle(&self, point: &Point, bytes: usize) {
        let mut slots = self.slots();
        if let Some(slot) = slots.iter_mut().find(|slot| slot.point == *point) {
            slot.bytes = Some(bytes);
        }
        loop {
            let built = slots.iter().filter_map(|slot| slot.bytes);
            let (count, held) = (built.clone().count(), built.fold(0, usize::saturating_add));
            if count <= self.keep && held <= self.keep_bytes {
                return;
            }
            match slots
                .iter()
                .position(|slot| slot.bytes.is_some() && slot.point != *point)
            {
                Some(oldest) => {
                    slots.remove(oldest);
                }
                None => return,
            }
        }
    }
}

/// A build in flight, which lets go of its point if it ends without having said how.
struct Building<V> {
    inner: Arc<Inner<V>>,
    point: Point,
    said: bool,
}

impl<V> Drop for Building<V> {
    fn drop(&mut self) {
        if !self.said {
            self.inner.forget(&self.point);
        }
    }
}

/// The rebuilt points, newest use last. A point of the log never changes, so one is never stale.
/// What the cache holds is bounded two ways, a count ([`KEEP`]) and a size ([`KEEP_BYTES`]), except
/// that the point built last is always kept; the rebuilds that run at once are bounded too
/// ([`BUILDS_AT_ONCE`]); and a point asked for while it is being built waits for that build rather
/// than starting another. A build is a task of the cache's own: it runs to its end whether or not
/// any request is still waiting for it.
pub struct Cache<V = AsOf> {
    inner: Arc<Inner<V>>,
}

impl<V> Default for Cache<V> {
    fn default() -> Self {
        Self::with_limits(KEEP, KEEP_BYTES, BUILDS_AT_ONCE, BUILDS_WAITING)
    }
}

impl<V> Cache<V> {
    /// A cache that keeps at most `keep` points (at least one) within `keep_bytes`, runs `at_once`
    /// builds (at least one) at a time, and lets `waiting` more wait their turn.
    #[must_use]
    pub fn with_limits(keep: usize, keep_bytes: usize, at_once: usize, waiting: usize) -> Self {
        let at_once = at_once.max(1);
        Self {
            inner: Arc::new(Inner {
                slots: Mutex::new(Vec::new()),
                builds: Arc::new(Semaphore::new(at_once)),
                places: Arc::new(Semaphore::new(at_once.saturating_add(waiting))),
                keep: keep.max(1),
                keep_bytes,
                rebuilt: AtomicUsize::new(0),
            }),
        }
    }

    /// How many builds have finished here, kept or not: a point asked for twice at once is one.
    #[must_use]
    pub fn rebuilds(&self) -> usize {
        self.inner.rebuilt.load(Ordering::SeqCst)
    }

    /// How many points are kept, and how many bytes they hold.
    #[cfg(test)]
    #[must_use]
    fn held(&self) -> (usize, usize) {
        let slots = self.inner.slots();
        let built = slots.iter().filter_map(|slot| slot.bytes);
        (built.clone().count(), built.fold(0, usize::saturating_add))
    }

    /// How many points are in the cache that are still being built.
    #[cfg(test)]
    #[must_use]
    fn pending(&self) -> usize {
        self.inner
            .slots()
            .iter()
            .filter(|slot| slot.bytes.is_none())
            .count()
    }
}

impl<V: Weighed + Send + Sync + 'static> Cache<V> {
    /// The point, if it is kept: what was built, at once, and not a second look at the log. A point
    /// being built, or not there, is none. What is found moves to the newest use.
    #[must_use]
    pub fn peek(&self, project: &Id, model: &Id, seq: u64) -> Option<Arc<V>> {
        let point = Point {
            project: project.clone(),
            model: model.clone(),
            seq,
        };
        let mut slots = self.inner.slots();
        let at = slots.iter().position(|slot| slot.point == point)?;
        let kept = match slots.get(at)?.done.borrow().as_ref() {
            Some(Ok(value)) => value.clone(),
            _ => return None,
        };
        let slot = slots.remove(at);
        slots.push(slot);
        Some(kept)
    }

    /// The point, as it is kept, or built by `build`. Asked for again while it is being built, a
    /// point waits for that build (one build, whoever asks); and only [`BUILDS_AT_ONCE`] builds
    /// of different points run at a time, the rest waiting their turn. The build is a task of its
    /// own: a request that is dropped while it waits leaves it to finish, and what it builds is
    /// kept for the next to ask. A build that fails is not kept: the next to ask builds again.
    ///
    /// # Errors
    ///
    /// What `build` gives when it fails, or [`BUSY`] when [`BUILDS_AT_ONCE`] builds run and
    /// [`BUILDS_WAITING`] more wait.
    pub async fn get_or_build<F, Fut>(
        &self,
        project: &Id,
        model: &Id,
        seq: u64,
        build: F,
    ) -> Result<Arc<V>, Refusal>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Result<V, Refusal>> + Send + 'static,
    {
        let point = Point {
            project: project.clone(),
            model: model.clone(),
            seq,
        };
        let done = {
            let mut slots = self.inner.slots();
            if let Some(at) = slots.iter().position(|slot| slot.point == point) {
                let slot = slots.remove(at);
                let done = slot.done.clone();
                slots.push(slot);
                done
            } else {
                // Past the builds that run and wait, a build is turned back, not queued.
                let place = self
                    .inner
                    .places
                    .clone()
                    .try_acquire_owned()
                    .map_err(|_| Refusal::Bad(BUSY.to_owned()))?;
                let (tell, done) = watch::channel(None);
                slots.push(Slot {
                    point: point.clone(),
                    done: done.clone(),
                    bytes: None,
                });
                tokio::spawn(Self::run(self.inner.clone(), point, place, tell, build));
                done
            }
        };
        Self::wait(done).await
    }

    /// Waits for what a build gives, and takes a copy of it.
    async fn wait(mut done: watch::Receiver<Option<Outcome<V>>>) -> Result<Arc<V>, Refusal> {
        let seen = done
            .wait_for(Option::is_some)
            .await
            .map_err(|e| stopped(&e.to_string()))?;
        match &*seen {
            Some(Ok(value)) => Ok(value.clone()),
            Some(Err(refusal)) => Err(again(refusal)),
            None => Err(stopped("it gave nothing")),
        }
    }

    /// One build, to its end: its turn among the builds that run, the build, what it weighs, and what
    /// it gave told to whoever waits. Its place among the builds that run or wait is held till the
    /// end, so it is never free while the build's thread is not.
    async fn run<F, Fut>(
        inner: Arc<Inner<V>>,
        point: Point,
        _place: OwnedSemaphorePermit,
        tell: watch::Sender<Option<Outcome<V>>>,
        build: F,
    ) where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Result<V, Refusal>> + Send + 'static,
    {
        let mut building = Building {
            inner: inner.clone(),
            point,
            said: false,
        };
        let outcome: Outcome<V> = match inner.builds.clone().acquire_owned().await {
            Ok(_turn) => build().await.map(|fresh| {
                inner.rebuilt.fetch_add(1, Ordering::SeqCst);
                Arc::new(fresh)
            }),
            Err(_) => Err(stopped("rebuilds have stopped")),
        };
        match &outcome {
            Ok(value) => inner.settle(&building.point, value.bytes()),
            Err(_) => inner.forget(&building.point),
        }
        building.said = true;
        tell.send_replace(Some(outcome));
    }
}

#[cfg(test)]
mod tests {
    use super::{BUSY, Cache, KEEP, KEEP_BYTES, Refusal, Weighed};
    use kit_core::Id;
    use kit_store::StoreError;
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

    /// Asks for a point of the model `m`, built as `Fake(bytes)` after `ms` milliseconds.
    async fn ask(
        cache: &Cache<Fake>,
        seq: u64,
        bytes: usize,
        ms: u64,
    ) -> Result<Arc<Fake>, Refusal> {
        cache
            .get_or_build(&id("p"), &id("m"), seq, move || async move {
                tokio::time::sleep(Duration::from_millis(ms)).await;
                Ok(Fake(bytes))
            })
            .await
    }

    /// The limits the server runs with are the ones its notes give.
    #[test]
    fn the_limits_are_the_ones_the_notes_give() {
        assert_eq!(KEEP, 4);
        assert_eq!(KEEP_BYTES, 256 * 1024 * 1024);
        assert_eq!(super::BUILDS_AT_ONCE, 2);
        assert_eq!(super::BUILDS_WAITING, 8);
    }

    /// A point is weighed once, when it is built, and not at each ask: weighing a rebuilt point is
    /// a walk over everything it holds, which an ask of a kept one (every element picked in an open
    /// version) must not make.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_point_is_weighed_once_when_it_is_built_and_not_at_each_ask() {
        struct Counted(Arc<AtomicUsize>);
        impl Weighed for Counted {
            fn bytes(&self) -> usize {
                self.0.fetch_add(1, Ordering::SeqCst);
                10
            }
        }
        let cache: Cache<Counted> = Cache::default();
        let weighed = Arc::new(AtomicUsize::new(0));
        for _ in 0..6 {
            let weighed = weighed.clone();
            cache
                .get_or_build(&id("p"), &id("m"), 1, move || async move {
                    Ok(Counted(weighed))
                })
                .await
                .unwrap();
        }
        assert_eq!(
            weighed.load(Ordering::SeqCst),
            1,
            "weighed when built, and never again"
        );
        assert!(cache.peek(&id("p"), &id("m"), 1).is_some());
        assert_eq!(
            weighed.load(Ordering::SeqCst),
            1,
            "and finding it weighs nothing either"
        );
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
                    .get_or_build(&id("p"), &id("m"), 7, move || async move {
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
        let again = started.clone();
        cache
            .get_or_build(&id("p"), &id("m"), 7, move || async move {
                again.fetch_add(1, Ordering::SeqCst);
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
                    .get_or_build(&id("p"), &id("m"), seq, move || async move {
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

    /// What is kept is bounded by size as well as by count: the oldest go until the rest fit.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_cache_keeps_within_a_size_and_not_only_a_count() {
        let cache: Cache<Fake> = Cache::with_limits(10, 250, 2, 100);
        for seq in 0..4 {
            ask(&cache, seq, 100, 0).await.unwrap();
        }
        assert_eq!(cache.held(), (2, 200), "the two newest fit in 250 bytes");
        // The count still bounds what the size alone would allow.
        let few: Cache<Fake> = Cache::with_limits(2, usize::MAX, 2, 100);
        for seq in 0..5 {
            ask(&few, seq, 1, 0).await.unwrap();
        }
        assert_eq!(few.held(), (2, 2));
        // A point kept is not built again; one that was let go is.
        let before = few.rebuilds();
        ask(&few, 4, 1, 0).await.unwrap();
        assert_eq!(few.rebuilds(), before);
        ask(&few, 0, 1, 0).await.unwrap();
        assert_eq!(few.rebuilds(), before + 1);
    }

    /// The point built last is kept, however large: a version open on a page is asked for again
    /// at every element picked, and a point too large for the cache would be rebuilt each time. The
    /// older points go to make room for it, and it goes when a newer one is built.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_newest_point_is_kept_even_when_it_is_larger_than_the_whole_cache() {
        let cache: Cache<Fake> = Cache::with_limits(10, 250, 2, 100);
        for seq in 0..3 {
            ask(&cache, seq, 100, 0).await.unwrap();
        }
        let big = ask(&cache, 9, 1_000, 0).await.unwrap();
        assert_eq!(big.0, 1_000, "it is given out");
        assert_eq!(
            cache.held(),
            (1, 1_000),
            "it is kept, and the older ones went"
        );
        let before = cache.rebuilds();
        for _ in 0..3 {
            ask(&cache, 9, 1_000, 0).await.unwrap();
        }
        assert_eq!(
            cache.rebuilds(),
            before,
            "and asked for again it is not built again"
        );
        ask(&cache, 10, 100, 0).await.unwrap();
        assert_eq!(cache.held(), (1, 100), "a newer point is the one kept now");
        // With one place to keep, the newest is the one that stays.
        let one: Cache<Fake> = Cache::with_limits(1, usize::MAX, 2, 100);
        ask(&one, 1, 5, 0).await.unwrap();
        ask(&one, 2, 5, 0).await.unwrap();
        assert_eq!(one.held(), (1, 5));
        assert!(one.peek(&id("p"), &id("m"), 2).is_some());
        assert!(one.peek(&id("p"), &id("m"), 1).is_none());
    }

    /// The fifth point asked for in turn (the count is four) is kept, and is not rebuilt at the
    /// next ask: a page that opens a fifth version keeps using it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_fifth_point_in_use_is_kept_and_the_oldest_goes() {
        let cache: Cache<Fake> = Cache::default();
        for seq in 0..5 {
            ask(&cache, seq, 10, 0).await.unwrap();
        }
        assert_eq!(cache.held(), (KEEP, KEEP * 10));
        assert!(
            cache.peek(&id("p"), &id("m"), 4).is_some(),
            "the fifth is kept"
        );
        assert!(
            cache.peek(&id("p"), &id("m"), 0).is_none(),
            "the oldest went"
        );
        let before = cache.rebuilds();
        ask(&cache, 4, 10, 0).await.unwrap();
        assert_eq!(cache.rebuilds(), before);
    }

    /// Builds past the ones that run and the ones that wait are turned back in words, and what was
    /// turned back leaves no place taken.
    #[tokio::test(flavor = "multi_thread")]
    async fn builds_past_those_that_run_and_wait_are_turned_back() {
        let cache: Arc<Cache<Fake>> = Arc::new(Cache::with_limits(100, usize::MAX, 1, 1));
        let mut asking = Vec::new();
        for seq in 0..5_u64 {
            let cache = cache.clone();
            asking.push(tokio::spawn(async move { ask(&cache, seq, 1, 150).await }));
        }
        let (mut built, mut turned_back) = (0, 0);
        for task in asking {
            match task.await.unwrap() {
                Ok(_) => built += 1,
                Err(Refusal::Bad(words)) => {
                    assert_eq!(words, BUSY);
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
        assert_eq!(
            cache.pending(),
            0,
            "what was turned back is not in the cache"
        );
        // The places were given back: the next to ask is built.
        ask(&cache, 9, 1, 0).await.unwrap();
        assert_eq!(cache.rebuilds(), 3);
    }

    /// The default cache runs two builds and lets eight wait: of twelve points asked for at once,
    /// ten are built and two are turned back.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_default_cache_runs_two_and_lets_eight_wait() {
        let cache: Arc<Cache<Fake>> = Arc::new(Cache::default());
        let mut asking = Vec::new();
        for seq in 0..12_u64 {
            let cache = cache.clone();
            asking.push(tokio::spawn(async move {
                ask(&cache, seq, 1, 100).await.is_ok()
            }));
        }
        let mut built = 0;
        for task in asking {
            if task.await.unwrap() {
                built += 1;
            }
        }
        assert_eq!(built, 10);
    }

    /// A build that fails is not kept, every one who waited for it is told why, and the next to ask
    /// builds again.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_build_that_fails_is_not_kept() {
        let cache: Arc<Cache<Fake>> = Arc::new(Cache::default());
        let mut asking = Vec::new();
        for _ in 0..3 {
            let cache = cache.clone();
            asking.push(tokio::spawn(async move {
                cache
                    .get_or_build(&id("p"), &id("m"), 1, || async {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        Err(Refusal::Bad("no".to_owned()))
                    })
                    .await
            }));
        }
        for task in asking {
            match task.await.unwrap() {
                Err(Refusal::Bad(words)) => assert_eq!(words, "no"),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(cache.held(), (0, 0));
        assert_eq!(cache.pending(), 0, "and nothing is left waiting");
        let made = ask(&cache, 1, 5, 0).await.unwrap();
        assert_eq!(made.0, 5);
        assert_eq!(cache.rebuilds(), 1, "only the build that finished counts");
        // A failure of the store is told as one.
        let failed = cache
            .get_or_build(&id("p"), &id("m"), 2, || async {
                Err(Refusal::Failed(StoreError::Unavailable("down".to_owned())))
            })
            .await;
        assert!(matches!(
            failed,
            Err(Refusal::Failed(StoreError::Unavailable(words))) if words == "down"
        ));
    }

    /// A build whose task is lost (it panicked) leaves nothing pending: those who waited are told it
    /// stopped, and the next to ask builds.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_build_that_panics_leaves_nothing_pending() {
        let cache: Cache<Fake> = Cache::default();
        let lost = cache
            .get_or_build(&id("p"), &id("m"), 1, || async {
                let nothing: Option<Fake> = std::hint::black_box(None);
                Ok(nothing.expect("a build that fails badly"))
            })
            .await;
        match lost {
            Err(Refusal::Failed(StoreError::Unavailable(words))) => {
                assert!(
                    words.starts_with("the work on a version stopped"),
                    "{words}"
                );
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(cache.pending(), 0);
        assert_eq!(cache.held(), (0, 0));
        ask(&cache, 1, 5, 0).await.unwrap();
        assert_eq!(cache.held(), (1, 5));
    }

    /// Requests that are dropped while their builds run do not stop the builds, free their places
    /// early, or throw away what they build: twenty asks for ten points, each dropped after a moment,
    /// give ten builds, never more than two at once, all kept, and nothing left pending.
    #[tokio::test(flavor = "multi_thread")]
    async fn requests_dropped_mid_build_leave_the_builds_to_finish_and_be_kept() {
        let cache: Arc<Cache<Fake>> = Arc::new(Cache::with_limits(100, usize::MAX, 2, 100));
        let (started, running, most) = (
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicUsize::new(0)),
        );
        let mut asking = Vec::new();
        for ask_number in 0..20_u64 {
            let (cache, started, running, most) = (
                cache.clone(),
                started.clone(),
                running.clone(),
                most.clone(),
            );
            asking.push(tokio::spawn(async move {
                let (project, model) = (id("p"), id("m"));
                let request =
                    cache.get_or_build(&project, &model, ask_number % 10, move || async move {
                        started.fetch_add(1, Ordering::SeqCst);
                        let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(now, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(150)).await;
                        running.fetch_sub(1, Ordering::SeqCst);
                        Ok(Fake(7))
                    });
                // The request is given up after a moment: its future is dropped.
                tokio::time::timeout(Duration::from_millis(30), request)
                    .await
                    .is_err()
            }));
        }
        for task in asking {
            assert!(
                task.await.unwrap(),
                "every request was dropped before its build ended"
            );
        }
        // The builds go on without them: ten of them, two at a time.
        let mut waited = 0;
        while cache.rebuilds() < 10 && waited < 100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            waited += 1;
        }
        assert_eq!(cache.rebuilds(), 10, "every point was built, once");
        assert_eq!(
            started.load(Ordering::SeqCst),
            10,
            "and never started twice"
        );
        assert_eq!(
            most.load(Ordering::SeqCst),
            2,
            "never more than two at a time"
        );
        assert_eq!(cache.held(), (10, 70), "every result was kept");
        assert_eq!(
            cache.pending(),
            0,
            "and no point is left waiting for a build that is over"
        );
        let before = started.load(Ordering::SeqCst);
        for seq in 0..10 {
            ask(&cache, seq, 7, 0).await.unwrap();
        }
        assert_eq!(
            started.load(Ordering::SeqCst),
            before,
            "asked for again, none is built"
        );
    }

    /// A point that is kept is found at once, and one that is being built, failed, or is not there is
    /// not.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_kept_point_is_found_and_the_others_are_not() {
        let cache: Arc<Cache<Fake>> = Arc::new(Cache::with_limits(2, usize::MAX, 2, 100));
        assert!(cache.peek(&id("p"), &id("m"), 1).is_none());
        let slow = {
            let cache = cache.clone();
            tokio::spawn(async move { ask(&cache, 1, 3, 200).await })
        };
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(
            cache.peek(&id("p"), &id("m"), 1).is_none(),
            "one being built is not found"
        );
        let built = slow.await.unwrap().unwrap();
        let found = cache.peek(&id("p"), &id("m"), 1).unwrap();
        assert!(Arc::ptr_eq(&built, &found));
        assert!(
            cache.peek(&id("p"), &id("other"), 1).is_none(),
            "another model's point is another"
        );
        assert!(
            cache.peek(&id("q"), &id("m"), 1).is_none(),
            "and so is another project's"
        );
        assert!(cache.peek(&id("p"), &id("m"), 2).is_none());
        // Finding a point makes it the newest use: with room for two, the third built pushes out
        // the one not looked at.
        ask(&cache, 2, 3, 0).await.unwrap();
        assert!(cache.peek(&id("p"), &id("m"), 1).is_some());
        ask(&cache, 3, 3, 0).await.unwrap();
        assert!(
            cache.peek(&id("p"), &id("m"), 1).is_some(),
            "the one looked at stayed"
        );
        assert!(
            cache.peek(&id("p"), &id("m"), 2).is_none(),
            "the one not looked at went"
        );
        let failed = cache
            .get_or_build(&id("p"), &id("m"), 8, || async { Err(Refusal::NotFound) })
            .await;
        assert!(matches!(failed, Err(Refusal::NotFound)));
        assert!(
            cache.peek(&id("p"), &id("m"), 8).is_none(),
            "a failed build is not found"
        );
    }
}
