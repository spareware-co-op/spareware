//! Versions of a model, through the edit log (job 19.1, piece A123, CON-A12 history): the two
//! commands, and the index that lists a model's versions.
//!
//! A version is a point in the project's log: the model as every entry up to and including its
//! number made it. Nothing of the model is copied. What is stored is only the list of marked
//! points, beside the log, and the log is never erased, so a point can always be built again.
//!
//! | Command | Arguments | What it does |
//! | --- | --- | --- |
//! | `version.save` | `comment` | Names the model as it stands: the entry is the version, and its row is written beside the log with the person, the log's time and the comment |
//! | `version.settings` | `gap_minutes`, `count` | Sets the project's two rules for automatic versions (0 turns a rule off); read out of the log in order, so it never moves a version already marked |
//!
//! Both go through the same log with the same access check as any edit of the model
//! (`model.edit`), and neither is a step a person can undo: a saved version stays saved, and the
//! way back from a mistake is a later version, not an undo. Neither changes a record, so neither
//! changes the model or any shape.
//!
//! The automatic versions are found by [`construct_versions::Fold`] over the log's entries in
//! order. [`catch_up`] feeds it the entries it has not seen, and writes the versions they make
//! and the fold's state in one transaction, so the index is a function of the log: delete it and
//! it comes back the same, and two servers catching up at once write the same rows. It runs
//! whenever the list is read ([`list`]), so the list is never behind the log.
//!
//! The rows, all under the project (`FORMAT.md` of construct-versions has them):
//!
//! | Key | Value |
//! | --- | --- |
//! | `versionpoint/<model>/<seq, 20 digits>` | the [`Version`], as JSON; the keys sort by log number |
//! | `versionindex` | `{ through, fold }`: how far the log has been read, and the fold's state |
//!
//! Refused, in words: a comment that is empty, long, or holds a control character; settings out
//! of range or of the wrong shape; a model that is not there. Nothing here reads a clock: a
//! version's time is the log entry's, set by the orderer.

use crate::cloud::tool::Tool;
use construct_model::keys::Place;
use construct_model::rows::Model;
use construct_versions::{Fold, SAVE_COMMAND, SETTINGS_COMMAND, Settings, Version, clean_comment};
use kit_core::Id;
use kit_ops::Edit;
use kit_store::{Key, Kv, Prefix, Scope, StoreError, Txn, read_row, scan_rows, to_row};
use kit_sync::{Applied, Context, Outcome, read_log};
use serde::{Deserialize, Serialize};

/// Entries the index reads in one transaction.
const BATCH: u64 = 512;
/// Times a catch-up starts again after another writer got there first.
const TRIES: usize = 20;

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
        context: &Context<'_>,
        edit: &Edit,
        _claim_ms: u64,
    ) -> Result<Outcome, StoreError> {
        match edit.cmd.as_str() {
            SAVE_COMMAND => save(txn, project, context, edit).await,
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

async fn save<T: Txn>(
    txn: &mut T,
    project: &Id,
    context: &Context<'_>,
    edit: &Edit,
) -> Result<Outcome, StoreError> {
    let args: Save = match serde_json::from_value(edit.args.clone()) {
        Ok(args) => args,
        Err(_) => {
            return Ok(Err(
                "A version is saved with a comment: the words that say what it is for.".to_owned(),
            ));
        }
    };
    let comment = match clean_comment(&args.comment) {
        Ok(comment) => comment,
        Err(words) => return Ok(Err(words)),
    };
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
    // The entry this command becomes is the next in the log: that is the version's point.
    let seq = context.head.saturating_add(1);
    let version = Version::named(
        seq,
        edit.target.as_str(),
        edit.person.as_str(),
        context.now_ms,
        comment,
    );
    txn.put(point_key(project, &edit.target, seq), to_row(&version)?)
        .await?;
    Ok(Ok(Applied::default()))
}

/// `version.settings`: checked here so that a refusal is in the entry; read out of the log by the
/// fold.
fn settings(args: &serde_json::Value) -> Outcome {
    Settings::from_args(args).map(|_| Applied::default())
}

/// How far the index has read the log, and the fold's state there.
#[derive(Serialize, Deserialize)]
struct Index {
    through: u64,
    fold: Fold,
}

/// Reads one batch of the log the index has not seen, and writes the versions it makes and the
/// index; whether there was one.
async fn step<T: Txn>(txn: &mut T, project: &Id, batch: u64) -> Result<bool, StoreError> {
    let scope = Scope::Project(project.clone());
    let index: Option<Index> = read_row(txn, &index_key(project)).await?;
    let (through, mut fold) = index.map_or_else(|| (0, Fold::new()), |i| (i.through, i.fold));
    let head: u64 = read_row(txn, &scope.head()).await?.unwrap_or(0);
    if through >= head {
        return Ok(false);
    }
    let to = head.min(through.saturating_add(batch));
    for entry in read_log(txn, &scope, through, to).await? {
        for version in fold.see(&entry) {
            let model = Id::parse(&version.model)
                .map_err(|e| StoreError::Damaged(format!("a model's ID in the log: {e}")))?;
            txn.put(point_key(project, &model, version.seq), to_row(&version)?)
                .await?;
        }
    }
    txn.put(index_key(project), to_row(&Index { through: to, fold })?)
        .await?;
    Ok(true)
}

/// Brings a project's index of versions up to the end of its log, so that every automatic
/// version the log makes is written.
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
    let mut failures = 0_usize;
    loop {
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
            return Ok(());
        }
        match txn.commit().await {
            Ok(()) => failures = 0,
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

/// A model's versions, newest first, and the project's settings, with the index brought up to the
/// end of the log first.
///
/// # Errors
///
/// A [`StoreError`] when the store fails or a row cannot be read.
pub async fn list<K: Kv>(
    kv: &K,
    project: &Id,
    model: &Id,
) -> Result<(Settings, Vec<Version>), StoreError> {
    catch_up(kv, project).await?;
    let mut snapshot = kv.snapshot().await?;
    let index: Option<Index> = read_row(&mut snapshot, &index_key(project)).await?;
    let settings = index.map_or(Settings::DEFAULT, |index| index.fold.settings());
    let mut versions: Vec<Version> = scan_rows(&mut snapshot, &points(project, model)).await?;
    versions.reverse();
    Ok((settings, versions))
}

/// The version of a model at log number `seq`, if it is one, with the index brought up to the end
/// of the log first.
///
/// # Errors
///
/// A [`StoreError`] when the store fails or the row cannot be read.
pub async fn find<K: Kv>(
    kv: &K,
    project: &Id,
    model: &Id,
    seq: u64,
) -> Result<Option<Version>, StoreError> {
    catch_up(kv, project).await?;
    let mut snapshot = kv.snapshot().await?;
    read_row(&mut snapshot, &point_key(project, model, seq)).await
}
