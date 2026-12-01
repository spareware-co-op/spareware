//! A version: one point of a project's log that a person or the log's rhythm has marked.

use serde::{Deserialize, Serialize};

/// The command a person sends to name the model as it stands: `{ "comment": "..." }`.
pub const SAVE_COMMAND: &str = "version.save";
/// The command that sets the project's automatic versions: `{ "gap_minutes": n, "count": n }`.
pub const SETTINGS_COMMAND: &str = "version.settings";
/// The longest comment, in characters.
pub const MAX_COMMENT_CHARS: usize = 200;

/// Who marked the point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A person saved it, with a comment, as a sync with a comment is saved.
    Named,
    /// The log's own rhythm marked it ([`Why`]).
    Automatic,
}

/// Which rule marked an automatic version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The model had been quiet for the project's gap: this is how it stood before work began
    /// again, as the last edit of the stretch left it.
    Gap,
    /// The stretch of work reached the project's count of edits: this is how it stood at the last
    /// of them.
    Count,
}

/// One version of one model. `seq` is the log number whose entry is the last the model is built
/// from; the people and times are the log's own, as they were written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Version {
    /// The log number: the model as every entry up to and including this one made it.
    pub seq: u64,
    /// The model, by its permanent ID.
    pub model: String,
    /// The person who made it: whoever saved it, or whoever made the edit it stands at.
    pub by: String,
    /// When, by the log's time in milliseconds: the entry's own, never a clock read later.
    pub at_ms: u64,
    /// Named by a person, or marked by the log's rhythm.
    pub kind: Kind,
    /// The rule that marked an automatic version; none for a named one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
    /// A named version's comment; an automatic version has none.
    pub comment: String,
}

impl Version {
    /// A version a person named.
    #[must_use]
    pub fn named(seq: u64, model: &str, by: &str, at_ms: u64, comment: String) -> Self {
        Self {
            seq,
            model: model.to_owned(),
            by: by.to_owned(),
            at_ms,
            kind: Kind::Named,
            why: None,
            comment,
        }
    }

    /// A version the log's rhythm marked.
    #[must_use]
    pub fn automatic(seq: u64, model: &str, by: &str, at_ms: u64, why: Why) -> Self {
        Self {
            seq,
            model: model.to_owned(),
            by: by.to_owned(),
            at_ms,
            kind: Kind::Automatic,
            why: Some(why),
            comment: String::new(),
        }
    }
}

/// A named version's comment as it is kept: trimmed, not empty, at most
/// [`MAX_COMMENT_CHARS`] characters, and no control character (a line break among them).
///
/// # Errors
///
/// What is wrong with it, in words a person can act on.
pub fn clean_comment(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Say what this version is for: type a comment.".to_owned());
    }
    if text.chars().count() > MAX_COMMENT_CHARS {
        return Err(format!(
            "A version's comment can be at most {MAX_COMMENT_CHARS} characters."
        ));
    }
    if text.chars().any(char::is_control) {
        return Err(
            "A version's comment can't hold a line break or another control character.".to_owned(),
        );
    }
    Ok(text.to_owned())
}
