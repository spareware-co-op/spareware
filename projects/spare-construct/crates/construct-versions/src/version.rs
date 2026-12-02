//! A version: one point of a project's log that a person or the log's rhythm has marked.

use serde::{Deserialize, Serialize};
use unicode_general_category::{GeneralCategory, get_general_category};

/// The command a person sends to name the model as it stands: `{ "comment": "..." }`.
pub const SAVE_COMMAND: &str = "version.save";
/// The command that sets a model's automatic versions: `{ "gap_minutes": n, "count": n }`.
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
/// Whether a character is one the comment may not hold: a control character (`Cc`, a line break
/// among them), a line or paragraph separator (`Zl`, `Zp`: U+2028 and U+2029 break a line as a
/// newline does), a format character (`Cf`: a text-direction override, a zero-width space or
/// joiner, a byte-order mark), or a code point no Unicode version has given a character yet
/// (`Cn`: it shows nothing now, and what it will show is not ours to say). The Unicode general
/// categories come from `unicode-general-category` (Apache-2.0), never from a table written here.
fn is_hidden_control(c: char) -> bool {
    matches!(
        get_general_category(c),
        GeneralCategory::Control
            | GeneralCategory::LineSeparator
            | GeneralCategory::ParagraphSeparator
            | GeneralCategory::Format
            | GeneralCategory::Unassigned
    )
}

/// Whether a character shows ink of its own: a letter, a number, a punctuation mark or a symbol.
/// A space, a mark that needs a base, and every control or format character show nothing.
fn is_visible(c: char) -> bool {
    use GeneralCategory as G;
    matches!(
        get_general_category(c),
        G::UppercaseLetter
            | G::LowercaseLetter
            | G::TitlecaseLetter
            | G::ModifierLetter
            | G::OtherLetter
            | G::DecimalNumber
            | G::LetterNumber
            | G::OtherNumber
            | G::ConnectorPunctuation
            | G::DashPunctuation
            | G::OpenPunctuation
            | G::ClosePunctuation
            | G::InitialPunctuation
            | G::FinalPunctuation
            | G::OtherPunctuation
            | G::MathSymbol
            | G::CurrencySymbol
            | G::ModifierSymbol
            | G::OtherSymbol
    )
}

/// A named version's comment as it is kept: trimmed, with at least one visible character (a
/// comment of only spaces, or only zero-width characters, says nothing and is empty), at most
/// [`MAX_COMMENT_CHARS`] characters, and none of the characters that show nothing or move the
/// text: no control character and no line or paragraph separator (so it cannot hold a line
/// break), no format character (so it cannot hold a text-direction override or a zero-width
/// character; the zero-width joiners that glue some emoji and some scripts together are format
/// characters too, so a comment cannot hold them either) and no unassigned code point.
///
/// This is what the command checks when a version is saved. The fold does not check an entry again
/// (it takes a saved comment as written), so a change to these rules never changes a version the
/// log has already made.
///
/// # Errors
///
/// What is wrong with it, in words a person can act on.
pub fn clean_comment(text: &str) -> Result<String, String> {
    let text = text.trim();
    if !text.chars().any(is_visible) {
        return Err("Say what this version is for: type a comment.".to_owned());
    }
    if text.chars().count() > MAX_COMMENT_CHARS {
        return Err(format!(
            "A version's comment can be at most {MAX_COMMENT_CHARS} characters."
        ));
    }
    if text.chars().any(is_hidden_control) {
        return Err("A version's comment can't hold a line break, a control character, or a character that shows nothing (such as a zero-width space or a text-direction mark).".to_owned());
    }
    Ok(text.to_owned())
}
