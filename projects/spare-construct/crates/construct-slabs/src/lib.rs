//! Spare Construct: floors from a boundary, the data half (CON-A4-F4-P1, first half).
//!
//! What a floor is, as data: a floor type's layers from the top face down (function, thickness,
//! material), with its total thickness and the rule for where it sits on its level (its top face
//! at the level's elevation plus its offset, the layers below); a floor's boundary, one closed
//! outer loop and any number of holes of straight edges in plan, held as the sketch solver's
//! geometry and checked; and what a floor reads back exactly: area, perimeter, volume and mass.
//! Map: projects/spare-construct/ARCHITECTURE.md, "Building elements" (floors); the stored form
//! is in FORMAT.md beside this crate (written with the handover's next step).
//!
//! - [`layers`]: [`Function`] (a wall layer's five, kept equal by a test), [`FloorLayer`],
//!   [`Layers`] ([`Layers::face_heights`] is the level rule), [`MOST_TOTAL`].
//! - [`stored`]: [`Layers::to_text`] and [`Layers::from_text`], the one spelling kept in the
//!   type's system block under [`OWNER`].
//! - [`floor_type`]: [`new_floor_type`], [`with_layers`], [`layers_of`].
//! - [`boundary`]: [`Boundary`], [`Segment`], [`Edge`], [`Ring`], [`Corner`]; every check and
//!   refusal; [`Boundary::profile`] for the builder; the stored and the plain (command) forms.
//! - [`lines`]: sketch mode's loose lines made into a floor's loops, or the other program's four
//!   refusals in its own words with the lines they are about ([`lines::loops`], [`lines::Fault`]).
//! - [`measure`]: [`area`], [`perimeter`], [`quantities`], [`read_only`], [`layer_read_only`].
//! - [`shape`]: a sloped floor and slab edges (job 5.2): [`SlopeArrow`], [`Rise`],
//!   [`EdgeProfile`], [`SlabEdge`], [`Shape`] (a boundary with both, checked), [`EdgePiece`],
//!   [`TopArea`].
//! - [`top`]: a floor's top face shape-edited (job 14.15): [`TopPoint`], [`SplitLine`],
//!   [`Edits`], [`Top`] (the triangles they make, exactly), [`Face`], [`EditError`]; a floor type's
//!   variable layer is [`Layers::with_variable`]. The triangles are made by `triangles`, a private
//!   module, interim (its header says why and what replaces it).
//! - [`square`]: a sloped or shape-edited floor's layers measured square to its top (piece
//!   A113): [`Depths`], [`Shape::depths`] and [`Shape::layer_volumes`]; the decisions are in the
//!   note CON-A4-F4-layers-square-to-face.
//! - [`floor`]: the element record and its recipe ([`floor_record`], [`floor_recipe`],
//!   [`shaped_recipe`], [`shape_of`], [`boundary_of`], [`with_boundary`], [`with_slope`],
//!   [`with_edges`], [`with_top`], [`filled`]).
//! - [`defaults`]: [`default_floors`], [`default_floor_types`], [`default_ceilings`],
//!   [`default_ceiling_types`].
//! - Ceilings (job A101, CON-A4-F4-P2): [`ceiling`] (the record, its recipe and its grid),
//!   [`ceiling_type`] (a type's layers), [`ceiling_measure`] (what a ceiling reads back) and
//!   [`tiles`] (a grid pattern, its exact count, and where a point stands against a boundary). A
//!   ceiling is a flat layered slab and is built as a floor is; its top is shape-edited by the
//!   same [`top`] edits ([`with_ceiling_top`], piece A121).
//! - [`error`]: [`SlabError`], every refusal as a value.
//!
//! Promises: every [`Layers`] and [`Boundary`] passes every check; every length is exact in
//! construct-params' unit and no float is stored or computed; the same data gives the same bytes;
//! reading refuses anything writing would not give; nothing panics. Depends on construct-solver,
//! construct-types, construct-params, construct-materials, construct-levels, construct-model,
//! construct-categories and kit-core.
//!
//! A floor's sketch may hold constraints, solved by construct-solver as a family recipe's are
//! ([`boundary`]); a floor may slope and carry slab edges ([`shape`]); the decisions are in the
//! note CON-A4-F4-P1-floor-slope-and-edges. A floor's top may be shape-edited instead ([`top`]),
//! with a variable layer in its type; the decisions are in the note CON-A4-F4-floor-shape-editing.
//!
//! Interim: an arc edge is held in the data and refused ([`SlabError::Arc`]) because the engine
//! seam's extrusion takes polygons only; it is built once the kernel's exact sweep takes arcs
//! (geom-sweep, chapter 13.4). Not here, with their places kept: slab edges under a sloped floor
//! ([`SlabError::SlopeWithEdges`]), openings by shafts (job 4.2),
//! structural decks.

pub mod boundary;
pub mod ceiling;
pub mod ceiling_measure;
pub mod ceiling_type;
pub mod defaults;
pub mod error;
pub mod floor;
pub mod floor_type;
pub mod layers;
pub mod lines;
pub mod measure;
pub mod overlap;
pub mod shape;
pub mod square;
pub mod stored;
pub mod ties;
pub mod tiles;
pub mod top;
mod triangles;

pub use boundary::{BOUNDARY_VERSION, Boundary, Corner, Edge, Ring, Segment};
pub use ceiling::{
    CEILING_KIND, CEILING_OP, GRID_ARG, ceiling_boundary, ceiling_recipe, ceiling_record,
    ceiling_shape_of, ceiling_shaped_recipe, grid_of, is_ceiling, with_ceiling_boundary,
    with_ceiling_ties, with_ceiling_top, with_grid,
};
pub use ceiling_measure::{
    HIGHEST as CEILING_HIGHEST, LOWEST as CEILING_LOWEST, ceiling_read_only,
    ceiling_shape_read_only, underside_range,
};
pub use ceiling_type::{
    OWNER as CEILING_OWNER, ceiling_layers_of, new_ceiling_type, slab_layers_of,
    with_ceiling_layers,
};
pub use construct_solver::{ConstraintId, Point};
pub use defaults::{
    DefaultFloor, default_ceiling_types, default_ceilings, default_floor_types, default_floors,
};
pub use error::SlabError;
pub use floor::{
    BOUNDARY_ARG, DEPTHS_ARG, EDGES_ARG, EDITED_VERSION, FACE_DEPTHS_ARG, FACES_ARG, FLOOR_KIND,
    FLOOR_OP, LAYERS_ARG, LOOPS_ARG, OP_VERSION, SHAPED_VERSION, SLOPE_ARG, TOP_ARG, TOPS_ARG,
    boundary_of, filled, floor_recipe, floor_record, is_floor, layers_arg, reads_layers, shape_of,
    shaped_recipe, with_boundary, with_edges, with_floor_ties, with_slope, with_top,
};
pub use floor_type::{layers_of, new_floor_type, with_layers};
pub use layers::{FloorLayer, Function, Layers, MOST_TOTAL};
pub use measure::{
    AREA, ELEVATION_BOTTOM, ELEVATION_BOTTOM_CORE, ELEVATION_TOP, ELEVATION_TOP_CORE, EdgeQuantity,
    HIGHEST, LOWEST, LayerQuantity, MASS, PERIMETER, Quantities, ShapeQuantities, THICKNESS,
    TOP_AREA, VOLUME, area, elevations_read_only, layer_read_only, perimeter, quantities,
    read_only, shape_layer_quantities, shape_quantities, shape_read_only,
};
pub use overlap::areas_overlap;
pub use shape::{EdgePiece, EdgeProfile, Rise, Shape, SlabEdge, SlopeArrow, TopArea};
pub use square::Depths;
pub use stored::{CORE_VERSION, FORMAT_VERSION, OWNER, VARIABLE_VERSION};
pub use ties::{TIES_ARG, Ties, WallTie, kept_on, reshaped, ties_of, ties_value};
pub use tiles::{Grid, MOST_TILES, Tiles, contains, interior_point};
pub use top::{EditError, Edits, Face, SplitLine, Top, TopPoint};
