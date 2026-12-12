//! Spare Construct on its cloud server: who may do what, and the commands the kit's orderer runs
//! for this program (CON-A25, CON-A26). Turned on by the `cloud` feature, so the browser's build
//! stays free of the store. The rest of the server is in `projects/spare-construct/server`.
//!
//! - [`access`]: what Cedar is told, from the rows, fresh on every request.
//! - [`elements`]: the `element.*` commands. They change inputs only, and never touch a shape.
//! - [`params`]: parameters, types, and an element's parameter values and type, through the same
//!   log.
//! - [`grids`]: grid lines and reference planes, through the same log.
//! - [`families`]: placing a family of the library on a wall, a door or a window, through the same
//!   log.
//! - [`loading`]: the families a document holds: loaded, reloaded keeping their placed copies,
//!   swapped, and door and window types made by the generator, through the same log.
//! - [`openings`]: openings in walls and floors, and shafts through floors, through the same log.
//! - [`hosting`]: hosting an element on a face of another, a door on a wall, through the same log.
//! - [`ifc`]: a document's levels, walls and floors read out for construct-interop's IFC writer
//!   (read only).
//! - [`levels`]: a document's levels, and tying elements and a wall's top to them, through the
//!   same log.
//! - [`walls`]: wall types and their layers, and drawing layered walls of them, through the same
//!   log.
//! - [`columns`]: column types and columns (at a point or where grid lines cross, by level and
//!   height), placed, retyped, moved, turned and deleted, through the same log.
//! - [`beams`]: beam types and beams (between two points or grid crossings, by level, offset and
//!   rise, cut back where they meet columns and beams), placed, retyped, moved and deleted, through
//!   the same log.
//! - [`floors`]: floor types and their layers, and floors drawn from a boundary, through the same
//!   log.
//! - [`ceilings`]: ceiling types and their layers, and ceilings placed by clicking inside a room's
//!   walls or drawn from a sketched outline, with a tile grid, through the same log.
//! - `slab_shape`: the shape-editing commands of a floor's, a ceiling's and a flat roof's top
//!   face, written once (`floor.shape.*`, `ceiling.shape.*`, `roof.shape.*`; each kind's module
//!   holds its names and registers its own tool).
//! - [`roofs`]: roof types and their layers, and roofs on a rectangle (flat, mono-pitch and gable),
//!   through the same log.
//! - [`curtains`]: curtain wall types (their grid and parts) and curtain walls, drawn on their own
//!   line or embedded in a wall, their grid lines, segments and panels, through the same log.
//! - [`profiles`]: the document's profiles, the cross-sections mullions are made from, made,
//!   changed, renamed and taken out, through the same log.
//! - [`rooms`]: placing and changing rooms (a point, a name, a number, an upper limit), through the
//!   same log.
//! - [`areas`]: area schemes, area boundary lines and areas, and the area plan views that show them,
//!   through the same log.
//! - [`stairs`]: making and changing stairs laid out by rules (width, direction, runs and
//!   landings), through the same log.
//! - [`railings`]: making and changing railings along a sketched path or on a stair (type, path,
//!   side), through the same log.
//! - [`views`]: making and changing views (plans, sections, elevations), through the same log.
//! - [`warnings`]: the problems a model holds (a room not enclosed, two walls overlapping, a
//!   dimension's reference that is gone), read-only
//!   and worked out each time from the document.
//! - [`schedules`]: making and changing schedules (a category, fields, filters, sorting), and the
//!   read of their rows, through the same log.
//! - [`sheets`]: sheets, the viewports on them and their alignments, through the same log.
//! - [`text`]: text styles, text notes and their leaders, through the same log.
//! - [`dimensions`]: linear dimensions bound to references, and the listing of a view's dimensions
//!   with their values worked out, through the same log.
//! - [`detailing`]: detail lines, filled regions, detail components and spot slopes in a view, and a
//!   person's own line styles, and the listing of a view's items, through the same log.
//! - [`modify`]: moving, copying, turning, mirroring and arraying a selection, hosted elements
//!   with their hosts, through the same log.
//! - [`deleting`]: deleting a selection of elements of any kind as one step, each by its own kind's
//!   command, through the same log.
//! - [`bounding`]: an element's and a type's Room Bounding, yes or no (job 6.3b), through the
//!   same log.
//! - [`undo`]: undo and redo, as new entries in the same log that reverse a person's own steps.
//! - [`transaction`]: every command fully applies or fully rolls back.
//! - [`spaces`]: models, packages, bridges and links.
//! - [`directory`]: hubs, projects and teams, in the directory's log.
//! - [`commands`]: a project's commands, each behind Cedar; a tool's are run through [`Tools`].
//! - [`tool`]: the contract every tool of the commands meets, and the one ordered list of them.

pub mod access;
pub mod areas;
pub mod beams;
pub mod bounding;
pub mod ceilings;
pub mod columns;
pub mod commands;
pub mod curtains;
pub mod deleting;
pub mod detailing;
pub mod dimensions;
pub mod directory;
pub mod elements;
pub mod families;
pub mod floors;
pub mod grids;
pub mod hosting;
pub mod ifc;
pub mod levels;
pub mod loading;
pub mod modify;
pub mod openings;
pub mod params;
pub mod profiles;
pub mod railings;
pub mod roofs;
pub mod rooms;
pub mod schedules;
pub mod sheets;
pub mod site;
mod slab_shape;
pub mod spaces;
pub mod spots;
pub mod stairs;
pub mod text;
pub mod tool;
pub mod transaction;
pub mod trimming;
pub mod undo;
pub mod view_templates;
pub mod views;
pub mod walls;
pub mod warnings;

pub use access::{Access, POLICY, SCHEMA, Target};
pub use commands::ProjectCommands;
pub use tool::Tool;

// The one list of the tools, in order ([`tool`]; note A96). A new tool adds its `pub mod` line
// above and its line at the end here, and nothing else outside its own module.
tool::tools! {
    elements::ElementTool,
    params::ParamTool,
    undo::UndoTool,
    grids::GridTool,
    levels::LevelTool,
    views::ViewTool,
    schedules::ScheduleTool,
    dimensions::DimensionTool,
    sheets::SheetTool,
    detailing::DetailTool,
    text::TextTool,
    families::FamilyTool,
    loading::LoadingTool,
    openings::OpeningTool,
    hosting::HostingTool,
    rooms::RoomTool,
    ceilings::CeilingTool,
    ceilings::CeilingShapeTool,
    floors::FloorTool,
    floors::FloorShapeTool,
    walls::WallTool,
    roofs::RoofTool,
    roofs::RoofShapeTool,
    columns::ColumnTool,
    stairs::StairTool,
    railings::RailingTool,
    curtains::CurtainTool,
    areas::AreaTool,
    modify::ModifyTool,
    bounding::BoundingTool,
    profiles::ProfileTool,
    spots::SpotTool,
    site::SiteTool,
    dimensions::AutoDimensionTool,
    beams::BeamTool,
    deleting::DeleteTool,
    trimming::TrimTool,
}
