//! Spare Construct: curtain walls, the data and shape half (CON-A4-F6-P1, first part; job 14.1,
//! piece A84).
//!
//! What a curtain wall is, as data: a wall of its own kind on a straight line between levels,
//! divided by a grid of vertical and horizontal lines into cells, each cell holding a panel
//! (glazed, solid, empty, or a door of the family library), with mullions standing on the grid
//! lines and the borders. Its type says the grid (in each direction none, a fixed spacing with a
//! justification, a fixed count or a most spacing) and the parts (the panel, the four kinds of
//! mullion, which mullion runs through where two cross); each wall adds or removes grid lines one
//! by one, leaves segments of lines out and swaps panels cell by cell. From these, exactly, where
//! every line, panel and mullion stands, every solid as a box in the wall's own frame, and what a
//! wall reads back. Map: projects/spare-construct/ARCHITECTURE.md, "Building elements"; the
//! stored form is FORMAT.md beside this crate, the decisions
//! notes/CON-A4-F6-P1-curtain-walls.md.
//!
//! - [`grid`]: [`Direction`], [`Justify`] and [`Layout`], the lines a layout puts on an extent.
//! - [`spec`]: [`CurtainSpec`], a type's grid and parts: [`Panel`] ([`Infill`], [`DoorPanel`],
//!   [`PanelKind`]), [`Mullions`] of [`Profile`]s, and [`Crossing`].
//! - [`edits`]: [`Edits`], a wall's own changes, each by where it stands ([`Segment`]).
//! - [`layout`]: [`Curtain`] and its [`Grid`] ([`GridLine`], [`PanelPlace`], [`MullionPlace`]),
//!   its [`Solid`]s ([`FrameBox`], [`Part`]) and [`DoorPlace`]s, and the pure edits
//!   ([`Curtain::with_line`], [`Curtain::without_line`], [`Curtain::with_segment_omitted`],
//!   [`Curtain::with_segment_restored`], [`Curtain::with_panel`]), each a valid new wall or the
//!   refusal.
//! - [`measure`]: [`quantities`] ([`Quantities`]) and [`read_only`], the parameters a schedule
//!   lists.
//! - [`stored`]: the type's block text under [`OWNER`] ([`CurtainSpec::to_text`],
//!   [`CurtainSpec::from_text`]).
//! - [`curtain_type`]: [`new_curtain_type`], [`with_spec`], [`spec_of`].
//! - [`record`]: the recipe ([`curtain_recipe`], [`embedded_recipe`], [`filled`], [`with_line`],
//!   [`with_edits`], [`edits_of`], [`Filled`]).
//! - [`corner`]: where two curtain walls meet square at their ends, one corner member built by
//!   one of them ([`with_corners`] among a level's curtain walls, [`Corners`] read from a filled
//!   recipe, each wall's [`CornerLine`] on its border), the other's border mullion there left
//!   out, and the two walls' parts asked exactly against each other there (the private `overlap`
//!   module), a wall whose parts reach into the other's refused ([`Overlap`], each part a
//!   [`Piece`]).
//! - [`defaults`]: the default set of types, [`default_curtains`], and of sloped glazing types,
//!   [`default_glazing`].
//! - [`error`]: [`CurtainError`], every refusal as a value.
//!
//! Sloped glazing and curtain systems on faces (CON-A4-F6-P2, piece A124; the decisions in
//! notes/CON-A4-F6-P2-sloped-glazing-and-curtain-systems.md):
//!
//! - [`face`]: a curtain grid laid on a roof's sloped or level face ([`lay`]: a [`Face`] in its
//!   [`FaceFrame`] gives a [`FaceGrid`] of [`FaceLine`]s, [`FacePanel`]s and [`FaceMullion`]s, its
//!   [`FaceSolid`]s, and [`face_quantities`]), the grid, panels and mullions a curtain wall's,
//!   turned in the face if its type says ([`CurtainSpec::with_turn`]) and cut to the face's edges,
//!   the face's own edges its borders.
//! - [`glazing`]: a sloped glazing type, a roof type of the roofs category holding a curtain
//!   block ([`new_glazing_type`], [`with_glazing_spec`], [`glazing_spec_of`], [`is_glazing_type`]).
//! - [`record`]: a curtain system on a wall's face ([`system_recipe`], [`is_system`],
//!   [`with_face`]): a curtain wall whose line is its host's face and whose height is its host's.
//! - [`measure`]: [`face_read_only`], what sloped glazing reads back over its faces.
//!
//! Promises: every length is construct-params' `Length` in the kernel's grid steps, worked only in
//! the private `length` module (and a face's points in the private `exact` module, and whether two
//! solids share room, in fractions, in the private `overlap` module); the only
//! roundings are a layout's equal divisions and a line at an angle's length, each the nearest step
//! once, and a face's points as [`face`] names them; no float is stored or computed; areas are exact;
//! the same data gives the same bytes; reading refuses anything writing would not give; nothing
//! panics. Nothing here builds a shape: construct-regen's builders read [`Grid::solids`] and
//! [`Grid::doors`], put each box on the kernel's grid in plan and make it through the kernel's
//! interface. Depends on construct-types, construct-params, construct-categories,
//! construct-materials, construct-families (a door panel's family and type), construct-model (the
//! recipe), construct-dimensions (a turned grid's direction), construct-profiles (a mullion made
//! from one of the document's profiles), kit-core, num-bigint, num-rational,
//! num-traits, serde and `serde_json`. Nothing here is interim.
//!
//! Mullions made from the document's profiles (job 14.1c, piece A126; the decisions in
//! notes/CON-A4-F6-P1-member-profiles.md): a mullion slot may name one of the document's profiles
//! (construct-profiles) in place of a rectangle ([`Profile::made_from`], stored as version 3). Its
//! width and depth are then that profile's box, read in from the profiles a filled recipe is handed
//! ([`spec_in`], [`CurtainSpec::read_in`]); the layout lays it out by its box as a rectangle's, a
//! panel or a stopped mullion beside it ending at its material (the private `meet` module), and
//! each of its solids carries the profile's outline ([`Solid::section`]), a corner profile (only on
//! the vertical borders) mirrored at the wall's start. A face's grid takes rectangles only.
//!
//! Not here, each with its place: curved curtain walls (job 14.4, with curved walls); a corner
//! member where two curtain walls meet other than square or where three meet (each keeps its own
//! border, in words), a corner mullion across a fold of sloped glazing, and profiles on a face's
//! grid (later parts of job 14.1c); sloped glazing on a
//! face that runs off the plan's axes or is not convex, and curtain systems on faces other than a
//! wall's along x or y (no masses are in the model yet). The page's curtain wall tool and its drawing are in
//! `app/tools/architecture/curtain.js`; sloped glazing's and curtain systems' in their own files
//! beside it.

pub mod corner;
pub mod curtain_type;
pub mod defaults;
pub mod edits;
pub mod error;
mod exact;
pub mod face;
pub mod glazing;
pub mod grid;
pub mod layout;
mod length;
pub mod measure;
mod meet;
mod overlap;
pub mod record;
pub mod spec;
pub mod stored;

pub use corner::{
    CORNERS_ARG, Corner, CornerLine, Corners, End, Meeting, Overlap, Toward, with_corners,
};
pub use curtain_type::{new_curtain_type, spec_of, with_spec};
pub use defaults::{DefaultCurtain, default_curtains, default_glazing};
pub use edits::{Edits, Segment};
pub use error::CurtainError;
pub use face::{
    Face, FaceFrame, FaceGrid, FaceLine, FaceMullion, FacePanel, FaceQuantities, FaceSolid,
    face_quantities, lay,
};
pub use glazing::{glazing_spec_of, is_glazing_type, new_glazing_type, with_glazing_spec};
pub use grid::{Direction, Justify, Layout, MOST_COUNT, MOST_LINES};
pub use layout::{
    Curtain, DoorPlace, FrameBox, Grid, GridLine, MOST_CELLS, MOST_EXTENT, MullionPlace,
    MullionSection, PanelPlace, Part, Piece, SegmentState, Solid,
};
pub use length::TOLERANCE;
pub use measure::{
    AREA, GLAZED_AREA, HEIGHT, LENGTH, MULLION_LENGTH, MULLIONS, PANEL_AREA, PANELS, Quantities,
    face_read_only, quantities, read_only,
};
pub use record::{
    CURTAIN_KIND, END_ARG, Filled, GRID_ARG, HEIGHT_ARG, LENGTH_ARG, ON_FACE, OP, SPEC_ARG,
    START_ARG, SYSTEM_ARG, curtain_recipe, edits_of, embedded_length, embedded_recipe, filled,
    height_of, is_curtain, is_embedded, is_system, line_length, line_of, profiles_named,
    reads_type, spec_in, system_recipe, type_arg, with_edits, with_face, with_line,
};
pub use spec::{
    Crossing, CurtainSpec, DoorPanel, Infill, MOST_SIZE, MOST_TURN, Mullions, Panel, PanelKind,
    Profile, Slot,
};
pub use stored::{BORDERS_VERSION, FORMAT_VERSION, OWNER, PROFILES_VERSION, TURNED_VERSION};
