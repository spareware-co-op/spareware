//! Spare Construct: the site (plan job 14.16, CON-A17-F1): the ground as a solid built from its
//! survey points, and the contours drawn on it in plan.
//!
//! What it offers:
//! - [`Points`]: a site's points, each an ID, a place in plan and an elevation from the project's
//!   zero, checked ([`points`]).
//! - [`Surface`]: the ground through them, triangles of the points' Delaunay triangulation, one
//!   surface for one set of points whatever their order ([`surface`]).
//! - [`contours()`]: the lines on the ground at every interval of elevation, major ones counted
//!   from the zero ([`mod@contours`]).
//! - [`Site`], its record, its recipe and the recipe the builder takes ([`site`]).
//! - [`SiteError`]: every refusal, in words a person can act on.
//!
//! What it promises: exact (every corner a grid point at a whole grid step of elevation, every
//! decision a sign of a whole number), deterministic (the same points give the same bytes in any
//! order, on every machine), and nothing panics: a refusal is a value. Nothing stored is a float.
//!
//! Depends on construct-model (records and recipes), construct-params (lengths), construct-solver
//! (points), construct-categories, construct-materials, construct-types and kit-core; the spade
//! crate triangulates (its use and why are in [`surface`]). Wiring into the commands is
//! construct-api's (`cloud/site.rs`), building is construct-regen's (`site_plan.rs`,
//! `kernel/site.rs`). The stored forms are in FORMAT.md beside this crate.

pub mod contours;
pub mod error;
pub mod points;
pub mod site;
pub mod surface;

/// A point in plan, as a site point's place is written ([`SitePoint::at`]).
pub use construct_solver::Point;
pub use contours::{
    Contour, ContourRule, LEAST_INTERVAL, MOST_CONTOURS, MOST_INTERVAL, MOST_MAJOR, contours,
};
pub use error::SiteError;
pub use points::{ELEVATION_LIMIT, MOST, Points, SitePoint};
pub use site::{
    BOTTOM_ARG, CONTOURS_ARG, DEFAULT_MATERIAL, DEFAULT_THICKNESS, FACES_ARG, MATERIAL_ARG,
    MOST_THICKNESS, OP_VERSION, OUTLINE_ARG, POINTS_ARG, SITE_KIND, SITE_OP, Site, THICKNESS_ARG,
    filled, is_site, is_site_recipe, site_of, site_of_record, site_recipe, site_record, with_site,
};
pub use surface::{Face, Surface};
