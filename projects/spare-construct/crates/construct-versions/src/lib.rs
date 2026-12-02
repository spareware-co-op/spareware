//! Spare Construct: versions of a model, read from the project's edit log (job 19.1, piece A123).
//!
//! A version is a point in a project's log, its sequence number: the model as every entry up to
//! and including that number made it. Nothing is copied: the log is the truth and is never
//! erased, so every point in it can be rebuilt (the server does, through the regenerator it
//! already has), and a version is only a name for one of those points.
//!
//! - [`Version`]: one point, with who made it, when (the log's own time, never a clock), its
//!   comment, and whether a person named it ([`Kind::Named`]) or the log's own rhythm did
//!   ([`Kind::Automatic`], and [`Why`]: a quiet gap or a count of edits).
//! - [`Settings`]: a model's two settings for its automatic versions: how many minutes of quiet
//!   in its edits end a stretch of work, and how many edits make a stretch long enough; either
//!   off at 0. They are read out of the log in log order ([`SETTINGS_COMMAND`], which targets the
//!   model), so a change of setting never moves or erases an earlier automatic version, and a
//!   person who may edit one model cannot change another's.
//! - [`Fold`]: the rule that finds every version, named and automatic. It is fed the log's entries in
//!   order ([`Fold::see`]) and says which versions each one makes: a `version.save` entry is a named
//!   version (its author, its time and its comment are the entry's own), and the quiet gaps and counts
//!   of edits make the automatic ones. It reads the entries and nothing else, so the same log gives
//!   the same versions on every machine and on every rerun, a replayed log gives back every version,
//!   and feeding the log in two halves gives what feeding it whole does (its state is data, stored by
//!   the server beside the log, and can always be made again from the log).
//! - [`clean_comment`]: what a named version's comment may be: some visible text, with no control,
//!   separator or format character (Unicode general categories, from `unicode-general-category`).
//!
//! Promises: no clock, no random number, no hash-map order; every refusal is a value in plain
//! words; nothing panics. Nothing here touches a store or the edit log's commands:
//! construct-api's `cloud::versions` is the commands and the index of versions, and the server
//! opens a version.
//! Depends on kit-ops (a log entry), `serde`, `serde_json` and `unicode-general-category` (Apache-2.0).
//! Nothing here is interim.
//!
//! Not built here (jobs 19.2 to 19.4): restoring a model to a version as new edits, comparing two
//! versions, and scheduled backups of one project.

mod fold;
mod settings;
mod version;

pub use fold::{Fold, counts_as_edit};
pub use settings::{DEFAULT_COUNT, DEFAULT_GAP_MINUTES, MAX_COUNT, MAX_GAP_MINUTES, Settings};
pub use version::{
    Kind, MAX_COMMENT_CHARS, SAVE_COMMAND, SETTINGS_COMMAND, Version, Why, clean_comment,
};
