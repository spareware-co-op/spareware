//! Which category each element kind belongs to.
//!
//! An element kind is the operation name in its recipe (`wall.straight`), as construct-model's
//! FORMAT.md names it; an operation whose owner is not Spare Construct itself is named with its
//! owner in front (`workshop.part`). This crate does not depend on the crates that define the
//! kinds; the table below lists them by name, and the job that adds a kind adds its line here.
//! construct-api turns back any command that makes an element with a shape of a kind with no line
//! here, so a new kind cannot be drawn without it.

use crate::{
    AREAS, CEILINGS, COLUMNS, CURTAIN_WALLS, CategoryError, CategoryId, DETAIL_COMPONENTS,
    DETAIL_LINES, DIMENSIONS, DOORS, FILLED_REGIONS, FLOORS, GENERIC_MODELS, GRIDS, LEVELS,
    MASKING_REGIONS, OPENINGS, PROPERTY_LINES, RAILINGS, REFERENCE_PLANES, ROOFS, ROOMS, SCHEDULES,
    SHEETS, SPOT_DIMENSIONS, STAIRS, TEXT_NOTES, TOPOGRAPHY, VIEWPORTS, VIEWS, WALLS,
};

/// Every element kind that exists, with its category, sorted by kind name.
///
/// Workshop's parts and assemblies (feature map area CON-A27) are made things that can go into
/// any building, so no category of building parts is theirs: they are generic models.
const KINDS: &[(&str, CategoryId)] = &[
    // Areas (job 14.6): an area, its boundary lines and the scheme it is measured in.
    ("area", AREAS),
    ("area.line", AREAS),
    ("area.scheme", AREAS),
    ("block", GENERIC_MODELS),
    ("ceiling", CEILINGS),
    ("column", COLUMNS),
    ("detail.component", DETAIL_COMPONENTS),
    ("detail.line", DETAIL_LINES),
    ("detail.linestyle", DETAIL_LINES),
    ("detail.masking", MASKING_REGIONS),
    ("detail.region", FILLED_REGIONS),
    ("detail.repeat", DETAIL_COMPONENTS),
    ("detail.slope", SPOT_DIMENSIONS),
    ("dimension", DIMENSIONS),
    ("dimension.style", DIMENSIONS),
    ("door.single", DOORS),
    // A placed family (job 6.4): its own category is its family's, which its record carries; by
    // its kind alone it is a generic model.
    ("family.instance", GENERIC_MODELS),
    ("floor", FLOORS),
    ("grid.arc", GRIDS),
    ("grid.line", GRIDS),
    ("level", LEVELS),
    ("opening.floor", OPENINGS),
    ("opening.wall", OPENINGS),
    // A property line, the boundary of a lot (job 28.31).
    ("property.line", PROPERTY_LINES),
    ("refplane.horizontal", REFERENCE_PLANES),
    ("refplane.vertical", REFERENCE_PLANES),
    ("shaft", OPENINGS),
    ("railing", RAILINGS),
    ("roof", ROOFS),
    ("room", ROOMS),
    // A room separation line (job 6.3).
    ("room.line", ROOMS),
    ("schedule", SCHEDULES),
    ("sheet", SHEETS),
    // A site's tile, its ground in one cell of its grid (job 14.16); the site's own record and
    // its cells' points have no shape.
    ("site.tile", TOPOGRAPHY),
    // Spot elevations and spot coordinates, and the survey point they read from (job 14.12).
    ("spot.coordinate", SPOT_DIMENSIONS),
    ("spot.elevation", SPOT_DIMENSIONS),
    ("spot.survey", SPOT_DIMENSIONS),
    ("stair", STAIRS),
    ("text-note", TEXT_NOTES),
    // A style is the notes' own record, so it shares their category.
    ("text-style", TEXT_NOTES),
    ("view", VIEWS),
    ("view_template", VIEWS),
    ("viewport", VIEWPORTS),
    // A curved wall (piece A102): a layered wall along an arc.
    ("wall.arc", WALLS),
    ("wall.curtain", CURTAIN_WALLS),
    ("wall.layered", WALLS),
    // A stacked wall (job 14.5): wall types one above another in one wall.
    ("wall.stacked", WALLS),
    ("wall.straight", WALLS),
    ("workshop.assembly", GENERIC_MODELS),
    ("workshop.part", GENERIC_MODELS),
];

/// The category of an element kind, by its exact name.
///
/// # Errors
///
/// [`CategoryError::UnknownKind`] when no element kind has that name.
pub fn category_of_kind(kind: &str) -> Result<CategoryId, CategoryError> {
    KINDS
        .iter()
        .find(|(name, _)| *name == kind)
        .map(|(_, id)| *id)
        .ok_or_else(|| CategoryError::UnknownKind(kind.to_string()))
}
