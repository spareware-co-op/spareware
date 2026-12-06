//! A report as an issue in the co-op's private tracker (piece A152, plan job 13.9b): what the issue
//! says, the labels the server reads back, and what the sender sees when the issue is labelled or
//! closed. Pure data, like the rest of the crate: the server opens the issue and reads it back
//! (`projects/spare-construct/server/src/report/tracker.rs`).
//!
//! The issue is the co-op's working copy, in a repository only the co-op can read: its title names
//! the report's number, its body says what the sender wrote and where it stands, and the server
//! attaches every part as sent, and the screenshot, beside it. The sender's words, which may hold
//! anything, are shown as text in a fence, never read as Markdown, so nothing they typed can mention
//! anyone or link anywhere.

use crate::report::Kind;
use crate::stored::{Issue, State, Stored, one_line};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// The label every report's issue carries, which the server looks for when it reads them back.
pub const REPORT_LABEL: &str = "report";

/// The label a problem's issue carries beside [`REPORT_LABEL`].
pub const PROBLEM_LABEL: &str = "problem";

/// The label feedback's issue carries beside [`REPORT_LABEL`].
pub const FEEDBACK_LABEL: &str = "feedback";

/// The label that marks a report reproduced.
pub const REPRODUCED_LABEL: &str = "reproduced";

/// The start of the label that marks a report fixed, followed by the version: `fixed in 1.4.2`.
pub const FIXED_IN: &str = "fixed in ";

/// The issue a report was opened as in the co-op's private tracker.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Tracked {
    /// Its number in the tracker.
    pub number: u64,
    /// Its address, for the co-op's people.
    pub address: String,
}

/// The version a label says a report is fixed in, if it is a fixed label: `fixed in <version>`, in
/// any case, the version one short line.
#[must_use]
pub fn fixed_in(label: &str) -> Option<String> {
    let label = label.trim();
    let head = label.get(..FIXED_IN.len())?;
    if !head.eq_ignore_ascii_case(FIXED_IN) {
        return None;
    }
    one_line(label.get(FIXED_IN.len()..)?)
}

/// The labels a report's issue is opened with.
#[must_use]
pub fn labels(stored: &Stored) -> Vec<String> {
    let kind = match stored.report.kind {
        Kind::Problem => PROBLEM_LABEL,
        Kind::Feedback => FEEDBACK_LABEL,
    };
    let mut labels = vec![REPORT_LABEL.to_owned(), kind.to_owned()];
    if stored.state == State::Reproduced {
        labels.push(REPRODUCED_LABEL.to_owned());
    }
    labels
}

impl Stored {
    /// Follows its issue in the tracker, which has `labels` and is `closed` or open: a fixed label
    /// marks it fixed in that version; otherwise a closed issue marks it closed, and an open one
    /// reproduced when it has the reproduced label or the server's replay reproduced it, else
    /// received. A report marked fixed stays fixed unless a label names another version. Whether
    /// its state changed.
    pub fn follow(&mut self, labels: &[String], closed: bool) -> bool {
        let fixed = labels.iter().find_map(|label| fixed_in(label));
        let reproduced = labels
            .iter()
            .any(|label| label.trim().eq_ignore_ascii_case(REPRODUCED_LABEL))
            || self.replay.as_ref().is_some_and(|replay| replay.reproduced);
        let next = match (fixed, &self.state) {
            (Some(version), _) => State::Fixed { version },
            (None, State::Fixed { .. }) => return false,
            (None, _) if closed => State::Closed,
            (None, _) if reproduced => State::Reproduced,
            (None, _) => State::Received,
        };
        if next == self.state {
            return false;
        }
        self.state = next;
        true
    }
}

/// `text` in a fence no run of backticks in it can close, so it shows as typed.
#[must_use]
pub fn fenced(text: &str) -> String {
    let mut longest = 0_usize;
    let mut run = 0_usize;
    for c in text.chars() {
        run = if c == '`' { run.saturating_add(1) } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest.saturating_add(1).max(3));
    format!("{fence}text\n{text}\n{fence}\n")
}

/// The report an issue's title names, as [`tracker_issue`] writes it: `Report 12`, or `Report 12:`
/// and its summary.
#[must_use]
pub fn titled(title: &str) -> Option<u64> {
    let rest = title.strip_prefix("Report ")?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let (digits, after) = rest.split_at_checked(end)?;
    let ends = after.is_empty() || after.starts_with(':');
    if !ends || digits.starts_with('0') {
        return None;
    }
    digits.parse().ok()
}

/// The issue a report is opened as: its number and summary as the title; the kind, the sender's
/// account, where it stands and the failure, then the sender's words in a fence. The parts and
/// the screenshot are attached beside it by the server, which adds their addresses.
#[must_use]
pub fn tracker_issue(stored: &Stored) -> Issue {
    let report = &stored.report;
    let summary = report.summary.trim();
    let title = if summary.is_empty() {
        format!("Report {}", stored.number)
    } else {
        format!("Report {}: {summary}", stored.number)
    };
    let kind = match (report.kind, report.topic) {
        (Kind::Problem, _) => "a problem".to_owned(),
        (Kind::Feedback, Some(topic)) => format!("feedback on {}", topic.label()),
        (Kind::Feedback, None) => "feedback".to_owned(),
    };
    let mut body = format!(
        "Report {} in the co-op's reports store: {kind}, from account `{}`. It stands: {}.\n\n",
        stored.number,
        stored.sender,
        stored.state.words()
    );
    if let Some(failure) = &report.failure {
        let _ = writeln!(
            body,
            "What went wrong, as the page showed it: `{}`",
            failure.code
        );
        body.push_str(&fenced(&failure.words));
        body.push('\n');
    }
    if let Some(replay) = &stored.replay {
        let found = if replay.reproduced {
            "reproduced it"
        } else {
            "did not reproduce it"
        };
        let _ = writeln!(
            body,
            "The server's replay on `{}` {found}.\n",
            replay.engine
        );
    }
    body.push_str("The one line:\n");
    body.push_str(&fenced(summary));
    if !report.words.trim().is_empty() {
        body.push_str("\nWhat they wrote:\n");
        body.push_str(&fenced(report.words.trim()));
    }
    let _ = write!(
        body,
        "\nLabel this issue `{REPRODUCED_LABEL}`, or `{FIXED_IN}<version>`, and the sender sees it; \
         closed without a version, it shows as closed.\n"
    );
    Issue { title, body }
}
