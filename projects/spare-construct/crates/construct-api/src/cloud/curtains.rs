//! The commands that make and change curtain wall types and curtain walls (job 14.1,
//! CON-A4-F6-P1, piece A84). They go through the same edit log as `element.*`, with the same access
//! check (`model.edit`) and the same claims: a piece another person is working on is refused, and
//! one person's edits land in log order. Each is one entry, so one undo takes back all it wrote
//! ([`crate::cloud::undo`]). They read as the roof commands do ([`crate::cloud::roofs`]).
//!
//! Each command checks the change with construct-curtain's own rules (a type's grid and parts, a
//! wall's lines, segments and panels, every refusal in its words), construct-types' (types) and
//! construct-levels' (ties), and a curtain wall with the very reader and plan the builders use
//! ([`construct_regen::levels::recipe_at`], its corners filled as the regenerator fills them
//! ([`construct_regen::curtain_corners::fill`]), and the default builder's build of it,
//! [`construct_regen::geometry`], which lays it out and evaluates each door panel's family), so a
//! curtain wall the command takes is one the builders take. A corner reshapes both walls that
//! meet there (job 14.1c), so a command that writes a curtain wall at a corner, or a type or
//! profile one is made of, builds the walls it meets there too, and a refusal names the wall. An
//! embedded one is fitted in its wall by the kernel builder's own rules for a plain opening
//! ([`construct_regen::kernel::fits`], through [`crate::cloud::hosting`]). A refusal is the
//! command's result and changes nothing.
//! Nothing here reads a clock or a random number: the claim's time is the orderer's.
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `curtain.type.create` | `type`, `name`, `spec`, `sloped` (default `false`) | A curtain wall type: of the curtain walls category, its grid and parts in its `@system.curtain` block, listing every parameter bound to curtain walls; with `sloped` `true`, a sloped glazing type: of the roofs category, the same block, listing every parameter bound to roofs (CON-A4-F6-P2) |
//! | `curtain.type.spec` | `type`, `spec` | The curtain wall type or sloped glazing type: its grid and parts |
//! | `curtain.type.rename` | `type`, `name` | The type, as `type.rename` |
//! | `curtain.type.duplicate` | `type`, `new`, `name` | A copy of the type, as `type.duplicate` |
//! | `curtain.type.delete` | `type` | Its pointer goes, as `type.delete`: refused while a curtain wall is of it |
//! | `curtain.defaults` | `sloped` (default `false`) | Each of construct-curtain's default curtain wall types the document lacks (by ID, or by name among its curtain wall types), or with `sloped` `true` each default sloped glazing type it lacks (by name among its roof types); nothing when it lacks none |
//! | `curtain.draw` | `element`, `name` (default the ID), `type`, `start`, `end`, `level`, `offset`, then `top` and `top_offset` or `height` | A new curtain wall on its own line |
//! | `curtain.embed` | `element`, `name`, `type`, `host` (a layered wall), `side` (`exterior` or `interior`, default `exterior`), `along`, `up` (default `0`), `length`, `height` | A new curtain wall embedded in the wall, cutting its own opening there |
//! | `curtain.face` | `element`, `name`, `type`, `host` (a layered wall), `side` (`exterior` or `interior`, default `exterior`) | A new curtain system on that face of the wall: it covers the face, its line the face's and its height the wall's, and cuts nothing (CON-A4-F6-P2) |
//! | `curtain.retype` | `element`, `type` | The curtain wall: its type, as `element.type` |
//! | `curtain.grid.add` | `element`, `direction`, `at` | The curtain wall: a grid line added |
//! | `curtain.grid.remove` | `element`, `direction`, `at` | The curtain wall: a grid line removed, its own or its type's |
//! | `curtain.segment.omit` | `element`, `direction`, `at`, `from` | The curtain wall: a segment left out |
//! | `curtain.segment.restore` | `element`, `direction`, `at`, `from` | The curtain wall: a left-out segment kept again |
//! | `curtain.panel` | `element`, `at` (`[along, up]`), `panel` (`null` for the type's) | The curtain wall: the panel of one cell swapped |
//! | `curtain.delete` | `element` | The curtain wall goes, as `element.delete` |
//!
//! A sloped glazing type is a roof type: a roof is made of it with `roof.create` and changed to it
//! with `roof.retype`, and each of its faces carries its grid ([`construct_regen::glazing`]). Its
//! `spec` may hold `angle`, the grid's turn in each face as typed text (`"30°"`, under a right
//! angle either way); a curtain wall type's may not, since a curtain wall's grid runs along and
//! up it.
//!
//! `spec` is a type's grid and parts as a person sends them: `{"vertical":{"layout":"spacing",
//! "spacing":"1.5 m","justify":"centre"},"horizontal":{"layout":"count","count":3},"panel":{"kind":
//! "glazed","thickness":"24 mm","material":"glass-plate"},"mullions":{"interior-vertical":{"width":
//! "50 mm","depth":"150 mm","material":"timber-douglas-fir"}},"crossing":"vertical"}`. A layout is
//! `none`, `spacing` (with `justify` `start`, `centre` or `end`, default `start`), `count` or `most`;
//! a panel `glazed` or `solid` (a `thickness`, an `offset` across, default `0`, and a `material`),
//! `empty`, or `door` (a `family` of the library by its permanent ID and its `type` by its key); a
//! mullion slot left out has none; `crossing` defaults to `vertical`. Every length is typed text.
//! The mullion slots are `interior-vertical` and `interior-horizontal`, and the four borders:
//! `border-vertical` puts one profile at both ends of a wall (or a face's verges) and
//! `border-horizontal` one at its foot and its head (a face's other edges), or each border is sent
//! on its own, `border-start` (a wall's left end, seen from outside), `border-end`, `border-foot`
//! and `border-head`; a pair sent both ways is refused. A type is listed the same way, each pair
//! once where its two borders are alike ([`spec_args`]).
//! A mullion slot is a rectangle (`width` and `depth`) or made from one of the document's profiles
//! (`profile`, its ID; job 14.1c, [`crate::cloud::profiles`]: then its width and depth are the
//! profile's box), with an `offset` across (default `0`) and a `material`. A profile the document
//! lacks, a corner profile on any slot but a wall's two ends, and a profile on a sloped glazing
//! type are refused; so is a horizontal mullion made from a profile that does not fill its box on
//! a type one of whose curtain walls runs off the plan's x and y axes, naming the wall and the
//! profile (construct-curtain's `stands_on`: such a mullion is swept along its wall, and its
//! outline stands on the kernel's grid only along x or y). `curtain.draw` and `curtain.embed`
//! refuse such a wall by the builders' words.
//!
//! `direction` is `vertical` (a line standing `at` that far along the wall from its start) or
//! `horizontal` (a line `at` that height above its base). `from` names a segment by the crossing it
//! starts at (`0` for the first). `at` of `curtain.panel` is the corner a panel's cell starts at.
//!
//! `curtain.draw`: `start` and `end` are its line in the model's plan, each `[x, y]` as typed text;
//! walking from the start to the end its exterior is on the right. Its base and top are tied as a
//! wall's are (`level`, `offset`, `top`, `top_offset`, or `height`). The record: kind `curtain`,
//! `level` 0, placement 0, its type and category, its ties, and the recipe `construct/wall.curtain`
//! with its line, its height and `curtain` `{"type":"curtain"}`, read from its type when it is
//! built. `curtain.embed`: the curtain wall stands on its host's reference line from `along` its
//! line (from the host's start to the curtain wall's) for `length`, `up` above the host's base and
//! `height` high, hosted on that side as a plain opening is, on its host's level; its recipe holds
//! its `length` and `height`, and its line is its host's (construct-regen's `hosting`), so it moves
//! with its wall. Refused: an element of that ID, a type the document lacks or of another category,
//! a line with no length, a host that is not a layered wall along x or y, an opening that would
//! not fit there (the kernel builder's words), and anything construct-curtain or the builders
//! would refuse, in their words. A wall drawn to end where another ends is refused when either
//! would not build at the corner they make, in construct-curtain's words, which name the corner
//! and the grid line; so are a grid edit, `curtain.retype` or `element.type`, `curtain.type.spec`
//! and a `profile.change` that leave a wall at a corner that does not build, and `curtain.delete`
//! or `element.delete` of a wall whose going leaves a wall it met at a corner that does not build
//! (three walls ending at one point each keep their own border; with one gone, the other two make
//! a corner). The modify commands make no corner: they do not move a curtain wall
//! (construct-modify refuses one, naming its own commands).
//!
//! The generic commands do not go behind these ([`generic_rules`]): `element.create` and
//! `hosted.place` of a curtain wall, `element.set` of a curtain wall's recipe, `type.create` of a
//! curtain walls type and `type.rename`, `type.duplicate` or `type.delete` of a curtain wall type
//! are refused, naming the command to use; `element.type` and `element.delete` of a curtain wall
//! are asked its corners, as `curtain.retype` and `curtain.delete` are. Nor do the profile
//! commands go behind the types made from a profile: `profile.change` is refused when a curtain
//! wall type made from it would not take the new profile (a corner profile off its vertical
//! borders) or a curtain wall of one would not stand on its line with it (as `curtain.type.spec`
//! is), and `profile.delete` while one is made from it, naming them. An undo or a redo that would
//! leave a curtain wall type made from a profile the document does not hold, or would not take,
//! or a curtain wall at a corner that does not build (one it writes, one of a type or made from a
//! profile it writes, or one that met a wall it takes away), is turned back (`undo_rules`).
//!
//! For the page, without the log: [`read_curtain_types`], a document's curtain wall types with
//! their grid and parts as these commands take them, the materials and the defaults.
//!
//! Typed text is read with construct-params' metric display settings until a project keeps its
//! own.

use crate::cloud::elements::ElementTool;
use crate::cloud::floors::{Answer, Run, length, need, units, why};
use crate::cloud::hosting::HostingTool;
use crate::cloud::hosting::{self, Which, fit};
use crate::cloud::params::ParamTool;
use crate::cloud::profiles::{self, ProfileTool};
use crate::cloud::tool::{MadeFrom, Tool};
use crate::cloud::walls::{MaterialView, materials_view};
use crate::cloud::{elements, levels, params};
use construct_categories::{CURTAIN_WALLS, CategoryId, ROOFS};
use construct_curtain::{
    CURTAIN_KIND, Crossing, Curtain, CurtainSpec, Direction, DoorPanel, Edits, Filled, Infill,
    Justify, Layout, Mullions, Panel, Profile, Segment, Slot, curtain_recipe, default_curtains,
    default_glazing, embedded_recipe, glazing_spec_of, is_curtain, is_glazing_type,
    new_curtain_type, new_glazing_type, spec_of, system_recipe, with_edits, with_glazing_spec,
    with_spec,
};
use construct_levels::{Length, Tie, base_of, write_base, write_top};
use construct_materials::MaterialId;
use construct_model::element::{Element, Placement};
use construct_model::geometry::{GeometryError, Recipe};
use construct_model::keys;
use construct_params::{Angle, Definition, Holder, Kind, Value};
use construct_profiles::{Profile as ProfileSection, ProfileError};
use construct_regen::hosting as placing;
use construct_regen::levels as shape_levels;
use construct_regen::parameters::{self as records, At, CATEGORY_KEY, Context, TYPE_KIND};
use construct_types::{ElementType, Instance, SYSTEM_KEY_PREFIX, TYPE_KEY, TypeError, Types};
use kit_core::Id;
use kit_ops::{Change, Edit};
use kit_store::{Place, Reader, Scope, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Context as Ordered, Outcome, read_log};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

/// Every command here.
pub const COMMANDS: [&str; 16] = [
    "curtain.type.create",
    "curtain.type.spec",
    "curtain.type.rename",
    "curtain.type.duplicate",
    "curtain.type.delete",
    "curtain.defaults",
    "curtain.draw",
    "curtain.embed",
    "curtain.face",
    "curtain.retype",
    "curtain.grid.add",
    "curtain.grid.remove",
    "curtain.segment.omit",
    "curtain.segment.restore",
    "curtain.panel",
    "curtain.delete",
];

/// Whether a command is one of these.
#[must_use]
pub fn is_command(cmd: &str) -> bool {
    COMMANDS.contains(&cmd)
}

/// The curtain wall tool ([`Tool`]): curtain wall types and curtain walls, their grids, segments
/// and panels.
pub struct CurtainTool;

impl Tool for CurtainTool {
    const NAME: &'static str = "curtain-wall";
    // Curtain walls bound rooms, by their line, unless a person says otherwise (job 6.3b).
    const ROOM_BOUNDING: &'static [construct_rooms::Bounding] = &[construct_rooms::Bounding {
        category: construct_categories::CURTAIN_WALLS,
        default: true,
    }];
    const COMMANDS: &'static [&'static str] = &COMMANDS;
    const GUARDS: &'static [&'static str] = &[
        ElementTool::NAME,
        ParamTool::NAME,
        HostingTool::NAME,
        ProfileTool::NAME,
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

    async fn undo_rules<T: Txn>(
        txn: &mut T,
        project: &Id,
        document: &Id,
        written: &[Element],
        deleted: &[Id],
        _whole: bool,
    ) -> Result<Result<(), String>, StoreError> {
        undo_rules(txn, project, document, written, deleted).await
    }

    async fn made_from_profile<R: Reader>(
        reader: &mut R,
        project: &Id,
        document: &Id,
        profile: &Id,
        instead: Option<&Id>,
    ) -> Result<Result<Vec<MadeFrom>, String>, StoreError> {
        made_from_profile(reader, project, document, profile, instead).await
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
    spec: Option<SpecArgs>,
    start: Option<[String; 2]>,
    end: Option<[String; 2]>,
    /// The base level: its ID ([`levels::tie_of_new`]).
    level: Option<Json>,
    offset: Option<String>,
    #[serde(default, with = "kit_ops::id::option")]
    top: Option<Id>,
    top_offset: Option<String>,
    height: Option<String>,
    #[serde(default, with = "kit_ops::id::option")]
    host: Option<Id>,
    side: Option<String>,
    /// `curtain.type.create` and `curtain.defaults`: a sloped glazing type, of the roofs category.
    sloped: Option<bool>,
    along: Option<String>,
    up: Option<String>,
    length: Option<String>,
    direction: Option<String>,
    /// A grid line's place, or a panel's corner (`[along, up]`).
    at: Option<Json>,
    from: Option<String>,
}

/// A type's grid and parts as a person sends them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpecArgs {
    vertical: LayoutArgs,
    horizontal: LayoutArgs,
    panel: PanelArgs,
    #[serde(default)]
    mullions: MullionArgs,
    crossing: Option<Crossing>,
    /// The grid's turn in a face, as typed text: a sloped glazing type's only.
    angle: Option<String>,
}

/// A layout as a person sends it.
#[derive(Deserialize)]
#[serde(tag = "layout", rename_all = "lowercase", deny_unknown_fields)]
enum LayoutArgs {
    None,
    Spacing {
        spacing: String,
        justify: Option<Justify>,
    },
    Count {
        count: u32,
    },
    Most {
        spacing: String,
    },
}

/// A panel as a person sends it.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum PanelArgs {
    Glazed {
        thickness: String,
        offset: Option<String>,
        material: String,
    },
    Solid {
        thickness: String,
        offset: Option<String>,
        material: String,
    },
    Empty,
    Door {
        family: String,
        #[serde(rename = "type")]
        ty: String,
    },
}

/// The mullion slots as a person sends them; one left out has none. A pair of borders is sent
/// once (`border-vertical`, `border-horizontal`) or each of its two on its own.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct MullionArgs {
    #[serde(rename = "interior-vertical")]
    interior_vertical: Option<ProfileArgs>,
    #[serde(rename = "interior-horizontal")]
    interior_horizontal: Option<ProfileArgs>,
    #[serde(rename = "border-vertical")]
    border_vertical: Option<ProfileArgs>,
    #[serde(rename = "border-horizontal")]
    border_horizontal: Option<ProfileArgs>,
    #[serde(rename = "border-start")]
    border_start: Option<ProfileArgs>,
    #[serde(rename = "border-end")]
    border_end: Option<ProfileArgs>,
    #[serde(rename = "border-foot")]
    border_foot: Option<ProfileArgs>,
    #[serde(rename = "border-head")]
    border_head: Option<ProfileArgs>,
}

/// A pair of borders as a person sent it: `both` (the pair's key) at the two, or each on its own;
/// sent both ways, refused naming the keys.
fn pair_from(
    both: Option<ProfileArgs>,
    own: [Option<ProfileArgs>; 2],
    keys: [&str; 3],
) -> Result<[Option<Profile>; 2], String> {
    let [first, last] = own;
    match both {
        Some(_) if first.is_some() || last.is_some() => Err(format!(
            "A type's mullions name `{}` for both its borders, or `{}` and `{}` each on its own: \
             not both.",
            keys[0], keys[1], keys[2]
        )),
        Some(both) => {
            let profile = profile_from(Some(both))?;
            Ok([profile.clone(), profile])
        }
        None => Ok([profile_from(first)?, profile_from(last)?]),
    }
}

/// A type's mullions as a person sent them.
fn mullions_from(sent: MullionArgs) -> Result<Mullions, String> {
    let [border_start, border_end] = pair_from(
        sent.border_vertical,
        [sent.border_start, sent.border_end],
        ["border-vertical", "border-start", "border-end"],
    )?;
    let [border_foot, border_head] = pair_from(
        sent.border_horizontal,
        [sent.border_foot, sent.border_head],
        ["border-horizontal", "border-foot", "border-head"],
    )?;
    Ok(Mullions {
        interior_vertical: profile_from(sent.interior_vertical)?,
        interior_horizontal: profile_from(sent.interior_horizontal)?,
        border_start,
        border_end,
        border_foot,
        border_head,
    })
}

/// A mullion profile as a person sends it: a rectangle (`width` and `depth`), or made from one of
/// the document's profiles (`profile`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileArgs {
    #[serde(default, with = "kit_ops::id::option")]
    profile: Option<Id>,
    width: Option<String>,
    depth: Option<String>,
    offset: Option<String>,
    material: String,
}

/// A material ID, or the refusal.
fn material(text: &str) -> Result<MaterialId, String> {
    MaterialId::parse(text).map_err(why)
}

/// An offset across: typed text, default 0.
fn offset_of(text: Option<&str>) -> Result<Length, String> {
    text.map_or(Ok(Length::from_steps(0)), length)
}

fn layout_from(sent: LayoutArgs) -> Result<Layout, String> {
    Ok(match sent {
        LayoutArgs::None => Layout::None,
        LayoutArgs::Spacing { spacing, justify } => Layout::Spacing {
            spacing: length(&spacing)?,
            justify: justify.unwrap_or(Justify::Start),
        },
        LayoutArgs::Count { count } => Layout::Count { count },
        LayoutArgs::Most { spacing } => Layout::Most {
            spacing: length(&spacing)?,
        },
    })
}

/// A panel from what a person sent: a door's family found in the library by its permanent ID.
fn panel_from(sent: PanelArgs) -> Result<Panel, String> {
    Ok(match sent {
        PanelArgs::Glazed {
            thickness,
            offset,
            material: m,
        } => Panel::Glazed(
            Infill::new(
                length(&thickness)?,
                offset_of(offset.as_deref())?,
                material(&m)?,
            )
            .map_err(why)?,
        ),
        PanelArgs::Solid {
            thickness,
            offset,
            material: m,
        } => Panel::Solid(
            Infill::new(
                length(&thickness)?,
                offset_of(offset.as_deref())?,
                material(&m)?,
            )
            .map_err(why)?,
        ),
        PanelArgs::Empty => Panel::Empty,
        PanelArgs::Door { family, ty } => {
            let library = construct_regen::families::Library::baked();
            let (content, recipe) = library
                .family(&family)
                .ok_or_else(|| format!("There is no family {family} in the library."))?;
            let key = construct_families::Key::parse(&ty)
                .filter(|key| recipe.named_type(key).is_some())
                .ok_or_else(|| format!("Family {family} has no type {ty}."))?;
            Panel::Door(DoorPanel::new(content.as_str(), key.as_str()).map_err(why)?)
        }
    })
}

fn profile_from(sent: Option<ProfileArgs>) -> Result<Option<Profile>, String> {
    sent.map(|p| {
        match (p.profile, p.width, p.depth) {
            (None, Some(width), Some(depth)) => Profile::rectangle(
                length(&width)?,
                length(&depth)?,
                offset_of(p.offset.as_deref())?,
                material(&p.material)?,
            ),
            (Some(id), None, None) => {
                Profile::made_from(id, offset_of(p.offset.as_deref())?, material(&p.material)?)
            }
            _ => {
                return Err(
                    "A mullion is a rectangle, with a width and a depth, or made from one \
                            of the document's profiles, by its ID: one or the other."
                        .to_owned(),
                );
            }
        }
        .map_err(why)
    })
    .transpose()
}

/// Whether the document holds every profile `spec`'s mullions are made from, each taken where it
/// stands (construct-curtain's `read_in`): the refusal, in its words.
async fn profiles_fit<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    spec: &CurtainSpec,
) -> Result<Result<(), String>, StoreError> {
    let mut found = BTreeMap::new();
    for id in spec.profiles_named() {
        let section = profiles::section_of(reader, project, document, &id).await?;
        found.insert(id, section);
    }
    let read = spec.read_in(|id| {
        found
            .get(id)
            .cloned()
            .unwrap_or_else(|| Err(ProfileError::Missing(id.clone())))
    });
    Ok(read.map(|_| ()).map_err(why))
}

/// A type's grid and parts from what a person sent, checked by construct-curtain.
fn spec_from(sent: SpecArgs) -> Result<CurtainSpec, String> {
    let mullions = mullions_from(sent.mullions)?;
    let spec = CurtainSpec::new(
        layout_from(sent.vertical)?,
        layout_from(sent.horizontal)?,
        panel_from(sent.panel)?,
        mullions,
        sent.crossing.unwrap_or(Crossing::Vertical),
    )
    .map_err(why)?;
    match sent.angle.as_deref() {
        None => Ok(spec),
        Some(text) => spec.with_turn(angle(text)?).map_err(why),
    }
}

/// The definition a typed angle is read and shown by.
fn angle_definition() -> Result<Definition, String> {
    let id = Id::parse("curtain.angle").map_err(|_| "An angle's definition.".to_owned())?;
    Definition::new(id, "Angle", Kind::Angle, Holder::Type).map_err(why)
}

/// A grid's turn from typed text: degrees, `"30"` or `"30°"`.
fn angle(text: &str) -> Result<Angle, String> {
    match angle_definition()?
        .parse(text.trim(), &units())
        .map_err(why)?
    {
        Value::Angle(turn) => Ok(turn),
        _ => Err(format!("{text:?} is not an angle.")),
    }
}

/// A length as typed text that reads back exactly.
fn typed(l: Length) -> String {
    l.to_string()
}

fn layout_json(layout: Layout) -> Json {
    match layout {
        Layout::None => json!({ "layout": "none" }),
        Layout::Spacing { spacing, justify } => {
            json!({ "layout": "spacing", "spacing": typed(spacing), "justify": justify })
        }
        Layout::Count { count } => json!({ "layout": "count", "count": count }),
        Layout::Most { spacing } => json!({ "layout": "most", "spacing": typed(spacing) }),
    }
}

/// A panel as these commands take it; a door's family by its permanent ID where the library holds
/// it, else by its content id.
fn panel_json(panel: &Panel) -> Json {
    let infill = |kind: &str, i: &Infill| {
        json!({ "kind": kind, "thickness": typed(i.thickness()), "offset": typed(i.offset()),
                "material": i.material().as_str() })
    };
    match panel {
        Panel::Glazed(i) => infill("glazed", i),
        Panel::Solid(i) => infill("solid", i),
        Panel::Empty => json!({ "kind": "empty" }),
        Panel::Door(door) => {
            let library = construct_regen::families::Library::baked();
            let family = library
                .recipes()
                .find(|(content, _)| *content == door.family())
                .map_or_else(
                    || door.family().as_str().to_owned(),
                    |(_, recipe)| recipe.id.as_str().to_owned(),
                );
            json!({ "kind": "door", "family": family, "type": door.ty().as_str() })
        }
    }
}

fn profile_json(profile: Option<&Profile>) -> Option<Json> {
    profile.map(|p| match p.profile_id() {
        Some(id) => json!({ "profile": id.as_str(), "offset": typed(p.offset()),
                            "material": p.material().as_str() }),
        None => json!({ "width": typed(p.width()), "depth": typed(p.depth()),
                        "offset": typed(p.offset()), "material": p.material().as_str() }),
    })
}

/// A type's grid and parts as `curtain.type.create` and `curtain.type.spec` take them, each
/// length as typed text that reads back exactly; an empty mullion slot is left out, and a pair of
/// borders that are alike is named once (`border-vertical`, `border-horizontal`), as a type's
/// text names it (construct-curtain's FORMAT.md).
#[must_use]
pub fn spec_args(spec: &CurtainSpec) -> Json {
    let m = spec.mullions();
    let mut slots = vec![
        ("interior-vertical", m.interior_vertical.as_ref()),
        ("interior-horizontal", m.interior_horizontal.as_ref()),
    ];
    for (pair, [first, last], keys) in [
        (
            "border-vertical",
            [&m.border_start, &m.border_end],
            ["border-start", "border-end"],
        ),
        (
            "border-horizontal",
            [&m.border_foot, &m.border_head],
            ["border-foot", "border-head"],
        ),
    ] {
        if first == last {
            slots.push((pair, first.as_ref()));
        } else {
            slots.extend([(keys[0], first.as_ref()), (keys[1], last.as_ref())]);
        }
    }
    let mut mullions = serde_json::Map::new();
    for (key, profile) in slots {
        if let Some(p) = profile_json(profile) {
            mullions.insert(key.to_owned(), p);
        }
    }
    let mut args = json!({
        "vertical": layout_json(spec.layout(Direction::Vertical)),
        "horizontal": layout_json(spec.layout(Direction::Horizontal)),
        "panel": panel_json(spec.panel()),
        "mullions": mullions,
        "crossing": spec.crossing(),
    });
    if spec.is_turned()
        && let Some(shown) = angle_typed(spec.turn())
        && let Some(fields) = args.as_object_mut()
    {
        fields.insert("angle".to_owned(), json!(shown));
    }
    args
}

/// A turn as typed text that reads back exactly: whole degrees and up to six decimals (a millionth
/// of a degree is 9 angle units), as every turn typed is; another (none is) as the display shows
/// it.
fn angle_typed(turn: Angle) -> Option<String> {
    let held = turn.units();
    if held.checked_rem(9) != Some(0) {
        return angle_definition()
            .ok()
            .and_then(|def| def.format(&Value::Angle(turn), &units()).ok());
    }
    let millionths = held.checked_div(9)?;
    let sign = if millionths < 0 { "-" } else { "" };
    let size = millionths.unsigned_abs();
    let (whole, rest) = (size.checked_div(1_000_000)?, size.checked_rem(1_000_000)?);
    Some(if rest == 0 {
        format!("{sign}{whole}°")
    } else {
        let digits = format!("{rest:06}");
        format!("{sign}{whole}.{}°", digits.trim_end_matches('0'))
    })
}

/// A curtain wall type of the document: a type of the curtain walls category with its grid and
/// parts in its block. The inner error is why not, in construct-types' or construct-curtain's
/// words.
async fn curtain_type<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    context: &Context,
    id: &Id,
) -> Result<Result<ElementType, String>, StoreError> {
    let ty = match records::read_type(txn, project, document, id, context).await? {
        Ok(ty) if ty.category() != CURTAIN_WALLS => {
            let refusal = TypeError::OtherCategory {
                from: CURTAIN_WALLS,
                to: ty.category(),
            };
            return Ok(Err(why(refusal)));
        }
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    Ok(spec_of(&ty).map(|_| ty).map_err(why))
}

/// A type whose grid and parts this tool changes: a curtain wall type, or a sloped glazing type
/// (a roof type with a curtain block). The inner error is why not, in construct-types' or
/// construct-curtain's words.
async fn grid_type<T: Txn>(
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
    if is_glazing_type(&ty) {
        return Ok(glazing_spec_of(&ty).map(|_| ty).map_err(why));
    }
    curtain_type(txn, project, document, context, id).await
}

/// A new type that lists every parameter bound to its category, as `type.create` makes one.
fn listed(ty: ElementType, context: &Context) -> Result<ElementType, String> {
    let mut ty = ty;
    let category = ty.category();
    for applicable in context.table.parameters_of(&context.categories, category) {
        let parameter = applicable.definition.id();
        if !ty.has(parameter) {
            ty.add_parameter(&context.params, parameter).map_err(why)?;
        }
    }
    Ok(ty)
}

/// The document's current curtain wall record, or the refusal: it is gone, or it is not one.
async fn curtain_record_of<T: Txn>(
    run: &mut Run<'_, T>,
    id: Option<Id>,
) -> Result<Result<Element, String>, StoreError> {
    let id = match need(id, "an element") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some((_, record)) = run.current(&id).await? else {
        return Ok(Err("That element no longer exists.".to_owned()));
    };
    Ok(if is_curtain(&record.recipe) {
        Ok(record)
    } else {
        Err(format!("{} is not a curtain wall.", record.name))
    })
}

/// A document's curtains as a command's checks read them, by ID: the ones the regenerator lists
/// ([`listed_curtains`]), each as the staged transaction holds it now, and the records the command
/// is writing, which no list holds yet. Only the free curtain walls among them (each on a line of
/// its own) have corners; the others are passed over where corners are found.
#[derive(Clone, Debug, Default)]
struct Curtains(BTreeMap<Id, Element>);

impl Curtains {
    /// The document's, with `written` as the command writes them.
    async fn read<T: Txn>(
        txn: &mut T,
        project: &Id,
        document: &Id,
        written: &[Element],
    ) -> Result<Curtains, StoreError> {
        let listed = listed_curtains(txn, project, document, |_| true).await?;
        Ok(Curtains::default().with(&listed).with(written))
    }

    /// The same, with `records` as they are given.
    fn with(mut self, records: &[Element]) -> Curtains {
        for record in records {
            self.0.insert(record.id.clone(), record.clone());
        }
        self
    }

    /// The ones on `record`'s base level: those its corners are found among, as the regenerator
    /// finds them.
    fn on_level_of(&self, record: &Element) -> Vec<Element> {
        let level = construct_regen::rooms::level_of(record);
        self.0
            .values()
            .filter(|wall| construct_regen::rooms::level_of(wall) == level)
            .cloned()
            .collect()
    }

    /// The free curtain walls on `record`'s level, other than it, that end where it ends: the
    /// walls it meets at a corner (or would, were the corner not refused). None for a record that
    /// is not a free curtain wall.
    fn meeting(&self, record: &Element) -> Vec<Element> {
        let Ok(mine) = construct_curtain::line_of(&record.recipe) else {
            return Vec::new();
        };
        self.on_level_of(record)
            .into_iter()
            .filter(|other| other.id != record.id)
            .filter(|other| {
                construct_curtain::line_of(&other.recipe)
                    .is_ok_and(|line| line.iter().any(|end| mine.contains(end)))
            })
            .collect()
    }
}

/// The recipe a curtain wall's own builder is handed, as the regenerator hands it: filled, with
/// its corners among `curtains` (the regenerator's [`construct_regen::curtain_corners::fill`]), and
/// an embedded one seated on its host's line. The inner error is the refusal, after its name.
async fn seated<T: Txn>(
    run: &mut Run<'_, T>,
    record: &Element,
    curtains: &Curtains,
) -> Result<Result<Recipe, String>, StoreError> {
    seated_in(run.txn, run.project, run.document, record, curtains).await
}

/// `record`'s filled recipe with its corners among the curtain walls of its level in `curtains`,
/// as the regenerator fills it ([`construct_regen::curtain_corners::fill`], one reader for both):
/// a recipe that is not a free curtain wall's is the filled recipe as it is.
async fn cornered_in<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    record: &Element,
    curtains: &Curtains,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    let filled = match shape_levels::recipe_at(txn, project, document, record, At::Now).await? {
        Ok(filled) => filled,
        Err(failed) => return Ok(Err(failed)),
    };
    let placed = match shape_levels::placed(txn, project, document, record, At::Now).await? {
        Ok(placed) => placed,
        Err(failed) => return Ok(Err(failed)),
    };
    let reading = construct_regen::curtain_corners::Reading {
        project,
        document,
        at: At::Now,
    };
    let walls = curtains.on_level_of(record);
    let (cornered, _) = construct_regen::curtain_corners::fill(
        txn,
        reading,
        record,
        filled,
        placed.elevation,
        &walls,
    )
    .await?;
    Ok(Ok(cornered))
}

/// [`seated`], in `document` of `project` as `txn` reads it.
async fn seated_in<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    record: &Element,
    curtains: &Curtains,
) -> Result<Result<Recipe, String>, StoreError> {
    let named = |message: String| format!("{}: {message}", record.name);
    let filled = match cornered_in(txn, project, document, record, curtains).await? {
        Ok(filled) => filled,
        Err(failed) => return Ok(Err(named(failed.message))),
    };
    if !construct_curtain::is_embedded(&filled) && !construct_curtain::is_system(&filled) {
        return Ok(Ok(filled));
    }
    let hosting = match placing::read(record) {
        Ok(Some(hosting)) => hosting,
        Ok(None) => return Ok(Err(named("it is on no wall".to_owned()))),
        Err(why) => return Ok(Err(why)),
    };
    let host = match hosting::host_for(
        txn,
        project,
        document,
        hosting.host(),
        Which::Name(hosting.face()),
        "a curtain wall",
    )
    .await?
    {
        Ok(host) => host,
        Err(refusal) => return Ok(Err(refusal)),
    };
    // Seated on its host as the regenerator seats it: on the wall with its joints filled.
    let joined =
        match construct_regen::joins::recipe_at(txn, project, document, &host.record, At::Now)
            .await?
        {
            Ok(joined) => joined,
            Err(failed) => return Ok(Err(named(failed.message))),
        };
    Ok(placing::seat(
        &host.edition,
        &host.record,
        &joined,
        record,
        &filled,
        &hosting,
    )
    .map(|(_, seated)| seated)
    .map_err(|e| e.message))
}

/// What the builders would make of `record`, read the way they read it: built by the default
/// builder ([`construct_regen::geometry`]), which lays it out and evaluates every door panel's
/// family. The inner error is the refusal, after its name.
///
/// `record` is about to be written (it, not the store's, is read for it); at a corner, the walls
/// it meets there are built too ([`corners_build`]).
async fn buildable<T: Txn>(
    run: &mut Run<'_, T>,
    record: &Element,
) -> Result<Result<(), String>, StoreError> {
    let written = std::slice::from_ref(record);
    let curtains = Curtains::read(run.txn, run.project, run.document, written).await?;
    buildable_in(run.txn, run.project, run.document, record, &curtains).await
}

/// [`buildable`], in `document` of `project` as `txn` reads it, among `curtains` (`record` as it
/// will be written among them).
async fn buildable_in<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    record: &Element,
    curtains: &Curtains,
) -> Result<Result<(), String>, StoreError> {
    if let Err(refusal) = builds(txn, project, document, record, curtains, None).await? {
        return Ok(Err(refusal));
    }
    corners_among(
        txn,
        project,
        document,
        std::slice::from_ref(record),
        curtains,
        None,
    )
    .await
}

/// `record` seated as the builders take it among `curtains` ([`seated_in`]), with `changed`, one
/// profile's text in place of the document's (a `profile.change` not yet written), and built by
/// the default builder. The inner error is the refusal, after its name.
async fn builds<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    record: &Element,
    curtains: &Curtains,
    changed: Option<(&Id, &ProfileSection)>,
) -> Result<Result<(), String>, StoreError> {
    let recipe = match seated_in(txn, project, document, record, curtains).await? {
        Ok(recipe) => recipe,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let recipe = match changed {
        Some((id, profile)) => match handed_as(&recipe, id, profile) {
            Ok(handed) => handed,
            Err(e) => return Ok(Err(why(e))),
        },
        None => recipe,
    };
    Ok(construct_regen::geometry()
        .build(&recipe)
        .map(|_| ())
        .map_err(|failed| format!("{}: {}", record.name, failed.message)))
}

/// Refuses a change, written in the staged transaction, that leaves a curtain wall of `walls` at
/// a corner that does not build (job 14.1c): each free one that ends where another free curtain
/// wall of its level ends, and each wall it meets there, is built with its corners as the
/// builders take it ([`builds`]), naming the wall; construct-curtain's words name the corner and
/// the grid line. A corner reshapes both walls, so the one already standing is asked again. A wall
/// at no corner is not this check's: what else of it the command asks, it asks.
async fn corners_build<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    walls: &[Element],
) -> Result<Result<(), String>, StoreError> {
    let curtains = Curtains::read(txn, project, document, walls).await?;
    corners_among(txn, project, document, walls, &curtains, None).await
}

/// [`corners_build`] among `curtains`, with `changed` as [`builds`] takes it.
async fn corners_among<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    walls: &[Element],
    curtains: &Curtains,
    changed: Option<(&Id, &ProfileSection)>,
) -> Result<Result<(), String>, StoreError> {
    for wall in walls {
        for other in curtains.meeting(wall) {
            for asked in [wall, &other] {
                if let Err(refusal) =
                    builds(txn, project, document, asked, curtains, changed).await?
                {
                    return Ok(Err(refusal));
                }
            }
        }
    }
    Ok(Ok(()))
}

/// Refuses taking the curtain walls `gone` away where a wall one of them met at a corner would
/// not build without them (job 14.1c): three walls ending at one point each keep their own
/// border, and with one gone the other two make a corner. Each wall a free one of `gone` met is
/// built among the curtain walls left ([`buildable_in`]), naming the wall. Asked before a delete
/// writes, or after an undo or a redo has taken them away (each then as it last stood). The
/// inner error is the refusal.
async fn met_build_without<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    gone: &[Element],
) -> Result<Result<(), String>, StoreError> {
    if !gone.iter().any(|record| is_curtain(&record.recipe)) {
        return Ok(Ok(()));
    }
    let mut curtains = Curtains::read(txn, project, document, &[]).await?;
    let met: Vec<Element> = gone
        .iter()
        .flat_map(|record| curtains.meeting(record))
        .filter(|wall| gone.iter().all(|record| record.id != wall.id))
        .collect();
    for record in gone {
        curtains.0.remove(&record.id);
    }
    for wall in &met {
        if let Err(refusal) = buildable_in(txn, project, document, wall, &curtains).await? {
            return Ok(Err(refusal));
        }
    }
    Ok(Ok(()))
}

/// Refuses `element.type` of a curtain wall `id` to the curtain wall type `ty` where a corner it
/// makes would not build (job 14.1c), as `curtain.retype` does: asked before the generic command
/// writes, of the wall with its type changed, all of what that command writes that a curtain
/// wall's shape reads ([`corners_build`]). Any other element or type is the command's to answer.
/// The inner error is the refusal.
async fn retype_builds<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    id: &Id,
    ty: &Id,
) -> Result<Result<(), String>, StoreError> {
    let wall = records::read_element(txn, project, document, id).await?;
    let to = records::read_element(txn, project, document, ty).await?;
    let (Some((_, wall)), Some((_, to))) = (wall, to) else {
        return Ok(Ok(()));
    };
    if to.kind != TYPE_KIND || records::stored_category(&to) != Some(CURTAIN_WALLS) {
        return Ok(Ok(()));
    }
    let mut retyped = wall;
    retyped
        .props
        .insert(TYPE_KEY.to_owned(), ty.as_str().to_owned());
    corners_build(txn, project, document, std::slice::from_ref(&retyped)).await
}

/// The curtain walls among `ids`, which the staged transaction takes away, as each last stood
/// before it: as the last entry after the regenerator's cursor that wrote it left it, else as the
/// regenerator lists it (the two places [`listed_curtains`] reads); none for any other piece.
async fn taken_curtains<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    ids: &[Id],
) -> Result<Vec<Element>, StoreError> {
    let Ok(kind) = Id::parse(CURTAIN_KIND) else {
        return Ok(Vec::new());
    };
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let cursor = keys::Place::Regenerated {
        project: project.clone(),
    };
    let through: u64 = read_row(txn, &cursor.key()).await?.unwrap_or(0);
    let scope = Scope::Project(project.clone());
    let head: u64 = read_row(txn, &scope.head()).await?.unwrap_or(0);
    let mut last: BTreeMap<Id, Option<Id>> = BTreeMap::new();
    for entry in read_log(txn, &scope, through, head).await? {
        if entry.target == *document {
            for change in entry.changes {
                if ids.contains(&change.piece) {
                    last.insert(change.piece, change.after);
                }
            }
        }
    }
    let mut found = Vec::new();
    for id in ids {
        let hash = if let Some(after) = last.remove(id) {
            after
        } else {
            let listed = keys::Place::Kind {
                project: project.clone(),
                document: document.clone(),
                kind: kind.clone(),
                element: id.clone(),
            };
            let hash: Option<String> = read_row(txn, &listed.key()).await?;
            hash.and_then(|hash| Id::parse(&hash).ok())
        };
        let Some(hash) = hash else {
            continue;
        };
        let place = Place::Record {
            project: project.clone(),
            hash,
        };
        let record: Option<Element> = read_row(txn, &place.key()).await?;
        found.extend(record.filter(|record| record.kind == CURTAIN_KIND));
    }
    Ok(found)
}

/// The curtain systems of `document` hosted on a wall of `hosts` (on any wall for `None`), each
/// with its record's content ID, in the order of their IDs: every current record read, so none
/// is missed (what a tie writes to).
pub(crate) async fn systems_on<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    hosts: Option<&[Id]>,
) -> Result<Vec<(Element, Id)>, StoreError> {
    let mut found = Vec::new();
    for (_, (hash, record)) in records::read_document(txn, project, document).await? {
        if system_on(&record, hosts) {
            found.push((record, hash));
        }
    }
    Ok(found)
}

/// [`systems_on`] among the model's curtains, each read as it is now by its pointer: what a
/// change to walls or levels checks, so that it reads the curtains and not every record
/// (construct-api's `replay_work` holds drawing a wall to that). The curtains are the ones the
/// regenerator lists by kind (`Place::Kind` "curtain"), as far as its cursor, and every element
/// an entry after the cursor wrote (read from the log, in this transaction with the cursor, so
/// the two meet exactly): a system made by the entry just before, which the regenerator has not
/// reached, is checked too. What the entries after the cursor add is as much as the regenerator
/// lags, which a server's keeper holds to the last few entries.
async fn listed_systems_on<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    hosts: Option<&[Id]>,
) -> Result<Vec<Element>, StoreError> {
    listed_curtains(txn, project, document, |record| system_on(record, hosts)).await
}

/// The model's curtains as [`listed_systems_on`] finds them, each read as it is now, that `keep`
/// keeps.
async fn listed_curtains<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    keep: impl Fn(&Element) -> bool,
) -> Result<Vec<Element>, StoreError> {
    listed_of_kind(txn, project, document, CURTAIN_KIND, keep).await
}

/// The elements of `document` of the kind `kind` that `keep` keeps, each read as it is now, found
/// as [`listed_systems_on`] finds the curtains: the regenerator's list of that kind as far as its
/// cursor, and every element an entry after the cursor wrote, so a command reads those and not
/// every record (construct-api's `replay_work` holds drawing a wall to that). An element of
/// another kind that such an entry wrote is offered to `keep` too: `keep` checks the kind where
/// that matters.
pub(crate) async fn listed_of_kind<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    kind: &str,
    keep: impl Fn(&Element) -> bool,
) -> Result<Vec<Element>, StoreError> {
    let Ok(kind) = Id::parse(kind) else {
        return Ok(Vec::new());
    };
    let mut listed = BTreeSet::new();
    for (key, _) in txn
        .scan(&keys::list::kind(project, document, &kind))
        .await?
    {
        if let Some(keys::Place::Kind { element, .. }) = keys::Place::parse(&key) {
            listed.insert(element);
        }
    }
    let cursor = keys::Place::Regenerated {
        project: project.clone(),
    };
    let through: u64 = read_row(txn, &cursor.key()).await?.unwrap_or(0);
    let scope = Scope::Project(project.clone());
    let head: u64 = read_row(txn, &scope.head()).await?.unwrap_or(0);
    for entry in read_log(txn, &scope, through, head).await? {
        if entry.target == *document {
            let written = entry.changes.into_iter().filter(|c| c.after.is_some());
            listed.extend(written.map(|change| change.piece));
        }
    }
    let mut found = Vec::new();
    for element in listed {
        let now = records::read_element(txn, project, document, &element).await?;
        if let Some((_, record)) = now.filter(|(_, record)| keep(record)) {
            found.push(record);
        }
    }
    Ok(found)
}

/// Refuses a change that would leave a curtain wall of the type `ty` on a line its type's
/// profiles cannot stand on (construct-curtain's `stands_on`: a horizontal mullion made from a
/// profile that does not fill its box, along a wall off the plan's x and y axes), naming the wall
/// and the profile, or at a corner that does not build ([`corners_build`]: a type's border mullion
/// is the corner's member, and its other walls are reshaped there). Each wall is seated as the
/// builders take it, its type as the staged transaction holds it; with `changed`, one profile's
/// text in place of the document's (a `profile.change` not yet written). A wall that does not
/// seat now is not this change's to refuse: the regenerator names it. The inner error is the
/// refusal.
async fn walls_stand<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    ty: &Id,
    changed: Option<(&Id, &ProfileSection)>,
) -> Result<Result<(), String>, StoreError> {
    let of_type = |record: &Element| {
        record.kind == CURTAIN_KIND
            && !construct_curtain::is_system(&record.recipe)
            && record.props.get(TYPE_KEY).map(String::as_str) == Some(ty.as_str())
    };
    let listed = listed_curtains(txn, project, document, |_| true).await?;
    let curtains = Curtains::default().with(&listed);
    let walls: Vec<Element> = listed.into_iter().filter(of_type).collect();
    for wall in &walls {
        let Ok(seated) = seated_in(txn, project, document, wall, &curtains).await? else {
            continue;
        };
        let handed = match changed {
            Some((id, profile)) => match handed_as(&seated, id, profile) {
                Ok(handed) => handed,
                Err(e) => return Ok(Err(why(e))),
            },
            None => seated,
        };
        let Ok(filled) = Filled::of(&handed) else {
            continue;
        };
        if let Err(e) = filled.curtain.spec().stands_on(filled.start, filled.end) {
            return Ok(Err(format!("{}: {e}", wall.name)));
        }
    }
    corners_among(txn, project, document, &walls, &curtains, changed).await
}

/// `recipe` with the profile `id` it was handed as `profile` instead, the others as they were.
fn handed_as(recipe: &Recipe, id: &Id, profile: &ProfileSection) -> Result<Recipe, ProfileError> {
    let mut found = BTreeMap::new();
    for named in construct_profiles::ids_in(recipe) {
        let Ok(named) = Id::parse(&named) else {
            continue;
        };
        let text = construct_profiles::profile_in(recipe, &named)
            .and_then(|p| p.to_text())
            .ok();
        found.insert(named, text);
    }
    found.insert(id.clone(), Some(profile.to_text()?));
    Ok(construct_profiles::with_profiles(recipe, &found))
}

/// Whether `record` is a curtain system hosted on a wall of `hosts` (on any wall for `None`).
fn system_on(record: &Element, hosts: Option<&[Id]>) -> bool {
    construct_curtain::is_system(&record.recipe)
        && matches!(placing::read(record), Ok(Some(hosting))
            if hosts.is_none_or(|hosts| hosts.contains(hosting.host())))
}

/// Refuses a change to walls, written in the staged transaction, that would leave a curtain system
/// on one of `hosts` (on any wall for `None`) that does not build, naming the system: each is
/// seated and built as the builders take it now (CON-A4-F6-P2), found among the curtains the
/// regenerator lists ([`listed_systems_on`]). The inner error is the refusal.
///
/// # Errors
/// A store error.
pub(crate) async fn systems_still_build<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    hosts: Option<&[Id]>,
) -> Result<Result<(), String>, StoreError> {
    // A system lies on its host's face, on no line of its own, so it has no corners.
    let none = Curtains::default();
    for system in listed_systems_on(txn, project, document, hosts).await? {
        if let Err(refusal) = buildable_in(txn, project, document, &system, &none).await? {
            return Ok(Err(format!("Curtain system {refusal}")));
        }
    }
    Ok(Ok(()))
}

/// Refuses a curtain system on `host`'s `face`, or a curtain wall embedded in `host`, that would
/// lie over another (CON-A4-F6-P2): a system is refused on a face that has one already and on a
/// wall with a curtain wall embedded in it, which it would cover; an embedded curtain wall is
/// refused in a wall that a system covers a face of. Each refusal names the other. `face` is
/// `None` for an embedded curtain wall.
async fn nothing_under<T: Txn>(
    run: &mut Run<'_, T>,
    host: &Element,
    face: Option<&str>,
) -> Result<Result<(), String>, StoreError> {
    for (_, (_, other)) in records::read_document(run.txn, run.project, run.document).await? {
        let Ok(Some(theirs)) = placing::read(&other) else {
            continue;
        };
        if *theirs.host() != host.id {
            continue;
        }
        let system = construct_curtain::is_system(&other.recipe);
        let embedded = construct_curtain::is_embedded(&other.recipe);
        match face {
            Some(face) if system && theirs.face() == face => {
                return Ok(Err(format!(
                    "Curtain system {} already covers that face of {}.",
                    other.name, host.name
                )));
            }
            Some(_) if embedded => {
                return Ok(Err(format!(
                    "Curtain wall {} is embedded in {}: a curtain system on its face would cover \
                     it.",
                    other.name, host.name
                )));
            }
            None if system => {
                return Ok(Err(format!(
                    "Curtain system {} covers a face of {}: no curtain wall is embedded under it.",
                    other.name, host.name
                )));
            }
            _ => {}
        }
    }
    Ok(Ok(()))
}

/// A curtain wall's layout inputs, from its record as it is now: its length, height, type's grid
/// and parts, and own edits. The inner error is the refusal, after its name.
async fn curtain_of<T: Txn>(
    run: &mut Run<'_, T>,
    record: &Element,
) -> Result<Result<Curtain, String>, StoreError> {
    // A curtain system is laid out on its host's face, so it is read as seated there.
    if construct_curtain::is_system(&record.recipe) {
        return Ok(match seated(run, record, &Curtains::default()).await? {
            Ok(recipe) => construct_curtain::Filled::of(&recipe)
                .map(|filled| filled.curtain)
                .map_err(|e| format!("{}: {e}", record.name)),
            Err(refusal) => Err(refusal),
        });
    }
    // With its corners, so an edit that leaves a part no room beside one is refused in the words
    // that name the corner.
    let curtains = Curtains::read(run.txn, run.project, run.document, &[]).await?;
    let filled = match cornered_in(run.txn, run.project, run.document, record, &curtains).await? {
        Ok(filled) => filled,
        Err(failed) => return Ok(Err(format!("{}: {}", record.name, failed.message))),
    };
    Ok(construct_regen::curtains::curtain_of(&filled).map_err(|e| format!("{}: {e}", record.name)))
}

/// A direction from its word.
fn direction_of(text: Option<&str>) -> Result<Direction, String> {
    let text = need(text, "a direction (vertical or horizontal)")?;
    Direction::from_word(text)
        .ok_or_else(|| format!("{text:?} is not a direction: vertical or horizontal."))
}

/// A typed length from a JSON argument that must be text.
fn length_arg(sent: Option<&Json>, what: &str) -> Result<Length, String> {
    let text = need(sent, what)?
        .as_str()
        .ok_or_else(|| format!("{what} is typed text, such as \"1.5 m\"."))?;
    length(text)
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
    // Renaming, copying and deleting a curtain wall type are the type commands' own, once it is
    // known to be one: the same rules, the same words.
    if let Some(as_type) = edit.cmd.strip_prefix("curtain.")
        && matches!(as_type, "type.rename" | "type.duplicate" | "type.delete")
    {
        let id = match need(args.type_id, "a curtain wall type") {
            Ok(id) => id,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if let Err(refusal) = grid_type(txn, project, &edit.target, &document, &id).await? {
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
        "curtain.type.create" => create_type(&mut run, &document, args).await,
        "curtain.type.spec" => set_spec(&mut run, &document, args).await,
        "curtain.defaults" => defaults(&mut run, &document, args.sloped.unwrap_or(false)).await,
        "curtain.draw" => draw(&mut run, &document, args).await,
        "curtain.embed" => embed(&mut run, &document, args).await,
        "curtain.face" => face(&mut run, &document, args).await,
        "curtain.retype" | "curtain.delete" => delegate(&mut run, &document, context, args).await,
        "curtain.grid.add"
        | "curtain.grid.remove"
        | "curtain.segment.omit"
        | "curtain.segment.restore"
        | "curtain.panel" => change_grid(&mut run, args).await,
        other => Ok(Err(format!("Unknown command {other}."))),
    }
}

/// `curtain.retype` and `curtain.delete`: the curtain wall checked as one, then the generic command
/// of the same job runs, with the same rules and the same words; a wall's corners asked as the
/// module header says.
async fn delegate<T: Txn>(
    run: &mut Run<'_, T>,
    document: &Context,
    context: &Ordered<'_>,
    args: Args,
) -> Result<Outcome, StoreError> {
    let record = match curtain_record_of(run, args.element.clone()).await? {
        Ok(record) => record,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut generic = run.edit.clone();
    if run.edit.cmd == "curtain.retype" {
        let id = match need(args.type_id, "a curtain wall type") {
            Ok(id) => id,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if let Err(refusal) =
            curtain_type(run.txn, run.project, run.document, document, &id).await?
        {
            return Ok(Err(refusal));
        }
        "element.type".clone_into(&mut generic.cmd);
        let applied = params::apply(run.txn, run.project, context, &generic, run.claim_ms).await?;
        // Its type's border mullion is a corner's member: the corners it makes must build.
        if applied.is_ok()
            && let Some(element) = &args.element
            && let Some((_, retyped)) = run.current(element).await?
        {
            let written = std::slice::from_ref(&retyped);
            if let Err(refusal) = corners_build(run.txn, run.project, run.document, written).await?
            {
                return Ok(Err(refusal));
            }
        }
        return Ok(applied);
    }
    if let Err(refusal) = met_build_without(run.txn, run.project, run.document, &[record]).await? {
        return Ok(Err(refusal));
    }
    "element.delete".clone_into(&mut generic.cmd);
    elements::apply(run.txn, run.project, context, &generic, run.claim_ms).await
}

async fn create_type<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let sent = (|| {
        let id = need(args.type_id, "a curtain wall type")?;
        let name = need(args.name, "a name")?;
        let spec = spec_from(need(args.spec, "the grid and parts")?)?;
        Ok::<_, String>((id, name, spec))
    })();
    let (id, name, spec) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if run.current(&id).await?.is_some() {
        return Ok(Err("That element already exists.".to_owned()));
    }
    let made = if args.sloped.unwrap_or(false) {
        new_glazing_type(id, &name, &spec, &context.categories)
    } else {
        new_curtain_type(id, &name, &spec, &context.categories)
    }
    .map_err(why)
    .and_then(|ty| listed(ty, context));
    let ty = match made {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Err(refusal) = profiles_fit(run.txn, run.project, run.document, &spec).await? {
        return Ok(Err(refusal));
    }
    let mut types = match run.types(context).await? {
        Ok(types) => types,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Err(e) = types.add(ty.clone()) {
        return Ok(Err(why(e)));
    }
    run.put_types(&[ty]).await
}

async fn set_spec<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let sent = (|| {
        let id = need(args.type_id, "a curtain wall type")?;
        let spec = spec_from(need(args.spec, "the grid and parts")?)?;
        Ok::<_, String>((id, spec))
    })();
    let (id, spec) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let ty = match grid_type(run.txn, run.project, run.document, context, &id).await? {
        Ok(ty) => ty,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let changed = match if is_glazing_type(&ty) {
        with_glazing_spec(ty, &spec)
    } else {
        with_spec(ty, &spec)
    } {
        Ok(changed) => changed,
        Err(e) => return Ok(Err(why(e))),
    };
    if let Err(refusal) = profiles_fit(run.txn, run.project, run.document, &spec).await? {
        return Ok(Err(refusal));
    }
    let applied = run.put_claimed(&changed.to_record(run.document)).await?;
    if applied.is_ok()
        && let Err(refusal) = walls_stand(run.txn, run.project, run.document, &id, None).await?
    {
        return Ok(Err(refusal));
    }
    Ok(applied)
}

/// Each default curtain wall type the document lacks, or with `sloped` each default sloped glazing
/// type: none of its ID is in the document and no type of its category in the document has its
/// name. None lacking writes nothing, which is no step.
async fn defaults<T: Txn>(run: &mut Run<'_, T>, context: &Context, sloped: bool) -> Answer {
    let made = if sloped {
        default_glazing().map(|list| list.into_iter().map(|d| (ROOFS, d)).collect::<Vec<_>>())
    } else {
        default_curtains().map(|list| {
            list.into_iter()
                .map(|d| (CURTAIN_WALLS, d))
                .collect::<Vec<_>>()
        })
    };
    let defaults = match made {
        Ok(defaults) => defaults,
        Err(e) => return Ok(Err(why(e))),
    };
    let mut types: Types = match run.types(context).await? {
        Ok(types) => types,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut made = Vec::new();
    for (category, default) in defaults {
        let named = types
            .in_category(category)
            .iter()
            .any(|other| other.name() == default.name);
        if named || run.current(&default.id).await?.is_some() {
            continue;
        }
        let ty = if category == ROOFS {
            new_glazing_type(default.id, default.name, &default.spec, &context.categories)
        } else {
            new_curtain_type(default.id, default.name, &default.spec, &context.categories)
        }
        .map_err(why)
        .and_then(|ty| listed(ty, context));
        let ty = match ty {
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

/// A point from two typed lengths.
fn point(sent: Option<[String; 2]>, what: &str) -> Result<[Length; 2], String> {
    let [x, y] = need(sent, what)?;
    Ok([length(&x)?, length(&y)?])
}

/// A new curtain wall's record of type `ty`: its type's values and its category in `props`, and
/// `recipe`.
fn new_record(id: &Id, document: &Id, name: &str, ty: &ElementType, recipe: Recipe) -> Element {
    let mut props = Instance::new(ty).to_props();
    props.insert(
        CATEGORY_KEY.to_owned(),
        records::write_category(CURTAIN_WALLS),
    );
    Element {
        id: id.clone(),
        document: document.clone(),
        kind: CURTAIN_KIND.to_owned(),
        name: name.to_owned(),
        // On no level by number: the tie in `props` is its level.
        level: 0,
        // Its line is in the model's plan, so its frame is the model's.
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe,
        props,
        references: Vec::new(),
    }
}

/// The ID, name and type of a new curtain wall. The inner error is the refusal.
async fn new_of<T: Txn>(
    run: &mut Run<'_, T>,
    context: &Context,
    args: &Args,
) -> Result<Result<(Id, String, ElementType), String>, StoreError> {
    let id = match need(args.element.clone(), "an element") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if run.current(&id).await?.is_some() {
        return Ok(Err("That element already exists.".to_owned()));
    }
    let name = args.name.clone().unwrap_or_else(|| id.to_string());
    let type_id = match need(args.type_id.clone(), "a curtain wall type") {
        Ok(type_id) => type_id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    Ok(
        curtain_type(run.txn, run.project, run.document, context, &type_id)
            .await?
            .map(|ty| (id, name, ty)),
    )
}

/// Writes a new record, as the command's whole result.
async fn create<T: Txn>(run: &mut Run<'_, T>, record: &Element) -> Answer {
    let hash = elements::write_record(run.txn, run.project, record).await?;
    let pointer = Place::Piece {
        project: run.project.clone(),
        document: run.document.clone(),
        piece: record.id.clone(),
    };
    run.txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
    Ok(Ok(Applied {
        changes: vec![Change {
            piece: record.id.clone(),
            before: None,
            after: Some(hash),
        }],
        ..Applied::default()
    }))
}

async fn draw<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let (id, name, ty) = match new_of(run, context, &args).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let line = (|| {
        let start = point(args.start.clone(), "a start")?;
        let end = point(args.end.clone(), "an end")?;
        if start == end {
            return Err(format!(
                "{name}'s start and end are the same point: a curtain wall has a length."
            ));
        }
        Ok::<_, String>((start, end))
    })();
    let (start, end) = match line {
        Ok(line) => line,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut props = BTreeMap::new();
    let height = match ties(run, &args, &name, &mut props).await? {
        Ok(height) => height,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let recipe = match curtain_recipe(start, end, height, &Edits::new()) {
        Ok(recipe) => recipe,
        Err(e) => return Ok(Err(why(e))),
    };
    let mut record = new_record(&id, run.document, &name, &ty, recipe);
    record.props.extend(props);
    if let Err(refusal) =
        levels::top_is_above_base(run.txn, run.project, run.document, &record).await?
    {
        return Ok(Err(refusal));
    }
    if let Err(refusal) = buildable(run, &record).await? {
        return Ok(Err(refusal));
    }
    create(run, &record).await
}

/// A new curtain wall's ties, written into `props`: its base on a level or on none, and its top on
/// a level; and its recipe's height, `{"tie":"top"}` or the stored length it was given. The inner
/// error is the refusal, in words.
async fn ties<T: Txn>(
    run: &mut Run<'_, T>,
    args: &Args,
    name: &str,
    props: &mut BTreeMap<String, String>,
) -> Result<Result<Json, String>, StoreError> {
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
                    shape_levels::top_arg()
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
        (Some(_), Some(_), _) => Err(
            "A curtain wall's top is tied to a level or given as a height, not both.".to_owned(),
        ),
        (None, None, _) => {
            Err("A curtain wall needs its top tied to a level or a height.".to_owned())
        }
    })
}

async fn embed<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let (id, name, ty) = match new_of(run, context, &args).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let sizes = (|| {
        Ok::<_, String>((
            need(args.host.clone(), "a wall to embed it in")?,
            length(need(
                args.along.as_deref(),
                "where it starts along its wall",
            )?)?,
            length(args.up.as_deref().unwrap_or("0"))?,
            length(need(args.length.as_deref(), "a length")?)?,
            length(need(args.height.as_deref(), "a height")?)?,
        ))
    })();
    let (host_id, along, up, own, height) = match sizes {
        Ok(sizes) => sizes,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let host = match hosting::host_for(
        run.txn,
        run.project,
        run.document,
        &host_id,
        Which::Role(args.side.as_deref().unwrap_or("exterior")),
        "a curtain wall",
    )
    .await?
    {
        Ok(host) => host,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let recipe = match embedded_recipe(own, height, &Edits::new()) {
        Ok(recipe) => recipe,
        Err(e) => return Ok(Err(format!("{name}: {e}"))),
    };
    let mut record = new_record(&id, run.document, &name, &ty, recipe);
    // It stands on its host's level, as a plain opening does.
    match base_of(&host.record) {
        Ok(base) => write_base(&mut record.props, base.as_ref()),
        Err(e) => return Ok(Err(why(e))),
    }
    placing::write(&mut record, &host_id, &host.face, along, up);
    if let Err(refusal) = nothing_under(run, &host.record, None).await? {
        return Ok(Err(refusal));
    }
    if let Err(refusal) = fit(run.txn, run.project, run.document, &host, &record).await? {
        return Ok(Err(refusal));
    }
    if let Err(refusal) = buildable(run, &record).await? {
        return Ok(Err(refusal));
    }
    create(run, &record).await
}

/// `curtain.face`: a curtain system on a face of a layered wall, covering it (CON-A4-F6-P2). It
/// stands on its host's level, hosted on that side as an embedded curtain wall is, and cuts
/// nothing, so nothing of its host's fit is asked. Refused on a face another system covers, and on
/// a wall with a curtain wall embedded in it ([`nothing_under`]).
async fn face<T: Txn>(run: &mut Run<'_, T>, context: &Context, args: Args) -> Answer {
    let (id, name, ty) = match new_of(run, context, &args).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let host_id = match need(args.host.clone(), "a wall to stand on") {
        Ok(host) => host,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let host = match hosting::host_for(
        run.txn,
        run.project,
        run.document,
        &host_id,
        Which::Role(args.side.as_deref().unwrap_or("exterior")),
        "a curtain system",
    )
    .await?
    {
        Ok(host) => host,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let recipe = match system_recipe(&Edits::new()) {
        Ok(recipe) => recipe,
        Err(e) => return Ok(Err(format!("{name}: {e}"))),
    };
    let mut record = new_record(&id, run.document, &name, &ty, recipe);
    match base_of(&host.record) {
        Ok(base) => write_base(&mut record.props, base.as_ref()),
        Err(e) => return Ok(Err(why(e))),
    }
    placing::write(
        &mut record,
        &host_id,
        &host.face,
        Length::from_steps(0),
        Length::from_steps(0),
    );
    if let Err(refusal) = nothing_under(run, &host.record, Some(&host.face.name)).await? {
        return Ok(Err(refusal));
    }
    if let Err(refusal) = buildable(run, &record).await? {
        return Ok(Err(refusal));
    }
    create(run, &record).await
}

/// The grid and panel commands: the wall's edits changed by construct-curtain's own edit, checked
/// as the builders take it, and written.
async fn change_grid<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let record = match curtain_record_of(run, args.element.clone()).await? {
        Ok(record) => record,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let curtain = match curtain_of(run, &record).await? {
        Ok(curtain) => curtain,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let changed = (|| {
        let line = || -> Result<(Direction, Length), String> {
            Ok((
                direction_of(args.direction.as_deref())?,
                length_arg(args.at.as_ref(), "where the grid line stands")?,
            ))
        };
        let segment = || -> Result<Segment, String> {
            let (direction, at) = line()?;
            let from = length(need(
                args.from.as_deref(),
                "the crossing the segment starts at",
            )?)?;
            Ok(Segment {
                direction,
                at,
                from,
            })
        };
        let next = match run.edit.cmd.as_str() {
            "curtain.grid.add" => {
                let (direction, at) = line()?;
                curtain.with_line(direction, at)
            }
            "curtain.grid.remove" => {
                let (direction, at) = line()?;
                curtain.without_line(direction, at)
            }
            "curtain.segment.omit" => curtain.with_segment_omitted(segment()?),
            "curtain.segment.restore" => curtain.with_segment_restored(segment()?),
            _ => {
                let corner = need(args.at.as_ref(), "the corner the panel's cell starts at")?;
                let pair = corner
                    .as_array()
                    .filter(|pair| pair.len() == 2)
                    .ok_or("A panel's corner is [along, up], each typed text.")?;
                let at = [
                    length_arg(pair.first(), "along")?,
                    length_arg(pair.get(1), "up")?,
                ];
                // Read from the edit itself, where a panel left out and one written null differ.
                let sent = need(
                    run.edit.args.get("panel").cloned(),
                    "a panel, or null for its type's",
                )?;
                let panel = if sent.is_null() {
                    None
                } else {
                    let sent: PanelArgs = serde_json::from_value(sent)
                        .map_err(|e| format!("That panel isn't valid: {e}"))?;
                    Some(panel_from(sent)?)
                };
                curtain.with_panel(at, panel)
            }
        };
        next.map_err(|e| format!("{}: {e}", record.name))
    })();
    let changed = match changed {
        Ok(changed) => changed,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut next = record.clone();
    next.recipe = match with_edits(&record.recipe, changed.edits()) {
        Ok(recipe) => recipe,
        Err(e) => return Ok(Err(why(e))),
    };
    if let Err(refusal) = buildable(run, &next).await? {
        return Ok(Err(refusal));
    }
    run.put_claimed(&next).await
}

/// The words for a curtain command that should have been used.
fn use_instead(what: &str, command: &str) -> String {
    format!("{what} with {command}, which checks it as a curtain wall.")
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

/// Whether a record is a curtain wall type or a sloped glazing type: of the curtain walls or the
/// roofs category, holding its grid and parts in its block.
fn is_curtain_type(record: &Element) -> bool {
    record.kind == TYPE_KIND
        && matches!(
            records::stored_category(record),
            Some(CURTAIN_WALLS | ROOFS)
        )
        && record
            .props
            .contains_key(&format!("{SYSTEM_KEY_PREFIX}{}", construct_curtain::OWNER))
}

/// The curtain wall rules of the generic commands, asked before one runs, as the wall rules are
/// ([`crate::cloud::walls::generic_rules`]): a curtain wall is drawn by `curtain.draw` or
/// `curtain.embed`, not made by `element.create` or `hosted.place` nor its recipe changed by
/// `element.set`; a
/// curtain wall type is made by `curtain.type.create`, not `type.create`, and renamed, copied and
/// deleted by `curtain.type.rename`, `curtain.type.duplicate` and `curtain.type.delete`. The inner
/// error is the refusal, naming the command to use. `element.type` and `element.delete` of a
/// curtain wall are asked its corners, as `curtain.retype` and `curtain.delete` are
/// (`retype_builds`, `met_build_without`). An edit these rules have nothing to say of is left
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
    if profiles::is_command(&edit.cmd) {
        return profile_rules(txn, project, edit).await;
    }
    let Ok(args) = serde_json::from_value::<GenericArgs>(edit.args.clone()) else {
        return Ok(Ok(()));
    };
    let document = &edit.target;
    let a_curtain_recipe = args.recipe.as_ref().is_some_and(is_curtain);
    Ok(match edit.cmd.as_str() {
        "element.create" if a_curtain_recipe => {
            Err(use_instead("A curtain wall is drawn", "curtain.draw"))
        }
        "hosted.place" if a_curtain_recipe => Err(use_instead(
            "A curtain wall is embedded in a wall",
            "curtain.embed",
        )),
        "element.set" if args.recipe.is_some() => {
            let Some(id) = &args.element else {
                return Ok(Ok(()));
            };
            match records::read_element(txn, project, document, id).await? {
                Some((_, record)) if is_curtain(&record.recipe) => Err(use_instead(
                    &format!("{}'s grid is changed", record.name),
                    "the curtain.grid, curtain.segment and curtain.panel commands",
                )),
                Some(_) if a_curtain_recipe => {
                    Err(use_instead("A curtain wall is drawn", "curtain.draw"))
                }
                _ => Ok(()),
            }
        }
        "element.delete" => {
            let Some(id) = &args.element else {
                return Ok(Ok(()));
            };
            let Some((_, record)) = records::read_element(txn, project, document, id).await? else {
                return Ok(Ok(()));
            };
            return met_build_without(txn, project, document, &[record]).await;
        }
        "element.type" => {
            let (Some(id), Some(ty)) = (&args.element, &args.type_id) else {
                return Ok(Ok(()));
            };
            return retype_builds(txn, project, document, id, ty).await;
        }
        "type.create" if args.category == Some(CURTAIN_WALLS) => Err(use_instead(
            "A curtain wall type is made",
            "curtain.type.create",
        )),
        cmd @ ("type.rename" | "type.duplicate" | "type.delete") => {
            let Some(id) = &args.type_id else {
                return Ok(Ok(()));
            };
            match records::read_element(txn, project, document, id).await? {
                Some((_, record)) if is_curtain_type(&record) => {
                    let what = match cmd {
                        "type.rename" => "A curtain wall type is renamed",
                        "type.duplicate" => "A curtain wall type is copied",
                        _ => "A curtain wall type is deleted",
                    };
                    Err(use_instead(what, &format!("curtain.{cmd}")))
                }
                _ => Ok(()),
            }
        }
        _ => Ok(()),
    })
}

/// The curtain wall rules of the profile commands, as the module header says: a profile changed
/// must still be taken by every curtain wall type made from it (construct-curtain's `takes`), and
/// every curtain wall of those types must still stand on its line with it ([`walls_stand`]); a
/// profile is not taken out while one is made from it. The inner error is the refusal.
async fn profile_rules<T: Txn>(
    txn: &mut T,
    project: &Id,
    edit: &Edit,
) -> Result<Result<(), String>, StoreError> {
    let Some(id) = profiles::changed_or_deleted(edit) else {
        return Ok(Ok(()));
    };
    let made_from = match types_made_from(txn, project, &edit.target, Some(&id)).await? {
        Ok(made_from) => made_from,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if made_from.is_empty() {
        return Ok(Ok(()));
    }
    if edit.cmd == profiles::DELETE {
        // With another profile in its place, every type made from it must take that one where it
        // stood, and every wall of those types stand with it; its own command checks the rest (a
        // profile in its own place, or one the document lacks).
        let Some(instead) = profiles::deleted_instead(edit) else {
            let names: Vec<&str> = made_from.iter().map(|(_, name, _)| name.as_str()).collect();
            return Ok(Err(format!(
                "The mullions of {} are made from this profile: make them of another first, or \
                 take it out with another in its place.",
                names.join(", ")
            )));
        };
        if instead == id {
            return Ok(Ok(()));
        }
        let Ok(section) = profiles::section_of(txn, project, &edit.target, &instead).await? else {
            return Ok(Ok(()));
        };
        for (ty, name, spec) in &made_from {
            if let Err(e) = spec.takes(&id, &section) {
                return Ok(Err(format!("{name}: {e}")));
            }
            let stand = walls_stand(txn, project, &edit.target, ty, Some((&id, &section))).await?;
            if let Err(refusal) = stand {
                return Ok(Err(refusal));
            }
        }
        return Ok(Ok(()));
    }
    let Some((_, changed)) = profiles::changed_to(edit) else {
        return Ok(Ok(()));
    };
    for (ty, name, spec) in &made_from {
        if let Err(e) = spec.takes(&id, &changed) {
            return Ok(Err(format!("{name}: {e}")));
        }
        let stand = walls_stand(txn, project, &edit.target, ty, Some((&id, &changed))).await?;
        if let Err(refusal) = stand {
            return Ok(Err(refusal));
        }
    }
    Ok(Ok(()))
}

/// What an undo or a redo may not leave: a curtain wall type made from a profile the document no
/// longer holds, or holds as one the type would not take, asked when it wrote a type or a
/// profile's record, or took any piece away; and a curtain wall at a corner that does not build
/// ([`corners_stand`]). The inner error is the refusal.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub(crate) async fn undo_rules<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    written: &[Element],
    deleted: &[Id],
) -> Result<Result<(), String>, StoreError> {
    let touched = !deleted.is_empty()
        || written
            .iter()
            .any(|r| construct_profiles::is_record(r) || is_curtain_type(r));
    if touched {
        let made_from = match types_made_from(txn, project, document, None).await? {
            Ok(made_from) => made_from,
            Err(refusal) => return Ok(Err(refusal)),
        };
        for (_, name, spec) in &made_from {
            if let Err(refusal) = profiles_fit(txn, project, document, spec).await? {
                return Ok(Err(format!("{name} would be left so: {refusal}")));
            }
        }
    }
    corners_stand(txn, project, document, written, deleted).await
}

/// What an undo or a redo may not leave at a corner (job 14.1c), as the commands it reverses are
/// asked: each curtain wall it wrote must build at its corners ([`corners_build`]), each of a
/// curtain wall type it wrote or made from a profile it wrote must stand ([`walls_stand`]), and
/// each that met a curtain wall it took away must build without it ([`met_build_without`]). The
/// inner error is the refusal.
async fn corners_stand<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    written: &[Element],
    deleted: &[Id],
) -> Result<Result<(), String>, StoreError> {
    let walls: Vec<Element> = written
        .iter()
        .filter(|record| is_curtain(&record.recipe))
        .cloned()
        .collect();
    if !walls.is_empty()
        && let Err(refusal) = corners_build(txn, project, document, &walls).await?
    {
        return Ok(Err(refusal));
    }
    let mut types: BTreeSet<Id> = written
        .iter()
        .filter(|record| is_curtain_type(record))
        .map(|record| record.id.clone())
        .collect();
    for profile in written.iter().filter(|r| construct_profiles::is_record(r)) {
        if let Ok(made_from) = types_made_from(txn, project, document, Some(&profile.id)).await? {
            types.extend(made_from.into_iter().map(|(ty, _, _)| ty));
        }
    }
    for ty in &types {
        if let Err(refusal) = walls_stand(txn, project, document, ty, None).await? {
            return Ok(Err(refusal));
        }
    }
    let gone = taken_curtains(txn, project, document, deleted).await?;
    met_build_without(txn, project, document, &gone).await
}

/// The document's curtain wall types whose mullions are made from the profile `id`, or from any
/// profile with none, each as its ID, its name and its grid and parts, in order of name. The inner
/// error is a record the document's rules can't read, in their words.
async fn types_made_from<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    id: Option<&Id>,
) -> Result<Result<Vec<(Id, String, CurtainSpec)>, String>, StoreError> {
    Ok(types_with_specs(reader, project, document, id)
        .await?
        .map(|made_from| {
            made_from
                .into_iter()
                .map(|(ty, spec)| (ty.id().clone(), ty.name().to_owned(), spec))
                .collect()
        }))
}

/// [`types_made_from`]'s types themselves, each with its spec: the curtain wall types and the
/// sloped glazing types whose mullions are made from the profile `id` (from any, with none), by
/// name.
async fn types_with_specs<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    id: Option<&Id>,
) -> Result<Result<Vec<(ElementType, CurtainSpec)>, String>, StoreError> {
    let context = match records::read_context(reader, project, document).await? {
        Ok(context) => context,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let records: Vec<Element> = records::read_document(reader, project, document)
        .await?
        .into_values()
        .map(|(_, record)| record)
        .filter(|record| record.kind == TYPE_KIND)
        .collect();
    let types = match Types::from_records(&records, &context.params, &context.categories) {
        Ok(types) => types,
        Err(e) => return Ok(Err(why(e))),
    };
    let curtain_types = types
        .in_category(CURTAIN_WALLS)
        .into_iter()
        .filter_map(|ty| spec_of(ty).ok().map(|spec| (ty.clone(), spec)));
    let glazing_types = types
        .in_category(ROOFS)
        .into_iter()
        .filter(|ty| is_glazing_type(ty))
        .filter_map(|ty| glazing_spec_of(ty).ok().map(|spec| (ty.clone(), spec)));
    let mut made_from: Vec<(ElementType, CurtainSpec)> = curtain_types
        .chain(glazing_types)
        .filter(|(_, spec)| {
            let named = spec.profiles_named();
            id.map_or(!named.is_empty(), |id| named.contains(id))
        })
        .collect();
    made_from.sort_by(|a, b| a.0.name().cmp(b.0.name()));
    Ok(Ok(made_from))
}

/// `spec` with each of its mullions made from the profile `from` made from `to` instead, each
/// keeping its offset across the wall and its material.
fn made_instead(spec: &CurtainSpec, from: &Id, to: &Id) -> Result<CurtainSpec, String> {
    let swap = |slot: Slot| {
        spec.mullions()
            .get(slot)
            .map(|p| {
                if p.profile_id() == Some(from) {
                    Profile::made_from(to.clone(), p.offset(), p.material().clone()).map_err(why)
                } else {
                    Ok(p.clone())
                }
            })
            .transpose()
    };
    let mullions = Mullions::try_from_slots(swap)?;
    Ok(spec.clone().with_mullions(mullions))
}

/// What of this tool's types is made from the document's profile `profile`, as the profile tool
/// lists and replaces it ([`Tool::made_from_profile`]): each curtain wall or sloped glazing type
/// by its name, with the mullions made from it; with `instead`, the type with those mullions made
/// from that profile, each keeping its offset and material. The inner error is why the types do
/// not read.
async fn made_from_profile<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    profile: &Id,
    instead: Option<&Id>,
) -> Result<Result<Vec<MadeFrom>, String>, StoreError> {
    let made_from = match types_with_specs(reader, project, document, Some(profile)).await? {
        Ok(made_from) => made_from,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut out = Vec::with_capacity(made_from.len());
    for (ty, spec) in made_from {
        let slots: Vec<String> = Slot::ALL
            .into_iter()
            .filter(|slot| {
                spec.mullions().get(*slot).and_then(Profile::profile_id) == Some(profile)
            })
            .map(|slot| slot.to_string())
            .collect();
        let glazing = is_glazing_type(&ty);
        let what = if glazing {
            "sloped glazing type"
        } else {
            "curtain wall type"
        };
        let listed = match slots.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => slots.join(""),
        };
        let words = format!("The {what} {}: its {listed} mullions", ty.name());
        let instead = match instead {
            None => None,
            Some(to) => {
                let spec = match made_instead(&spec, profile, to) {
                    Ok(spec) => spec,
                    Err(refusal) => return Ok(Err(refusal)),
                };
                let changed = if glazing {
                    with_glazing_spec(ty, &spec)
                } else {
                    with_spec(ty, &spec)
                };
                match changed {
                    Ok(changed) => Some(changed.to_record(document)),
                    Err(e) => return Ok(Err(why(e))),
                }
            }
        };
        out.push(MadeFrom { words, instead });
    }
    Ok(Ok(out))
}

/// The `curtain.type.create` arguments that make construct-curtain's default types, in their
/// order, each under its permanent ID.
///
/// # Errors
/// None for this fixed data; construct-curtain checks each value, in its words.
pub fn default_type_args() -> Result<Vec<Json>, String> {
    Ok(default_curtains()
        .map_err(why)?
        .iter()
        .map(|d| json!({ "type": d.id.as_str(), "name": d.name, "spec": spec_args(&d.spec) }))
        .collect())
}

/// A document's curtain wall types, as the page lists them for its curtain wall tool (its sloped
/// glazing types are roof types: [`crate::cloud::roofs::read_roof_types`] lists them).
#[derive(Serialize, Debug)]
pub struct CurtainTypesView {
    /// Every type of the curtain walls category with its grid and parts, by name, then ID.
    pub types: Vec<CurtainTypeView>,
    /// The materials a panel or a mullion may be made of, each with the colours a view draws it
    /// in.
    pub materials: Vec<MaterialView>,
    /// [`default_type_args`].
    pub defaults: Vec<Json>,
}

/// One curtain wall type.
#[derive(Serialize, Debug)]
pub struct CurtainTypeView {
    /// Its ID.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its grid and parts, as [`spec_args`] gives them.
    pub spec: Json,
}

/// A document's curtain wall types as they are now, the materials (construct-materials' default
/// library until a project keeps its own) and the defaults. The inner error is a record the
/// document's rules can't read, in their words.
///
/// # Errors
/// A store error.
pub async fn read_curtain_types<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Result<CurtainTypesView, String>, StoreError> {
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
    let mut listed: Vec<CurtainTypeView> = types
        .in_category(CURTAIN_WALLS)
        .into_iter()
        .filter_map(|ty| {
            let spec = spec_of(ty).ok()?;
            Some(CurtainTypeView {
                id: ty.id().to_string(),
                name: ty.name().to_owned(),
                spec: spec_args(&spec),
            })
        })
        .collect();
    listed.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    let defaults = match default_type_args() {
        Ok(defaults) => defaults,
        Err(refusal) => return Ok(Err(refusal)),
    };
    Ok(Ok(CurtainTypesView {
        types: listed,
        materials: materials_view(),
        defaults,
    }))
}

/// Where an embedded curtain wall stands and what it cuts, as the regenerator seats it
/// ([`construct_regen::hosting`]): what a page needs to build it and its host, and a drawing to
/// cut it, without working out where a wall's line is itself.
#[derive(Clone, Debug)]
pub struct Seat {
    /// Where its record stands in the model: its host's placement and its own height above it.
    pub placement: Placement,
    /// Its filled recipe with its line written in (the host's reference line, from where it
    /// starts for its length).
    pub recipe: Recipe,
    /// What it cuts in its host: where the opening is in the host's frame, and its recipe
    /// (`opening.wall`); none for a curtain system on a face, which cuts nothing.
    pub cut: Option<(Placement, Recipe)>,
}

/// The seat of the curtain wall `record`, whose filled recipe is `filled`: none for a curtain wall
/// that is neither embedded nor a curtain system on a face. The inner error is why it cannot be
/// seated, in words.
///
/// # Errors
/// A store error.
pub async fn read_seat<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    record: &Element,
    filled: &Recipe,
) -> Result<Result<Option<Seat>, String>, StoreError> {
    if !construct_curtain::is_embedded(filled) && !construct_curtain::is_system(filled) {
        return Ok(Ok(None));
    }
    let hosting = match placing::read(record) {
        Ok(Some(hosting)) => hosting,
        Ok(None) => return Ok(Err("it is hosted on no wall".to_owned())),
        Err(e) => return Ok(Err(e)),
    };
    let Some((_, host)) = records::read_element(reader, project, document, hosting.host()).await?
    else {
        return Ok(Err(format!(
            "its wall {} is not in this model",
            hosting.host()
        )));
    };
    // The wall with its joints filled, as the regenerator seats on it.
    let host_recipe =
        match construct_regen::joins::recipe_at(reader, project, document, &host, At::Now).await? {
            Ok(recipe) => recipe,
            Err(e) => return Ok(Err(e.message)),
        };
    let place = construct_model::keys::Place::Model {
        project: project.clone(),
        model: document.clone(),
    };
    let model: Option<construct_model::rows::Model> =
        kit_store::read_row(reader, &place.key()).await?;
    let Some(model) = model else {
        return Ok(Err("this document has no edition".to_owned()));
    };
    let edition = model.edition;
    let seated = placing::seat(&edition, &host, &host_recipe, record, filled, &hosting)
        .and_then(|(at, recipe)| Ok((placing::in_model(host.placement, at)?, recipe)));
    let (placement, recipe) = match seated {
        Ok(found) => found,
        Err(e) => return Ok(Err(e.message)),
    };
    let cut = match placing::cut_of(&edition, &host, &host_recipe, record, filled, &hosting) {
        // An embedded curtain wall cuts its opening; a curtain system on a face cuts nothing.
        Ok(cut) => cut,
        Err(e) => return Ok(Err(e.message)),
    };
    Ok(Ok(Some(Seat {
        placement,
        recipe,
        cut,
    })))
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::*;

    /// A turn as typed text reads back exactly, either way, whole or to six decimals.
    #[test]
    fn a_turn_is_typed_as_it_reads_back() {
        let per = Angle::UNITS_PER_DEGREE;
        assert_eq!(angle_typed(Angle::from_units(0)).unwrap(), "0°");
        for (units, typed) in [
            (30 * per, "30°"),
            (-30 * per, "-30°"),
            (30 * per + per / 2, "30.5°"),
            (-(30 * per + per / 2), "-30.5°"),
            (-(per / 4), "-0.25°"),
            (12 * per + 9, "12.000001°"),
            (-(12 * per + 9), "-12.000001°"),
        ] {
            let turn = Angle::from_units(units);
            assert_eq!(angle_typed(turn).unwrap(), typed);
            assert_eq!(angle(typed).unwrap(), turn, "{typed}");
        }
        // One no typed turn gives (not a whole millionth of a degree) is shown as the display
        // shows an angle.
        let odd = Angle::from_units(30 * per + 1);
        assert_eq!(
            angle_typed(odd),
            angle_definition()
                .unwrap()
                .format(&Value::Angle(odd), &units())
                .ok()
        );
        assert!(angle("thirty").is_err());
    }
}
