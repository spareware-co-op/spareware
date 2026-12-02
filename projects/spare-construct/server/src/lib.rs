//! Spare Construct's cloud server. See README.md for what it proves, deploy/README.md for putting
//! it online, and note K08 for why it is shaped this way. Thin on purpose: the rules are in the
//! kit, in `construct-api`, and in [`service`].

pub mod as_of;
pub mod backup;
pub mod directory;
pub mod fills;
pub mod fonts;
pub mod geometry;
pub mod http;
mod ifc_export;
pub mod plan;
pub mod recent;
pub mod replay;
pub mod report;
pub mod scene_cells;
pub mod scene_display;
pub mod scene_displays;
pub mod scene_occupied;
pub mod scratch;
pub mod section;
pub mod seed;
pub mod service;
pub mod settings;
pub mod shapes;
pub mod version_routes;
pub mod versions;
mod ws;
