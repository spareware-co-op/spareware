//! Spare Construct: object snaps (CON-A3-F3-P1, plan job 25.2): the exact grid points a pointer
//! snaps to while a person draws, picks or moves.
//!
//! A view's items ([`Item`]: a point, a segment, an arc or a circle, each part of an element, a
//! grid line, a level or a reference plane, by [`Of`]) are made into a [`Scene`] once; as the
//! pointer moves the page asks it ([`Ask`]: the pointer, the reach, the last point picked, the
//! tracking lines, the kinds switched on) and is given every [`Snap`] within reach, best first.
//! Map: projects/spare-construct/ARCHITECTURE.md, "Rendering and front end" (picking and
//! snapping); the choices are in notes/CON-A3-F3-P1-object-snaps.md.
//!
//! - The kinds ([`KINDS`], [`Kind`]): endpoint, midpoint, centre, quadrant, intersection,
//!   perpendicular, tangent, point, tracking, nearest, grid, level and reference plane. Each lives
//!   in its own file under `kinds/`, holding its name, its two override keys, its glyph
//!   ([`Stroke`]) and the one function that finds its points; the ordered list names each once.
//!   Adding a kind is a file and two lines in `kinds/mod.rs`; the page reads the list and needs
//!   nothing new.
//! - Ranking ([`Class`]): a particular point (an end, a crossing) before any point along a curve,
//!   then the nearer to the pointer, then the list's order (`find.rs`).
//! - Exact points: every point is the nearest grid step (1/6,400 mm) to the true point, a half
//!   rounding up, found in whole numbers of any size (`exact.rs`, `geom.rs`): crossings of lines
//!   are rational; where a line meets a circle, where two circles meet, a circle's point nearest a
//!   point and a tangent's point share one square root, whose sign and floor are found exactly.
//!   An arc's middle is the one point found through angles (construct-dimensions' proved `trig`):
//!   within half a step and 2^-60 of a step.
//! - Increments by zoom ([`Increments`], [`incremented`], [`on_grid`], [`MIN_PIXELS`]): where the
//!   pointer goes when no snap is within reach: whole length increments and angle increments from
//!   the point drawn from, chosen by how large they are on screen.
//! - The page's JSON ([`find_json`], [`scene_json`], [`ask_json`], [`kinds_json`],
//!   [`increment_json`]): text in and out for the browser's package.
//!
//! Promises: pure functions over the types here; no float, no clock, no random number and no
//! hash-map order, so the same question gives the same answer on every machine and run; every
//! input is checked where it is made and refused in words ([`SnapError`]); nothing panics; every
//! coordinate within the kernel's limit (construct-grids' `LIMIT`, 171.8 km). Builds for the
//! browser (no store, no threads). Depends on construct-grids (points in plan, the limit),
//! construct-params (lengths, angles), construct-dimensions (its `trig`), num-bigint and
//! num-integer (MIT OR Apache-2.0, pinned) for whole numbers of any size, and serde with
//! `serde_json` for the JSON.
//!
//! Not here: what is drawn, the keys typed and the settings kept (the page's snap service, the next
//! piece of job 25.2); where each element's items come from (each tool gives its own); the work
//! plane's grid (job 25.10); snapping in 3D (job 25.11).

mod error;
mod exact;
mod find;
mod geom;
mod increments;
mod item;
mod json;
mod kind;
mod kinds;

pub use error::SnapError;
pub use find::{Ask, Scene, Snap};
pub use increments::{Increments, MIN_PIXELS, Stepped, incremented, on_grid};
pub use item::{END_TOLERANCE, Item, MOST_DIRECTION, Of, Shape, Track};
pub use json::{ask_json, find_json, increment_json, kinds_json, scene_json};
pub use kind::{Class, Kind, Stroke};
pub use kinds::KINDS;
