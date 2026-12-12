//! The commands that make and change ceiling types and ceilings, placed by clicking inside a room's
//! walls or drawn from a sketched outline (job A101, CON-A4-F4-P2). They go through the same edit
//! log as `element.*`, with the same access check (`model.edit`) and the same claims, and read as
//! the floor commands do ([`crate::cloud::floors`]): each is one entry, so one undo takes back all
//! it wrote.
//!
//! A ceiling is a flat layered slab, held and built as a floor is (construct-slabs' `ceiling`),
//! with two differences a person sees: its height is its exposed face, `offset` above its level
//! (the layers stand above it), and it may carry a grid pattern of tiles.
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `ceiling.type.create` | `type`, `name`, `layers` | A ceiling type: of the ceilings category, its layers in its `@system.ceiling` block |
//! | `ceiling.type.layers` | `type`, `layers` | The ceiling type: its layers |
//! | `ceiling.type.rename` | `type`, `name` | The ceiling type, as `type.rename` |
//! | `ceiling.type.duplicate` | `type`, `new`, `name` | A copy of the ceiling type, as `type.duplicate` |
//! | `ceiling.type.delete` | `type` | Its pointer goes, as `type.delete`: refused while a ceiling is of it |
//! | `ceiling.defaults` | none (`{}`) | Each of construct-slabs' default ceiling types the document lacks, as `ceiling.type.create` makes one |
//! | `ceiling.create` | `element`, `name` (default the ID), `type`, `level`, `offset` (default `0`), `boundary`, `lines` or `at`, `grid` (optional) | A new ceiling |
//! | `ceiling.boundary` | `element`, `boundary`, `lines` or `at` | The ceiling: its outline |
//! | `ceiling.grid` | `element`, `grid`: `{"width","depth","origin":[x, y],"angle":degrees}` | The ceiling: its grid pattern, set or changed |
//! | `ceiling.grid.clear` | `element` | The ceiling: its grid taken away |
//! | `ceiling.shape.*` | see `shape` | The ceiling: its top face shape-edited by points, split lines and supports, or reset (piece A121) |
//!
//! `boundary` is a floor's ([`crate::cloud::floors`]): the outer loop and the holes (the ceiling's
//! openings, drawn by sketch), each corner's `at` an `[x, y]` of typed text. `at` is instead a
//! point `[x, y]` of typed text inside a room's walls: the outline is the loop of walls round it
//! on the ceiling's level, found by the very search a room uses ([`construct_rooms::find`]) at the
//! walls' faces, with its island walls as holes, and written as an ordinary boundary (it does not
//! follow the walls afterwards). `lines` is sketch mode's loose lines, read as a floor's are
//! (`sketch_lines`, piece A245), each side named by its line. Exactly one of the
//! three is given. A point not enclosed, or on a
//! wall, is refused in the search's words.
//!
//! `grid`: `width` and `depth` are a tile's size along the pattern's x and y axes (typed
//! lengths), `origin` a point a grid line goes through (the lower left corner of the outline's
//! bounding box when left out), `angle` whole degrees from 0 up to 180 (default `0`). A turned
//! grid (any angle but 0 and 90) is kept and drawn, and its tiles are not counted until plan job
//! 14.18 counts them (construct-slabs' `tiles`, a row of the interim register).
//!
//! `ceiling.create`: `level` is the level the ceiling's exposed face stands over (its ID),
//! `offset` above it. The record: kind `ceiling`, its type and category, its tie, and the recipe
//! `construct/ceiling` as construct-slabs' `ceiling_recipe` writes it. Refused: an element of that
//! ID, a type the document lacks, a type of another category or one without layers, no level or
//! one not in the model, an outline construct-slabs refuses (the loop and the edge named), and
//! anything the builders would refuse, in their words. Every outline's area is held exactly, half
//! square steps and all (piece A103).
//!
//! The generic commands do not go behind these ([`generic_rules`]): `element.create` of a
//! ceiling, `element.set` of a ceiling's recipe, `type.create` of a ceilings type and
//! `type.rename`, `type.duplicate` or `type.delete` of a ceiling type are refused, naming the
//! command to use. A ceiling's level and offset are changed by `level.tie`, as any element's.
//!
//! For the page, without the log: [`read_ceiling_types`], a document's ceiling types with their
//! layers and the materials the layers are drawn in, which the page's ceiling tool lists (it sends
//! `ceiling.defaults` where there are none).
//!
//! A ceiling's top is shape-edited as a floor's is (piece A121): `ceiling.shape.point`,
//! `.height`, `.split`, `.support`, `.remove` and `.reset`, held in the recipe as the floor's are
//! and built through the same builders, so a ceiling can be sloped or warped; the commands are
//! the shared module's (`crate::cloud::slab_shape`) and `shape` holds their names. A point's
//! height is how far the ceiling is raised or lowered there from its tie, every layer following
//! the top.
//!
//! Not here: the floors' slope arrow on a ceiling (its edits slope it instead), and the room
//! volume under a ceiling whose shape is edited: a room is capped by a flat ceiling only, so a
//! room such a ceiling would cap is refused by name (`SlopedCeiling`, construct-regen's `rooms`)
//! rather than capped at the height its tie gives the ceiling; reset the ceiling's shape and the
//! room is capped again.

mod shape;

use crate::cloud::elements::ElementTool;
use crate::cloud::floors::{
    Answer, BoundaryArgs, LayerArgs, Run, layers, layers_args, length, need, plain_boundary, why,
};
use crate::cloud::params::ParamTool;
use crate::cloud::sketch_lines::{self, LineArgs};
use crate::cloud::ties;
use crate::cloud::tool::Tool;
use crate::cloud::walls::{MaterialView, materials_view};
use crate::cloud::{levels, params};
use construct_categories::{CEILINGS, CategoryId};
use construct_levels::{Tie, base_of};
use construct_model::element::Element;
use construct_regen::floor_plan::FloorPlan;
use construct_regen::levels as placing;
use construct_regen::parameters::{self as records, At, Context, TYPE_KIND};
use construct_slabs::{
    Boundary, Grid, Point, Ring, area, ceiling_boundary, ceiling_layers_of, ceiling_record,
    default_ceiling_types, grid_of, is_ceiling, new_ceiling_type, ties_of, with_ceiling_boundary,
    with_ceiling_layers, with_ceiling_ties, with_grid,
};
use construct_types::{ElementType, TypeError, Types};
use kit_core::Id;
use kit_ops::Edit;
use kit_store::{Place, Reader, StoreError, Txn, to_row};
use kit_sync::{Applied, Context as Ordered, Outcome};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

/// Every command here.
pub const COMMANDS: [&str; 10] = [
    "ceiling.create",
    "ceiling.boundary",
    "ceiling.grid",
    "ceiling.grid.clear",
    "ceiling.defaults",
    "ceiling.type.create",
    "ceiling.type.layers",
    "ceiling.type.rename",
    "ceiling.type.duplicate",
    "ceiling.type.delete",
];

/// Whether a command is one of these.
#[must_use]
pub fn is_command(cmd: &str) -> bool {
    COMMANDS.contains(&cmd) || shape::COMMANDS.contains(&cmd)
}

/// The ceiling tool ([`Tool`]): ceiling types and ceilings placed in a room's walls or sketched,
/// with a tile grid. It is guarded before a generic command, as the floor tool is, and registers
/// its warning rule, its schedule fields and its category's Room Bounding.
pub struct CeilingTool;

impl Tool for CeilingTool {
    const NAME: &'static str = "ceiling";
    // Ceilings bound a room's volume above unless a person says otherwise (job A101, with 6.3b's
    // Room Bounding): construct-regen's room cap reads only the ceilings that bound.
    const ROOM_BOUNDING: &'static [construct_rooms::Bounding] = &[construct_rooms::Bounding {
        category: CEILINGS,
        default: true,
    }];
    const COMMANDS: &'static [&'static str] = &COMMANDS;
    const GUARDS: &'static [&'static str] = &[ElementTool::NAME, ParamTool::NAME];
    const RULES: &'static [construct_warnings::Rule] = &[construct_warnings::CEILING_NOT_ENCLOSED];
    const FIELDS: &'static [construct_schedules::Quantity] = &[
        construct_schedules::CEILING_AREA,
        construct_schedules::CEILING_PERIMETER,
        construct_schedules::CEILING_THICKNESS,
        construct_schedules::CEILING_VOLUME,
        construct_schedules::CEILING_MASS,
        construct_schedules::CEILING_TILES,
        construct_schedules::CEILING_TILES_CUT,
    ];

    async fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        context: &Ordered<'_>,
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

/// The ceiling shape tool ([`Tool`]): editing a ceiling's top by its points, heights, split lines
/// and supports (`ceiling.shape.*`, piece A121). Its commands run with the ceiling tool's
/// ([`apply`] hands them on to its shape module).
pub struct CeilingShapeTool;

impl Tool for CeilingShapeTool {
    const NAME: &'static str = "ceiling-shape";
    const COMMANDS: &'static [&'static str] = &shape::COMMANDS;

    async fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        context: &Ordered<'_>,
        edit: &Edit,
        claim_ms: u64,
    ) -> Result<Outcome, StoreError> {
        apply(txn, project, context, edit, claim_ms).await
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
    layers: Option<Vec<LayerArgs>>,
    /// The level: its ID ([`levels::tie_of_new`]).
    level: Option<Json>,
    offset: Option<String>,
    boundary: Option<BoundaryArgs>,
    /// Sketch mode's loose lines, in place of `boundary`.
    lines: Option<Vec<LineArgs>>,
    /// A point inside a room's walls, typed text.
    at: Option<[String; 2]>,
    grid: Option<GridArgs>,
}

/// A grid pattern as a person sends it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GridArgs {
    width: String,
    depth: String,
    #[serde(default)]
    origin: Option<[String; 2]>,
    #[serde(default)]
    angle: Option<i64>,
}

/// A ceiling type of the document: a type of the ceilings category with layers in its ceiling
/// block. The inner error is why not, in construct-types' or construct-slabs' words.
async fn ceiling_type<T: Txn>(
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
    Ok(ceiling_layers_of(&ty).map(|_| ty).map_err(why))
}

/// A new ceiling type that lists every parameter bound to ceilings, as `type.create` makes one.
fn listed(ty: ElementType, context: &Context) -> Result<ElementType, String> {
    let mut ty = ty;
    for applicable in context.table.parameters_of(&context.categories, CEILINGS) {
        let parameter = applicable.definition.id();
        if !ty.has(parameter) {
            ty.add_parameter(&context.params, parameter).map_err(why)?;
        }
    }
    Ok(ty)
}

/// What the builders would make of `record`, read the way they read it: the refusal, after its
/// name, when they would refuse it.
async fn buildable<T: Txn>(
    run: &mut Run<'_, T>,
    record: &Element,
) -> Result<Result<(), String>, StoreError> {
    let filled = placing::recipe_at(run.txn, run.project, run.document, record, At::Now).await?;
    let built = filled.and_then(|filled| FloorPlan::of(&filled).map(|_| ()));
    Ok(built.map_err(|failed| format!("{}: {}", record.name, failed.message)))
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
    // Renaming, copying and deleting a ceiling type are the type commands' own, once it is known
    // to be a ceiling type: the same rules, the same words.
    if let Some(as_type) = edit.cmd.strip_prefix("ceiling.")
        && matches!(as_type, "type.rename" | "type.duplicate" | "type.delete")
    {
        let id = match need(args.type_id, "a ceiling type") {
            Ok(id) => id,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if let Err(refusal) = ceiling_type(txn, project, &edit.target, &document, &id).await? {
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
        "ceiling.type.create" => create_type(&mut run, &document, args).await,
        "ceiling.type.layers" => set_layers(&mut run, &document, args).await,
        "ceiling.defaults" => defaults(&mut run, &document).await,
        "ceiling.create" => create(&mut run, &document, args).await,
        "ceiling.boundary" => set_boundary(&mut run, args).await,
        "ceiling.grid" => set_grid(&mut run, args, false).await,
        "ceiling.grid.clear" => set_grid(&mut run, args, true).await,
        // Every other command routed here is one of the shape commands ([`is_command`]), and the
        // shape module refuses what it does not know.
        _ => shape::apply(&mut run).await,
    }
}

async fn create_type<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let sent = (|| {
        let id = need(args.type_id, "a ceiling type")?;
        let name = need(args.name, "a name")?;
        let layers = layers(need(args.layers, "the layers")?)?;
        Ok::<_, String>((id, name, layers))
    })();
    let (id, name, layers) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if run.current(&id).await?.is_some() {
        return Ok(Err("That element already exists.".to_owned()));
    }
    let made = new_ceiling_type(id, &name, &layers, &context.categories)
        .map_err(why)
        .and_then(|ty| listed(ty, context));
    let ty = match made {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut types = match run.types(context).await? {
        Ok(types) => types,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Err(e) = types.add(ty.clone()) {
        return Ok(Err(why(e)));
    }
    run.put_types(&[ty]).await
}

async fn set_layers<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let sent = (|| {
        let id = need(args.type_id, "a ceiling type")?;
        let layers = layers(need(args.layers, "the layers")?)?;
        Ok::<_, String>((id, layers))
    })();
    let (id, layers) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let ty = match ceiling_type(run.txn, run.project, run.document, context, &id).await? {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let changed = match with_ceiling_layers(ty, &layers) {
        Ok(changed) => changed,
        Err(e) => return Ok(Err(why(e))),
    };
    run.put_claimed(&changed.to_record(run.document)).await
}

/// Each default ceiling type the document lacks: none of its ID is in the document and no ceiling
/// type of the document has its name. None lacking writes nothing, which is no step.
async fn defaults<T: Txn>(run: &mut Run<'_, T>, context: &Context) -> Answer {
    let defaults = match default_ceiling_types(&context.categories) {
        Ok(defaults) => defaults,
        Err(e) => return Ok(Err(why(e))),
    };
    let mut types = match run.types(context).await? {
        Ok(types) => types,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut made = Vec::new();
    for ty in defaults {
        let named = types
            .in_category(CEILINGS)
            .iter()
            .any(|other| other.name() == ty.name());
        if named || run.current(ty.id()).await?.is_some() {
            continue;
        }
        let ty = match listed(ty, context) {
            Ok(ty) => ty,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if let Err(e) = types.add(ty.clone()) {
            return Ok(Err(why(e)));
        }
        made.push(ty);
    }
    run.put_types(&made).await
}

/// A ceiling's outline from what a person sent: `boundary`, each corner's typed text read as a
/// length and checked by construct-slabs with its area held exactly, `lines`, sketch mode's loose
/// lines, or `at`, the loop of walls round a point of the level `level`. The inner error is the
/// refusal, in words, after `name` (a sketch's alone, in the other program's words).
async fn outline<T: Txn>(
    run: &mut Run<'_, T>,
    name: &str,
    level: &Id,
    sent: (
        Option<BoundaryArgs>,
        Option<Vec<LineArgs>>,
        Option<[String; 2]>,
    ),
) -> Result<Result<(Boundary, BTreeMap<Id, Id>), String>, StoreError> {
    let plain = match sent {
        (None, Some(lines), None) => {
            return Ok(sketch_lines::boundary(&lines, name).map(|b| (b, BTreeMap::new())));
        }
        (None, None, None) => {
            return Ok(Err(
                "This command needs a boundary, a sketch's lines or a point in a room.".to_owned(),
            ));
        }
        (Some(sent), None, None) => match plain_boundary(sent) {
            Ok(plain) => plain,
            Err(refusal) => return Ok(Err(refusal)),
        },
        (None, None, Some([x, y])) => {
            let point = match (length(&x), length(&y)) {
                (Ok(x), Ok(y)) => [x.steps(), y.steps()],
                (Err(refusal), _) | (_, Err(refusal)) => return Ok(Err(refusal)),
            };
            let found = construct_regen::rooms::loop_at(
                run.txn,
                run.project,
                run.document,
                level,
                point,
                At::Now,
                crate::cloud::Tools::bounds(),
            )
            .await?;
            match found {
                Ok(Some(found)) => {
                    let ring = |corners: &[construct_rooms::Corner]| -> Vec<Json> {
                        corners.iter().map(|c| json!({ "at": c.at })).collect()
                    };
                    let plain = json!({
                        "outer": ring(&found.outer),
                        "holes": found.holes.iter().map(|h| ring(h)).collect::<Vec<_>>(),
                    });
                    let checked = Boundary::from_plain(&plain).and_then(|b| area(&b).map(|_| b));
                    let boundary = match checked {
                        Ok(boundary) => boundary,
                        Err(e) => return Ok(Err(format!("{name}'s boundary: {e}"))),
                    };
                    // Each edge's wall (piece A173): the edge from corner k runs along corner k's
                    // wall, the boundary keeping the search's corners in their order.
                    let mut walls = BTreeMap::new();
                    let found_rings = std::iter::once(&found.outer).chain(found.holes.iter());
                    let rings = std::iter::once(Ring::Outer)
                        .chain((0..boundary.holes().len()).map(Ring::Hole));
                    for (ring, corners) in rings.zip(found_rings) {
                        for ((edge, _), corner) in boundary
                            .corners(ring)
                            .unwrap_or_default()
                            .into_iter()
                            .zip(corners)
                        {
                            walls.insert(edge, corner.wall.clone());
                        }
                    }
                    return Ok(Ok((boundary, walls)));
                }
                Ok(None) => {
                    return Ok(Err(
                        "No closed loop of walls on that level round that point.".to_owned(),
                    ));
                }
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
        _ => {
            return Ok(Err(
                "A ceiling's outline is one of a boundary, a sketch's lines or a point in a room."
                    .to_owned(),
            ));
        }
    };
    let checked = Boundary::from_plain(&plain).and_then(|b| area(&b).map(|_| b));
    Ok(checked
        .map(|b| (b, BTreeMap::new()))
        .map_err(|e| format!("{name}'s boundary: {e}")))
}

/// A grid from what a person sent, its origin at the lower left of `boundary`'s bounding box when
/// it names none.
fn grid_of_args(sent: GridArgs, boundary: &Boundary) -> Result<Grid, String> {
    let width = length(&sent.width)?;
    let depth = length(&sent.depth)?;
    let origin = if let Some([x, y]) = sent.origin {
        Point {
            x: length(&x)?.steps(),
            y: length(&y)?.steps(),
        }
    } else {
        let corners = boundary.corners(Ring::Outer).unwrap_or_default();
        Point {
            x: corners.iter().map(|(_, p)| p.x).min().unwrap_or(0),
            y: corners.iter().map(|(_, p)| p.y).min().unwrap_or(0),
        }
    };
    Grid::new(width, depth, origin, sent.angle.unwrap_or(0)).map_err(why)
}

async fn create<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let id = match need(args.element, "an element") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if run.current(&id).await?.is_some() {
        return Ok(Err("That element already exists.".to_owned()));
    }
    let name = args.name.unwrap_or_else(|| id.to_string());
    let type_id = match need(args.type_id, "a ceiling type") {
        Ok(type_id) => type_id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let ty = match records::read_type(run.txn, run.project, run.document, &type_id, context).await?
    {
        Ok(ty) if ty.category() != CEILINGS => {
            let refusal = TypeError::OtherCategory {
                from: CEILINGS,
                to: ty.category(),
            };
            return Ok(Err(why(refusal)));
        }
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Err(e) = ceiling_layers_of(&ty) {
        return Ok(Err(why(e)));
    }
    let tie = match tie(run, args.level.as_ref(), args.offset.as_deref()).await? {
        Ok(tie) => tie,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let line_ties = match args.lines.as_deref().map(sketch_lines::ties).transpose() {
        Ok(ties) => ties.unwrap_or_default(),
        Err(refusal) => return Ok(Err(refusal)),
    };
    let sent = (args.boundary, args.lines, args.at);
    let (boundary, walls) = match outline(run, &name, &tie.level, sent).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let grid = match args
        .grid
        .map(|sent| grid_of_args(sent, &boundary))
        .transpose()
    {
        Ok(grid) => grid,
        Err(refusal) => return Ok(Err(format!("{name}: {refusal}"))),
    };
    let record = ceiling_record(
        &id,
        run.document,
        &name,
        &type_id,
        &tie,
        &boundary,
        grid.as_ref(),
    );
    // Placed by a click in a room, each edge is tied to the wall it runs along; sketched, each line
    // picked from a wall is tied to it while it lies on its face (piece A173).
    let ties = if walls.is_empty() {
        ties::still_on(run.txn, run.project, run.document, &boundary, &line_ties).await?
    } else {
        ties::tied_outline(run.txn, run.project, run.document, &boundary, &walls).await?
    };
    let record = match with_ceiling_ties(record, &ties) {
        Ok(record) => record,
        Err(e) => return Ok(Err(why(e))),
    };
    if let Err(refusal) = buildable(run, &record).await? {
        return Ok(Err(refusal));
    }
    let hash = crate::cloud::elements::write_record(run.txn, run.project, &record).await?;
    let pointer = Place::Piece {
        project: run.project.clone(),
        document: run.document.clone(),
        piece: id.clone(),
    };
    run.txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
    Ok(Ok(Applied {
        changes: vec![kit_ops::Change {
            piece: id,
            before: None,
            after: Some(hash),
        }],
        ..Applied::default()
    }))
}

/// A new ceiling's tie: its exposed face on the level `level` names, `offset` above it. The inner
/// error is the refusal, in words.
async fn tie<T: Txn>(
    run: &mut Run<'_, T>,
    level: Option<&Json>,
    offset: Option<&str>,
) -> Result<Result<Tie, String>, StoreError> {
    let base = match levels::tie_of_new(run.txn, run.project, run.document, level).await? {
        Ok(Some(base)) => base,
        Ok(None) => {
            return Ok(Err(
                "A ceiling stands over a level: this command needs a level.".to_owned(),
            ));
        }
        Err(refusal) => return Ok(Err(refusal)),
    };
    Ok(match offset {
        None => Ok(base),
        Some(text) => length(text).map(|offset| Tie { offset, ..base }),
    })
}

/// The ceiling `element` names, as the document has it, or the refusal.
async fn ceiling_of<T: Txn>(
    run: &mut Run<'_, T>,
    element: Option<Id>,
) -> Result<Result<Element, String>, StoreError> {
    let id = match need(element, "an element") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some((_, before)) = run.current(&id).await? else {
        return Ok(Err("That element no longer exists.".to_owned()));
    };
    Ok(if is_ceiling(&before) {
        Ok(before)
    } else {
        Err(format!("{} is not a ceiling.", before.name))
    })
}

async fn set_boundary<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let before = match ceiling_of(run, args.element.clone()).await? {
        Ok(before) => before,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let name = before.name.clone();
    let level = match base_of(&before) {
        Ok(Some(tie)) => tie.level,
        Ok(None) => return Ok(Err(format!("{name} stands over no level."))),
        Err(e) => return Ok(Err(format!("{name}: {e}"))),
    };
    let line_ties = match args.lines.as_deref().map(sketch_lines::ties).transpose() {
        Ok(ties) => ties,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let sent = (args.boundary, args.lines, args.at);
    let (boundary, walls) = match outline(run, &name, &level, sent).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    // Its ties (piece A173): found again from a room's walls, or those its sketch's lines carry or
    // it held, each kept while its edge lies on its wall's face (an edge moved off it is untied).
    let ties = if walls.is_empty() {
        let held = line_ties.unwrap_or_else(|| ties_of(&before.recipe.args).unwrap_or_default());
        ties::still_on(run.txn, run.project, run.document, &boundary, &held).await?
    } else {
        ties::tied_outline(run.txn, run.project, run.document, &boundary, &walls).await?
    };
    let record = match with_ceiling_boundary(before, &boundary)
        .and_then(|record| with_ceiling_ties(record, &ties))
    {
        Ok(record) => record,
        Err(e) => return Ok(Err(e.in_words("ceiling"))),
    };
    if let Err(refusal) = buildable(run, &record).await? {
        return Ok(Err(refusal));
    }
    run.put_claimed(&record).await
}

async fn set_grid<T: Txn>(run: &mut Run<'_, T>, args: Args, clear: bool) -> Answer {
    let before = match ceiling_of(run, args.element.clone()).await? {
        Ok(before) => before,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let name = before.name.clone();
    let grid = if clear {
        None
    } else {
        let built = ceiling_boundary(&before.recipe)
            .map_err(why)
            .and_then(|boundary| {
                let sent = args
                    .grid
                    .ok_or_else(|| "This command needs a grid.".to_owned())?;
                grid_of_args(sent, &boundary)
            });
        match built {
            Ok(grid) => Some(grid),
            Err(refusal) => return Ok(Err(format!("{name}: {refusal}"))),
        }
    };
    if clear && matches!(grid_of(&before.recipe), Ok(None)) {
        return Ok(Err(format!("{name} has no grid to clear.")));
    }
    let record = match with_grid(before, grid.as_ref()) {
        Ok(record) => record,
        Err(e) => return Ok(Err(why(e))),
    };
    run.put_claimed(&record).await
}

/// The part of a generic command's arguments these rules read.
#[derive(Deserialize, Default)]
struct GenericArgs {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    kind: Option<String>,
    recipe: Option<construct_model::geometry::Recipe>,
    #[serde(default, rename = "type", with = "kit_ops::id::option")]
    type_id: Option<Id>,
    category: Option<CategoryId>,
}

/// The words for a ceiling command that should have been used.
fn use_instead(what: &str, command: &str) -> String {
    format!("{what} with {command}, which checks it as a ceiling.")
}

/// The ceiling rules of the generic commands, asked before one runs: a ceiling is made by
/// `ceiling.create`, not `element.create`; its outline and grid are changed by `ceiling.boundary`,
/// `ceiling.grid` and `ceiling.grid.clear`, not by `element.set` of its recipe; a ceiling type is
/// made by `ceiling.type.create`, not `type.create`, and renamed, copied and deleted by
/// `ceiling.type.rename`, `ceiling.type.duplicate` and `ceiling.type.delete`. The inner error is
/// the refusal, naming the command to use; an edit these rules have nothing to say of is left to
/// the command, which answers it as it always has.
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
    let a_ceiling_recipe = args.recipe.as_ref().is_some_and(|recipe| {
        recipe.owner == "construct" && recipe.op == construct_slabs::CEILING_OP
    });
    Ok(match edit.cmd.as_str() {
        "element.create"
            if a_ceiling_recipe || args.kind.as_deref() == Some(construct_slabs::CEILING_KIND) =>
        {
            Err(use_instead("A ceiling is made", "ceiling.create"))
        }
        "element.set" if args.recipe.is_some() => {
            let Some(id) = &args.element else {
                return Ok(Ok(()));
            };
            match records::read_element(txn, project, document, id).await? {
                Some((_, record)) if is_ceiling(&record) => Err(format!(
                    "{}'s outline and grid are changed with ceiling.boundary, ceiling.grid or ceiling.grid.clear, which check it as a ceiling.",
                    record.name
                )),
                Some(_) if a_ceiling_recipe => {
                    Err(use_instead("A ceiling is made", "ceiling.create"))
                }
                _ => Ok(()),
            }
        }
        "type.create" if args.category == Some(CEILINGS) => {
            Err(use_instead("A ceiling type is made", "ceiling.type.create"))
        }
        cmd @ ("type.rename" | "type.duplicate" | "type.delete") => {
            let Some(id) = &args.type_id else {
                return Ok(Ok(()));
            };
            match records::read_element(txn, project, document, id).await? {
                Some((_, record))
                    if record.kind == TYPE_KIND
                        && records::stored_category(&record) == Some(CEILINGS) =>
                {
                    let what = match cmd {
                        "type.rename" => "A ceiling type is renamed",
                        "type.duplicate" => "A ceiling type is copied",
                        _ => "A ceiling type is deleted",
                    };
                    Err(use_instead(what, &format!("ceiling.{cmd}")))
                }
                _ => Ok(()),
            }
        }
        _ => Ok(()),
    })
}

/// A document's ceiling types, as the page lists them for its ceiling tool: each with its layers,
/// and the materials those are drawn in.
#[derive(Serialize, Debug)]
pub struct CeilingTypesView {
    /// Every type of the ceilings category with layers, by name, then ID.
    pub types: Vec<CeilingTypeView>,
    /// The materials a layer may be made of, each with the colours a view draws it in.
    pub materials: Vec<MaterialView>,
}

/// One ceiling type.
#[derive(Serialize, Debug)]
pub struct CeilingTypeView {
    /// Its ID.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its whole thickness, as typed text.
    pub thickness: String,
    /// Its layers from the upper face down, as [`layers_args`] gives them.
    pub layers: Json,
}

/// A document's ceiling types as they are now, and the materials: construct-materials' default
/// library until a project keeps its own. A type of the ceilings category without layers is not
/// listed (no ceiling can be of it). The inner error is a record the document's rules can't read,
/// in their words.
///
/// # Errors
/// A store error.
pub async fn read_ceiling_types<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Result<CeilingTypesView, String>, StoreError> {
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
    let mut listed: Vec<CeilingTypeView> = types
        .in_category(CEILINGS)
        .into_iter()
        .filter_map(|ty| {
            let layers = ceiling_layers_of(ty).ok()?;
            Some(CeilingTypeView {
                id: ty.id().to_string(),
                name: ty.name().to_owned(),
                thickness: layers.total().to_string(),
                layers: layers_args(&layers),
            })
        })
        .collect();
    listed.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    Ok(Ok(CeilingTypesView {
        types: listed,
        materials: materials_view(),
    }))
}
