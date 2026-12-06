//! A report as an issue in the co-op's private tracker (piece A152): what the issue says, the
//! labels it carries and reads back, and what the sender sees when it is labelled or closed.

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_report::{
    FEEDBACK_LABEL, FIXED_IN, Failure, Kind, PROBLEM_LABEL, REPORT_LABEL, REPRODUCED_LABEL, Replay,
    Report, State, Stored, Topic, fenced, fixed_in, labels, titled, tracker_issue,
};

/// A report of a value turned back, with words that would mention someone and break a fence.
fn problem(summary: &str, words: &str) -> Report {
    Report {
        format: 1,
        kind: Kind::Problem,
        summary: summary.to_owned(),
        words: words.to_owned(),
        topic: None,
        failure: Some(Failure::refused(
            "element.param",
            "Sill height takes a length, such as 900 mm.",
        )),
        place: None,
        elements: Vec::new(),
        edits: Vec::new(),
        program: None,
        browser: None,
        page_errors: Vec::new(),
        server_log: Vec::new(),
        screenshot: None,
    }
}

fn feedback(topic: Option<Topic>, summary: &str, words: &str) -> Report {
    Report {
        kind: Kind::Feedback,
        topic,
        failure: None,
        ..problem(summary, words)
    }
}

fn replay(reproduced: bool) -> Replay {
    Replay {
        engine: "stand-in 1".to_owned(),
        reproduced,
        code: None,
        words: None,
        steps: Vec::new(),
        note: None,
    }
}

fn names(labels: &[&str]) -> Vec<String> {
    labels.iter().map(|&label| label.to_owned()).collect()
}

fn fixed(version: &str) -> State {
    State::Fixed {
        version: version.to_owned(),
    }
}

#[test]
fn a_fixed_label_names_its_version_in_any_case() {
    assert_eq!(fixed_in("fixed in 1.4.2"), Some("1.4.2".to_owned()));
    assert_eq!(fixed_in(" Fixed In  2 "), Some("2".to_owned()));
    assert_eq!(
        fixed_in(&format!("{FIXED_IN}0.2+abc")),
        Some("0.2+abc".to_owned())
    );
    for label in [
        "fixed",
        "fixed in ",
        "fixed in  \t",
        "fixed on 2",
        "reproduced",
        "fixed in 1\u{7}",
    ] {
        assert_eq!(fixed_in(label), None, "{label:?}");
    }
    let longest = "9".repeat(100);
    assert_eq!(
        fixed_in(&format!("fixed in {longest}")),
        Some(longest.clone())
    );
    assert_eq!(fixed_in(&format!("fixed in {longest}9")), None);
}

#[test]
fn an_issue_is_labelled_a_report_and_its_kind() {
    let (mut stored, _) = Stored::received(1, "anna", 0, problem("S", ""));
    assert_eq!(labels(&stored), names(&[REPORT_LABEL, PROBLEM_LABEL]));
    stored.replayed(replay(true));
    assert_eq!(
        labels(&stored),
        names(&["report", "problem", REPRODUCED_LABEL])
    );
    let (idea, _) = Stored::received(2, "anna", 0, feedback(Some(Topic::Views), "S", ""));
    assert_eq!(labels(&idea), names(&[REPORT_LABEL, FEEDBACK_LABEL]));
    assert_eq!(names(&[FEEDBACK_LABEL]), names(&["feedback"]));
}

#[test]
fn an_issues_labels_and_closing_are_what_the_sender_sees() {
    let (mut stored, _) = Stored::received(3, "anna", 0, problem("S", ""));
    // Open with no labels: as it was.
    assert!(!stored.follow(&[], false));
    assert_eq!(stored.state, State::Received);
    // Labelled reproduced, in any case.
    assert!(stored.follow(&names(&["bug", " Reproduced "]), false));
    assert_eq!(stored.state, State::Reproduced);
    assert!(!stored.follow(&names(&["reproduced"]), false));
    // The label taken off, it is received again.
    assert!(stored.follow(&[], false));
    assert_eq!(stored.state, State::Received);
    // Closed, even with the reproduced label; opened again, received.
    assert!(stored.follow(&names(&["reproduced"]), true));
    assert_eq!(stored.state, State::Closed);
    assert!(!stored.follow(&[], true));
    assert!(stored.follow(&[], false));
    assert_eq!(stored.state, State::Received);
    // Fixed in a version, open or closed; another version moves it; no version keeps it fixed.
    assert!(stored.follow(&names(&["reproduced", "fixed in 1.4.2"]), false));
    assert_eq!(stored.state, fixed("1.4.2"));
    assert!(!stored.follow(&names(&["Fixed in 1.4.2"]), true));
    assert!(stored.follow(&names(&["fixed in 1.5"]), true));
    assert_eq!(stored.state, fixed("1.5"));
    assert!(!stored.follow(&[], true));
    assert!(!stored.follow(&names(&["reproduced"]), false));
    assert_eq!(stored.state, fixed("1.5"));
    // A report the replay reproduced stays reproduced while its issue is open.
    let (mut replayed, _) = Stored::received(4, "anna", 0, problem("S", ""));
    replayed.replayed(replay(true));
    assert!(!replayed.follow(&[], false));
    assert_eq!(replayed.state, State::Reproduced);
    assert!(replayed.follow(&[], true));
    assert_eq!(replayed.state, State::Closed);
    assert_eq!(State::Closed.words(), "Closed");
}

#[test]
fn a_fence_shows_what_it_holds_as_typed() {
    assert_eq!(fenced("plain"), "```text\nplain\n```\n");
    assert_eq!(fenced(""), "```text\n\n```\n");
    assert_eq!(fenced("a ``` b"), "````text\na ``` b\n````\n");
    assert_eq!(fenced("a ` b `` c"), "```text\na ` b `` c\n```\n");
    assert_eq!(fenced("`````"), "``````text\n`````\n``````\n");
    assert_eq!(fenced("x ````\n``"), "`````text\nx ````\n``\n`````\n");
}

#[test]
fn a_title_names_its_report() {
    assert_eq!(titled("Report 12: The wall won't join"), Some(12));
    assert_eq!(titled("Report 12"), Some(12));
    assert_eq!(titled("Report 7:"), Some(7));
    for title in [
        "Report 12x",
        "Report 012",
        "Report : x",
        "Report",
        "report 12",
        "A Report 12",
        "Report 12 : x",
        "Report 99999999999999999999999",
    ] {
        assert_eq!(titled(title), None, "{title:?}");
    }
    let (stored, _) = Stored::received(31, "anna", 0, problem("S", ""));
    assert_eq!(titled(&tracker_issue(&stored).title), Some(31));
}

#[test]
fn a_problem_opens_as_an_issue_whose_words_are_text_only() {
    let words = "Ben said @everyone should see this ```\n[a link](https://example.com)";
    let (mut stored, _) =
        Stored::received(7, "anna", 0, problem(" The door won't take it ", words));
    stored.replayed(replay(true));
    let issue = tracker_issue(&stored);
    assert_eq!(issue.title, "Report 7: The door won't take it");
    let code = &stored.report.failure.as_ref().unwrap().code;
    let expected = format!(
        "Report 7 in the co-op's reports store: a problem, from account `anna`. It stands: \
         Reproduced.\n\n\
         What went wrong, as the page showed it: `{code}`\n\
         ```text\nSill height takes a length, such as 900 mm.\n```\n\n\
         The server's replay on `stand-in 1` reproduced it.\n\n\
         The one line:\n```text\nThe door won't take it\n```\n\
         \nWhat they wrote:\n````text\n{words}\n````\n\
         \nLabel this issue `reproduced`, or `fixed in <version>`, and the sender sees it; \
         closed without a version, it shows as closed.\n"
    );
    assert_eq!(issue.body, expected);
}

#[test]
fn feedback_and_an_unreproduced_problem_open_as_they_are() {
    let (idea, _) = Stored::received(8, "anna", 0, feedback(Some(Topic::Views), " ", "  "));
    let issue = tracker_issue(&idea);
    assert_eq!(issue.title, "Report 8");
    let topic = Topic::Views.label();
    assert_eq!(
        issue.body,
        format!(
            "Report 8 in the co-op's reports store: feedback on {topic}, from account `anna`. \
             It stands: Received.\n\n\
             The one line:\n```text\n\n```\n\
             \nLabel this issue `reproduced`, or `fixed in <version>`, and the sender sees it; \
             closed without a version, it shows as closed.\n"
        )
    );
    let (untopical, _) = Stored::received(9, "bo", 0, feedback(None, "S", ""));
    let body = tracker_issue(&untopical).body;
    assert!(
        body.starts_with("Report 9 in the co-op's reports store: feedback, from account `bo`.")
    );
    let (mut missed, _) = Stored::received(10, "anna", 0, problem("S", ""));
    missed.replayed(replay(false));
    let body = tracker_issue(&missed).body;
    assert!(body.contains(
        "\n\nThe server's replay on `stand-in 1` did not reproduce it.\n\nThe one line:"
    ));
    assert!(body.contains("It stands: Received."));
}
