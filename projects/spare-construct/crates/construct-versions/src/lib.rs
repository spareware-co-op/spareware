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
//! - [`Settings`]: the project's two settings for automatic versions: how many minutes of quiet
//!   in a model's edits end a stretch of work, and how many edits make a stretch long enough;
//!   either off at 0. They are read out of the log in log order ([`SETTINGS_COMMAND`]), so a
//!   change of setting never moves or erases an earlier automatic version.
//! - [`Fold`]: the rule that finds the automatic versions. It is fed the log's entries in order
//!   ([`Fold::see`]) and says which automatic versions each one makes. It reads the entries' own
//!   times and nothing else, so the same log gives the same versions on every machine and on
//!   every rerun, and feeding the log in two halves gives what feeding it whole does (its state
//!   is data, stored by the server beside the log, and can always be made again from the log).
//! - [`clean_comment`]: what a named version's comment may be.
//!
//! Promises: no clock, no random number, no hash-map order; every refusal is a value in plain
//! words; nothing panics. Nothing here touches a store or the edit log's commands:
//! construct-api's `cloud::versions` is the commands and the index of versions, and the server
//! opens a version.
//! Depends on kit-core (IDs), kit-ops (a log entry), `serde` and `serde_json`. Nothing here is
//! interim.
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
