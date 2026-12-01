//! A model as of one point of its project's log, rebuilt by the regenerator the server already has.
//!
//! The log is the truth and is never erased (note K08), so a point of it is a point a model can be
//! built at again: the records every entry names are kept under their hashes, and the pieces at a
//! point are what the entries up to it left. [`AsOf::build`] takes the model's entries through the
//! point out of the project's own store, with the records they name and the model's own row, folds
//! the pieces as `kit_sync::verify_log` does, and writes all of it into a store of its own
//! ([`crate::scratch`]). Then the same [`Regenerator`] that keeps the project's shapes up to date
//! rebuilds every shape in it from that log, with the same geometry. There is no second rebuilder
//! here: this is the regenerator's own pass over a log that ends at the point. Only the model's
//! own entries are taken, because a model's shapes are built from its own document, so what a
//! version costs follows the model and not the project.
//!
//! The project's own store is only read. What is built is in the scratch store, which is thrown
//! away with the [`AsOf`] (a few are kept, [`Cache`]: a point of the log never changes, so what
//! is built at one never goes stale).
//!
//! What it reads of a version is what the page needs to show one: the model as a package file
//! holds it ([`AsOf::package`], the very function a publish reads the live model with) and an
//! element's parameters ([`AsOf::element`], the very function a person's request for the live
//! element uses). Both read the rebuilt store.
//!
//! Depends on the regenerator, the kit's log reader and the scratch store. Nothing here is
//! interim.

use crate::scratch::{Scratch, ScratchFiles};
use crate::service::{PackageFile, Refusal, element_view, package_of};
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_regen::parameters::ElementView;
use construct_regen::regenerator::Regenerator;
use kit_core::Id;
use kit_store::{Key, Kv, Place as KitPlace, Reader, Scope, StoreError, Txn, to_row};
use kit_sync::read_log;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

/// Entries of the log read in one step.
const CHUNK: u64 = 1_024;
/// How many rebuilt points are kept.
const KEEP: usize = 4;

/// A model rebuilt at one point of its project's log.
pub struct AsOf {
    regen: Regenerator<Scratch, ScratchFiles>,
    project: Id,
    model: Id,
}

impl AsOf {
    /// The model `model` of `project` as its log stood through entry `seq`, read from `kv` and built
    /// with `geometry`.
    ///
    /// # Errors
    ///
    /// A [`StoreError`] when the store fails, when `seq` is past the end of the log, or when a
    /// record an entry names is not there.
    pub async fn build<K: Kv>(
        kv: &K,
        geometry: Arc<dyn Geometry>,
        project: &Id,
        model: &Id,
        seq: u64,
    ) -> Result<Self, StoreError> {
        let mut real = kv.snapshot().await?;
        let scope = Scope::Project(project.clone());
        let head: u64 = kit_store::read_row(&mut real, &scope.head())
            .await?
            .unwrap_or(0);
        if seq > head {
            return Err(StoreError::Damaged(format!(
                "the log has {head} entries, and there is no point {seq} in it"
            )));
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
        // A model is a row of its own beside the log (the edition it builds with).
        let key: Key = Place::Model {
            project: project.clone(),
            model: model.clone(),
        }
        .key();
        if let Some(row) = real.get(&key).await? {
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
        let regen = Regenerator::new(scratch, ScratchFiles::default(), geometry)
            .with_bounds(construct_api::cloud::Tools::bounds());
        regen.catch_up_to_head(project).await?;
        Ok(Self {
            regen,
            project: project.clone(),
            model: model.clone(),
        })
    }

    /// The model as a package file holds it at this point: what a publish reads the live model
    /// with, read from the rebuilt store.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when the store fails, or the model is not in the project at this point.
    pub async fn package(&self) -> Result<PackageFile, Refusal> {
        package_of(&self.regen, &self.project, &self.model).await
    }

    /// An element's category, type and parameters at this point: what a request for the live
    /// element reads, read from the rebuilt store.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] when the store fails or there is no such element at this point;
    /// [`Refusal::Bad`] when its stored values cannot be read, saying why.
    pub async fn element(&self, element: &Id) -> Result<ElementView, Refusal> {
        let mut snapshot = self.regen.caught_up(&self.project).await?;
        element_view(&mut snapshot, &self.project, &self.model, element).await
    }
}

/// One rebuilt point, kept: which project, model and log number it is of.
struct Kept {
    project: Id,
    model: Id,
    seq: u64,
    as_of: Arc<AsOf>,
}

impl Kept {
    fn is(&self, project: &Id, model: &Id, seq: u64) -> bool {
        self.project == *project && self.model == *model && self.seq == seq
    }
}

/// The rebuilt points kept, newest last: a point of the log never changes, so one is never stale.
#[derive(Default)]
pub struct Cache {
    kept: Mutex<Vec<Kept>>,
}

impl Cache {
    /// The rebuilt point, when it is kept.
    #[must_use]
    pub fn get(&self, project: &Id, model: &Id, seq: u64) -> Option<Arc<AsOf>> {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.iter()
            .find(|held| held.is(project, model, seq))
            .map(|held| held.as_of.clone())
    }

    /// Keeps a rebuilt point, and lets the oldest go beyond the few kept.
    pub fn put(&self, project: &Id, model: &Id, seq: u64, as_of: Arc<AsOf>) {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|held| !held.is(project, model, seq));
        kept.push(Kept {
            project: project.clone(),
            model: model.clone(),
            seq,
            as_of,
        });
        while kept.len() > KEEP {
            kept.remove(0);
        }
    }
}
