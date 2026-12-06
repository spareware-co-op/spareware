//! Spare Construct: object snaps (CON-A3-F3-P1, plan job 25.2): the exact grid points a pointer
//! snaps to while a person draws, picks or moves.
//!
//! A view's items ([`Item`]: a shape ([`Shape`]), part of an element, a grid line, a level, a
//! reference plane or a pack's own sort ([`Of`]), perhaps of a linked model ([`Link`])) are made
//! into a [`Scene`] once; as the pointer moves the page asks it ([`Ask`]: the pointer, the reach,
//! the chain being drawn, the tracking lines, the hovered element, the view's turn, the kinds
//! switched on) and is given one [`Snap`] for each place within reach, best first.
//! Map: projects/spare-construct/ARCHITECTURE.md, "Rendering and front end" (picking and
//! snapping); the choices are in notes/CON-A3-F3-P1-object-snaps.md.
//!
//! - **Kinds** ([`Kind`], [`KINDS`], [`Kinds`]): close, endpoint, midpoint, centre, quadrant,
//!   intersection, apparent intersection, perpendicular, tangent, point, tracking, parallel,
//!   extension, nearest, grid, level and reference plane. Each lives in its own file under
//!   `kinds/`, holding its name, its two override keys, its rank, its glyph ([`Stroke`]) and the
//!   one function that finds its points; the build script lists the files, so a new kind is a new
//!   file. A caller adds its own kinds through [`Kinds::with`]; each is handed a [`Look`] and
//!   hands back what it [`Found`].
//! - **Shapes** ([`Shape`], [`shapes`]): a point, a segment, a whole line, an arc either way round
//!   and a circle, each in its own file under `shapes/`, listed by the build script. A kind asks
//!   the trait (ends, middle, centre, quadrants, nearest point, feet, tangents, crossings, rays
//!   past the ends), so a new shape (an ellipse, a spline) is a new file and no kind changes.
//! - **Ranking** ([`Class`]): one snap a place, named by the best kind there with the others
//!   listed; a particular point before any point along a curve, then the hovered element's, then
//!   the nearer to the pointer, then the kinds' ranks (`find.rs`).
//! - **Exact points**: every point is the nearest grid step (1/6,400 mm) to the true point, a half
//!   rounding up, found in whole numbers of any size ([`Exact`], `shape.rs`): crossings of lines
//!   are rational; where a line meets a circle, where two circles meet, a circle's point nearest a
//!   point and a tangent's point share one square root, whose sign and floor are found exactly. An
//!   arc's middle, a quadrant in a turned frame and a linked model's turned points are found
//!   through angles (construct-dimensions' proved `trig`): within half a step and 2^-60 of a step,
//!   and exact at whole quarter turns.
//! - **Increments by zoom** ([`Increments`], [`incremented`], [`SCREEN_MM`]): where the pointer
//!   goes when no snap is within reach: whole length increments from the point drawn from, in
//!   whole angle increments from the view's x axis or the last segment, chosen by how large they
//!   are on screen; the first point is free. Points along walls and tracking lines step by the
//!   length increment from the last point too ([`Look::stepped`]).
//! - **The page's JSON** ([`find_json`], [`scene_json`], [`ask_json`], [`kinds_json`],
//!   [`increment_json`]): text in and out for the browser's package.
//!
//! Promises: pure functions over the types here; no float, no clock, no random number and no
//! hash-map order, so the same question gives the same answer on every machine and run; every
//! input is checked where it is made and refused in words ([`SnapError`]); nothing panics; every
//! coordinate within the kernel's limit (construct-grids' `LIMIT`, 171.8 km). Builds for the
//! browser (no store, no threads). Depends on construct-grids (points in plan, the limit),
//! construct-params (lengths, angles), construct-dimensions (its `trig`), num-bigint and
//! num-integer (MIT OR Apache-2.0, pinned) for whole numbers of any size, and serde with
//! `serde_json` (MIT OR Apache-2.0, pinned) for the JSON.
//!
//! Not here: what is drawn, the keys typed and the settings kept (the page's snap service, the next
//! piece of job 25.2); where each element's items come from (each element kind gives its own); the
//! work plane's grid (job 25.10); snapping in 3D (job 25.11); point clouds; ellipses and splines,
//! which arrive as shapes through the trait (jobs 28.21 and 25.4).

mod error;
mod exact;
mod find;
mod increments;
mod item;
mod json;
mod kind;
mod kinds;
mod shape;
pub mod shapes;

pub use error::SnapError;
pub use exact::Exact;
pub use find::{Ask, Scene, Snap};
pub use increments::{
    Increments, PIXELS_PER_INCH, SCREEN_MM, Stepped, direction, incremented,
};
pub use item::{Item, Link, Of, Track};
pub use json::{ask_json, find_json, increment_json, kinds_json, scene_json};
pub use kind::{Class, Found, Kind, Kinds, Look, RESERVED_KEYS, Stroke};
pub use kinds::KINDS;
pub use shape::{
    Carrier, MOST_DIRECTION, Ray, Shape, Shared, Sweep, TOLERANCE, placed_direction, placed_point,
};
