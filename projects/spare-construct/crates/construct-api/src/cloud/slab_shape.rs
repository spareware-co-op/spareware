//! The commands that shape-edit a slab's top face, once for every kind of slab that has one: a
//! floor's (job 14.15, CON-A4-F4), and a ceiling's and a flat roof's (piece A121). Points with
//! heights, split lines, a wall or a beam picked as a support, and a reset, through the same edit
//! log, access check and claims as the other commands of the slab ([`super::floors`]). Each is one
//! entry, so one undo takes back all it wrote ([`crate::cloud::undo`]). The rules are
//! construct-slabs' ([`construct_slabs::top`]): a refusal is its words after the slab's name, and
//! changes nothing.
//!
//! A kind of slab is a [`Slab`]: what it is called, how its record is read as a construct-slabs
//! [`Shape`], how its record takes new edits, and how a changed record is written. A kind's
//! module (`floors/shape.rs`, `ceilings/shape.rs`, `roofs/shape.rs`) holds that and its seven
//! command names, and registers its own tool; nothing here names a kind.
//!
//! | Command (`<kind>` is `floor`, `ceiling` or `roof`) | Arguments | What it writes |
//! | --- | --- | --- |
//! | `<kind>.shape.point` | `element`, `at` (`[x, y]` typed), `height` (typed, from the slab's top; left out: the top's height there now), `point` (its ID; left out: `p<n>`, the first free) | The slab: a point on its top, or the point of that ID moved and set |
//! | `<kind>.shape.height` | `element`, `point` or `split`, `height` (typed) | The slab: that point's height, or both ends of that split line |
//! | `<kind>.shape.split` | `element`, `from` and `to` (each `[x, y]` typed), `split` (its ID; left out: `s<n>`) | The slab: a split line between the points at those places, each end a new point at the top's height there when no point is there yet |
//! | `<kind>.shape.edge` | `element`, `edge` (the ID of an edge of the slab's outline or of a hole), `height` (typed) | The slab: the edge raised or lowered, every point on it (a new one at each end where there is none) set to that height |
//! | `<kind>.shape.support` | `element`, `wall` (a wall's or a beam's ID) | The slab: a split line along the wall's location line (or the beam's line in plan) where it crosses the slab, its ends at the top's height there, so the top folds over it |
//! | `<kind>.shape.remove` | `element`, `point` or `split` | The slab: that point, with every split line ending at it, or that split line, taken away |
//! | `<kind>.shape.reset` | `element` | The slab: every point and split line taken away, its top plain again |
//!
//! A point on an edge of the slab divides the edge there, so splitting an edge is a point put on
//! it; a point on a corner sets that corner's height; a split line between two points on the
//! slab's edges, or inside it, folds the top along it. A new point's height, left out, is the top
//! face's height there now, to the nearest grid step, a half away from zero (the one rounding), so
//! a point or a split line added changes nothing until a height is set. A slab that cannot be
//! shape-edited (a floor that slopes by an arrow or has slab edges, a roof with a pitch) is
//! refused by name: one or the other. A support is a layered wall or a beam (job 18.1): a beam's
//! line is where its ends stand in plan now, its grid ends where their grid lines cross.

use super::floors::{Answer, Run, length, need};
use construct_levels::Length;
use construct_model::element::Element;
use construct_regen::wall_plan::line_of;
use construct_slabs::{Edits, Point, Shape, SplitLine, TopPoint};
use kit_core::Id;
use kit_store::{StoreError, Txn};
use serde::Deserialize;

/// A kind of slab whose top face is shape-edited.
pub(super) trait Slab {
    /// What the slab is called: `floor`, `ceiling` or `roof`. Its commands are
    /// `<NAME>.shape.<verb>`, and its refusals say it.
    const NAME: &'static str;

    /// `found`, if it is of this kind; the refusal, after its name, if not.
    fn of_kind(found: Element) -> Result<Element, String>;

    /// The slab record's whole shape: its outline and its edits, if it has any.
    fn shape(record: &Element) -> Result<Shape, String>;

    /// The record with its top shape-edited by `edits`, or reset with `None`, in the slab's
    /// words when its rules refuse them.
    fn with_top(record: Element, edits: Option<Edits>) -> Result<Element, String>;

    /// Writes the changed record if the builders take it, claimed by this person, as the whole
    /// result of the command.
    fn put<T: Txn>(run: &mut Run<'_, T>, record: Element) -> impl Future<Output = Answer> + Send;
}

/// The arguments of every command here; each uses some of them.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Args {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    /// A point's ID.
    point: Option<String>,
    /// A split line's ID.
    split: Option<String>,
    /// A place in plan, typed.
    at: Option<[String; 2]>,
    /// A height from the slab's top, typed.
    height: Option<String>,
    /// A split line's ends, typed.
    from: Option<[String; 2]>,
    to: Option<[String; 2]>,
    /// A wall or a beam picked as a support: its ID.
    #[serde(default, with = "kit_ops::id::option")]
    wall: Option<Id>,
    /// An edge of the slab's outline or of a hole: its ID.
    edge: Option<String>,
}

/// Runs one of the kind's shape commands.
pub(super) async fn apply<T: Txn, K: Slab>(run: &mut Run<'_, T>) -> Answer {
    let args: Args = match serde_json::from_value(run.edit.args.clone()) {
        Ok(args) => args,
        Err(e) => return Ok(Err(format!("That edit isn't valid: {e}"))),
    };
    let id = match need(args.element.clone(), "an element") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some((_, found)) = run.current(&id).await? else {
        return Ok(Err("That element no longer exists.".to_owned()));
    };
    let before = match K::of_kind(found) {
        Ok(before) => before,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let name = before.name.clone();
    let cmd = run.edit.cmd.clone();
    let verb = cmd
        .strip_prefix(K::NAME)
        .and_then(|rest| rest.strip_prefix(".shape."))
        .unwrap_or_default();
    let changed = match verb {
        "reset" => Ok(None),
        "support" => match support::<T, K>(run, &before, &args).await? {
            Ok(edits) => Ok(Some(edits)),
            Err(refusal) => Err(refusal),
        },
        _ => edit::<K>(&before, verb, &args).map(Some),
    };
    let edits = match changed {
        Ok(edits) => edits,
        Err(refusal) => return Ok(Err(format!("{name}'s shape: {refusal}"))),
    };
    match K::with_top(before, edits) {
        Ok(record) => K::put(run, record).await,
        Err(refusal) => Ok(Err(format!("{name}'s shape: {refusal}"))),
    }
}

/// An ID from what a person sent.
fn id_of(text: &str) -> Result<Id, String> {
    Id::parse(text).map_err(|_| format!("{text:?} is not an ID."))
}

/// A place in plan from typed text, in grid steps.
fn place(at: &[String; 2]) -> Result<Point, String> {
    Ok(Point {
        x: length(&at[0])?.steps(),
        y: length(&at[1])?.steps(),
    })
}

/// A slab's edits as its shape holds them: none on a plain slab.
fn edits_of(shape: &Shape) -> (Vec<TopPoint>, Vec<SplitLine>) {
    shape.edits().map_or_else(
        || (Vec::new(), Vec::new()),
        |e| (e.points().to_vec(), e.splits().to_vec()),
    )
}

/// The first free ID `<tag><n>` among the points' and split lines' IDs.
fn free_id(tag: &str, points: &[TopPoint], splits: &[SplitLine]) -> Result<Id, String> {
    let taken = |id: &Id| points.iter().any(|p| p.id == *id) || splits.iter().any(|s| s.id == *id);
    // One more try than there are IDs taken always finds a free one.
    for n in 0..=points.len().saturating_add(splits.len()) {
        let id = id_of(&format!("{tag}{n}"))?;
        if !taken(&id) {
            return Ok(id);
        }
    }
    Err("No free ID is left.".to_owned())
}

/// The top face's height at `p` now, to the nearest grid step (a half away from zero); 0 on a
/// plain slab or off it.
fn height_now(shape: &Shape, p: Point) -> Length {
    let exact = shape.top().and_then(|t| t.height_at(p));
    let steps = exact.map_or(0, |(num, den)| {
        // den is above zero; the nearest whole number, a half away from zero.
        let twice = num.saturating_mul(2);
        let rounded = if num >= 0 {
            twice.saturating_add(den)
        } else {
            twice.saturating_sub(den)
        };
        let whole = rounded.checked_div(den.saturating_mul(2)).unwrap_or(0);
        i64::try_from(whole).unwrap_or(0)
    });
    Length::from_steps(steps)
}

/// The point at `p`, or a new one there at the top's height now, named `p<n>`.
fn end_at(
    shape: &Shape,
    p: Point,
    points: &mut Vec<TopPoint>,
    splits: &[SplitLine],
) -> Result<Id, String> {
    if let Some(found) = points.iter().find(|q| q.at == p) {
        return Ok(found.id.clone());
    }
    let id = free_id("p", points, splits)?;
    points.push(TopPoint {
        id: id.clone(),
        at: p,
        height: height_now(shape, p),
    });
    Ok(id)
}

/// The two ends in plan of the edge of the outline or of a hole whose ID is `edge`: the corner it
/// starts at and the next one round its loop.
fn edge_ends(shape: &Shape, edge: &Id) -> Result<(Point, Point), String> {
    for ring in shape.boundary().profile() {
        for (at, (id, from)) in ring.iter().enumerate() {
            if id == edge {
                let to = ring
                    .get(at.saturating_add(1))
                    .or_else(|| ring.first())
                    .map_or(*from, |(_, p)| *p);
                return Ok((*from, to));
            }
        }
    }
    Err(format!("there is no edge {edge}"))
}

/// Whether `p` is on the segment `a`-`b`, ends included: on its line and between its ends.
fn on_segment(a: Point, b: Point, p: Point) -> bool {
    let span = |from: Point, to: Point| {
        [
            i128::from(to.x).saturating_sub(i128::from(from.x)),
            i128::from(to.y).saturating_sub(i128::from(from.y)),
        ]
    };
    let ([ux, uy], [vx, vy]) = (span(a, b), span(a, p));
    let cross = ux.saturating_mul(vy).saturating_sub(uy.saturating_mul(vx));
    let along = ux.saturating_mul(vx).saturating_add(uy.saturating_mul(vy));
    let length = ux.saturating_mul(ux).saturating_add(uy.saturating_mul(uy));
    cross == 0 && (0..=length).contains(&along)
}

/// The edits a command other than a reset or a support makes of `record`'s: `verb` is the word
/// after `.shape.`.
fn edit<K: Slab>(record: &Element, verb: &str, args: &Args) -> Result<Edits, String> {
    let shape = K::shape(record)?;
    let (mut points, mut splits) = edits_of(&shape);
    match verb {
        "point" => {
            let at = place(need(args.at.as_ref(), "where the point is")?)?;
            let id = match &args.point {
                Some(text) => id_of(text)?,
                None => free_id("p", &points, &splits)?,
            };
            let height = match &args.height {
                Some(text) => length(text)?,
                None => height_now(&shape, at),
            };
            points.retain(|p| p.id != id);
            points.push(TopPoint { id, at, height });
        }
        "height" => {
            let height = length(need(args.height.as_deref(), "a height")?)?;
            let ends: Vec<Id> = match (&args.point, &args.split) {
                (Some(point), None) => vec![id_of(point)?],
                (None, Some(split)) => {
                    let id = id_of(split)?;
                    let line = splits
                        .iter()
                        .find(|s| s.id == id)
                        .ok_or_else(|| format!("there is no split line {id}"))?;
                    vec![line.from.clone(), line.to.clone()]
                }
                _ => return Err("This command needs a point or a split line.".to_owned()),
            };
            for end in ends {
                let point = points
                    .iter_mut()
                    .find(|p| p.id == end)
                    .ok_or_else(|| format!("there is no point {end}"))?;
                point.height = height;
            }
        }
        "split" => {
            let from = place(need(args.from.as_ref(), "where the line starts")?)?;
            let to = place(need(args.to.as_ref(), "where the line ends")?)?;
            let id = match &args.split {
                Some(text) => id_of(text)?,
                None => free_id("s", &points, &splits)?,
            };
            let a = end_at(&shape, from, &mut points, &splits)?;
            let b = end_at(&shape, to, &mut points, &splits)?;
            splits.retain(|s| s.id != id);
            splits.push(SplitLine { id, from: a, to: b });
        }
        "edge" => {
            let edge = id_of(need(args.edge.as_deref(), "an edge")?)?;
            let height = length(need(args.height.as_deref(), "a height")?)?;
            let (from, to) = edge_ends(&shape, &edge)?;
            // Every point already on the edge is set, so the whole edge stands at one height.
            for point in points.iter_mut().filter(|p| on_segment(from, to, p.at)) {
                point.height = height;
            }
            for end in [from, to] {
                if !points.iter().any(|p| p.at == end) {
                    let id = free_id("p", &points, &splits)?;
                    points.push(TopPoint {
                        id,
                        at: end,
                        height,
                    });
                }
            }
        }
        "remove" => match (&args.point, &args.split) {
            (Some(point), None) => {
                let id = id_of(point)?;
                if !points.iter().any(|p| p.id == id) {
                    return Err(format!("there is no point {id}"));
                }
                points.retain(|p| p.id != id);
                splits.retain(|s| s.from != id && s.to != id);
            }
            (None, Some(split)) => {
                let id = id_of(split)?;
                if !splits.iter().any(|s| s.id == id) {
                    return Err(format!("there is no split line {id}"));
                }
                splits.retain(|s| s.id != id);
            }
            _ => return Err("This command needs a point or a split line.".to_owned()),
        },
        other => return Err(format!("Unknown command {}.shape.{other}.", K::NAME)),
    }
    Edits::new(points, splits).map_err(|e| e.in_words(K::NAME))
}

/// Where the segment `a`-`b` crosses the line through `p` and `q`, as a parameter along `a`-`b`
/// `(num, den)`, `den` above zero; `None` when they are parallel.
fn crossing(a: Point, b: Point, p: Point, q: Point) -> Option<(i128, i128)> {
    let span = |from: Point, to: Point| {
        [
            i128::from(to.x).saturating_sub(i128::from(from.x)),
            i128::from(to.y).saturating_sub(i128::from(from.y)),
        ]
    };
    let cross = |first: [i128; 2], second: [i128; 2]| {
        first[0]
            .saturating_mul(second[1])
            .saturating_sub(first[1].saturating_mul(second[0]))
    };
    let (along, other) = (span(a, b), span(p, q));
    let den = cross(along, other);
    if den == 0 {
        return None;
    }
    let num = cross(span(a, p), other);
    // The sign of `den` moves to the numerator, so the denominator is above zero.
    let sign = den.signum();
    Some((num.saturating_mul(sign), den.saturating_mul(sign)))
}

/// `a + (b - a) * t` for `t = num / den` in `[0, 1]`, to the nearest grid step.
fn at_fraction(a: Point, b: Point, (num, den): (i128, i128)) -> Option<Point> {
    let one = |from: i64, to: i64| {
        let span = i128::from(to).checked_sub(i128::from(from))?;
        let twice = span.checked_mul(num)?.checked_mul(2)?;
        let rounded = if twice >= 0 {
            twice.checked_add(den)?
        } else {
            twice.checked_sub(den)?
        };
        let step = rounded.checked_div(den.checked_mul(2)?)?;
        i64::try_from(i128::from(from).checked_add(step)?).ok()
    };
    Some(Point {
        x: one(a.x, b.x)?,
        y: one(a.y, b.y)?,
    })
}

/// A wall or a beam picked as a support: a split line along the wall's location line (the beam's
/// line in plan, [`super::beams::plan_ends`]) over the slab, between the two places it crosses the
/// slab's outer loop, or from one of them to its end on the slab, or the whole line when it
/// stands wholly on the slab. Each end where the line crosses an edge is rounded once to the
/// nearest grid step (on an edge along x or y it lands on the edge exactly); a line the slab's
/// rules refuse (it leaves the slab) is refused in their words.
async fn support<T: Txn, K: Slab>(
    run: &mut Run<'_, T>,
    record: &Element,
    args: &Args,
) -> Result<Result<Edits, String>, StoreError> {
    let wall_id = match need(args.wall.clone(), "a wall") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some((_, wall)) = run.current(&wall_id).await? else {
        return Ok(Err("That wall no longer exists.".to_owned()));
    };
    let (line, what) = if construct_beams::is_beam(&wall) {
        // A beam's ends stand in the model's plan: its record has no placement.
        match super::beams::plan_ends(run.txn, run.project, run.document, &wall).await? {
            Ok([[sx, sy], [ex, ey]]) => ((Point { x: sx, y: sy }, Point { x: ex, y: ey }), "beam"),
            Err(refusal) => return Ok(Err(refusal)),
        }
    } else {
        let Some(([sx, sy], [ex, ey])) = line_of(&wall.recipe) else {
            return Ok(Err(format!(
                "{} is neither a layered wall nor a beam: only a wall or a beam is picked as a \
                 support",
                wall.name
            )));
        };
        // The line is in the wall's frame: the model's plan less its placement (whole millimetres).
        let (Some(px), Some(py)) = (
            Length::checked_from_mm(wall.placement.x),
            Length::checked_from_mm(wall.placement.y),
        ) else {
            return Ok(Err("the wall's place is beyond the grid".to_owned()));
        };
        let moved = |x: i64, y: i64| Point {
            x: x.saturating_add(px.steps()),
            y: y.saturating_add(py.steps()),
        };
        ((moved(sx, sy), moved(ex, ey)), "wall")
    };
    let shape = match K::shape(record) {
        Ok(shape) => shape,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut last = Err(format!("the {what} does not cross the {}", K::NAME));
    for (from, to) in support_lines(&shape, line) {
        let made = (|| {
            let (mut points, mut splits) = edits_of(&shape);
            let id = free_id("s", &points, &splits)?;
            let a = end_at(&shape, from, &mut points, &splits)?;
            let b = end_at(&shape, to, &mut points, &splits)?;
            splits.push(SplitLine { id, from: a, to: b });
            let edits = Edits::new(points, splits).map_err(|e| e.in_words(K::NAME))?;
            K::with_top(record.clone(), Some(edits.clone()))?;
            Ok::<_, String>(edits)
        })();
        match made {
            Ok(edits) => return Ok(Ok(edits)),
            Err(refusal) => last = Err(refusal),
        }
    }
    Ok(last)
}

/// The candidate parts of a support's line `a`-`b` (grid steps in the model's plan) over the
/// slab, as [`support`] says, the likeliest first.
fn support_lines(shape: &Shape, (a, b): (Point, Point)) -> Vec<(Point, Point)> {
    let outer: Vec<Point> = shape
        .boundary()
        .profile()
        .first()
        .map(|ring| ring.iter().map(|(_, p)| *p).collect())
        .unwrap_or_default();
    let within = |(num, den): (i128, i128)| num >= 0 && num <= den;
    let mut hits: Vec<(i128, i128)> = Vec::new();
    for (k, p) in outer.iter().enumerate() {
        let q = outer
            .get(k.saturating_add(1))
            .or_else(|| outer.first())
            .copied()
            .unwrap_or(*p);
        if let (Some(t), Some(u)) = (crossing(a, b, *p, q), crossing(*p, q, a, b))
            && within(t)
            && within(u)
        {
            hits.push(t);
        }
    }
    hits.sort_by(|x, y| x.0.saturating_mul(y.1).cmp(&y.0.saturating_mul(x.1)));
    let ends: Vec<Point> = hits.iter().filter_map(|t| at_fraction(a, b, *t)).collect();
    let mut out = match (ends.first(), ends.last()) {
        (Some(first), Some(last)) if first != last => vec![(*first, *last)],
        (Some(only), _) => vec![(a, *only), (*only, b)],
        _ => vec![(a, b)],
    };
    out.retain(|(from, to)| from != to);
    out
}
