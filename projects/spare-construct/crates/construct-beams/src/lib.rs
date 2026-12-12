//! Spare Construct: structural beams, the data half (CON-A5-F1-P2, job 18.1).
//!
//! What a beam is, as data: a member swept along a line between two ends, each at a point or where
//! two grid lines cross, tied to a level (its start's height an offset above it, its end's a rise
//! above its start), of a type that holds its section (a rectangle of its own sizes, or one of the
//! document's profiles, job 14.1c) and its material. Where it meets a column or frames into another
//! beam, its end is cut back to clear it. Everything a beam's shape depends on is read when it is
//! built, so moving a grid, a level, a column or a beam it frames into moves or trims the beam and
//! no beam record changes. Map: projects/spare-construct/ARCHITECTURE.md, "Beams, built so far";
//! the stored form is in FORMAT.md beside this crate; the choices behind it are in the decision
//! note `projects/spare-construct/notes/CON-A5-F1-P2-beams.md`.
//!
//! - [`section`]: [`BeamSection`] (a rectangle, checked as construct-profiles checks one, or a
//!   profile by ID) and the [`construct_profiles::Profile`] every section is built as.
//! - [`stored`], [`beam_type`]: [`BeamSpec`], the text a type's system block holds, and
//!   [`new_beam_type`], [`with_spec`], [`spec_of`].
//! - [`beam`]: [`Beam`], [`End`] (a point, or two grid lines' crossing), the element record
//!   ([`beam_record`], [`beam_of`], [`with_beam`]), the recipe, [`filled_by_type`],
//!   [`line_of`] and [`finish`] (what the builders take), [`released`] (an end let go of grids
//!   that were deleted keeps its place as a point).
//! - [`sweep`]: [`Line`] (checked: some run in plan, at most [`MOST_LENGTH`], at most 60 degrees
//!   steep) and [`Sweep`] (the section stood at the line's start, square to it in plan and plumb,
//!   the line along its box's top middle, and the run it is swept along).
//! - [`cut`]: [`cut()`](cut::cut): what each end meets ([`Member`]) and how far it is cut back.
//! - [`measure`]: [`quantities`] and [`read_only`]: length once cut back, section area, volume
//!   and mass, worked out, never stored.
//! - [`defaults`]: [`default_beams`], [`default_beam_types`]: three types of our own.
//! - [`BeamError`]: every refusal, as a value.
//!
//! Promises: every length is exact in construct-params' unit and no float is stored or used; a
//! square root (a corner across a beam at an angle, a section stretched on a slope, a length) is
//! rounded once to the nearest step, decided in whole numbers; a cut-back is worked out in exact
//! fractions and rounded once; the same data gives the same bytes; reading refuses anything
//! writing would not give; nothing panics. Depends on construct-model (the record),
//! construct-categories, construct-levels (the tie), construct-grids (crossings),
//! construct-profiles (sections), construct-types, construct-params, construct-materials and
//! kit-core; `serde`, `serde_json`, and `num-bigint`, `num-rational` and `num-traits` (exact
//! fractions).
//!
//! Not built here, with their places kept:
//! - A section other than a rectangle on a beam at an angle to the grid's axes in plan
//!   ([`BeamError::NotFlat`]): its corners would not stand in one plane once rounded. The place:
//!   [`Sweep::of`], once the kernel's interface takes a section placed by an exact turn.
//! - Square ends on a sloping beam (its ends are plumb), an end shaped to a round or angled member
//!   it meets (it is cut back square, leaving a wedge of room), and two beams ending at one point
//!   joined (each runs to the point). The places: [`Sweep::of`] and [`cut()`](cut::cut).
//! - Justification other than the top middle, a section turned about the line, and a start or end
//!   extended past its point. The place: the recipe's arguments, a new op version.
//! - Beam systems (job 18.2), braces and structural columns (job 18.3).

pub mod beam;
pub mod beam_type;
pub mod cut;
pub mod defaults;
pub mod error;
pub mod measure;
pub mod section;
pub mod stored;
pub mod sweep;

pub use beam::{
    BEAM_KIND, BEAM_OP, Beam, END_ARG, End, GRIDS_ARG, LINE_ARG, MATERIAL_ARG, MEETS_ARG,
    MOST_LENGTH, OP_VERSION, RELEASED_KEY, RISE_ARG, SECTION_ARG, START_ARG, beam_of, beam_recipe,
    beam_record, filled_by_type, filled_line, finish, grids_read, is_beam, is_beam_recipe, kept,
    line_of, meets_read, profile_of, reads_section, released, released_from, section_arg,
    section_of, with_beam,
};
pub use beam_type::{new_beam_type, spec_of, with_spec};
pub use cut::{Cut, Member};
pub use defaults::{DefaultBeam, default_beam_types, default_beams};
pub use error::BeamError;
pub use measure::{AREA, LENGTH, MASS, Quantities, VOLUME, quantities, read_only};
pub use section::{BeamSection, rectangle_profile};
pub use stored::{BeamSpec, FORMAT_VERSION, OWNER};
pub use sweep::{Line, Sweep};
