//! The kinds of snap built into the crate, each in its own file holding one constant
//! [`crate::Kind`] named `KIND` and the function that finds its points. The build script lists the
//! files (`build.rs`), so adding a kind is adding a file and nothing else: the finder asks every
//! kind the question switches on, and the page reads the list for the settings, the keys and the
//! glyphs.
//!
//! **Order.** Snaps within reach are ranked by their class (a particular point before a point
//! along a curve), then whether they are on the hovered element, then by how near the pointer
//! they are, then by their kinds' ranks (`find.rs`). A kind's rank also names a place several
//! kinds find (a corner is an end, a crossing and a nearest point): the lowest names it, and the
//! others are listed with it.

include!(concat!(env!("OUT_DIR"), "/kinds.rs"));
