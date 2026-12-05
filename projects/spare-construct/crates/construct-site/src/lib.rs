//! Spare Construct: the site (plan job 14.16, CON-A17-F1): the ground as a solid built from its
//! survey points, and the contours drawn on it in plan, for sites of a few points to millions.
//!
//! What it offers:
//! - [`Points`]: points, each a place in plan and an elevation from the project's zero, checked
//!   ([`points`]); [`Breaks`], the breaklines the ground's triangles follow between them
//!   ([`breaks`]).
//! - [`Surface`]: the ground through them, triangles of the points' Delaunay triangulation, one
//!   surface for one set of points whatever their order ([`surface`]).
//! - [`contours()`]: the lines on the ground at every interval of elevation, major ones counted
//!   from the zero ([`mod@contours`]).
//! - [`Cell`]: the square cells a site is cut into, a record of points and a tile of ground each,
//!   and the blocks of 4 by 4 cells ([`cells`]); [`Marks`], which cells of a block hold points
//!   and how the outline reaches each ([`blocks`]); [`hull()`], its outline ([`mod@hull`]);
//!   [`tile()`], the ground over one cell, worked from the records near it, meeting the tiles
//!   beside it with no gap ([`mod@tile`]).
//! - [`Site`], its records (the site, its outline, its summary, a block, a cell's points, a
//!   tile), and the recipe the builder takes for a tile ([`site`]).
//! - [`snap_round()`]: segments between grid points, some crossing, turned into chains of grid
//!   points meeting only at their corners ([`mod@snap`]); [`refine()`], the ground's faces cut
//!   along sub-divisions' outlines, each face after the cut a [`Part`] of the site or of one
//!   sub-division ([`mod@refine`]).
//! - [`Subdivision`]: a path, lawn or bed drawn as an outline on a site's ground, of its own
//!   material, its record and the blocks' lists of them that tiles read ([`mod@subdivision`]).
//! - [`SiteError`]: every refusal, in words a person can act on.
//!
//! What it promises: exact (every corner a grid point at a whole grid step of elevation, every
//! decision a sign of a whole number), deterministic (the same points give the same bytes in any
//! order, on every machine), and nothing panics: a refusal is a value. Nothing stored is a float.
//!
//! Depends on construct-model (records and recipes), construct-params (lengths), construct-solver
//! (points), construct-categories, construct-materials, construct-types and kit-core; the spade
//! crate triangulates and the robust crate decides four points on one circle (their use and why
//! are in [`surface`]). Wiring into the commands is construct-api's (`cloud/site.rs`), building is
//! construct-regen's (`sites.rs`, `site_plan.rs`, `kernel/site.rs`). The stored forms are in
//! FORMAT.md beside this crate.

pub mod blocks;
pub mod breaks;
pub mod cells;
pub mod contours;
pub mod error;
mod exact;
pub mod hull;
pub mod points;
pub mod refine;
pub mod site;
pub mod snap;
pub mod subdivision;
pub mod surface;
pub mod tile;
pub mod volume;

pub use blocks::{
    BLOCK_ARG, BLOCK_KIND, BLOCK_OP, Class, MARKS_ARG, Mark, Marks, block_record, class_of, marks,
    marks_of, site_marks,
};
pub use breaks::{
    Breaks, Checker, Segment, cells_of_segment, check_breaks, check_point, line, meet, segment,
};
pub use cells::{
    BLOCK, Block, Cell, DEFAULT_CELL, LEAST_CELL, MOST_CELL, MOST_SITE_ID, block_id, cells_meeting,
    edge_cells, index_id, listing_id, outline_id, points_id, summary_id, tile_id,
};
/// A point in plan, as a site point's place is written ([`SitePoint::at`]).
pub use construct_solver::Point;
pub use contours::{
    Contour, ContourRule, LEAST_INTERVAL, MOST_CONTOURS, MOST_INTERVAL, MOST_MAJOR, contours,
    contours_in,
};
pub use error::SiteError;
pub use hull::hull;
pub use points::{ELEVATION_LIMIT, Points, SitePoint, place};
pub use refine::{Part, Refined, Rings, refine, refine_with};
pub use site::{
    BOTTOM_ARG, BREAKS_ARG, Base, CELL_ARG, CONTOURS_ARG, DEFAULT_MATERIAL, DEFAULT_THICKNESS,
    FACES_ARG, Fill, GROUNDS_ARG, HELD_ARG, HIGH_ARG, LEAST_LONGEST, LONGEST_ARG, LOW_ARG, Loaded,
    MATERIAL_ARG, MOST_IN_CELL, MOST_LONGEST, MOST_THICKNESS, MOST_TILES, OP_VERSION, OUTLINE_ARG,
    OUTLINE_KIND, OUTLINE_OP, POINTS_ARG, POINTS_KIND, POINTS_OP, READS_ARG, REGIONS_ARG,
    RINGS_ARG, SITE_ARG, SITE_KIND, SITE_OP, SQUARE_ARG, SUBDIVIDED_ARG, SUMMARY_KIND, SUMMARY_OP,
    Settings, Site, THICKNESS_ARG, TILE_KIND, TILE_OP, Wants, base_of, cell_of_record, cell_record,
    cells_of_triangle, fill, filled_reads, is_site, is_site_part, is_tile_recipe, outline_hole,
    outline_of, outline_record, outline_with, outline_without, points_of, points_record,
    site_of_record, site_of_records, site_recipe, site_record, summary_of, summary_record, tile_of,
    tile_reads, tile_recipe, tile_record, with_site, with_subdivided,
};
pub use snap::{Seg, snap_round};
pub use subdivision::{
    ELEVATION_ARG, INDEX_KIND, INDEX_OP, LISTED_ARG, LISTING_KIND, LISTING_OP, MOST_BLOCKS,
    MOST_CORNERS, MOST_IN_BLOCK, SUBDIVISION_KIND, SUBDIVISION_OP, SUBDIVISIONS_ARG, Subdivision,
    index_of, index_record, is_subdivision_part, listing_of, listing_record, subdivision_of,
    subdivision_record,
};
pub use surface::{Face, Surface, kept_edge};
pub use tile::{Known, Need, Step, Tile, tile};
pub use volume::{Volumes, face_volumes};
