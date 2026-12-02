//! The rule that finds the automatic versions, as a fold over the log's entries in order.
//!
//! For each model the fold keeps the last edit it saw (its log number, time and author) and how
//! many edits there have been since the model's last version of any kind. An edit that arrives
//! after the project's quiet gap, with edits waiting since the last version, makes the model as
//! the last edit left it a version ([`Why::Gap`]); an edit that makes the stretch the project's
//! count long makes the model as that edit leaves it a version ([`Why::Count`]). A person's
//! named version restarts the count (the model is already marked as it stands).
//!
//! A named version is read out of the log the same way: a `version.save` entry that applied is
//! the version, by the entry's author at the entry's time, with the comment the entry carries. So
//! every version of a project, named or automatic, is a function of the log alone, and a log
//! replayed gives them all back; nothing about a version is kept anywhere the log does not hold.
//!
//! The fold reads only the entries it is given, in the order it is given them: their log number,
//! their time, their author, their model, their command and whether they applied. So the
//! automatic versions are a function of the log, the same on every machine, and the fold's state
//! (which is plain data) can be kept beside the log and picked up where it stopped.
//!
//! An entry that applied was checked by the command when it was ordered, under the rules of that
//! day. The fold does not check it again: a rule that changes later (a longer count, a newer
//! Unicode table) must not change a version the log has already made, because FORMAT.md promises
//! that the versions of a log come back the same bytes. So it takes a saved entry's comment and a
//! settings entry's two numbers as they were written, and checks only their types.
//!
//! The settings are a model's own: a `version.settings` entry targets a model, behind the same
//! access check as any edit of that model, so a person who may edit one model cannot change when
//! another model's versions are made.

use crate::settings::Settings;
use crate::version::{SAVE_COMMAND, SETTINGS_COMMAND, Version, Why};
use kit_ops::Entry;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Whether an entry is an edit of its model for the fold: it applied, and it changed what the
/// model holds. A claim, a release, a checkpoint of the server's shapes, a saved version and a
/// package published change nothing the model is built from, so they are not edits.
#[must_use]
pub fn counts_as_edit(entry: &Entry) -> bool {
    entry.failed.is_none() && !entry.changes.is_empty() && entry.cmd != "document.checkpoint"
}

/// The last edit of a model the fold has seen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Last {
    seq: u64,
    at_ms: u64,
    by: String,
}

/// What the fold keeps of one model.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Tracker {
    last: Option<Last>,
    /// Edits since the model's last version, of any kind.
    since: u32,
}

/// The fold's whole state: each model's settings as the log last set them (a model the log has set
/// none for has the defaults), and each model's tracker.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fold {
    model_settings: BTreeMap<String, Settings>,
    models: BTreeMap<String, Tracker>,
}

impl Fold {
    /// A fold that has seen nothing, with the settings every project starts with.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The settings of `model` as the entries seen so far set them: the defaults until an entry
    /// has set them for that model.
    #[must_use]
    pub fn settings(&self, model: &str) -> Settings {
        self.model_settings.get(model).copied().unwrap_or_default()
    }

    /// Takes the next entry of the log, and gives the automatic versions it makes: none, one, or
    /// two (a quiet gap before it and the count it completes).
    pub fn see(&mut self, entry: &Entry) -> Vec<Version> {
        if entry.failed.is_some() {
            return Vec::new();
        }
        let model = entry.target.as_str();
        if entry.cmd == SETTINGS_COMMAND {
            // The command checked the numbers when it was ordered; they are taken as written. An
            // entry whose numbers are not whole numbers is not a setting: it leaves them as they are.
            if let Some(settings) = Settings::as_written(&entry.args) {
                self.model_settings.insert(model.to_owned(), settings);
            }
            return Vec::new();
        }
        if entry.cmd == SAVE_COMMAND {
            self.models.entry(model.to_owned()).or_default().since = 0;
            return named(entry).into_iter().collect();
        }
        if !counts_as_edit(entry) {
            return Vec::new();
        }
        let settings = self.settings(model);
        let tracker = self.models.entry(model.to_owned()).or_default();
        let mut made = Vec::new();
        if let Some(last) = &tracker.last {
            let quiet = entry.orderer_ms.saturating_sub(last.at_ms);
            if settings.gap_minutes > 0 && tracker.since > 0 && quiet >= settings.gap_ms() {
                made.push(Version::automatic(
                    last.seq,
                    model,
                    &last.by,
                    last.at_ms,
                    Why::Gap,
                ));
                tracker.since = 0;
            }
        }
        tracker.since = tracker.since.saturating_add(1);
        tracker.last = Some(Last {
            seq: entry.seq,
            at_ms: entry.orderer_ms,
            by: entry.author.as_str().to_owned(),
        });
        if settings.count > 0 && tracker.since >= settings.count {
            made.push(Version::automatic(
                entry.seq,
                model,
                entry.author.as_str(),
                entry.orderer_ms,
                Why::Count,
            ));
            tracker.since = 0;
        }
        made
    }
}

/// The version a saved entry names: the model as that entry leaves it, by the entry's author at
/// the entry's time, with the comment the entry carries, as it was written. The command checked the
/// comment when it was ordered, under the rules of that day, and a rule that has changed since is
/// not applied to it (see the header); only its type is checked, so an entry whose comment is not
/// text makes no version.
fn named(entry: &Entry) -> Option<Version> {
    let comment = entry.args.get("comment").and_then(Value::as_str)?;
    Some(Version::named(
        entry.seq,
        entry.target.as_str(),
        entry.author.as_str(),
        entry.orderer_ms,
        comment.to_owned(),
    ))
}
