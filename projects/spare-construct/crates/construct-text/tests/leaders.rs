//! A leader that follows an element: its stored form, and where its last point is as the element
//! moves.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_params::Length;
use construct_text::{Arrow, Attachment, Leader, TextNote};
use kit_core::Id;

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn mm(mm: i32) -> Length {
    Length::from_mm(mm)
}

fn note_with(leader: Leader) -> TextNote {
    let note = TextNote::new(i("N-1"), i("V-1"), i("ST-1"), (mm(10), mm(20)), "see wall").unwrap();
    note.with_leader(leader).unwrap().0
}

#[test]
fn a_followed_element_is_stored_after_the_points_and_read_back() {
    let leader = Leader::new(vec![(mm(0), mm(0)), (mm(500), mm(300))], Arrow::Filled)
        .unwrap()
        .with_attachment(Some(Attachment::new(i("W-1"), mm(100), mm(-50))));
    let note = note_with(leader.clone());
    let record = note.to_record(&i("DOC-1"));
    let stored = &record.props["@text.leader.1"];
    assert_eq!(
        stored,
        &format!(
            "filled;length:q0:0,length:q0:0;length:q0:{},length:q0:{};@W-1,length:q0:{},length:q0:{}",
            500 * 6400,
            300 * 6400,
            100 * 6400,
            -50 * 6400
        )
    );
    let again = TextNote::from_record(&record).unwrap();
    assert_eq!(again, note);
    assert_eq!(
        again.leaders()[&1].attachment().unwrap().element(),
        &i("W-1")
    );
}

#[test]
fn an_older_record_with_no_following_reads_as_following_none() {
    let leader = Leader::new(vec![(mm(0), mm(0)), (mm(5), mm(5))], Arrow::Open).unwrap();
    let record = note_with(leader).to_record(&i("DOC-1"));
    let again = TextNote::from_record(&record).unwrap();
    assert!(again.leaders()[&1].attachment().is_none());
    assert!(!record.props["@text.leader.1"].contains('@'));
}

#[test]
fn the_last_point_is_the_elements_placement_plus_the_offset_and_the_rest_stay() {
    let leader = Leader::new(
        vec![(mm(0), mm(0)), (mm(40), mm(40)), (mm(500), mm(300))],
        Arrow::Filled,
    )
    .unwrap()
    .with_attachment(Some(Attachment::new(i("W-1"), mm(100), mm(-50))));
    // The wall is at (400, 250): the end is at (500, 200), and the other points have not moved.
    let at = |id: &Id| (id == &i("W-1")).then(|| (mm(400), mm(250)));
    assert_eq!(
        leader.resolved(at),
        [(mm(0), mm(0)), (mm(40), mm(40)), (mm(500), mm(200))]
    );
    // The wall moves 1,000 mm along x: the end goes with it.
    let moved = |id: &Id| (id == &i("W-1")).then(|| (mm(1400), mm(250)));
    assert_eq!(leader.resolved(moved).last(), Some(&(mm(1500), mm(200))));
    // The wall is gone: the leader stays where it was written.
    assert_eq!(leader.resolved(|_| None), leader.points());
}

#[test]
fn a_malformed_following_is_refused_not_repaired() {
    let leader = Leader::new(vec![(mm(0), mm(0)), (mm(5), mm(5))], Arrow::Open).unwrap();
    let mut record = note_with(leader).to_record(&i("DOC-1"));
    for bad in [
        "open;length:q0:0,length:q0:0;length:q0:1,length:q0:1;@W-1,length:q0:1",
        "open;length:q0:0,length:q0:0;length:q0:1,length:q0:1;@,length:q0:1,length:q0:1",
        "open;length:q0:0,length:q0:0;@W-1,length:q0:1,length:q0:1;length:q0:1,length:q0:1",
    ] {
        record
            .props
            .insert("@text.leader.1".to_owned(), bad.to_owned());
        assert!(TextNote::from_record(&record).is_err(), "{bad}");
    }
}
