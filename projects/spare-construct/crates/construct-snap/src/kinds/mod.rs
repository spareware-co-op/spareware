//! The kinds of snap, each in its own file, and the one ordered list of them.
//!
//! **Adding a kind** adds its file here, holding one constant [`Kind`] named `KIND` and the
//! function that finds its points, and two lines in this file: its `mod` line and its place in
//! [`KINDS`]. Nothing else changes: the finder asks every kind in the list that the question
//! switches on, and the page reads the list for the settings, the keys and the glyphs.
//!
//! **Order.** Snaps within reach are ranked by their class (a particular point before a point
//! along a curve), then by how near the pointer they are, then by this list's order, then by
//! their point and what they are on. So the list decides only between snaps of one class at one
//! distance, such as an end that is also a crossing: the end is named.

use crate::kind::Kind;

mod along;
mod centre;
mod end;
mod grid;
mod intersection;
mod level;
mod middle;
mod nearest;
mod perpendicular;
mod point;
mod quadrant;
mod reference_plane;
mod tangent;
mod tracking;

/// Every kind of snap, in the order that breaks a tie between two snaps of one class at one
/// distance from the pointer.
pub const KINDS: &[Kind] = &[
    end::KIND,
    middle::KIND,
    centre::KIND,
    quadrant::KIND,
    intersection::KIND,
    perpendicular::KIND,
    tangent::KIND,
    point::KIND,
    tracking::KIND,
    nearest::KIND,
    grid::KIND,
    level::KIND,
    reference_plane::KIND,
];
