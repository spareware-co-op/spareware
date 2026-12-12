//! The commands that make and change wall types and draw layered walls (job 4.1, CON-A4-F2-P1).
//! They go through the same edit log as `element.*`, with the same access check (`model.edit`)
//! and the same claims: a piece another person is working on is refused, and one person's edits
//! land in log order. Each is one entry, so one undo takes back all it wrote
//! ([`crate::cloud::undo`]).
//!
//! Each command checks the change with construct-walls' own rules (a wall type's layers and
//! core), construct-types' (types and instances) and construct-levels' (ties), and a drawn wall
//! with the very reader and plan the builders use ([`construct_regen::levels::recipe_at`] and
//! [`construct_regen::wall_plan::Layered::of`]), so a wall the command takes is one the builders
//! take. A refusal is the command's result, in the data crate's words, and changes nothing.
//! Nothing here reads a clock or a random number: the claim's time is the orderer's.
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `wall.type.create` | `type`, `name`, `assembly` | A wall type: of the walls category, its layers and core in its `@system.wall` block, listing every parameter bound to walls. If the document's parameter table does not yet define and bind `wall.location-line` and `wall.flipped` to walls, the table too, in the same entry, and every other type of the walls category then lists them |
//! | `wall.type.layers` | `type`, `assembly` | The wall type: its layers and core |
//! | `wall.type.rename` | `type`, `name` | The wall type, as `type.rename` |
//! | `wall.type.duplicate` | `type`, `new`, `name` | A copy of the wall type, layers and all, as `type.duplicate` |
//! | `wall.type.delete` | `type` | Its pointer goes, as `type.delete`: refused while a wall is of it |
//! | `wall.draw` | `element`, `name` (default the ID), `type`, `start`, `end`, `level`, `offset`, then `top` and `top_offset` or `height`, and `line`, `flipped`; for a curved wall `centre` and `turn`, or `through` | A new layered wall, straight or curved |
//! | `wall.join` | `element`, `with` (two layered walls that meet), `kind` (`butt`, `mitre` or `square-off`), `first` (the wall that runs through: for a butt or a square-off at a corner, either; at a cross, either; default `element`) | The wall of the two whose ID is the lower: its recipe's `joining`, the joint's choice kept there (a mitre with no wall that runs through) |
//! | `wall.join.end` | `element`, `at` (`start` or `end`), `allow` (yes or no) | The wall: whether joins are allowed at that end, in its recipe's `joining` |
//! | `wall.wrap` | `element`, `at` (`start` or `end`), `wrap` (whether that end wraps) | The wall: its wrapping at that end switched on or off, its recipe's `wrapping`, as the other program's control by each end; refused, in its words, where the wall's type does not wrap at ends |
//! | `wall.type.wrap` | `type`, `ends` and `inserts`, each optional (left out, kept) | The wall type: its wrapping at free ends (`none`, `exterior`, `interior`) and at inserts (`none`, `exterior`, `interior`, `both`) |
//! | `wall.type.stack` | `type`, `name`, `stack` | A stacked wall type (`stacked`): wall types one above another |
//! | `wall.ends` | `element`; `start`, `end` or both | The wall's ends moved, the walls joined at a moved end with it, what it hosts kept from the end that stayed (`handles`) |
//! | `wall.drag` | `element`, `by` | The straight wall moved square to its line, the walls joined to it going with it (`handles`) |
//! | `wall.flip` | `element` | The wall flipped about its location line (`handles`) |
//! | `wall.attach` | `element`, `attach` (`top` or `base`), `to` (a floor or a ceiling) | The wall's top or base attached to `to`, kept in its recipe's `attached` (`attach`) |
//! | `wall.detach` | `element`, `to` (left out, every one) | The wall detached from `to`, at both ends, or from all (`attach`) |
//! | `wall.levels` | `element`; any of `level`, `offset`, `top`, `top_offset`, `height`, `base_extension`, `top_extension` | The wall's base and top: its Constraints and its shape arrows; its Base and Top Extension Distance (`reach`) |
//! | `wall.slant` | `element`; `cross_section` (`vertical` or `slanted`), `angle` (typed, strictly between -90 and 90 degrees), either or both | The wall's Cross-Section and Angle From Vertical, its recipe's `slant`: there while Slanted (made Slanted it starts at 0), gone while Vertical (`slant`) |
//!
//! `assembly` is the layers from the exterior face to the interior face and the core between its
//! two boundaries, as construct-walls takes them: `{"core":{"exterior":1,"interior":2},
//! "layers":[{"function":"finish","thickness":"12.5 mm","material":"plasterboard-gypsum",
//! "wraps":true}, ...]}`; `function` is one of construct-walls' stored names (`structure`,
//! `substrate`, `thermal`, `finish` for Finish 1, `finish_2`, `membrane`), `thickness` typed text,
//! `wraps` no when left out. A layer may give its own `priority` at joins, 1 to 5 (the other
//! program's Priority column; its function's when left out, and given back only where it differs).
//! A layer may also say `"structural":true` (its material is the type's
//! structural material: one core layer at most) and `"variable":true` (its thickness may vary: one
//! layer at most, never 0 thick); each is no when left out, and a type's layers are given back with
//! each only where it is on. A layer may say `"extends"`: `top`, `bottom` or `both` (the edges at
//! which it runs past its wall's top or base by the wall's Top and Base Extension Distance, the
//! other program's unlocked region edges, job 28.35; never a layer 0 thick); `none` when left out,
//! and given back only where it extends.
//!
//! `wall.draw`: `start` and `end` are the reference line's two points in the model's plan, each
//! `[x, y]` as typed text (`["0", "4 m"]`); walking from `start` to `end`, the exterior is on the
//! right. `level` ties its base to a level (its ID; left out, on no level) `offset` above it
//! (typed text, default `0`). Its top is tied to the level `top`, `top_offset` above it, or it is
//! `height` (typed text) high, one or the other. `line` is the location line on its reference
//! line (construct-walls' keys, default the wall centreline) and `flipped` puts its exterior on
//! the left; each, when given, is the instance's own value. The record: kind `wall`, `level` 0,
//! placement 0, its type and category, its ties, and the recipe `construct/wall.layered` with
//! `start` and `end` as stored lengths, `height` a stored length or `{"tie":"top"}`, and `layers`
//! `{"wall":"type"}`, read from its type when it is built. Refused: an element of that ID, a line
//! with no length, a type the document lacks, a type of another category or one without layers,
//! a top at or below the base, both a top and a height or neither, and anything the builders
//! would refuse, in their words.
//!
//! A wall of a stacked wall type (piece A127, construct-regen's `stack`) is drawn by the same
//! command, straight only: its recipe is `construct/wall.stacked`, with `parts`
//! `{"wall":"stack"}` in place of `layers`, read from its type and its parts' types when it is
//! built.
//!
//! A curved wall (piece A102, construct-regen's `arc`) is drawn by the same command with a
//! `centre` (`[x, y]`, typed text) and `turn` (`left`, anticlockwise, the default, or `right`):
//! round the centre from `start`, its radius the start's distance from it to the nearest grid
//! step, to the direction of `end`; or with a `through` point: from `start` through it to `end`,
//! its centre the nearest grid point to the three points' circle's. The record is the same but
//! for its recipe, `construct/wall.arc`, which adds `centre`, `radius` and `turn` (`end` is the
//! point on the circle in the end's direction). Refused besides: both a centre and a third point,
//! three points in a line, a turn that is neither word, and a face that would reach the centre.
//!
//! Joins and wrapping (job 6.1, notes CON-A4-F2-P2-wall-joins and CON-A4-F2-P4-wall-wrapping):
//! a joint is two walls', so its choice is kept once, by the wall of the lower ID
//! (construct-walls' `keeper`), and `wall.join` writes and claims that wall's record; the other
//! is built again through the regenerator's `reads` as a change to any wall it meets builds it.
//! `wall.join` asks how the two meet (construct-regen's `joins::meeting_of`): at a corner any
//! kind; at a T nothing is chosen (the wall abutted always runs through, by layer priority),
//! and at a cross only a butt, either wall first (the stronger by layer priority runs through
//! whatever is chosen). Refused: walls that do not meet, a kind the joint does not take, a first
//! wall that is neither, a mitre with one. Each command is one entry, so one undo takes it back.
//!
//! `wall.draw` (a new wall joins the walls it meets), `wall.type.layers`, `wall.join` and
//! `wall.join.end` change walls' faces, so each is refused, naming the curtain system, when a
//! curtain system on a wall would no longer build (CON-A4-F6-P2).
//!
//! A selected wall's handles (plan job 25.5, piece A153) send `wall.ends`, which moves a straight
//! wall's ends and the walls joined at them, and `wall.flip`, which turns its side over; both are
//! in this module's `handles` file, with their table.
//!
//! Typed text is read with construct-params' metric display settings until a project keeps its
//! own. Later, with its place: changing a drawn wall's location line after it is drawn.
//!
//! The generic commands do not go behind these ([`generic_rules`]), as they do not behind the
//! floor commands: `element.create` of a layered wall, `element.set` of a layered wall's recipe
//! (or of a recipe that would make one), `type.create` of a walls type, and `type.rename`,
//! `type.duplicate` or `type.delete` of a wall type (a walls type holding its layers) are refused,
//! naming the command to use. A walls type without layers, which only a document made before this
//! rule can hold and which the wall commands refuse, is renamed, copied and deleted by the type
//! commands as before; a straight wall (`construct/wall.straight`) is no layered wall and is made
//! and changed by the element commands as before.
//!
//! For the page and the seed, without the log: [`default_type_args`], the `wall.type.create`
//! arguments of construct-walls' default wall types, which the page sends where a document has no
//! wall types and the seed sends for its models; and [`read_wall_types`], a document's wall types
//! with their layers as these commands take them, and the materials the layers are drawn in.

use crate::cloud::elements::ElementTool;
use crate::cloud::elements::write_record;
use crate::cloud::params::ParamTool;
use crate::cloud::tool::Tool;
use crate::cloud::{curtains, levels, params};
use construct_categories::{CategoryId, WALLS};
use construct_levels::{Length, Tie, parse_length, write_base, write_top};
use construct_materials::{MaterialId, Materials};
use construct_model::element::{Element, Placement};
use construct_model::geometry::{GeometryError, Recipe};
use construct_params::{ProjectParams, Units, Value};
use construct_regen::arc;
use construct_regen::joins::meeting_of;
use construct_regen::levels as placing;
use construct_regen::parameters::{self as records, At, CATEGORY_KEY, Context, TYPE_KIND};
use construct_regen::stack;
use construct_regen::wall_plan::{self, Layered};
use construct_regen::walls::type_arg;
use construct_types::{ElementType, Instance, SYSTEM_KEY_PREFIX, TypeError, Types};
use construct_views::VIEW_KIND;
use construct_walls::{
    Assembly, AtEnds, AtInserts, Choice, Edge, Extends, FLIPPED, Function, JOINING, JoinDisplay,
    JoinKind, Joining, LOCATION_LINE, Layer, LocationLine, Meeting, OwnWrap, Region, Rise, SAMPLE,
    Side, WRAPPING, WallEnd, WallError, Wrapping, assembly_of, default_walls, is_stacked_type,
    keeper, location_line_value, new_wall_type, parameter_definitions, vertical, with_assembly,
};
use kit_core::Id;
use kit_ops::{Change, Claim, ClaimChange, Edit};
use kit_store::{Place, Reader, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Context as Ordered, Outcome, claims};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;

pub(crate) mod arrivals;
mod attach;
mod handles;
mod reach;
mod slant;
mod stacked;

/// Every command here.
pub const COMMANDS: [&str; 18] = [
    "wall.draw",
    "wall.join",
    "wall.join.end",
    "wall.wrap",
    "wall.type.create",
    "wall.type.layers",
    "wall.type.wrap",
    "wall.type.rename",
    "wall.type.duplicate",
    "wall.type.delete",
    stacked::CREATE,
    handles::ENDS,
    handles::DRAG,
    handles::FLIP,
    attach::ATTACH,
    attach::DETACH,
    reach::LEVELS,
    slant::SLANT_COMMAND,
];

/// The kind of a drawn wall's record.
const WALL_KIND: &str = "wall";

/// Whether a command is one of these.
#[must_use]
pub fn is_command(cmd: &str) -> bool {
    COMMANDS.contains(&cmd)
}

/// The wall tool ([`Tool`]): wall types and layered walls.
pub struct WallTool;

impl Tool for WallTool {
    const NAME: &'static str = "wall";
    // Walls bound rooms unless a person says otherwise (job 6.3b): every wall this tool draws,
    // straight (`wall.layered`) or curved (`wall.arc`, piece A102), is of the walls category.
    const ROOM_BOUNDING: &'static [construct_rooms::Bounding] = &[construct_rooms::Bounding {
        category: construct_categories::WALLS,
        default: true,
    }];
    const COMMANDS: &'static [&'static str] = &COMMANDS;
    const GUARDS: &'static [&'static str] = &[ElementTool::NAME, ParamTool::NAME];
    const RULES: &'static [construct_warnings::Rule] = &[construct_warnings::WALL_OVERLAP];
    const FIELDS: &'static [construct_schedules::Quantity] = &[
        construct_schedules::WALL_LENGTH,
        construct_schedules::WALL_AREA,
        construct_schedules::WALL_VOLUME,
    ];

    async fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        context: &kit_sync::Context<'_>,
        edit: &Edit,
        claim_ms: u64,
    ) -> Result<Outcome, StoreError> {
        apply(txn, project, context, edit, claim_ms).await
    }

    async fn guard<T: Txn>(
        txn: &mut T,
        project: &Id,
        edit: &Edit,
    ) -> Result<Result<(), String>, StoreError> {
        generic_rules(txn, project, edit).await
    }
}

/// The arguments of every command here; each uses some of them.
#[derive(Deserialize, Default)]
struct Args {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    name: Option<String>,
    #[serde(default, rename = "type", with = "kit_ops::id::option")]
    type_id: Option<Id>,
    assembly: Option<AssemblyArgs>,
    start: Option<[String; 2]>,
    end: Option<[String; 2]>,
    /// A curved wall's centre (`wall.draw`, piece A102): drawn round it from `start` to the
    /// direction of `end`, the way `turn` says.
    centre: Option<[String; 2]>,
    /// A curved wall's third point: drawn from `start` through it to `end`.
    through: Option<[String; 2]>,
    /// Which way a curved wall drawn round its centre turns: `left` (anticlockwise) or `right`.
    turn: Option<String>,
    /// The base level: its ID, or an old page's integer ([`levels::tie_of_new`]).
    level: Option<serde_json::Value>,
    offset: Option<String>,
    #[serde(default, with = "kit_ops::id::option")]
    top: Option<Id>,
    top_offset: Option<String>,
    height: Option<String>,
    /// `wall.levels`' Base Extension Distance, typed text (job 28.35).
    base_extension: Option<String>,
    /// `wall.levels`' Top Extension Distance, typed text.
    top_extension: Option<String>,
    /// `wall.slant`: the wall's Cross-Section, `vertical` or `slanted`.
    cross_section: Option<String>,
    /// `wall.slant`: its Angle From Vertical, typed.
    angle: Option<String>,
    line: Option<String>,
    flipped: Option<bool>,
    /// `wall.join`'s other wall.
    #[serde(default, with = "kit_ops::id::option")]
    with: Option<Id>,
    /// `wall.join`'s kind.
    kind: Option<String>,
    /// `wall.join`'s wall that runs through.
    #[serde(default, with = "kit_ops::id::option")]
    first: Option<Id>,
    /// `wall.join`'s display: `view` (the view's setting), `clean` or `dont-clean`.
    display: Option<String>,
    /// `wall.join`'s view the display is for: a joint is drawn its own way in each view.
    #[serde(default, with = "kit_ops::id::option")]
    view: Option<Id>,
    /// `wall.drag`'s pull, `[x, y]` as typed text: only its part square to the wall's line counts.
    by: Option<[String; 2]>,
    /// `wall.join.end`'s end: `start` or `end`.
    at: Option<String>,
    /// `wall.join.end`'s answer.
    allow: Option<bool>,
    /// `wall.join.end`'s ends of every wall at one joint, for one edit (the Wall Joins tool).
    joint: Option<Vec<EndArgs>>,
    /// `wall.wrap`'s answer: whether the end `at` wraps.
    wrap: Option<bool>,
    /// `wall.type.wrap`'s wrapping at free ends.
    ends: Option<String>,
    /// Their wrapping at inserts.
    inserts: Option<String>,
    /// A stacked wall type's parts and alignment (`wall.type.stack`).
    stack: Option<serde_json::Value>,
    /// `wall.attach`'s end: `top` or `base`.
    attach: Option<String>,
    /// The element `wall.attach` attaches to, or `wall.detach` detaches from.
    #[serde(default, with = "kit_ops::id::option")]
    to: Option<Id>,
}

/// One end of one wall, as `wall.join.end`'s `joint` names it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EndArgs {
    #[serde(with = "kit_ops::id")]
    element: Id,
    at: String,
}

/// A wall type's layers and core as a person sends them, and its wrapping when it wraps.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssemblyArgs {
    core: CoreArgs,
    layers: Vec<LayerArgs>,
    wrap: Option<WrapArgs>,
    /// Its vertical structure (job 28.35); layers sent without it keep the type's.
    vertical: Option<VerticalArgs>,
}

/// A wall type's vertical structure as a person sends it: its Sample Height (6000 mm left out),
/// its cut-off height (half the Sample Height left out) and its regions (none: each layer its own
/// thickness from base to top), each length as typed text.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VerticalArgs {
    #[serde(default)]
    sample: Option<String>,
    #[serde(default)]
    cutoff: Option<String>,
    #[serde(default)]
    regions: Vec<RegionArgs>,
}

/// One region as a person sends it: its layer, its two depths from the exterior face, its bottom
/// and top, and where it extends.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RegionArgs {
    layer: usize,
    across: [String; 2],
    up: [RiseArgs; 2],
    #[serde(default)]
    extends: Extends,
}

/// A rise as a person sends it: `{"base": "1000 mm"}` up from the wall's base, `{"top": ...}` down
/// from its top.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum RiseArgs {
    Base(String),
    Top(String),
}

/// A wall type's wrapping as a person sends it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrapArgs {
    ends: String,
    inserts: String,
}

/// The core's two boundaries: each the count of layers on its exterior side.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CoreArgs {
    exterior: usize,
    interior: usize,
}

/// One layer as a person sends it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LayerArgs {
    function: Function,
    /// Typed text.
    thickness: String,
    material: String,
    #[serde(default)]
    wraps: bool,
    /// Its own priority, 1 to 5 (none for a membrane); its function's when left out.
    #[serde(default)]
    priority: Option<u8>,
    #[serde(default)]
    structural: bool,
    #[serde(default)]
    variable: bool,
    /// Where it runs past its wall's top or base: `top`, `bottom`, `both` or `none` (left out).
    #[serde(default)]
    extends: Extends,
}

/// The part of a person's row a claim needs.
#[derive(Deserialize)]
struct Named {
    name: String,
}

/// A command's answer: a store failure, or the command's own result.
type Answer = Result<Outcome, StoreError>;

fn need<T>(value: Option<T>, what: &str) -> Result<T, String> {
    value.ok_or_else(|| format!("This command needs {what}."))
}

/// Turns a data crate's refusal into the command's result.
fn why(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// How typed lengths are read: construct-params' metric display settings, until a project keeps
/// its own.
fn units() -> Units {
    Units::default()
}

/// A typed length, or construct-levels' refusal of the text.
fn length(text: &str) -> Result<Length, String> {
    parse_length(text, &units()).map_err(why)
}

/// One of construct-walls' fixed parameter IDs.
fn fixed(text: &str) -> Result<Id, String> {
    Id::parse(text).map_err(|_| format!("{text:?} is not an ID."))
}

/// A wrapping from what a person sent.
fn wrapping(sent: &WrapArgs) -> Result<Wrapping, String> {
    Ok(Wrapping {
        ends: at_ends(&sent.ends)?,
        inserts: at_inserts(&sent.inserts)?,
    })
}

fn at_ends(key: &str) -> Result<AtEnds, String> {
    AtEnds::from_key(key)
        .ok_or_else(|| format!("{key:?} is not a wrapping at ends: none, exterior or interior."))
}

fn at_inserts(key: &str) -> Result<AtInserts, String> {
    AtInserts::from_key(key).ok_or_else(|| {
        format!("{key:?} is not a wrapping at inserts: none, exterior, interior or both.")
    })
}

/// A wall type's layers and core from what a person sent, checked by construct-walls, with its
/// wrapping when sent (else none).
fn assembly(sent: AssemblyArgs) -> Result<Assembly, String> {
    let wrap = sent.wrap.as_ref().map(wrapping).transpose()?;
    let mut layers = Vec::with_capacity(sent.layers.len());
    for (at, layer) in sent.layers.into_iter().enumerate() {
        let thickness = parse_length(&layer.thickness, &units())
            .map_err(|e| format!("layer {at}'s thickness: {e}"))?;
        let material = MaterialId::parse(&layer.material).map_err(|e| why(WallError::from(e)))?;
        layers.push(
            Layer::new(layer.function, thickness, material, layer.wraps)
                .with_priority(layer.priority.or(layer.function.priority()))
                .with_structural(layer.structural)
                .with_variable(layer.variable)
                .with_extends(layer.extends),
        );
    }
    let made = Assembly::new(layers, sent.core.exterior, sent.core.interior).map_err(why)?;
    let made = match wrap {
        Some(wrap) => made.with_wrapping(wrap),
        None => made,
    };
    match &sent.vertical {
        Some(sent) => with_vertical(made, sent),
        None => Ok(made),
    }
}

/// `made` with the vertical structure a person sent, checked by construct-walls: the Sample
/// Height, then the cut-off height, then the regions.
fn with_vertical(made: Assembly, sent: &VerticalArgs) -> Result<Assembly, String> {
    let made = match &sent.sample {
        Some(sample) => made
            .with_sample(length(sample).map_err(|e| format!("the Sample Height: {e}"))?)
            .map_err(why)?,
        None => made,
    };
    let cutoff = match &sent.cutoff {
        Some(cutoff) => length(cutoff).map_err(|e| format!("the cut-off height: {e}"))?,
        None => vertical::half(made.sample()),
    };
    let made = made.with_cutoff(cutoff).map_err(why)?;
    let mut regions = Vec::with_capacity(sent.regions.len());
    for (at, region) in sent.regions.iter().enumerate() {
        let read =
            |text: &str, what: &str| length(text).map_err(|e| format!("region {at}'s {what}: {e}"));
        let rise = |sent: &RiseArgs, what: &str| -> Result<Rise, String> {
            Ok(match sent {
                RiseArgs::Base(by) => Rise {
                    from: Edge::Base,
                    by: read(by, what)?,
                },
                RiseArgs::Top(by) => Rise {
                    from: Edge::Top,
                    by: read(by, what)?,
                },
            })
        };
        let [near, far] = &region.across;
        let [bottom, top] = &region.up;
        regions.push(Region {
            layer: region.layer,
            across: [read(near, "depth")?, read(far, "depth")?],
            up: [rise(bottom, "bottom")?, rise(top, "top")?],
            extends: region.extends,
        });
    }
    made.with_regions(regions).map_err(why)
}

/// `made` with the vertical structure of the type it replaces, `before`: its Sample Height, and
/// its cut-off height and regions where it has regions (a plain type's layers set anew put the
/// cut-off at half the Sample Height, as the other program's do). Regions a change of the layers'
/// thicknesses no longer fits are refused: the layers and regions are then sent together.
fn keeping_vertical(made: &Assembly, before: &Assembly) -> Result<Assembly, String> {
    let made = made.with_sample(before.sample()).map_err(why)?;
    if before.regions().is_empty() {
        return made
            .with_cutoff(vertical::half(before.sample()))
            .map_err(why);
    }
    made.with_cutoff(before.cutoff())
        .and_then(|made| made.with_regions(before.regions().to_vec()))
        .map_err(|_| {
            "a type whose layers change up its height takes a change of its layers' thicknesses with its regions".to_owned()
        })
}

/// The document's parameter table with the two wall instance parameters defined and bound to
/// walls, each held by the instance with its default; `None` when it has them already. A table
/// that defines either ID as another parameter is refused: its wall types could not read it.
fn with_wall_parameters(context: &Context) -> Result<Option<ProjectParams>, String> {
    let mut table = context.table.clone();
    let mut changed = false;
    for (definition, default) in parameter_definitions().map_err(why)? {
        let id = definition.id().clone();
        match table.definition(&id) {
            None => {
                table = table
                    .add_project_parameter(definition.clone())
                    .map_err(why)?;
                changed = true;
            }
            Some(found) if *found == definition => {}
            Some(_) => {
                return Err(format!(
                    "{id} is another parameter in this model, so a wall type cannot read it."
                ));
            }
        }
        let bound = table
            .binding(&id)
            .is_some_and(|(_, categories)| categories.contains(&WALLS));
        if !bound {
            table = table
                .bind(
                    &context.categories,
                    &id,
                    &[WALLS],
                    definition.holder(),
                    Some(default),
                )
                .map_err(why)?;
            changed = true;
        }
    }
    Ok(changed.then_some(table))
}

/// What a command is run against: the store, where, who, and when the orderer says it is.
struct Run<'a, T: Txn> {
    txn: &'a mut T,
    project: &'a Id,
    document: &'a Id,
    edit: &'a Edit,
    now_ms: u64,
    claim_ms: u64,
}

impl<T: Txn> Run<'_, T> {
    /// The claim this person takes on a piece, or who else holds it.
    async fn claim(&mut self, piece: &Id) -> Result<Result<Claim, String>, StoreError> {
        let holder = claims::held_by_another(
            self.txn,
            self.project,
            self.document,
            piece,
            &self.edit.person,
            self.now_ms,
        )
        .await?;
        if let Some(claim) = holder {
            return Ok(Err(format!("{} is working on this.", claim.name)));
        }
        let person: Option<Named> =
            read_row(self.txn, &Place::Person(self.edit.person.clone()).key()).await?;
        let name = person.map_or_else(|| self.edit.person.to_string(), |person| person.name);
        Ok(Ok(Claim {
            person: self.edit.person.clone(),
            name,
            // milliseconds since 1970 plus a claim's length: far below u64::MAX
            until_ms: self.now_ms.saturating_add(self.claim_ms),
        }))
    }

    /// The document's current record of a piece, and its hash.
    async fn current(&mut self, id: &Id) -> Result<Option<(Id, Element)>, StoreError> {
        records::read_element(self.txn, self.project, self.document, id).await
    }

    /// Writes a record and points its piece at it; the change, from what it was.
    async fn put(&mut self, record: &Element) -> Result<Change, StoreError> {
        let before = self.current(&record.id).await?.map(|(hash, _)| hash);
        let hash = write_record(self.txn, self.project, record).await?;
        let pointer = Place::Piece {
            project: self.project.clone(),
            document: self.document.clone(),
            piece: record.id.clone(),
        };
        self.txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
        Ok(Change {
            piece: record.id.clone(),
            before,
            after: Some(hash),
        })
    }

    /// Writes one record whose piece this person claims, as the command's whole result.
    async fn put_claimed(&mut self, record: &Element) -> Answer {
        let claim = match self.claim(&record.id).await? {
            Ok(claim) => claim,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let change = self.put(record).await?;
        let claim = claims::take(self.txn, self.project, self.document, &record.id, claim).await?;
        Ok(Ok(Applied {
            changes: vec![change],
            claims: vec![claim],
            ..Applied::default()
        }))
    }

    /// Writes records whose pieces this person claims, as the command's whole result, refused
    /// when it leaves a curtain system on a wall that no longer builds, as [`Run::put_checked`].
    async fn put_all_checked(&mut self, records: &[Element]) -> Answer {
        let mut held = Vec::with_capacity(records.len());
        for record in records {
            match self.claim(&record.id).await? {
                Ok(claim) => held.push(claim),
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
        let mut applied = Applied::default();
        for (record, claim) in records.iter().zip(held) {
            applied.changes.push(self.put(record).await?);
            let claim =
                claims::take(self.txn, self.project, self.document, &record.id, claim).await?;
            applied.claims.push(claim);
        }
        let still =
            curtains::systems_still_build(self.txn, self.project, self.document, None).await?;
        if let Err(refusal) = still {
            return Ok(Err(refusal));
        }
        Ok(Ok(applied))
    }

    /// [`Run::put_claimed`], refused when it leaves a curtain system on a wall that no longer
    /// builds, naming the system (CON-A4-F6-P2): a wall's layers and joints shape its faces.
    async fn put_checked(&mut self, record: &Element) -> Answer {
        let applied = self.put_claimed(record).await?;
        if applied.is_ok() {
            let still =
                curtains::systems_still_build(self.txn, self.project, self.document, None).await?;
            if let Err(refusal) = still {
                return Ok(Err(refusal));
            }
        }
        Ok(applied)
    }

    /// Every type of the document, read against `context`, as construct-types keeps them.
    async fn types(&mut self, context: &Context) -> Result<Result<Types, String>, StoreError> {
        let all = records::read_document(self.txn, self.project, self.document).await?;
        let records: Vec<Element> = all
            .into_values()
            .map(|(_, record)| record)
            .filter(|record| record.kind == TYPE_KIND)
            .collect();
        Ok(Types::from_records(&records, &context.params, &context.categories).map_err(why))
    }
}

/// A wall type of the document: a type of the walls category with layers in its wall block. The
/// inner error is why not, in construct-types' or construct-walls' words.
async fn wall_type<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    context: &Context,
    id: &Id,
) -> Result<Result<ElementType, String>, StoreError> {
    let ty = match records::read_type(txn, project, document, id, context).await? {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    Ok(assembly_of(&ty).map(|_| ty).map_err(why))
}

/// Runs one of these commands.
///
/// # Errors
///
/// A store error; a command that cannot be made is the outcome's error instead.
pub async fn apply<T: Txn>(
    txn: &mut T,
    project: &Id,
    context: &Ordered<'_>,
    edit: &Edit,
    claim_ms: u64,
) -> Result<Outcome, StoreError> {
    let args: Args = match serde_json::from_value(edit.args.clone()) {
        Ok(args) => args,
        Err(e) => return Ok(Err(format!("That edit isn't valid: {e}"))),
    };
    let document = match records::read_context(txn, project, &edit.target).await? {
        Ok(document) => document,
        Err(refusal) => return Ok(Err(refusal)),
    };
    // Renaming, copying and deleting a wall type are the type commands' own, once it is known to
    // be a wall type: the same rules, the same words.
    if let Some(as_type) = edit.cmd.strip_prefix("wall.")
        && matches!(as_type, "type.rename" | "type.duplicate" | "type.delete")
    {
        let id = match need(args.type_id, "a wall type") {
            Ok(id) => id,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if let Err(refusal) = wall_type(txn, project, &edit.target, &document, &id).await? {
            return Ok(Err(refusal));
        }
        let mut by_type = edit.clone();
        as_type.clone_into(&mut by_type.cmd);
        return params::apply(txn, project, context, &by_type, claim_ms).await;
    }
    let mut run = Run {
        txn,
        project,
        document: &edit.target,
        edit,
        now_ms: context.now_ms,
        claim_ms,
    };
    match edit.cmd.as_str() {
        "wall.type.create" => create_type(&mut run, &document, args).await,
        "wall.type.layers" => set_layers(&mut run, &document, args).await,
        "wall.type.wrap" => type_wrap(&mut run, &document, args).await,
        "wall.draw" => draw(&mut run, &document, args).await,
        "wall.join" => join(&mut run, args).await,
        "wall.join.end" => join_end(&mut run, args).await,
        "wall.wrap" => wall_wrap(&mut run, &document, args).await,
        stacked::CREATE => stacked::create(&mut run, &document, args).await,
        handles::ENDS => handles::move_ends(&mut run, args).await,
        handles::DRAG => handles::drag_wall(&mut run, args).await,
        handles::FLIP => handles::flip(&mut run, args).await,
        attach::ATTACH => attach::attach(&mut run, args).await,
        attach::DETACH => attach::detach(&mut run, args).await,
        reach::LEVELS => reach::set_levels(&mut run, &document, args).await,
        slant::SLANT_COMMAND => slant::set_slant(&mut run, args).await,
        other => Ok(Err(format!("Unknown command {other}."))),
    }
}

async fn create_type<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let sent = (|| {
        let id = need(args.type_id, "a wall type")?;
        let name = need(args.name, "a name")?;
        let assembly = assembly(need(args.assembly, "the layers and core")?)?;
        Ok::<_, String>((id, name, assembly))
    })();
    let (id, name, assembly) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    add_type(run, context, &id, |after| {
        new_wall_type(
            id.clone(),
            &name,
            &assembly,
            &after.params,
            &after.categories,
        )
        .map_err(why)
    })
    .await
}

/// A new wall type `id`, made by `build_type` against the document's context once its parameter
/// table defines and binds the wall parameters, written as `wall.type.create` writes one: listing
/// every parameter bound to walls, the table too when it grew, and every other wall type then
/// listing the wall parameters. The stacked wall type's command ([`stacked`]) writes its type the
/// same way.
async fn add_type<T: Txn>(
    run: &mut Run<'_, T>,
    context: &Context,
    id: &Id,
    build_type: impl FnOnce(&Context) -> Result<ElementType, String>,
) -> Answer {
    if run.current(id).await?.is_some() {
        return Ok(Err("That element already exists.".to_owned()));
    }
    let grown = match with_wall_parameters(context) {
        Ok(grown) => grown,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let after = match &grown {
        Some(table) => match Context::new(table.clone()) {
            Ok(after) => after,
            Err(refusal) => return Ok(Err(refusal)),
        },
        None => context.clone(),
    };
    // A new wall type lists every parameter bound to walls, as `type.create` does.
    let made = (|| {
        let mut ty = build_type(&after)?;
        for applicable in after.table.parameters_of(&after.categories, WALLS) {
            let parameter = applicable.definition.id();
            if !ty.has(parameter) {
                ty.add_parameter(&after.params, parameter).map_err(why)?;
            }
        }
        Ok::<_, String>(ty)
    })();
    let ty = match made {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut types = match run.types(&after).await? {
        Ok(types) => types,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let others: Vec<ElementType> = types.in_category(WALLS).into_iter().cloned().collect();
    let record = ty.to_record(run.document);
    if let Err(e) = types.add(ty) {
        return Ok(Err(why(e)));
    }

    // Every piece it writes is claimed first, so another person's claim turns it all back.
    let mut pieces = vec![record.id.clone()];
    if grown.is_some() {
        pieces.push(records::table_id());
    }
    let mut held = Vec::new();
    for piece in pieces {
        match run.claim(&piece).await? {
            Ok(claim) => held.push((piece, claim)),
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
    let mut changes = vec![run.put(&record).await?];
    if let Some(table) = &grown {
        let table = match records::table_record(run.document, table) {
            Ok(table) => table,
            Err(refusal) => return Ok(Err(refusal)),
        };
        changes.push(run.put(&table).await?);
        // Every other wall type lists the two parameters from now on, as `parameter.bind` does.
        let wall_parameters = [fixed(LOCATION_LINE), fixed(FLIPPED)];
        for other in others {
            let mut listed = other.clone();
            for parameter in &wall_parameters {
                let parameter = match parameter {
                    Ok(parameter) => parameter,
                    Err(refusal) => return Ok(Err(refusal.clone())),
                };
                if !listed.has(parameter)
                    && let Err(e) = listed.add_parameter(&after.params, parameter)
                {
                    return Ok(Err(why(e)));
                }
            }
            if listed != other {
                changes.push(run.put(&listed.to_record(run.document)).await?);
            }
        }
    }
    let mut taken: Vec<ClaimChange> = Vec::new();
    for (piece, claim) in held {
        taken.push(claims::take(run.txn, run.project, run.document, &piece, claim).await?);
    }
    Ok(Ok(Applied {
        changes,
        claims: taken,
        ..Applied::default()
    }))
}

async fn set_layers<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let sent = (|| {
        let id = need(args.type_id, "a wall type")?;
        let sent = need(args.assembly, "the layers and core")?;
        let keeps = (sent.wrap.is_none(), sent.vertical.is_none());
        Ok::<_, String>((id, assembly(sent)?, keeps))
    })();
    let (id, assembly, (keeps_wrap, keeps_vertical)) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let ty = match wall_type(run.txn, run.project, run.document, context, &id).await? {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    // Layers sent without a wrap keep the type's wrapping, and without a vertical structure its
    // vertical structure.
    let before = assembly_of(&ty).ok();
    let assembly = match (keeps_wrap, &before) {
        (true, Some(before)) => assembly.with_wrapping(before.wrap()),
        _ => assembly,
    };
    let assembly = match (keeps_vertical, &before) {
        (true, Some(before)) => match keeping_vertical(&assembly, before) {
            Ok(kept) => kept,
            Err(refusal) => return Ok(Err(refusal)),
        },
        _ => assembly,
    };
    let changed = match with_assembly(ty, &assembly) {
        Ok(changed) => changed,
        Err(e) => return Ok(Err(why(e))),
    };
    run.put_checked(&changed.to_record(run.document)).await
}

async fn type_wrap<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let id = match need(args.type_id, "a wall type") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let ty = match wall_type(run.txn, run.project, run.document, context, &id).await? {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let changed = (|| {
        let before = assembly_of(&ty).map_err(why)?;
        let mut wrap = before.wrap();
        if let Some(ends) = &args.ends {
            wrap.ends = at_ends(ends)?;
        }
        if let Some(inserts) = &args.inserts {
            wrap.inserts = at_inserts(inserts)?;
        }
        if args.ends.is_none() && args.inserts.is_none() {
            return Err("This command needs a wrapping at ends or at inserts.".to_owned());
        }
        with_assembly(ty.clone(), &before.with_wrapping(wrap)).map_err(why)
    })();
    match changed {
        Ok(changed) => run.put_claimed(&changed.to_record(run.document)).await,
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// A layered wall of the document, by ID, or why not.
async fn layered_wall<T: Txn>(
    run: &mut Run<'_, T>,
    id: &Id,
) -> Result<Result<Element, String>, StoreError> {
    Ok(match run.current(id).await? {
        Some((_, record)) if arc::is_wall(&record.recipe) => Ok(record),
        Some((_, record)) => Err(format!("{} is not a layered wall.", record.name)),
        None => Err(format!("{id} is not in this model.")),
    })
}

/// `record` with its recipe argument `key` set to `value`, or taken away for `None`.
fn with_arg(record: &Element, key: &str, value: Option<serde_json::Value>) -> Element {
    let mut out = record.clone();
    match value {
        Some(value) => {
            out.recipe.args.insert(key.to_owned(), value);
        }
        None => {
            out.recipe.args.remove(key);
        }
    }
    out
}

/// A wall's own join choices as its record keeps them, or why they do not read.
fn joining_of(record: &Element) -> Result<Joining, String> {
    Joining::from_json(record.recipe.args.get(JOINING)).map_err(|e| format!("{}: {e}", record.name))
}

/// `wall.join`'s display as sent, with its view: `None` for none sent, `Some((view, None))` for
/// the view's setting.
type Shown = Option<(Id, Option<JoinDisplay>)>;

/// What `wall.join` was sent: the two walls, the kind of joint (if one) and the display (if one),
/// or why it is refused before any wall is read.
fn join_sent(args: &Args) -> Result<(Id, Id, Option<JoinKind>, Shown), String> {
    let a = need(args.element.clone(), "a wall")?;
    let b = need(args.with.clone(), "the wall it meets")?;
    let kind = match &args.kind {
        None => None,
        Some(kind) => Some(JoinKind::from_key(kind).ok_or_else(|| {
            format!("{kind:?} is not a kind of joint: butt, mitre or square-off.")
        })?),
    };
    let display = match args.display.as_deref() {
        None => None,
        Some(shown) => {
            let display = match shown {
                "view" => None,
                shown => Some(JoinDisplay::from_key(shown).ok_or_else(|| {
                    format!("{shown:?} is not a display of a joint: view, clean or dont-clean.")
                })?),
            };
            let view = need(args.view.clone(), "the view the display is for")?;
            Some((view, display))
        }
    };
    if display.is_none() && args.view.is_some() {
        return Err("A view is named with a display.".to_owned());
    }
    if kind.is_none() && display.is_none() {
        return Err("This command needs a kind of joint or a display.".to_owned());
    }
    if kind.is_none() && args.first.is_some() {
        return Err("The wall that runs through is chosen with a kind of joint.".to_owned());
    }
    if a == b {
        return Err("A wall is not joined with itself.".to_owned());
    }
    Ok((a, b, kind, display))
}

/// `wall.join`: the joint of two walls made a kind (`butt`, `mitre` or `square-off`, `first` the
/// wall that runs through) and drawn a way (`display`), each as the Wall Joins tool chooses
/// (job 28.36). Kept by the wall of the lower ID. A kind is chosen at a corner or, as a butt, at
/// a cross; a display at any joint.
async fn join<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let (a, b, kind, display) = match join_sent(&args) {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let one = match layered_wall(run, &a).await? {
        Ok(one) => one,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let two = match layered_wall(run, &b).await? {
        Ok(two) => two,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let met = meeting_of(run.txn, run.project, run.document, (&one, &two), At::Now).await?;
    let Some(met) = met else {
        return Ok(Err(format!("{} and {} do not meet.", one.name, two.name)));
    };
    if let Some(first) = &args.first
        && *first != a
        && *first != b
    {
        return Ok(Err(format!(
            "The wall that runs through is {} or {}.",
            one.name, two.name
        )));
    }
    let names = (one.name.clone(), two.name.clone());
    let (a_text, b_text) = (a.to_string(), b.to_string());
    let (kept, other) = if keeper(&a_text, &b_text) == a_text {
        (one, b_text)
    } else {
        (two, a_text)
    };
    let mut joining = match joining_of(&kept) {
        Ok(joining) => joining,
        Err(refusal) => return Ok(Err(refusal)),
    };
    // The wall the joint's order names first: as sent, else as the joint has it.
    let named = match &args.first {
        Some(first) => Some(first.to_string()),
        None => joining.with.get(&other).and_then(|c| c.first.clone()),
    };
    let choice = match (&met, kind) {
        (_, None) => None,
        (Meeting::Tee { through }, Some(_)) => {
            return Ok(Err(format!(
                "{} and {} meet at a T: {through} runs through, as their layers' priorities                  have it, and there is nothing to choose.",
                names.0, names.1
            )));
        }
        (Meeting::Cross, Some(JoinKind::Mitre | JoinKind::SquareOff)) => {
            return Ok(Err(format!(
                "{} and {} cross: a cross is a butt, one wall running through.",
                names.0, names.1
            )));
        }
        // A mitre at a corner is kept: a corner with no choice is a butt, the wall there first
        // running through (piece A259, as the other program's default join). Every kind keeps the
        // joint's order (the other program's Previous and Next stay on at a mitre, read 13 Dec
        // 2026): the wall named first, else the one the joint had; a mitre need not have one.
        (Meeting::Corner, Some(JoinKind::Mitre)) => Some(Choice {
            kind: JoinKind::Mitre,
            first: named.clone(),
        }),
        (_, Some(kind)) => Some(Choice {
            kind,
            first: Some(named.clone().unwrap_or_else(|| a.to_string())),
        }),
    };
    if let Some(choice) = choice {
        joining.with.insert(other.clone(), choice);
    }
    if let Some((view, display)) = display {
        match run.current(&view).await? {
            Some((_, record)) if record.kind == VIEW_KIND => {}
            Some((_, record)) => return Ok(Err(format!("{} is not a view.", record.name))),
            None => return Ok(Err(format!("{view} is not in this model."))),
        }
        let views = joining.display.entry(other.clone()).or_default();
        match display {
            Some(display) => {
                views.insert(view.to_string(), display);
            }
            None => {
                views.remove(view.as_str());
            }
        }
        if views.is_empty() {
            joining.display.remove(&other);
        }
    }
    let record = with_arg(&kept, JOINING, joining.to_json());
    run.put_checked(&record).await
}

/// The ends `wall.join.end` was sent, each wall's ID and end: `element` and `at`, or every one of
/// `joint`; or why not.
fn ends_sent(args: &Args) -> Result<Vec<(Id, WallEnd)>, String> {
    let end_of = |at: &str| {
        WallEnd::from_key(at)
            .ok_or_else(|| format!("{at:?} is not an end of a wall: start or end."))
    };
    match (&args.joint, &args.element) {
        (Some(_), Some(_)) => {
            Err("Name one wall's end, or the ends at a joint, not both.".to_owned())
        }
        (Some(joint), None) => {
            if joint.is_empty() {
                return Err("The joint names no wall's end.".to_owned());
            }
            let mut out: Vec<(Id, WallEnd)> = Vec::with_capacity(joint.len());
            for one in joint {
                let end = end_of(&one.at)?;
                if out.iter().any(|(id, _)| *id == one.element) {
                    return Err(format!("{} is named twice at the joint.", one.element));
                }
                out.push((one.element.clone(), end));
            }
            Ok(out)
        }
        (None, _) => {
            let id = need(args.element.clone(), "a wall")?;
            let at = need(args.at.clone(), "an end: start or end")?;
            Ok(vec![(id, end_of(&at)?)])
        }
    }
}

/// `wall.join.end`: joins allowed or not at one end of a wall, or at the ends of every wall at
/// one joint in one edit (the Wall Joins tool's Allow join and Disallow join, job 28.36), each
/// wall's record claimed.
async fn join_end<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let sent = ends_sent(&args).and_then(|ends| {
        let allow = need(args.allow, "whether joins are allowed there")?;
        Ok::<_, String>((ends, allow))
    });
    let (ends, allow) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut records = Vec::with_capacity(ends.len());
    for (id, end) in &ends {
        let wall = match layered_wall(run, id).await? {
            Ok(wall) => wall,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let mut joining = match joining_of(&wall) {
            Ok(joining) => joining,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if let Some(slot) = joining.allowed.get_mut(end.index()) {
            *slot = allow;
        }
        records.push(with_arg(&wall, JOINING, joining.to_json()));
    }
    run.put_all_checked(&records).await
}

/// `wall.wrap`: a wall's wrapping switched on or off at one end, as the other program's control
/// by each end of a chosen wall (read from its 2027 on 12 Dec 2026). Its type says which side
/// wraps; where the type does not wrap at ends it is refused in that program's words, as there.
/// A stacked wall's parts each read their own type, so it is not refused for its stacked type.
async fn wall_wrap<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let sent = (|| {
        let id = need(args.element.clone(), "a wall")?;
        let at = need(args.at.clone(), "an end: start or end")?;
        let end = WallEnd::from_key(&at)
            .ok_or_else(|| format!("{at:?} is not an end of a wall: start or end."))?;
        let wrap = need(args.wrap, "whether that end wraps")?;
        Ok::<_, String>((id, end, wrap))
    })();
    let (id, end, wrap) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let wall = match layered_wall(run, &id).await? {
        Ok(wall) => wall,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some(type_id) = construct_regen::parameters::type_of(&wall) else {
        return Ok(Err(format!("{} names no wall type.", wall.name)));
    };
    let ty = match records::read_type(run.txn, run.project, run.document, &type_id, context).await?
    {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if !is_stacked_type(&ty) {
        let ends = match assembly_of(&ty) {
            Ok(assembly) => assembly.wrap().ends,
            Err(e) => return Ok(Err(why(e))),
        };
        if ends == AtEnds::None {
            return Ok(Err("End wrapping is disabled in wall type.".to_owned()));
        }
    }
    let mut own = match OwnWrap::from_json(wall.recipe.args.get(WRAPPING)) {
        Ok(own) => own,
        Err(e) => return Ok(Err(format!("{}: {e}", wall.name))),
    };
    if let Some(slot) = own.off.get_mut(end.index()) {
        *slot = !wrap;
    }
    let record = with_arg(&wall, WRAPPING, own.to_json());
    run.put_claimed(&record).await
}

/// A point from two typed lengths.
fn point(sent: Option<[String; 2]>, what: &str) -> Result<[Length; 2], String> {
    let [x, y] = need(sent, what)?;
    Ok([length(&x)?, length(&y)?])
}

/// A point as a recipe holds it: `[x, y]` as two stored lengths.
fn stored_point([x, y]: [Length; 2]) -> serde_json::Value {
    json!([Value::Length(x).stored(), Value::Length(y).stored()])
}

/// A plan point in grid steps.
fn steps_of([x, y]: [Length; 2]) -> [i64; 2] {
    [x.steps(), y.steps()]
}

/// A drawn wall's recipe: a layered wall's on its line, or a curved wall's on its arc, its
/// height as its ties give it and its layers read from its type.
fn drawn_recipe(
    (start, end): ([Length; 2], [Length; 2]),
    arc: Option<&arc::ArcLine>,
    height: serde_json::Value,
    is_stack: bool,
) -> Recipe {
    if is_stack {
        return stacked::drawn_recipe((start, end), height);
    }
    let mut recipe_args = BTreeMap::new();
    recipe_args.insert("start".to_owned(), stored_point(start));
    recipe_args.insert("end".to_owned(), stored_point(end));
    if let Some(arc) = arc {
        for (key, value) in arc.args() {
            recipe_args.insert(key.to_owned(), value);
        }
    }
    recipe_args.insert("height".to_owned(), height);
    recipe_args.insert("layers".to_owned(), type_arg());
    let op = if arc.is_some() {
        arc::OP
    } else {
        wall_plan::OP
    };
    Recipe::construct(op, recipe_args)
}

/// The arc a `wall.draw` of a curved wall asks for (piece A102): round `centre` from `start` to
/// the direction of `end`, the way `turn` says, or from `start` through `through` to `end`; `None`
/// for a straight wall. The inner error is the refusal, in words.
fn arc_of(
    args: &Args,
    name: &str,
    (start, end): ([Length; 2], [Length; 2]),
) -> Result<Option<arc::ArcLine>, String> {
    let made = match (&args.centre, &args.through) {
        (None, None) => return Ok(None),
        (Some(_), Some(_)) => {
            return Err(format!(
                "{name}: a curved wall is drawn round a centre or through a third point, not both."
            ));
        }
        (Some(centre), None) => {
            let centre = point(Some(centre.clone()), "a centre")?;
            let turn = match args.turn.as_deref() {
                None => arc::Turn::Left,
                Some(word) => arc::Turn::from_key(word).ok_or_else(|| {
                    format!("{name}: a curved wall turns left or right, not {word}.")
                })?,
            };
            arc::from_centre(steps_of(centre), steps_of(start), steps_of(end), turn)
        }
        (None, Some(through)) => {
            let through = point(Some(through.clone()), "a third point")?;
            arc::through(steps_of(start), steps_of(through), steps_of(end))
        }
    };
    made.map(Some).map_err(|e| format!("{name}: {}", e.message))
}

/// Whether the builders take a drawn wall's filled recipe, read the way they read it: the build
/// failure, in their words, if not. A layered wall's solids are worked out here too, so a wall no
/// taller than its type's regions allow is refused when drawn or lowered, in the other program's
/// words, not only when built (job 28.35).
fn builds(filled: &Recipe) -> Result<(), GeometryError> {
    if arc::is_arc(filled) {
        return arc::ArcWall::of(filled)
            .and_then(|wall| wall.facetted())
            .map(|_| ());
    }
    if stack::is_stacked(filled) {
        return stack::Stacked::of(filled).map(|_| ());
    }
    Layered::of(filled).and_then(|wall| {
        construct_regen::wall_regions::columns(&wall)?;
        construct_regen::kernel::attach_holds(&wall)
    })
}

async fn draw<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let id = match need(args.element.clone(), "an element") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if run.current(&id).await?.is_some() {
        return Ok(Err("That element already exists.".to_owned()));
    }
    let name = args.name.clone().unwrap_or_else(|| id.to_string());
    let type_id = match need(args.type_id.clone(), "a wall type") {
        Ok(type_id) => type_id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let ty = match records::read_type(run.txn, run.project, run.document, &type_id, context).await?
    {
        Ok(ty) if ty.category() != WALLS => {
            let refusal = TypeError::OtherCategory {
                from: WALLS,
                to: ty.category(),
            };
            return Ok(Err(why(refusal)));
        }
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let is_stack = match stacked::readable(&ty) {
        Ok(is_stack) => is_stack,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let shaped = (|| {
        let start = point(args.start.clone(), "a start")?;
        let end = point(args.end.clone(), "an end")?;
        if start == end {
            return Err(format!(
                "{name}'s start and end are the same point: a wall has a length."
            ));
        }
        let arc = arc_of(&args, &name, (start, end))?;
        if is_stack && arc.is_some() {
            return Err(format!("{name}: a stacked wall runs straight."));
        }
        Ok::<_, String>((start, end, arc, own_values(context, &ty, &args)?))
    })();
    let (start, end, arc, mut props) = match shaped {
        Ok(shaped) => shaped,
        Err(refusal) => return Ok(Err(refusal)),
    };
    props.insert(CATEGORY_KEY.to_owned(), records::write_category(WALLS));
    let height = match ties(run, &args, &name, &mut props).await? {
        Ok(height) => height,
        Err(refusal) => return Ok(Err(refusal)),
    };

    let record = Element {
        id: id.clone(),
        document: run.document.clone(),
        kind: WALL_KIND.to_owned(),
        name: name.clone(),
        // On no level by number: the tie in `props` is its level.
        level: 0,
        // Its line is in the model's plan, so its frame is the model's.
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: drawn_recipe((start, end), arc.as_ref(), height, is_stack),
        props,
        references: Vec::new(),
    };
    if let Err(refusal) =
        levels::top_is_above_base(run.txn, run.project, run.document, &record).await?
    {
        return Ok(Err(refusal));
    }
    // What the builders would make of it, read the way they read it.
    let built =
        match placing::recipe_at(run.txn, run.project, run.document, &record, At::Now).await? {
            Ok(filled) => builds(&filled),
            Err(failed) => Err(failed),
        };
    if let Err(failed) = built {
        return Ok(Err(format!("{name}: {}", failed.message)));
    }

    let hash = write_record(run.txn, run.project, &record).await?;
    let pointer = Place::Piece {
        project: run.project.clone(),
        document: run.document.clone(),
        piece: id.clone(),
    };
    run.txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
    // A new wall that meets another is joined to it, which reshapes that wall's faces.
    if let Err(refusal) =
        curtains::systems_still_build(run.txn, run.project, run.document, None).await?
    {
        return Ok(Err(refusal));
    }
    Ok(Ok(Applied {
        changes: vec![Change {
            piece: id,
            before: None,
            after: Some(hash),
        }],
        ..Applied::default()
    }))
}

/// A new wall's ties, written into its `props`: its base on a level or on none, and its top on a
/// level; and its recipe's `height`, `{"tie":"top"}` or the stored length it was given. The inner
/// error is the refusal, in words.
async fn ties<T: Txn>(
    run: &mut Run<'_, T>,
    args: &Args,
    name: &str,
    props: &mut BTreeMap<String, String>,
) -> Result<Result<serde_json::Value, String>, StoreError> {
    let base =
        match levels::tie_of_new(run.txn, run.project, run.document, args.level.as_ref()).await? {
            Ok(base) => base,
            Err(refusal) => return Ok(Err(refusal)),
        };
    let base = match (base, args.offset.as_deref()) {
        (base, None) => base,
        (Some(tie), Some(text)) => match length(text) {
            Ok(offset) => Some(Tie { offset, ..tie }),
            Err(refusal) => return Ok(Err(refusal)),
        },
        (None, Some(_)) => {
            return Ok(Err(
                "A base offset is measured from a level, and none is given.".to_owned(),
            ));
        }
    };
    write_base(props, base.as_ref());
    Ok(match (&args.top, &args.height, &args.top_offset) {
        (Some(top), None, offset) => {
            if let Err(refusal) = levels::level_now(run.txn, run.project, run.document, top).await?
            {
                return Ok(Err(refusal));
            }
            offset
                .as_deref()
                .map_or(Ok(Length::from_steps(0)), length)
                .map(|offset| {
                    let tie = Tie {
                        level: top.clone(),
                        offset,
                    };
                    write_top(props, Some(&tie));
                    placing::top_arg()
                })
        }
        (None, Some(_), Some(_)) => {
            Err("A top offset is measured from a top level, and none is given.".to_owned())
        }
        (None, Some(text), None) => match length(text) {
            Ok(height) if height > Length::from_steps(0) => {
                Ok(json!(Value::Length(height).stored()))
            }
            Ok(height) => Err(format!(
                "{name} would be {height} high: a top is above its base."
            )),
            Err(refusal) => Err(refusal),
        },
        (Some(_), Some(_), _) => {
            Err("A wall's top is tied to a level or given as a height, not both.".to_owned())
        }
        (None, None, _) => Err("A wall needs its top tied to a level or a height.".to_owned()),
    })
}

/// A new wall's own values as its record's `props`: its type, and its location line and side
/// when they are given, each checked by construct-types against its type.
fn own_values(
    context: &Context,
    ty: &ElementType,
    args: &Args,
) -> Result<BTreeMap<String, String>, String> {
    let mut instance = Instance::new(ty);
    if let Some(key) = &args.line {
        let line = LocationLine::from_key(key)
            .ok_or_else(|| format!("{key:?} is not a location line."))?;
        instance
            .set(
                &context.params,
                ty,
                &fixed(LOCATION_LINE)?,
                location_line_value(line),
            )
            .map_err(why)?;
    }
    if let Some(flipped) = args.flipped {
        instance
            .set(&context.params, ty, &fixed(FLIPPED)?, Value::YesNo(flipped))
            .map_err(why)?;
    }
    Ok(instance.to_props())
}

/// A wall type's layers and core as `wall.type.create` and `wall.type.layers` take them: from the
/// exterior face, each thickness as typed text that reads back exactly.
#[must_use]
pub fn assembly_args(assembly: &Assembly) -> serde_json::Value {
    let layers: Vec<serde_json::Value> = assembly
        .layers()
        .iter()
        .map(|layer| {
            let mut sent = json!({ "function": layer.function, "thickness": layer.thickness.to_string(),
                    "material": layer.material.as_str(), "wraps": layer.wraps });
            if let Some(object) = sent.as_object_mut() {
                if layer.priority != layer.function.priority() {
                    object.insert("priority".to_owned(), json!(layer.priority));
                }
                if layer.structural {
                    object.insert("structural".to_owned(), json!(true));
                }
                if layer.variable {
                    object.insert("variable".to_owned(), json!(true));
                }
                if !layer.extends.is_none() {
                    object.insert("extends".to_owned(), json!(layer.extends.key()));
                }
            }
            sent
        })
        .collect();
    let mut args = json!({
        "core": {
            "exterior": assembly.boundary(Side::Exterior),
            "interior": assembly.boundary(Side::Interior),
        },
        "layers": layers,
    });
    let wrap = assembly.wrap();
    if !wrap.is_none()
        && let Some(object) = args.as_object_mut()
    {
        object.insert(
            "wrap".to_owned(),
            json!({ "ends": wrap.ends.key(), "inserts": wrap.inserts.key() }),
        );
    }
    if let Some(sent) = vertical_args(assembly)
        && let Some(object) = args.as_object_mut()
    {
        object.insert("vertical".to_owned(), sent);
    }
    args
}

/// A type's vertical structure as `wall.type.layers` takes it, only what is not its default: its
/// Sample Height where it is not 6000 mm, its cut-off height where it is not half that, its
/// regions where its layers change up its height. `None` when all three are their defaults.
fn vertical_args(assembly: &Assembly) -> Option<serde_json::Value> {
    let mut sent = serde_json::Map::new();
    if assembly.sample() != SAMPLE {
        sent.insert("sample".to_owned(), json!(assembly.sample().to_string()));
    }
    if assembly.cutoff() != vertical::half(assembly.sample()) {
        sent.insert("cutoff".to_owned(), json!(assembly.cutoff().to_string()));
    }
    if !assembly.regions().is_empty() {
        let rise = |rise: &Rise| match rise.from {
            Edge::Base => json!({ "base": rise.by.to_string() }),
            Edge::Top => json!({ "top": rise.by.to_string() }),
        };
        let regions: Vec<serde_json::Value> = assembly
            .regions()
            .iter()
            .map(|region| {
                let mut one = json!({
                    "layer": region.layer,
                    "across": region.across.map(|depth| depth.to_string()),
                    "up": region.up.iter().map(rise).collect::<Vec<_>>(),
                });
                if !region.extends.is_none()
                    && let Some(object) = one.as_object_mut()
                {
                    object.insert("extends".to_owned(), json!(region.extends.key()));
                }
                one
            })
            .collect();
        sent.insert("regions".to_owned(), json!(regions));
    }
    (!sent.is_empty()).then_some(serde_json::Value::Object(sent))
}

/// The `wall.type.create` arguments that make construct-walls' default wall types, in their order,
/// each under its permanent ID: what the seed sends for its models, and what the page sends where a
/// document has no wall types, so that both go through the log.
///
/// # Errors
/// None for this fixed data; construct-walls checks each layer, in its words.
pub fn default_type_args() -> Result<Vec<serde_json::Value>, String> {
    Ok(default_walls()
        .map_err(why)?
        .iter()
        .map(|wall| {
            json!({ "type": wall.id, "name": wall.name, "assembly": assembly_args(&wall.assembly) })
        })
        .collect())
}

/// A document's wall types, as the page lists them for its wall tool: each with its layers, the
/// materials those are drawn in, and the defaults to make where there are none.
#[derive(Serialize, Debug)]
pub struct WallTypesView {
    /// Every type of the walls category with layers, by name, then ID.
    pub types: Vec<WallTypeView>,
    /// The materials a layer may be made of, each with the colours a view draws it in.
    pub materials: Vec<MaterialView>,
    /// [`default_type_args`].
    pub defaults: Vec<serde_json::Value>,
}

/// One wall type.
#[derive(Serialize, Debug)]
pub struct WallTypeView {
    /// Its ID.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its whole thickness, as typed text.
    pub thickness: String,
    /// Its layers and core, as [`assembly_args`] gives them.
    pub assembly: serde_json::Value,
}

/// A material, as a view draws it.
#[derive(Serialize, Debug)]
pub struct MaterialView {
    /// Its ID, as a layer names it.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its colour seen in projection, `#rrggbb`.
    pub surface: String,
    /// Its colour where a view cuts it, `#rrggbb`.
    pub cut: String,
}

/// A colour's red, green and blue as `#rrggbb`.
fn hex(red: u8, green: u8, blue: u8) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// The materials a layer may be made of, each with the colours a view draws it in:
/// construct-materials' default library until a project keeps its own. The wall types' and the
/// floor types' views both list them.
#[must_use]
pub fn materials_view() -> Vec<MaterialView> {
    Materials::default_metric()
        .materials()
        .iter()
        .map(|material| {
            let (surface, cut) = (
                &material.drawing.surface.colour,
                &material.drawing.cut.colour,
            );
            MaterialView {
                id: material.id.as_str().to_owned(),
                name: material.name.clone(),
                surface: hex(surface.0, surface.1, surface.2),
                cut: hex(cut.0, cut.1, cut.2),
            }
        })
        .collect()
}

/// A document's wall types as they are now, and the materials: construct-materials' default
/// library until a project keeps its own. The inner error is a record the document's rules can't
/// read, in their words.
///
/// # Errors
/// A store error.
pub async fn read_wall_types<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Result<WallTypesView, String>, StoreError> {
    let context = match records::read_context(reader, project, document).await? {
        Ok(context) => context,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let all = records::read_document(reader, project, document).await?;
    let records: Vec<Element> = all
        .into_values()
        .map(|(_, record)| record)
        .filter(|record| record.kind == TYPE_KIND)
        .collect();
    let types = match Types::from_records(&records, &context.params, &context.categories) {
        Ok(types) => types,
        Err(e) => return Ok(Err(why(e))),
    };
    let mut listed: Vec<WallTypeView> = types
        .in_category(WALLS)
        .into_iter()
        .filter_map(|ty| {
            let assembly = assembly_of(ty).ok()?;
            Some(WallTypeView {
                id: ty.id().to_string(),
                name: ty.name().to_owned(),
                thickness: assembly.total().to_string(),
                assembly: assembly_args(&assembly),
            })
        })
        .collect();
    listed.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    let materials = materials_view();
    let defaults = match default_type_args() {
        Ok(defaults) => defaults,
        Err(refusal) => return Ok(Err(refusal)),
    };
    Ok(Ok(WallTypesView {
        types: listed,
        materials,
        defaults,
    }))
}

/// The words for a wall command that should have been used.
fn use_instead(what: &str, command: &str) -> String {
    format!("{what} with {command}, which checks it as a wall.")
}

/// The part of a generic command's arguments these rules read.
#[derive(Deserialize, Default)]
struct GenericArgs {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    recipe: Option<Recipe>,
    #[serde(default, rename = "type", with = "kit_ops::id::option")]
    type_id: Option<Id>,
    category: Option<CategoryId>,
}

/// Whether a record is a wall type the wall commands take: a type of the walls category holding
/// its layers in its wall block.
fn is_layered_type(record: &Element) -> bool {
    record.kind == TYPE_KIND
        && records::stored_category(record) == Some(WALLS)
        && record
            .props
            .contains_key(&format!("{SYSTEM_KEY_PREFIX}{}", construct_walls::OWNER))
}

/// The wall rules of the generic commands, asked before one runs, as the floor rules are
/// ([`crate::cloud::floors::generic_rules`]): a layered wall is drawn by `wall.draw`, not made by
/// `element.create` nor changed by `element.set` of its recipe; a wall type is made by
/// `wall.type.create`, not `type.create`, and renamed, copied and deleted by `wall.type.rename`,
/// `wall.type.duplicate` and `wall.type.delete`. The inner error is the refusal, naming the
/// command to use. An edit these rules have nothing to say of (another command, arguments that do
/// not read, an element that is not there, a straight wall, a walls type without layers) is left
/// to the command, which answers it as it always has.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn generic_rules<T: Txn>(
    txn: &mut T,
    project: &Id,
    edit: &Edit,
) -> Result<Result<(), String>, StoreError> {
    let Ok(args) = serde_json::from_value::<GenericArgs>(edit.args.clone()) else {
        return Ok(Ok(()));
    };
    let document = &edit.target;
    // A stacked wall is layered walls one above another, drawn as a layered wall is.
    let layered = |recipe: &Recipe| wall_plan::is_layered(recipe) || stack::is_stacked(recipe);
    let a_layered_recipe = args.recipe.as_ref().is_some_and(layered);
    Ok(match edit.cmd.as_str() {
        "element.create" if a_layered_recipe => {
            Err(use_instead("A layered wall is drawn", "wall.draw"))
        }
        "element.set" if args.recipe.is_some() => {
            let Some(id) = &args.element else {
                return Ok(Ok(()));
            };
            match records::read_element(txn, project, document, id).await? {
                Some((_, record)) if layered(&record.recipe) => Err(use_instead(
                    &format!("{} is a layered wall, drawn", record.name),
                    "wall.draw",
                )),
                Some(_) if a_layered_recipe => {
                    Err(use_instead("A layered wall is drawn", "wall.draw"))
                }
                _ => Ok(()),
            }
        }
        "type.create" if args.category == Some(WALLS) => {
            Err(use_instead("A wall type is made", "wall.type.create"))
        }
        cmd @ ("type.rename" | "type.duplicate" | "type.delete") => {
            let Some(id) = &args.type_id else {
                return Ok(Ok(()));
            };
            match records::read_element(txn, project, document, id).await? {
                Some((_, record)) if is_layered_type(&record) => {
                    let what = match cmd {
                        "type.rename" => "A wall type is renamed",
                        "type.duplicate" => "A wall type is copied",
                        _ => "A wall type is deleted",
                    };
                    Err(use_instead(what, &format!("wall.{cmd}")))
                }
                _ => Ok(()),
            }
        }
        _ => Ok(()),
    })
}
