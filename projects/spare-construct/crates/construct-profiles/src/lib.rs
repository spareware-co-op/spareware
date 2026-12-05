//! Spare Construct: profiles, the cross-sections members are made from (CON-A4-F6-P1, job 14.1c,
//! piece A126).
//!
//! What a profile is, as data: a closed outline across a member, exact on the kernel's grid, kept
//! in a document as a record of its own kind and named by the members made from it. Its kinds are
//! a rectangle, a circle, an angle, a tee, an I, a hollow box, a person's own outline, and the
//! corner profiles (an angle, a V, a trapezoid and a quarter round) that stand where two members
//! meet at a right angle. A curtain wall type's mullions are made from them (construct-curtain);
//! beams and other swept members (job 18.1) will be, by the same record and the same recipe
//! argument, so nothing here knows which member names a profile. Map:
//! projects/spare-construct/ARCHITECTURE.md, "Building elements"; the stored form is FORMAT.md
//! beside this crate, the decisions notes/CON-A4-F6-P1-member-profiles.md.
//!
//! - `kind` and `kinds`: what a kind of profile is (its word, its sizes as [`Field`]s, how it is
//!   drawn, and the checks every kind holds) and the one list of kinds, each its own file under
//!   `kinds/`. A new kind is a new file and its line in that list; nothing else here or in any
//!   other crate names a kind ([`words`] and [`fields`] say which there are).
//! - [`shape`]: [`Shape`] (what a person gives: a kind and its sizes) and [`Profile`] (checked,
//!   its [`Outline`] worked out: the outer ring, any holes, convex pieces covering it, its box,
//!   its exact area, and its mirror for a corner at a member's other end).
//! - [`stored`]: a profile's text ([`Profile::to_text`], [`Profile::from_text`]).
//! - [`mod@record`]: a profile's record in a document ([`record()`], [`read_record`], [`KIND`]) and
//!   the profiles a member's recipe is handed ([`with_profiles`], [`profile_in`], [`ids_in`],
//!   [`PROFILES_ARG`]).
//! - [`error`]: [`ProfileError`], every refusal as a value.
//!
//! Promises: every length is construct-params' `Length` in the kernel's grid steps; every corner is
//! a whole step and every decision (a ring's turn, whether two edges meet, a convex piece) is the
//! sign of a whole-number determinant; the area is exact; the same profile gives the same bytes;
//! reading refuses anything writing would not give; nothing panics. Nothing here builds a shape:
//! a member's builder puts the outline where the member stands and extrudes it through the
//! kernel's interface. Depends on construct-model (the record and the recipe), construct-params,
//! construct-dimensions (a circle's corners), kit-core, serde and `serde_json`.
//!
//! Interim, each in one module so that replacing it changes that module and no caller: a round
//! profile is a polygon of 48 corners, each the nearest step to its circle ([`round`]), until the
//! kernel's facade extrudes a circle; and a person's own outline is cut into triangles here, by
//! ear cutting on exact signs (`ring`), until the facade offers the kernel's own triangulation.
//!
//! Not here, each with its place: an own outline with holes (a plan row of its own, with its
//! sketching on the page); the page's profile editor and a mullion slot's profile picker (plan row 14.1d); a
//! corner profile at any angle other than a right angle (the corner frame is fixed here); beams
//! (job 18.1).

pub mod error;
mod kind;
mod kinds;
pub mod record;
mod ring;
pub mod round;
pub mod shape;
pub mod stored;

pub use error::ProfileError;
pub use kind::{Field, Holds, LEAST_SIZE, MOST_CORNERS, MOST_SIZE, Size};
pub use kinds::{fields, name_of, words};
pub use record::{
    KIND, PROFILES_ARG, SHAPE_KEY, ids_in, is_record, profile_in, read_record, record,
    with_profiles,
};
pub use shape::{Outline, Profile, Shape};
pub use stored::FORMAT_VERSION;
