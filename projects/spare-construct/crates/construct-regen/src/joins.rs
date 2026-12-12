//! How a layered wall's recipe is filled with its joints with the walls it meets (job 5.1, the
//! first half of CON-A4-F2-P2; note CON-A4-F2-P2-wall-joins). The regenerator fills a wall's
//! recipe through [`fill`] before building it, and the server's `/filled` reads it through
//! [`recipe_at`], so what a page builds and what the server builds cannot differ.
//!
//! What it promises:
//! - The walls a wall meets are found from the stored walls of its document on its base level,
//!   as of the state read ([`At`]): each layered wall's line in the model's plan (its recipe's
//!   `start` and `end` plus its placement), tested exactly with construct-walls'
//!   [`lines_meet`](construct_walls::lines_meet); the walls it meets and the walls they meet are
//!   filled as they would be built and handed, in the order of their IDs, to construct-walls' join
//!   rule ([`join`]). So the same model gives the same joints in the same order on every machine.
//! - The recipe's `joins` argument ([`wall_plan::JOINS`]) is then what the rule gave: each
//!   layer's pieces and the whole outline (each corner a stored length, in the element's frame),
//!   the walls it is joined with, and why each wall that meets it is not joined with it. A wall
//!   that meets none has no `joins`, and one in a stored record is dropped first: joints are
//!   derived, never stored.
//! - Each wall is read with its own choices (construct-walls' [`Joining`], the stored recipe
//!   argument [`JOINING`]: joins allowed or not at each end, and the choice of each joint it
//!   keeps) and its wrapping at free ends ([`wall_plan::WRAP`]), so the rule makes the joints
//!   and wraps the ends a person chose (job 6.1).
//! - A joint some view draws not cleaned (construct-walls' `JoinDisplay`, job 28.36) is made as any
//!   other; each of its two walls' `lines` also list, under `uncleaned`, the strokes that view adds
//!   (its edges along the other run on across it), which the page draws in that view alone.
//! - [`fill`] also gives the IDs of every wall it read (the walls it meets, and the walls they
//!   meet): the regenerator lists them in the wall's `reads` row, so a change to any of them
//!   builds it again.
//! - [`on_level`] fills every wall of a level at once, each recipe the one [`fill`] gives it: a
//!   room's walls are read so (construct-regen's `rooms`), each by its outline as its joints
//!   shape it, so a room's faces are the walls' faces as they are built. Each wall's joints are
//!   made among the walls within two meetings of it there too, found through a grid of their
//!   lines, so filling a level reads each wall's neighbours and not the whole level for each.
//!
//! The walls a wall meets are found through [`WallIndex`], the document's walls by where their
//! lines run, which tests exactly the walls a full read would and gives the same set: the
//! regenerator keeps one in step with the kind index ([`fill_among`]), so building a wall reads
//! its neighbours and not every wall of the document; [`fill`] and [`recipe_at`] read one first.
//! It is made from the walls' records, never from built shapes: the regenerator's area index is
//! made from built shapes, which joints change, so a search through it would depend on what was
//! built first.
//!
//! A curved wall (piece A102) takes part as [`crate::arc::joins`] says: found by a short line at
//! each end, read by the rule as a stub at the end that meets, and filled with its pieces (its
//! facets and its joints) when a joint is made or an end wraps.
//!
//! Depends on construct-model (records), construct-params (lengths), construct-levels (an
//! element's base level), construct-walls (the join rule) and this crate's readers. Nothing here
//! is interim but a curved wall's stubs ([`crate::arc::joins`]).

use crate::arc::joins::{self as arc_joins, Curved, Of};
use crate::levels;
use crate::parameters::{self, At};
use crate::read_memo::{Memo, Recording, Written};
use crate::wall_index::{Grid, Line, WallIndex, base_level, lines_in_model};
use crate::wall_plan::{self, JOINS, Layered};
use construct_model::element::{Element, Placement};
use construct_model::geometry::{GeometryError, Recipe};
use construct_params::{Length, Value};
use construct_walls::joins::join;
use construct_walls::{
    AtEnds, Function, JOINING, Joined, Joining, LayerLines, Meeting, PlanLayer, PlanRegion,
    PlanWall, Stroke, band_edges, plan_lines, sections, solids, through,
};

/// The key a curved wall's end line is listed under in a level's [`Grid`]: its ID and the end.
fn end_key(id: &str, end: usize) -> String {
    format!("{id}\u{0}{end}")
}

/// The wall a [`Grid`] key names.
fn key_id(key: &str) -> &str {
    key.split('\u{0}').next().unwrap_or(key)
}
use kit_core::Id;
use kit_store::{Reader, StoreError};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

/// A placement's plan corner in steps.
fn placed_at(placement: &Placement) -> Option<[i64; 2]> {
    Some([
        Length::checked_from_mm(placement.x)?.steps(),
        Length::checked_from_mm(placement.y)?.steps(),
    ])
}

/// `point` of an element's frame in the model's plan.
fn in_model(point: [i64; 2], at: [i64; 2]) -> Option<[Length; 2]> {
    let ([x, y], [ax, ay]) = (point, at);
    Some([
        Length::from_steps(x.checked_add(ax)?),
        Length::from_steps(y.checked_add(ay)?),
    ])
}

/// The recipe without a `joins` argument: a stored one is never read.
fn without_joins(recipe: &Recipe) -> Recipe {
    let mut out = recipe.clone();
    out.args.remove(JOINS);
    out
}

/// A filled layered wall as the join rule reads it, in the model's plan, known by its ID and
/// placement: `None` for one that does not read as a wall.
fn plan_wall_at(
    id: String,
    placement: &Placement,
    recipe: &Recipe,
    elevation: Option<Length>,
) -> Option<PlanWall> {
    if !wall_plan::is_layered(recipe) {
        return None;
    }
    let wall = Layered::of(recipe).ok()?;
    let at = placed_at(placement)?;
    let mut layers = Vec::with_capacity(wall.layers.len());
    for (k, strip) in wall.layers.iter().enumerate() {
        let function: Function =
            serde_json::from_value(Json::String(strip.function.clone())).ok()?;
        layers.push(PlanLayer {
            function,
            priority: strip.priority.or(function.priority()),
            material: strip.material.clone(),
            exterior: Length::from_steps(strip.exterior),
            interior: Length::from_steps(strip.interior),
            wraps: wall
                .wrap
                .as_ref()
                .and_then(|w| w.layers.get(k).copied())
                .unwrap_or(false),
        });
    }
    let base = elevation
        .unwrap_or(Length::from_mm(0))
        .checked_add(Length::checked_from_mm(placement.z)?)?;
    // A wall that wraps nothing has no core to read: every layer stands in for it, and nothing
    // turns.
    let (core, wrap_ends, wrap_off) = match &wall.wrap {
        Some(wrap) => ([wrap.core.0, wrap.core.1], wrap.ends, wrap.off),
        None => ([0, layers.len()], AtEnds::None, [false; 2]),
    };
    let mut plan = PlanWall::new(
        id,
        (
            in_model(wall.plan.start(), at)?,
            in_model(wall.plan.end(), at)?,
        ),
        (base, base.checked_add(Length::from_steps(wall.height))?),
        layers,
        core,
    );
    plan.wrap_ends = wrap_ends;
    plan.wrap_off = wrap_off;
    // A slanted wall turns about its level (job 28.32): its joints are made where its faces
    // stand at its base and at its top (`joins_of`).
    plan.slant = wall.slant;
    plan.about = elevation.unwrap_or(Length::from_mm(0));
    // A wall whose own choices do not read is joined as if it had none.
    plan.joining = Joining::from_json(recipe.args.get(JOINING)).unwrap_or_default();
    // Its regions where its type's layers change up its height (job 28.35), each at its own bottom
    // and top in the model, so its joints are made band by band (piece A261, `with_bands`).
    let height = Length::from_steps(wall.height);
    for (slot, region) in wall.regions.iter().enumerate() {
        let strip = &region.strip;
        let function: Function =
            serde_json::from_value(Json::String(strip.function.clone())).ok()?;
        let [low, high] = region.up.map(|rise| rise.at(height));
        plan.regions.push(PlanRegion {
            layer: PlanLayer {
                function,
                priority: strip.priority.or(function.priority()),
                material: strip.material.clone(),
                exterior: Length::from_steps(strip.exterior),
                interior: Length::from_steps(strip.interior),
                wraps: false,
            },
            slot,
            low: base.checked_add(low?)?,
            high: base.checked_add(high?)?,
        });
    }
    Some(plan)
}

/// A filled wall, straight or curved, as the joins read it: `None` for one that does not read.
fn of_wall(
    id: String,
    placement: &Placement,
    recipe: &Recipe,
    elevation: Option<Length>,
) -> Option<Of> {
    if crate::arc::is_arc(recipe) {
        let base = elevation
            .unwrap_or(Length::from_mm(0))
            .checked_add(Length::checked_from_mm(placement.z)?)?;
        return Curved::of(id, placed_at(placement)?, recipe, base)
            .map(|c| Of::Curved(Box::new(c)));
    }
    plan_wall_at(id, placement, recipe, elevation).map(|plan| Of::Straight(Box::new(plan)))
}

/// A neighbour's recipe filled as it is built, without its joints, and where its base stands: the
/// wall, straight or curved, as the joins read it.
async fn neighbour<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    at: At,
) -> Result<Option<Of>, StoreError> {
    let Ok(recipe) = parameters::recipe_at(reader, project, document, element, at).await? else {
        return Ok(None);
    };
    let Ok(placed) = levels::placed(reader, project, document, element, at).await? else {
        return Ok(None);
    };
    let Ok(recipe) = levels::filled(&without_joins(&recipe), &placed) else {
        return Ok(None);
    };
    Ok(of_wall(
        element.id.to_string(),
        &element.placement,
        &recipe,
        placed.elevation,
    ))
}

/// How the layered walls `a` and `b` of a document meet, as it is `at` that state: construct-walls'
/// [`meeting`](construct_walls::meeting) of their lines in the model's plan, each filled as it is
/// built; `None` when either does not read as a layered wall, they stand on different levels, or
/// they do not meet. What a command checks a joint's choice against.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn meeting_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    (a, b): (&Element, &Element),
    at: At,
) -> Result<Option<Meeting>, StoreError> {
    if base_level(a) != base_level(b) {
        return Ok(None);
    }
    let (Some(one), Some(two)) = (
        neighbour(reader, project, document, a, at).await?,
        neighbour(reader, project, document, b, at).await?,
    ) else {
        return Ok(None);
    };
    // Two straight walls by their lines; a curved one by its stub at the end that meets.
    Ok(arc_joins::meeting_of(&one, &two))
}

/// The neighbours a pass has filled (`neighbour`), each kept with the rows it read
/// ([`crate::read_memo`]): a wall near many that are built in one pass is filled once.
pub type Fills = Memo<Option<Of>>;

/// [`neighbour`], or what `fills` kept of it while every row it read reads the same.
async fn neighbour_kept<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    at: At,
    fills: &mut Fills,
    written: Option<&Written>,
) -> Result<Option<Of>, StoreError> {
    if let Some(kept) = fills.kept(reader, element, written).await? {
        return Ok(kept);
    }
    let mut recording = Recording::new(reader);
    let made = neighbour(&mut recording, project, document, element, at).await?;
    let noted = recording.noted();
    fills.keep(element, noted, made.clone(), written);
    Ok(made)
}

/// A length in its stored spelling.
fn stored(length: Length) -> Json {
    Json::String(Value::Length(length).stored())
}

/// A polygon of the model's plan in the element's frame, each corner as two stored lengths.
fn framed(polygon: &[[Length; 2]], at: [i64; 2]) -> Option<Json> {
    let [ax, ay] = at;
    let mut out = Vec::with_capacity(polygon.len());
    for [x, y] in polygon {
        out.push(json!([
            stored(Length::from_steps(x.steps().checked_sub(ax)?)),
            stored(Length::from_steps(y.steps().checked_sub(ay)?))
        ]));
    }
    Some(Json::Array(out))
}

/// Each layer's pieces and the whole outline the rule gave, in the element's frame:
/// `{"layers":[[<piece>...]...],"outline":<polygon>}`.
fn pieces_arg(joined: &Joined, at: [i64; 2]) -> Option<Json> {
    let mut layers = Vec::with_capacity(joined.layers.len());
    for pieces in &joined.layers {
        let pieces = pieces
            .iter()
            .map(|p| framed(p, at))
            .collect::<Option<Vec<_>>>()?;
        layers.push(Json::Array(pieces));
    }
    Some(json!({ "layers": layers, "outline": framed(&joined.outline, at)? }))
}

/// Which wall runs through each joint of wall `at` of `walls` (as construct-walls' `solids` gives
/// them), by the other wall's ID: `{"<other>":"<through>"}`, a mitre left out.
fn through_arg(walls: &[PlanWall], at: usize) -> serde_json::Map<String, Json> {
    let mut out = serde_json::Map::new();
    for (other, wall) in walls.iter().enumerate() {
        if other != at
            && let Some(id) = through(walls, at, other)
        {
            out.insert(wall.id.clone(), Json::String(id));
        }
    }
    out
}

/// Every stroke of a wall's plan lines, its layers' pieces' and its outline's.
fn every_stroke((layers, outline): &(LayerLines, Vec<Stroke>)) -> Vec<Stroke> {
    let mut out: Vec<Stroke> = layers.iter().flatten().flatten().copied().collect();
    out.extend(outline.iter().copied());
    out
}

/// The strokes wall `at` of `walls` adds in a view that does not clean its joint with another
/// wall (job 28.36, piece A215, construct-walls' [`Joining::drawn_uncleaned`]), by that wall's ID:
/// its plan lines (construct-walls' `plan_lines`, each wall's plan joints in `joined`) worked out
/// with that wall left out of what its edges are cleaned against, less the lines it strokes
/// cleaned, so its edges along the other run on across it (the other program's joint line, read
/// in its 2027 on 13 Dec 2026). Only joints some view draws not cleaned are listed. The joints
/// themselves are as made.
fn uncleaned(walls: &[PlanWall], joined: &[Joined], at: usize) -> BTreeMap<String, Vec<Stroke>> {
    let mut out = BTreeMap::new();
    let Some(me) = walls.get(at) else {
        return out;
    };
    let clean = plan_lines(walls, joined, at)
        .map(|lines| every_stroke(&lines))
        .unwrap_or_default();
    for (k, other) in walls.iter().enumerate() {
        if k == at || !Joining::drawn_uncleaned((&me.id, &me.joining), (&other.id, &other.joining))
        {
            continue;
        }
        let (kept, plans): (Vec<PlanWall>, Vec<Joined>) = walls
            .iter()
            .zip(joined)
            .enumerate()
            .filter(|&(n, _)| n != k)
            .map(|(_, (w, j))| (w.clone(), j.clone()))
            .unzip();
        let Some(mine) = kept.iter().position(|w| w.id == me.id) else {
            continue;
        };
        let more: Vec<Stroke> = plan_lines(&kept, &plans, mine)
            .map(|lines| every_stroke(&lines))
            .unwrap_or_default()
            .into_iter()
            .filter(|stroke| !clean.contains(stroke))
            .collect();
        if !more.is_empty() {
            out.insert(other.id.clone(), more);
        }
    }
    out
}

/// `arg` (a [`joins_arg`] with joints) given the plan's `lines` (construct-walls' `plan_lines`)
/// under `lines`, in the element's frame: `{"layers":[[[<stroke>...]...]...],"outline":
/// [<stroke>...]}`, each stroke two points, and `uncleaned` ([`uncleaned`]'s strokes by the other
/// wall's ID, `{"<wall>":[<stroke>...]}`) when it lists any; `None` only past the grid.
fn with_lines(
    arg: &mut Option<Json>,
    lines: Option<(LayerLines, Vec<Stroke>)>,
    more: &BTreeMap<String, Vec<Stroke>>,
    at: [i64; 2],
) -> Option<()> {
    let (Some(Json::Object(out)), Some((layers, outline))) = (arg, lines) else {
        return Some(());
    };
    if !out.contains_key("layers") {
        return Some(());
    }
    let strokes = |list: &[Stroke]| -> Option<Json> {
        list.iter()
            .map(|s| framed(s, at))
            .collect::<Option<Vec<_>>>()
            .map(Json::Array)
    };
    let mut listed = Vec::with_capacity(layers.len());
    for pieces in &layers {
        let pieces = pieces
            .iter()
            .map(|p| strokes(p))
            .collect::<Option<Vec<_>>>()?;
        listed.push(Json::Array(pieces));
    }
    let mut lines = json!({ "layers": listed, "outline": strokes(&outline)? });
    if !more.is_empty()
        && let Json::Object(lines) = &mut lines
    {
        let mut by_wall = serde_json::Map::new();
        for (other, list) in more {
            by_wall.insert(other.clone(), strokes(list)?);
        }
        lines.insert(wall_plan::UNCLEANED.to_owned(), Json::Object(by_wall));
    }
    out.insert(wall_plan::LINES.to_owned(), lines);
    Some(())
}

/// `arg` (a [`joins_arg`] with joints) given [`through_arg`]'s map under `through`, when it holds
/// anything.
fn with_through(arg: &mut Option<Json>, runs: serde_json::Map<String, Json>) {
    if let Some(Json::Object(out)) = arg
        && out.contains_key("layers")
        && !runs.is_empty()
    {
        out.insert("through".to_owned(), Json::Object(runs));
    }
}

/// `arg` (a [`joins_arg`]) given its solids' joints, `base` and among slanted walls `top`, under
/// [`wall_plan::SOLID_JOINS`], when it has joints at all; `None` only past the grid.
fn with_solid(
    arg: &mut Option<Json>,
    base: &Joined,
    top: Option<&Joined>,
    at: [i64; 2],
) -> Option<()> {
    let Some(Json::Object(out)) = arg else {
        return Some(());
    };
    if !out.contains_key("layers") || base.layers.is_empty() {
        return Some(());
    }
    let mut solid = pieces_arg(base, at)?;
    if let (Some(top), Json::Object(inner)) = (top.filter(|t| !t.layers.is_empty()), &mut solid) {
        inner.insert(wall_plan::TOP_JOINS.to_owned(), pieces_arg(top, at)?);
    }
    out.insert(wall_plan::SOLID_JOINS.to_owned(), solid);
    Some(())
}

/// `arg` (a [`joins_arg`] with joints) given wall `at` of `list`'s joints band by band under
/// [`wall_plan::BANDS`], where a wall of `list` has regions (job 28.35, piece A261; construct-walls'
/// [`construct_walls::joins::bands`]): between each two of its [`band_edges`], every wall read as
/// it stands there and joined by the rule, as the whole wall is (its plan's joints, its solids'
/// under `solid`, its plan's lines under `lines`), with the band's bottom and top above its base
/// (`from`, `to`) and what each of its layers there is (`slots`: a region's index, or a layer's
/// for a wall without regions): `[{"from":<length>,"to":<length>,"slots":[k...],"layers":...,
/// "outline":...,"solid":...,"lines":...}...]`. `None` only past the grid.
fn with_bands(
    arg: &mut Option<Json>,
    list: &[PlanWall],
    at: usize,
    origin: [i64; 2],
) -> Option<()> {
    let Some(Json::Object(out)) = arg else {
        return Some(());
    };
    if !out.contains_key("layers") || list.iter().all(|w| w.regions.is_empty()) {
        return Some(());
    }
    let me = list.get(at)?;
    let edges = band_edges(list, me);
    let mut bands = Vec::with_capacity(edges.len());
    for pair in edges.windows(2) {
        let &[low, high] = pair else {
            return None;
        };
        // A height inside the band: what stands there stands over the whole band.
        let half = high.steps().checked_sub(low.steps())?.checked_div(2)?;
        let mid = Length::from_steps(low.steps().checked_add(half)?);
        let (walls, slots): (Vec<PlanWall>, Vec<Vec<usize>>) =
            list.iter().map(|w| w.at_height(mid)).unzip();
        let plans: Vec<Joined> = (0..walls.len()).map(|k| join(&walls, k)).collect();
        let mut band = joins_arg(plans.get(at)?, origin);
        with_solid(&mut band, &join(&solids(&walls), at), None, origin)?;
        with_lines(
            &mut band,
            plan_lines(&walls, &plans, at),
            &uncleaned(&walls, &plans, at),
            origin,
        )?;
        let Some(Json::Object(mut band)) = band else {
            return None;
        };
        band.remove("with");
        band.remove("unjoined");
        band.insert(
            "from".to_owned(),
            stored(Length::from_steps(
                low.steps().checked_sub(me.base.steps())?,
            )),
        );
        band.insert(
            "to".to_owned(),
            stored(Length::from_steps(
                high.steps().checked_sub(me.base.steps())?,
            )),
        );
        band.insert("slots".to_owned(), json!(slots.get(at)?));
        bands.push(Json::Object(band));
    }
    out.insert(wall_plan::BANDS.to_owned(), Json::Array(bands));
    Some(())
}

/// The `joins` argument for what the rule gave, in the element's frame; `None` when nothing
/// meets the wall.
fn joins_arg(joined: &Joined, at: [i64; 2]) -> Option<Json> {
    let mut out = serde_json::Map::new();
    if !joined.layers.is_empty() {
        if let Json::Object(pieces) = pieces_arg(joined, at)? {
            out.extend(pieces);
        }
        out.insert("with".to_owned(), json!(joined.with));
    }
    if !joined.unjoined.is_empty() {
        out.insert("unjoined".to_owned(), json!(joined.unjoined));
    }
    (!out.is_empty()).then_some(Json::Object(out))
}

/// `recipe`, the filled recipe of `element` (its layers and its height filled, `elevation` its
/// base's height), with its `joins` argument filled from the walls it meets as the document is
/// `at` that state; and the IDs of every wall read for it. A recipe that is not a layered wall's,
/// or does not read as one, is returned as it is, without `joins`. It reads the document's walls
/// first ([`WallIndex::read`]); a reader that fills many walls keeps one and calls
/// [`fill_among`].
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn fill<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    recipe: &Recipe,
    elevation: Option<Length>,
    at: At,
) -> Result<(Recipe, BTreeSet<String>), StoreError> {
    let plain = without_joins(recipe);
    if of_wall(
        element.id.to_string(),
        &element.placement,
        &plain,
        elevation,
    )
    .is_none()
        || lines_in_model(element).is_empty()
    {
        return Ok((without_joins(recipe), BTreeSet::new()));
    }
    let walls = WallIndex::read(reader, project, document, at).await?;
    let mut fills = Fills::default();
    fill_among(
        reader, project, document, element, recipe, elevation, at, &walls, &mut fills, None,
    )
    .await
}

/// [`fill`] with the document's walls as `at` that state already read, in `walls`: the walls it
/// meets are found through it, and nothing else of the document is read but each of those walls'
/// type, parameters and levels, each neighbour filled once while what it read stands (`fills`;
/// `written`, the rows a pass of the regenerator wrote, when this is one).
///
/// # Errors
/// A [`StoreError`] when the store fails.
#[allow(
    clippy::too_many_arguments,
    reason = "fill's arguments and the walls it reads them among"
)]
pub async fn fill_among<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    recipe: &Recipe,
    elevation: Option<Length>,
    at: At,
    walls: &WallIndex,
    fills: &mut Fills,
    written: Option<&Written>,
) -> Result<(Recipe, BTreeSet<String>), StoreError> {
    let mut recipe = without_joins(recipe);
    let (Some(me), Some(origin)) = (
        of_wall(
            element.id.to_string(),
            &element.placement,
            &recipe,
            elevation,
        ),
        placed_at(&element.placement),
    ) else {
        return Ok((recipe, BTreeSet::new()));
    };
    if lines_in_model(element).is_empty() {
        return Ok((recipe, BTreeSet::new()));
    }
    let near = walls.within_two(element);
    let mut met: BTreeMap<String, Of> = BTreeMap::new();
    for id in &near {
        if let Some(record) = walls.get(id)
            && let Some(wall) =
                neighbour_kept(reader, project, document, record, at, fills, written).await?
        {
            met.insert(id.to_string(), wall);
        }
    }
    let mut walls = met;
    let read: BTreeSet<String> = near.iter().map(ToString::to_string).collect();
    walls.insert(element.id.to_string(), me.clone());
    let walls: Vec<Of> = walls.into_values().collect();
    if let Some(arg) = joins_of(&walls, &me, origin) {
        recipe.args.insert(JOINS.to_owned(), arg);
    }
    Ok((recipe, read))
}

/// The `joins` argument of wall `me` among the walls near it `walls` (`me` among them, in the
/// order of their IDs), in its frame at `origin`: a straight wall's from the rule, a curved
/// wall's from its stubs ([`arc_joins::curved_joins`]); `None` when nothing meets it.
fn joins_of(walls: &[Of], me: &Of, origin: [i64; 2]) -> Option<Json> {
    match me {
        Of::Straight(plan) => {
            let mut list = arc_joins::rule_walls(walls, [plan.start, plan.end], None);
            list.sort_by(|a, b| a.id.cmp(&b.id));
            let at = list.iter().position(|w| w.id == plan.id)?;
            // Its solids' joints too (piece A259): plain butts, under `solid`, and which wall runs
            // through each, under `through`.
            let solid = |walls: &[PlanWall]| join(&solids(walls), at);
            let runs = through_arg(&solids(&list), at);
            if list.iter().all(|w| w.slant == 0) {
                // The plan's lines too, under `lines`: every wall's joints, then this one's edges
                // less what lies on another's of its kind (piece A259).
                let plans: Vec<Joined> = (0..list.len()).map(|k| join(&list, k)).collect();
                let mut arg = joins_arg(plans.get(at)?, origin);
                with_solid(&mut arg, &solid(&list), None, origin)?;
                with_through(&mut arg, runs);
                with_lines(
                    &mut arg,
                    plan_lines(&list, &plans, at),
                    &uncleaned(&list, &plans, at),
                    origin,
                )?;
                // Band by band where a wall of the joint has regions (piece A261); not with a
                // curved wall, whose joints are its stubs' at every height: a wall with regions
                // joined so is refused by name (construct-regen's `wall_regions::holds`).
                if walls.iter().all(|w| matches!(w, Of::Straight(_))) {
                    with_bands(&mut arg, &list, at, origin)?;
                }
                return arg;
            }
            // Among slanted walls (job 28.32, piece A254): its joints where the walls' faces stand
            // at its base, and at its top under `top`, its solids' the same way.
            let (low, high) = (sections(&list, plan.base)?, sections(&list, plan.top)?);
            let (base, top) = (join(&low, at), join(&high, at));
            let mut arg = joins_arg(&base, origin);
            if !top.layers.is_empty()
                && let Some(Json::Object(out)) = &mut arg
            {
                out.insert(wall_plan::TOP_JOINS.to_owned(), pieces_arg(&top, origin)?);
            }
            with_solid(&mut arg, &solid(&low), Some(&solid(&high)), origin)?;
            with_through(&mut arg, runs);
            arg
        }
        Of::Curved(c) => {
            let (joints, with, unjoined) = arc_joins::curved_joins(walls, c);
            let joined = Joined {
                layers: joints
                    .as_ref()
                    .map(|j| {
                        j.layers
                            .iter()
                            .map(|pieces| pieces.iter().map(|p| lengths(p, c.at)).collect())
                            .collect()
                    })
                    .unwrap_or_default(),
                outline: joints
                    .as_ref()
                    .map(|j| lengths(&j.outline, c.at))
                    .unwrap_or_default(),
                with,
                unjoined,
            };
            joins_arg(&joined, origin)
        }
    }
}

/// A polygon of a wall's frame placed at `at`, in the model's plan.
fn lengths(ring: &[[i64; 2]], at: [i64; 2]) -> Vec<[Length; 2]> {
    ring.iter()
        .map(|p| {
            [
                Length::from_steps(p[0].saturating_add(at[0])),
                Length::from_steps(p[1].saturating_add(at[1])),
            ]
        })
        .collect()
}

/// The recipe `element` is built from, as the document is `at` that state, every argument that
/// reads a record filled ([`levels::recipe_at`]) and its joints with the walls it meets
/// ([`fill`]): what a page builds a layered wall from.
///
/// # Errors
/// A [`StoreError`] when the store fails. The inner error is the build failure, as
/// [`levels::recipe_at`] gives it.
pub async fn recipe_at<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    at: At,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    let recipe = match levels::recipe_at(reader, project, document, element, at).await? {
        Ok(recipe) => recipe,
        Err(e) => return Ok(Err(e)),
    };
    if construct_curtain::is_curtain(&recipe) {
        return cornered(reader, project, document, element, recipe, at).await;
    }
    if !crate::arc::is_wall(&recipe) {
        return Ok(Ok(recipe));
    }
    let elevation = match levels::placed(reader, project, document, element, at).await? {
        Ok(placed) => placed.elevation,
        Err(e) => return Ok(Err(e)),
    };
    let (recipe, _) = fill(reader, project, document, element, &recipe, elevation, at).await?;
    if !wall_plan::is_layered(&recipe) {
        return Ok(Ok(recipe));
    }
    let (recipe, _) =
        crate::attach::fill(reader, (project, document), element, recipe, elevation, at).await?;
    Ok(recipe)
}

/// The curtain wall `element`'s filled `recipe` with its corners among the curtain walls of its
/// base level as the document is `at` that state ([`crate::curtain_corners`]).
async fn cornered<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    recipe: Recipe,
    at: At,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    let placed = match levels::placed(reader, project, document, element, at).await? {
        Ok(placed) => placed,
        Err(e) => return Ok(Err(e)),
    };
    let curtains = crate::rooms::of_kind(
        reader,
        project,
        document,
        construct_curtain::CURTAIN_KIND,
        at,
    )
    .await?;
    let level: Vec<Element> = curtains
        .into_iter()
        .filter(|record| crate::rooms::level_of(record) == placed.level)
        .collect();
    let reading = crate::curtain_corners::Reading {
        project,
        document,
        at,
    };
    let (recipe, _) =
        crate::curtain_corners::fill(reader, reading, element, recipe, placed.elevation, &level)
            .await?;
    Ok(Ok(recipe))
}

/// [`recipe_at`] with the document's walls as `at` that state already read, in `walls`, and the
/// neighbours filled among them kept in `fills`: what a reader that fills many walls of one state
/// calls. A curtain wall's corners are read as [`recipe_at`] reads them.
///
/// # Errors
/// As [`recipe_at`].
pub async fn recipe_among<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    at: At,
    walls: &WallIndex,
    fills: &mut Fills,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    let recipe = match levels::recipe_at(reader, project, document, element, at).await? {
        Ok(recipe) => recipe,
        Err(e) => return Ok(Err(e)),
    };
    if construct_curtain::is_curtain(&recipe) {
        return cornered(reader, project, document, element, recipe, at).await;
    }
    if !crate::arc::is_wall(&recipe) {
        return Ok(Ok(recipe));
    }
    let elevation = match levels::placed(reader, project, document, element, at).await? {
        Ok(placed) => placed.elevation,
        Err(e) => return Ok(Err(e)),
    };
    let (recipe, _) = fill_among(
        reader, project, document, element, &recipe, elevation, at, walls, fills, None,
    )
    .await?;
    Ok(Ok(recipe))
}

/// Each of `walls`, an ID and a filled layered wall's recipe placed at the model's origin with its
/// base at zero, all on one level, with its `joins` filled among the others as [`fill`] fills it
/// from a store: for tests and tools that hold their walls in hand. A recipe that does not read
/// as a layered wall is returned as it is.
#[must_use]
pub fn among(walls: &[(&str, &Recipe)]) -> Vec<Recipe> {
    let origin = Placement { x: 0, y: 0, z: 0 };
    let level: Vec<OnLevel<'_>> = walls
        .iter()
        .map(|&(id, recipe)| OnLevel {
            id,
            placement: &origin,
            recipe,
            elevation: None,
        })
        .collect();
    on_level(&level)
}

/// A wall of one level as [`on_level`] takes it.
#[derive(Clone, Copy, Debug)]
pub struct OnLevel<'a> {
    /// Its element's ID.
    pub id: &'a str,
    /// Where its frame sits in the model.
    pub placement: &'a Placement,
    /// Its filled recipe (its layers and its height filled), as the regenerator hands [`fill`] it.
    pub recipe: &'a Recipe,
    /// The height of its base, from its level.
    pub elevation: Option<Length>,
}

/// Each of `walls`, the walls of one level, with its `joins` filled among the others: the recipe
/// [`fill`] gives each from a store. Like [`fill`], it hands the join rule the walls within two
/// meetings of each wall (construct-walls' [`join`] reads no other), in the order of their IDs,
/// found through a [`Grid`] of their lines, so a level of many walls costs each wall its
/// neighbours and not the whole level. What a reader of a whole level takes (a room reads every
/// wall of its level), so it reads each wall once and not once for each wall it meets. A recipe
/// that does not read as a layered wall is returned as it is, without `joins`.
#[must_use]
pub fn on_level(walls: &[OnLevel<'_>]) -> Vec<Recipe> {
    let mut plans: BTreeMap<String, Of> = BTreeMap::new();
    let mut grid: Grid<String> = Grid::default();
    // Each wall's lines by the keys they are listed under: a straight wall's by its ID, a curved
    // wall's at each end by its ID and the end.
    let mut keyed: BTreeMap<String, Vec<(String, Line)>> = BTreeMap::new();
    for wall in walls {
        let recipe = without_joins(wall.recipe);
        let Some(plan) = of_wall(wall.id.to_owned(), wall.placement, &recipe, wall.elevation)
        else {
            continue;
        };
        let lines: Vec<(String, Line)> = match &plan {
            Of::Straight(p) => vec![(wall.id.to_owned(), [p.start, p.end])],
            Of::Curved(c) => c
                .end_lines()
                .into_iter()
                .enumerate()
                .map(|(k, (_, line))| (end_key(wall.id, k), line))
                .collect(),
        };
        for (key, line) in &lines {
            grid.insert(key.clone(), None, Some(*line));
        }
        keyed.insert(wall.id.to_owned(), lines);
        plans.insert(wall.id.to_owned(), plan);
    }
    walls
        .iter()
        .map(|wall| {
            let mut out = without_joins(wall.recipe);
            let (Some(me), Some(lines)) = (plans.get(wall.id), keyed.get(wall.id)) else {
                return out;
            };
            let mut near: BTreeSet<String> = lines
                .iter()
                .flat_map(|(key, line)| grid.within_two(None, *line, key))
                .map(|key| key_id(&key).to_owned())
                .collect();
            near.insert(wall.id.to_owned());
            let given: Vec<Of> = near
                .iter()
                .filter_map(|id| plans.get(id).cloned())
                .collect();
            if let Some(origin) = placed_at(wall.placement)
                && let Some(arg) = joins_of(&given, me, origin)
            {
                out.args.insert(JOINS.to_owned(), arg);
            }
            out
        })
        .collect()
}
