//! Fill patterns (CON-A7-F9-P3, job 8.8): what an area is filled with, as project data.
//!
//! A fill pattern is made of line families (an exact direction, an origin, a shift, an offset and
//! a cycle of dashes, gaps and dots: [`family`]) and is one of two kinds ([`pattern`]):
//!
//! - **drafting**, fixed to the paper in printed micrometres, the same size at every view scale,
//!   for cut faces and filled regions; a drafting pattern of no line is the solid fill;
//! - **model**, fixed to the model in real lengths, laid on the face it covers and moving and
//!   turning with the element, for surfaces (brick courses, tiles).
//!
//! The project's table ([`table`]) holds the standard set and the project's own. The standard set
//! is data, one file each in `fill-patterns/`, built in by `build.rs` and read by [`standard`]; a
//! new standard pattern is a new file and nothing else. Everything is whole numbers: no float is
//! stored or compared. The stored form is in `FORMAT.md`.
//!
//! Who reads it: construct-drawing lays a pattern's lines over a region exactly (its `hatch`);
//! construct-materials names a fill by pattern name for a material's cut (drafting) and surface
//! (model); construct-detailing's filled regions and construct-views' graphics rules name drafting
//! patterns. Putting a change to the table through the edit log is a later job, as it is for pens.

pub mod family;
pub mod pattern;
pub mod standard;
pub mod table;
pub mod unit;
