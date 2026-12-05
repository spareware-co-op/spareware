//! Spare Construct: a site's points read from a survey file or a drawing (plan job 14.16, piece
//! A134, CON-A17-F1-P4), for construct-site to make the ground from.
//!
//! What it offers:
//! - [`Survey`]: what a file holds, as groups of points on the land (a column of codes, a `LandXML`
//!   surface or point code), each point its east, north and elevation, so a person keeps the
//!   ground and leaves out the rest (a tree, a roof); and the lines it skipped, each with why
//!   ([`survey`]).
//! - [`columns`]: delimited text (comma, tab, semicolon or spaces), its columns picked by the
//!   person, [`columns::peek`] showing the first rows to pick them from.
//! - [`landxml`]: a `LandXML` file's surfaces, their points and breaklines, and its coordinate
//!   points by code.
//! - [`drawing`]: a DXF or DWG drawing's layers, each a group: its points, lines, polylines, curves
//!   ([`curve`]), 3D faces and meshes, block references, and levels written as text or in block
//!   attributes.
//! - [`place()`]: the groups a person keeps, put on the plan through the document's survey point
//!   and checked as a site's points are ([`mod@place`]); [`place_ground`] their breaklines too,
//!   checked as a site's breaklines are.
//! - [`Unit`] and [`number`]: a number as a file writes it, or a drawing's double, read exactly to
//!   grid steps.
//! - [`text`]: a file written in UTF-16, as a spreadsheet's "Unicode text" and some survey
//!   programs write it, read as any other.
//! - [`SurveyError`]: every refusal, in words a person can act on.
//!
//! What it promises: exact (a number is read from its digits, a drawing's double from its bits, to
//! the nearest grid step), deterministic (the same file and choices give the same points, in the same
//! order, on every machine), and nothing panics: a refusal is a value, and a line that cannot be
//! read is skipped with its number and why, never guessed at.
//!
//! Depends on construct-params (lengths), construct-dimensions (the survey point), construct-site
//! (a site's points and their checks), the csv crate (delimited text), the quick-xml crate
//! (`LandXML`, read from its published definitions; nothing is copied or generated from its
//! schema), cadkit (DXF and DWG, a clean-room reader) and libm (a curve's sines and cosines, the
//! same bits on every machine). Wiring into the server is construct-api's.

pub mod columns;
pub mod curve;
pub mod drawing;
pub mod error;
pub mod landxml;
pub mod number;
pub mod place;
pub mod survey;
pub mod text;

pub use error::SurveyError;
pub use number::Unit;
pub use place::{Ground, LineSkipped, Placed, place, place_ground};
pub use survey::{Group, LandPoint, Numbering, Shot, Skipped, Survey};
