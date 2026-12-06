//! Spare Construct: regeneration.
//!
//! Dependency graph: only what changed is rebuilt, across every CPU core. Map: "Regeneration and
//! constraints". The order and caching wait on piece A03; for now every changed element is rebuilt
//! in log order.
//!
//! - [`stand_in`]: makes boxes until the geometry kernel can. The only file that knows. Interim:
//!   [`kernel`] replaces it once the browser can run the kernel's engine too.
//! - [`kernel`]: builds through the geometry kernel's engine seam, over whichever engine the
//!   program hands it. It names no engine.
//! - [`datum`]: the display shape of grids and reference planes, which have no solid; both
//!   builders hand a datum's recipe to it first.
//! - [`regenerator`]: reads the log and keeps a project's derived shapes up to date.
//! - [`turns`]: one pass of a project at a time on one regenerator, so the server's shape keeper
//!   and a read that catches up never build the same entries side by side (piece A114).
//! - [`parameters`]: how categories, parameters and types sit in a document's records, and how a
//!   recipe that names a parameter is filled before it is built; the server's commands read
//!   through it too, so the two cannot differ.
//! - [`levels`]: how an element's place and shape read its levels (its base, and a wall's top
//!   tied to the level above), and a document's levels as a page shows them.
//! - [`catalog`]: what a page shows to manage them: the parameter kinds, the categories, the
//!   project's parameters with where they are bound, and the types with their values in units.
//! - [`floor_plan`]: a floor (`floor`) as both builders read it: its filled recipe's loops and
//!   layers in grid steps (job 4.3). The kernel builds one solid per layer, the stand-in one box.
//! - [`slabs`]: how a floor's recipe reads its layers from its floor type and has its boundary
//!   checked (construct-slabs), filled with the parameters by [`parameters::recipe_at`].
//! - [`roof_plan`]: a roof (`roof`) as both builders read it: its filled recipe's form, slopes,
//!   eaves outline and each layer's solid in grid steps (job 5.3). The kernel builds one solid per
//!   layer, the stand-in one box with its layers drawn.
//! - [`roofs`]: how a roof's recipe reads its layers from its roof type and has its shape worked
//!   out (construct-roofs), filled with the parameters by [`parameters::recipe_at`].
//!
//! - [`flat`]: the display shape of a room separation line, an area boundary line and an area
//!   (jobs 6.3 and 14.6), which have no solid; both builders hand their recipes to it first.
//!
//! - [`column_plan`]: a column (`column`) as both builders read it: its filled recipe's ring, height
//!   and material in grid steps (job 14.7). The kernel builds one solid, the stand-in one box.
//! - [`columns`]: how a column's recipe reads its section from its type and its position from the
//!   grid lines it stands on (construct-columns), filled with the levels' height before it is built.
//! - [`beam_plan`]: a beam (`beam`, job 18.1) as both builders read it: its filled recipe's line,
//!   its section stood at the line's start and the run it is swept along (construct-beams). The
//!   kernel builds one swept solid, the stand-in its convex pieces swept.
//! - [`beams`]: how a beam's recipe reads its section from its type and its ends from the grid
//!   lines they stand on, its ends cut back where they meet the columns and beams of the
//!   document's plan (construct-beams), before it is built.
//!
//! - [`room_plan`]: a room (`room`) as both builders read it: its filled recipe's loops and
//!   height in grid steps (job 5.4). The kernel builds its volume as one solid, the stand-in one
//!   box.
//! - [`rooms`]: how a room's recipe finds its loop from the walls of its level (construct-rooms)
//!   as regeneration has reached them, and which rooms a changed wall or room builds again.
//! - [`site_plan`]: a site (`site`) as both builders read it: its filled recipe's ground
//!   triangles, outline, bottom and material in grid steps (job 14.16). The kernel builds it as
//!   one solid; the stand-in does not build it.
//! - [`sites`]: how a site's recipe has its ground and contours worked out from its own points
//!   (construct-site), filled by [`parameters::recipe_at`].
//!
//! - [`stair_plan`]: a stair (`stair`) as both builders read it: its filled recipe's material and
//!   each piece with its solid in grid steps (job 6.7). The kernel builds one solid per piece (a
//!   run lofted across its width, a landing extruded up), the stand-in one box with its pieces
//!   drawn.
//! - [`stairs`]: how a stair's recipe is laid out from the rise its levels give it and filled with
//!   its pieces (construct-stairs), its layout as a command or a view reads it, and its read-only
//!   quantities.
//!
//! - [`railing_plan`]: a railing (`railing`) as both builders read it: its filled recipe's
//!   material and each piece, a flat profile swept along a vector in grid steps (job 14.2). The
//!   kernel builds one solid per piece, the stand-in one box with its pieces drawn.
//! - [`railings`]: how a railing's recipe is laid out along its path or the stair it follows and
//!   filled with its pieces (construct-railings), what it reads, its layout, read-only quantities
//!   and warnings as a command or a view reads them.
//!
//! - [`arc`]: a curved wall (`wall.arc`, piece A102): a layered wall on an arc, its layers
//!   concentric arcs held exactly and built as facets (interim), its doors and windows seated on
//!   the tangent at their middles; both builders, hosting, rooms and quantities read it there.
//! - [`stack`]: a stacked wall (`wall.stacked`, piece A127): wall types one above another on a
//!   line, each part the layered wall it is, standing in its band of the wall's height; its parts
//!   filled from their types, both builders and hosting read it there.
//! - [`wall_plan`]: a layered wall (`wall.layered`) in plan: where each layer face lies on the
//!   kernel's grid, rounded once per face, read from its filled recipe (job 4.1). Both builders
//!   build it: the kernel one solid per layer, the stand-in one box of its whole thickness.
//! - [`walls`]: how a layered wall's recipe reads its layers from its wall type, filled with the
//!   parameters by [`parameters::recipe_at`].
//! - [`joins`]: how a layered wall's recipe is filled with its joints with the walls it meets
//!   (job 5.1): the walls are found from the stored walls of its level, the rule is
//!   construct-walls', and the regenerator and the server's `/filled` both fill through it.
//! - [`wall_index`]: a document's layered walls by where their lines run, which the joins search
//!   and a room's walls are read from, and what the regenerator keeps of them between passes.
//! - [`read_memo`]: a value worked out from an element and the rows it read, kept with those rows
//!   and worked out again only when one of them changed.
//! - [`pass_plan`]: each document's walls and rooms as a pass of the regenerator reads them, read
//!   once and kept in step with what the pass writes, and kept between passes.
//! - [`display_index`]: which elements of a document name a display, written and deleted with
//!   their built rows (piece A119), so the display route reads one display's rows, not the model's.
//! - [`parallel`]: a run of independent work done side by side on the machine's cores, kept in
//!   its order (job 14.16), so a run of a site's tiles fills and builds spread over the cores.
//!
//! - [`curtain_plan`]: a curtain wall (`wall.curtain`, job 14.1) in plan: every panel and mullion
//!   a quadrilateral on the kernel's grid rising between two heights, and every door panel where
//!   its family stands, read from its filled recipe. The kernel builds one solid per panel and
//!   mullion, the stand-in one box with each drawn as a part. A mullion made from one of the
//!   document's profiles (job 14.1c) carries that profile's outline swept along it.
//! - [`curtain_corners`]: a curtain wall's corners with the curtain walls that meet it (piece
//!   A126): their recipes filled as they are built and handed to construct-curtain's rule, so one
//!   corner member stands where two meet; the walls met are listed as joined.
//! - [`curtains`]: how a curtain wall's recipe reads its grid and parts from its curtain wall
//!   type, filled with the parameters by [`parameters::recipe_at`], its read-only quantities, and
//!   [`curtains::CurtainView`], the grid a page edits by (every line and panel as laid out).
//! - [`profiles`]: the document's profiles a member is made from (job 14.1c), handed to its recipe
//!   by [`parameters::recipe_at`] and listed among what it reads.
//!
//! - [`voids`]: the display shape of an opening and a shaft (job 4.2), which have no solid; both
//!   builders hand a void's recipe to it first, as a datum's. What one cuts is its host's builder's.
//!
//! - [`hosting`]: how a hosted element (a door) sits in its record, on a face of its host (a wall)
//!   at an offset along and up it, and where that puts it; the regenerator builds a wall with its
//!   doors through it, and the server's commands check through it, so the two cannot differ.
//! - [`seating`]: the seat a builder is handed with an element hosted on a wall at an angle
//!   (piece A83), read by both builders and written by [`hosting`].
//! - [`inserts`]: the doors, windows and plain openings hosted in a document's walls, and the
//!   stretch of its wall each opening takes, as the wall's builder places it (the warnings read it
//!   for an opening across a joined wall, a wall's quantities for the openings to take out).
//! - [`wall_measure`]: a layered wall's length, one-face area and volume (and each layer's), the
//!   openings taken out and the joints counted, exact, and the same as read-only parameters
//!   (note CON-A4-F2-P3).
//! - [`families`]: a placed family (`family.instance`, job 6.4): its record (the family recipe
//!   version and the type), where its recipe comes from (the [`families::FamilySource`] trait;
//!   interim, the library baked in at build time, until job 7.6 stores families in the document),
//!   and the opening it cuts in its wall. Both builders build it, the kernel through the recipe
//!   evaluator, the stand-in as a box per solid; a layered wall cuts its opening on the same path
//!   as a door's.
//!
//! [`geometry`] is the default builder, the stand-in, which the browser and the server both run
//! today. A program that links an engine builds a [`kernel::Kernel`] over it in its own one place
//! instead: the server picks between the two by a setting. [`face_names`] names a recipe's faces
//! as the builder of an edition names them, without building it.

pub mod arc;
pub mod beam_plan;
#[cfg(feature = "server")]
pub mod beams;
#[cfg(feature = "server")]
pub mod catalog;
pub mod column_plan;
#[cfg(feature = "server")]
pub mod columns;
#[cfg(feature = "server")]
pub mod curtain_corners;
pub mod curtain_plan;
#[cfg(feature = "server")]
pub mod curtains;
pub mod datum;
#[cfg(feature = "server")]
pub mod display_index;
pub mod families;
pub mod flat;
pub mod floor_plan;
#[cfg(feature = "server")]
pub mod glazing;
#[cfg(feature = "server")]
pub mod hosting;
#[cfg(feature = "server")]
pub mod inserts;
#[cfg(feature = "server")]
pub mod joins;
pub mod kernel;
#[cfg(feature = "server")]
pub mod levels;
#[cfg(feature = "server")]
pub mod parallel;
#[cfg(feature = "server")]
pub mod parameters;
#[cfg(feature = "server")]
pub mod pass_plan;
#[cfg(feature = "server")]
pub mod profiles;
pub mod railing_plan;
#[cfg(feature = "server")]
pub mod railings;
#[cfg(feature = "server")]
pub mod read_memo;
#[cfg(feature = "server")]
pub mod regenerator;
pub mod roof_plan;
#[cfg(feature = "server")]
pub mod roofs;
pub mod room_plan;
#[cfg(feature = "server")]
pub mod rooms;
pub mod seating;
pub mod site_plan;
#[cfg(feature = "server")]
pub mod sites;
#[cfg(feature = "server")]
pub mod slabs;
pub mod stack;
pub mod stair_plan;
#[cfg(feature = "server")]
pub mod stairs;
pub mod stand_in;
#[cfg(feature = "server")]
pub mod turns;
pub mod voids;
#[cfg(feature = "server")]
pub mod wall_index;
#[cfg(feature = "server")]
pub mod wall_measure;
pub mod wall_plan;
#[cfg(feature = "server")]
pub mod walls;

use construct_model::geometry::{Edition, FaceName, Geometry, GeometryError, Recipe};
use std::sync::Arc;

/// What builds shapes by default.
#[must_use]
pub fn geometry() -> Arc<dyn Geometry> {
    Arc::new(stand_in::Boxes)
}

/// The persistent names of the faces `recipe` builds to under `edition`, without building it: the
/// names the builder of that edition writes from the recipe ([`stand_in::names`],
/// [`kernel::names`]). A hosted element names its host's face by one of these.
///
/// # Errors
///
/// `EditionUnavailable` for an edition neither builder here is; the builder's own error for a
/// recipe it cannot build.
pub fn face_names(edition: &Edition, recipe: &Recipe) -> Result<Vec<FaceName>, GeometryError> {
    if *edition == stand_in::Boxes.edition() {
        stand_in::names(recipe)
    } else if edition.engine == kernel::ENGINE && edition.name_scheme == kernel::NAME_SCHEME {
        kernel::names(recipe)
    } else {
        Err(GeometryError {
            code: "EditionUnavailable".to_owned(),
            message: format!(
                "faces built by {} {} are not named here",
                edition.engine, edition.version
            ),
        })
    }
}
