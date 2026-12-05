//! Close: the first point of the chain being drawn, so that its last segment ends where the first
//! began.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, find, found, mm, wall};
use construct_snap::Class;

#[test]
fn the_first_point_of_the_chain_closes_it() {
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    let mut ask = common::ask(mm(5, 5), 50 * MM, &["close", "end"]);
    // Nothing drawn yet: only the wall's end.
    assert_eq!(found(&find(items.clone(), &ask)), vec![("end", [0, 0])]);
    // The chain began at the wall's end: one snap there, close first and the end named.
    ask.first = Some(mm(0, 0));
    let snaps = find(items.clone(), &ask);
    assert_eq!(found(&snaps), vec![("close", [0, 0])]);
    assert_eq!(snaps[0].name, "Close");
    assert_eq!(snaps[0].also, vec!["end"]);
    assert_eq!(snaps[0].class, Class::Point);
    assert_eq!(snaps[0].items, vec![0]);
    // A first point on no item is found all the same, after the nearer end; one out of reach is
    // not.
    ask.first = Some(mm(20, 30));
    let snaps = find(items.clone(), &ask);
    assert_eq!(
        found(&snaps),
        vec![("end", [0, 0]), ("close", [20 * MM, 30 * MM])]
    );
    assert_eq!(snaps[1].items, Vec::<usize>::new());
    ask.first = Some(mm(60, 0));
    assert_eq!(found(&find(items, &ask)), vec![("end", [0, 0])]);
}
