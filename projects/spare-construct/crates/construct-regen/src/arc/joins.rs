//! A curved wall's joints at its ends (piece A102, with note CON-A4-F2-P2-wall-joins): an arc
//! wall meets a straight wall or another curved wall at its start or its end, at an L or abutting
//! the other's side at a T, and its layers are joined by priority, as a person chose (butt, mitre,
//! square-off) and wrapped at a free end as its type says, by construct-walls' own join rule.
//!
//! **How.** The rule reads straight walls. At each end a curved wall is handed to it as a stub: the
//! straight wall on the chord of its reference arc from its end point `E` to the point `F` a band
//! along it, run on as far again to `G` (so its far end is clear of the joint), with its layers'
//! offsets the chord's (each face's chord between those two angles lies `o cos(phi / 2)` from the
//! reference chord, `phi` the band's angle, the nearest step), its own choices and its wrapping.
//! Its pieces from the rule are then cut on the radius through `F`, the part on the joint's side
//! kept, every corner on that radius put on the face arc's own point there, so the facets of the
//! rest of the wall (`super::ArcWall::facets_between`) start on the same grid points. The band
//! is what the joint reaches: the rule is asked first with a stub on the end's tangent, and the
//! band is the farthest any corner of the joint lies along it, 1 mm more. Every wall at the joint
//! reaches the same stub from the same records: a straight wall sees a curved one as that stub, and
//! two curved walls each read the other's tangent stub to find their bands.
//!
//! **Interim.** Across the band each face of the curved wall is one chord, so it strays from its
//! arc by up to `band^2 / (8 r)` there (2.25 mm where a 300 mm wall meets an arc of 5 m), more than
//! the facets' own tolerance; the rule's corners on it are the chord's. The interim register's row
//! names the replacement: construct-walls' join rule asking the crossing of a line and a circle
//! (and of two circles) exactly, rounded once, in place of the chord. A wall abutting the side of
//! a curved wall away from its ends, and a wall crossing one, are left unjoined (said so in
//! `unjoined` where the search finds them meeting the ends' stubs, not at all elsewhere).
//!
//! Pure and deterministic: whole numbers, walls read in the order of their IDs.

use super::cells::{Jamb, area_twice};
use super::{ArcWall, exact};
use crate::wall_plan::{self, Joints};
use construct_params::Length;
use construct_walls::joins::join;
use construct_walls::{AtEnds, Function, Joined, Joining, PlanLayer, PlanWall, lines_meet};
use num_bigint::BigInt;

/// How far past the joint's own reach a stub's chord runs: 1 mm, in grid steps.
const MARGIN: i64 = 6_400;

/// How long the search line at each end is, into the wall along its tangent: 1 mm.
const PROBE: i64 = 6_400;

/// The scale a cosine is worked to: `2^30`.
const COS: i64 = 1 << 30;

/// A line in the model's plan.
pub type Line = [[Length; 2]; 2];

/// One end of a curved wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Its start.
    Start,
    /// Its end.
    Finish,
}

impl End {
    fn index(self) -> usize {
        match self {
            End::Start => 0,
            End::Finish => 1,
        }
    }
}

/// A curved wall of a level as the joins read it: its ID, where its frame sits, its filled arc
/// wall, its heights, its own choices and its wrapping at free ends.
#[derive(Clone, Debug)]
pub struct Curved {
    /// Its element's ID.
    pub id: String,
    /// Its placement's plan corner, in grid steps.
    pub at: [i64; 2],
    /// The wall.
    pub wall: ArcWall,
    /// The height of its base, in the model.
    pub base: Length,
    /// The height of its top.
    pub top: Length,
    /// Its own choices.
    pub joining: Joining,
}

/// A wall of a level, straight or curved.
#[derive(Clone, Debug)]
pub enum Of {
    /// A straight layered wall, as the rule reads it, boxed as a curved one is: its own choices
    /// (construct-walls' `Joining`) make it far larger than a box.
    Straight(Box<PlanWall>),
    /// A curved wall, boxed: it is more than twice a straight one's size.
    Curved(Box<Curved>),
}

impl Of {
    fn id(&self) -> &str {
        match self {
            Of::Straight(wall) => &wall.id,
            Of::Curved(wall) => &wall.id,
        }
    }
}

fn plus(a: [i64; 2], b: [i64; 2]) -> Option<[i64; 2]> {
    Some([a[0].checked_add(b[0])?, a[1].checked_add(b[1])?])
}

fn less(a: [i64; 2], b: [i64; 2]) -> Option<[i64; 2]> {
    Some([a[0].checked_sub(b[0])?, a[1].checked_sub(b[1])?])
}

fn line(a: [i64; 2], b: [i64; 2]) -> Line {
    [
        [Length::from_steps(a[0]), Length::from_steps(a[1])],
        [Length::from_steps(b[0]), Length::from_steps(b[1])],
    ]
}

/// `length` steps along the whole vector `way`, rounded once.
fn along(way: [i64; 2], length: i64) -> Option<[i64; 2]> {
    let dd = u128::try_from(
        i128::from(way[0])
            .checked_mul(i128::from(way[0]))?
            .checked_add(i128::from(way[1]).checked_mul(i128::from(way[1]))?)?,
    )
    .ok()?;
    Some([
        wall_plan::nearest(length, way[0], dd),
        wall_plan::nearest(length, way[1], dd),
    ])
}

/// How far along the whole vector `way` the point `p` is from `from`, in steps (rounded down).
fn reach(from: [i64; 2], way: [i64; 2], p: [i64; 2]) -> Option<i64> {
    let d = less(p, from)?;
    let dot = i128::from(d[0])
        .checked_mul(i128::from(way[0]))?
        .checked_add(i128::from(d[1]).checked_mul(i128::from(way[1]))?)?;
    let size = u128::try_from(
        i128::from(way[0])
            .checked_mul(i128::from(way[0]))?
            .checked_add(i128::from(way[1]).checked_mul(i128::from(way[1]))?)?,
    )
    .ok()?
    .isqrt();
    i64::try_from(dot.checked_div(i128::try_from(size).ok()?.max(1))?).ok()
}

impl Curved {
    /// The curved wall of `recipe`, a filled `wall.arc`, by ID `id` and placed at `at` (grid
    /// steps), its base `base`; `None` for a recipe that does not read as one.
    #[must_use]
    pub fn of(
        id: String,
        at: [i64; 2],
        recipe: &construct_model::geometry::Recipe,
        base: Length,
    ) -> Option<Curved> {
        let wall = ArcWall::of(recipe).ok()?;
        let top = base.checked_add(Length::from_steps(wall.height))?;
        let joining =
            Joining::from_json(recipe.args.get(construct_walls::JOINING)).unwrap_or_default();
        Some(Curved {
            id,
            at,
            wall,
            base,
            top,
            joining,
        })
    }

    /// The arc distance of an end from the start.
    fn s_of(&self, end: End) -> Option<i64> {
        match end {
            End::Start => Some(0),
            End::Finish => self.wall.arc.length().ok(),
        }
    }

    /// The angle `s` along the reference arc, the end's own angle exactly at either end.
    fn angle_at(&self, s: i64) -> BigInt {
        if Some(s) == self.wall.arc.length().ok() {
            self.wall.arc.theta_end()
        } else {
            self.wall.arc.theta_at(s)
        }
    }

    /// An end's point in the model's plan.
    fn end_point(&self, end: End) -> Option<[i64; 2]> {
        let (a, b) = self.wall.arc.ends().ok()?;
        plus(if end == End::Start { a } else { b }, self.at)
    }

    /// The way into the wall at an end, a whole vector.
    fn inward(&self, end: End) -> Option<[i64; 2]> {
        let theta = self.angle_at(self.s_of(end)?);
        let way = self.wall.arc.way_at(&theta).ok()?;
        match end {
            End::Start => Some(way),
            End::Finish => Some([way[0].checked_neg()?, way[1].checked_neg()?]),
        }
    }

    /// The short line at each end the search finds the walls that meet it by ([`end_lines`]).
    #[must_use]
    pub fn end_lines(&self) -> Vec<(End, Line)> {
        end_lines(&self.wall.arc, self.at)
    }

    /// How thick it is.
    fn thickness(&self) -> i64 {
        i64::try_from(self.wall.thickness()).unwrap_or(i64::MAX)
    }

    /// Its layers as the rule reads them, each offset times `cos / COS`, the nearest step.
    fn layers(&self, cos: i64) -> Option<Vec<PlanLayer>> {
        let scale = |o: i64| -> Option<Length> {
            let n = i128::from(o).checked_mul(i128::from(cos))?;
            let (size, negative) = (n.checked_abs()?, n < 0);
            let half = i128::from(COS).checked_div(2)?;
            let r = size.checked_add(half)?.checked_div(i128::from(COS))?;
            let r = i64::try_from(r).ok()?;
            Some(Length::from_steps(if negative {
                r.checked_neg()?
            } else {
                r
            }))
        };
        self.wall
            .layers
            .iter()
            .enumerate()
            .map(|(k, strip)| {
                let function = serde_json::from_value::<Function>(serde_json::Value::String(
                    strip.function.clone(),
                ))
                .ok()?;
                Some(PlanLayer {
                    function,
                    priority: strip.priority.or(function.priority()),
                    material: strip.material.clone(),
                    exterior: scale(strip.exterior)?,
                    interior: scale(strip.interior)?,
                    wraps: self
                        .wall
                        .wrap
                        .as_ref()
                        .and_then(|w| w.layers.get(k).copied())
                        .unwrap_or(false),
                })
            })
            .collect()
    }

    /// The straight wall a stub of `end` is, on `stub_line` (model plan, walked the way the wall
    /// is), its layers' offsets times `cos / COS`; joins allowed at its far end, and at its near end
    /// as the wall's own choice says.
    fn stub_wall(&self, end: End, stub_line: Line, cos: i64) -> Option<PlanWall> {
        let layers = self.layers(cos)?;
        let (core, wrap_ends, [off_start, off_end]) = match &self.wall.wrap {
            Some(wrap) => ([wrap.core.0, wrap.core.1], wrap.ends, wrap.off),
            None => ([0, layers.len()], AtEnds::None, [false; 2]),
        };
        let [s, e] = stub_line;
        let mut plan = PlanWall::new(self.id.clone(), (s, e), (self.base, self.top), layers, core);
        plan.wrap_ends = wrap_ends;
        // Its near end is the arc's own, switched off as the arc's is; its far end is not an end.
        plan.wrap_off = match end {
            End::Start => [off_start, false],
            End::Finish => [false, off_end],
        };
        let mut joining = self.joining.clone();
        let own = joining.allowed.get(end.index()).copied().unwrap_or(true);
        joining.allowed = match end {
            End::Start => [own, true],
            End::Finish => [true, own],
        };
        plan.joining = joining;
        Some(plan)
    }

    /// The stub on the end's tangent, `length` long: how the joint's reach is found.
    fn tangent_stub(&self, end: End, length: i64) -> Option<PlanWall> {
        let e = self.end_point(end)?;
        let g = plus(e, along(self.inward(end)?, length)?)?;
        let stub = match end {
            End::Start => line(e, g),
            End::Finish => line(g, e),
        };
        self.stub_wall(end, stub, COS)
    }

    /// How long the tangent stub of an end is when walls of thickness up to `other` meet it:
    /// four times both thicknesses and 1 m more, at most half the wall.
    fn probe_length(&self, other: i64) -> Option<i64> {
        let half = self.wall.arc.length().ok()?.checked_div(2)?;
        let wanted = self
            .thickness()
            .checked_add(other)?
            .checked_mul(4)?
            .checked_add(6_400_000)?;
        Some(wanted.min(half))
    }

    /// The stub a wall meeting this one's `end` reads it as while working out its own band.
    fn plain_stub(&self, end: End) -> Option<PlanWall> {
        self.tangent_stub(end, self.probe_length(self.thickness())?)
    }

    /// The radius through the point `s` along the wall as a cut, and that point's angle, in the
    /// model's plan: what is ahead of it lies farther along the wall.
    fn radius_at(&self, s: i64) -> Option<(Jamb, BigInt)> {
        let theta = self.angle_at(s);
        let f = plus(
            self.wall.arc.point(self.wall.arc.radius(), &theta).ok()?,
            self.at,
        )?;
        let centre = plus(self.wall.arc.centre(), self.at)?;
        let ahead = self.wall.arc.way_at(&theta).ok()?;
        Some((
            Jamb {
                a: centre,
                b: f,
                ahead,
            },
            theta,
        ))
    }

    /// The chord stub of `end` for a band `band` long (the module header), its cut and the arc
    /// distance of the cut from the start.
    fn chord_stub(&self, end: End, band: i64) -> Option<(PlanWall, Jamb, i64)> {
        let length = self.wall.arc.length().ok()?;
        let s = match end {
            End::Start => band,
            End::Finish => length.checked_sub(band)?,
        };
        let (cut, _) = self.radius_at(s)?;
        let e = self.end_point(end)?;
        let f = cut.b;
        let g = plus(f, less(f, e)?)?;
        let stub = match end {
            End::Start => line(e, g),
            End::Finish => line(g, e),
        };
        let half = exact::halved(&exact::of_distance(band, self.wall.arc.radius()));
        let cos = exact::point([0, 0], COS, &half)?[0];
        Some((self.stub_wall(end, stub, cos)?, cut, s))
    }
}

/// The short line at each end of the arc `arc` placed at `at` that the search finds the walls
/// meeting it by: from the end point 1 mm into the wall along its tangent. Read from the record
/// alone, as a straight wall's line is.
#[must_use]
pub fn end_lines(arc: &super::ArcLine, at: [i64; 2]) -> Vec<(End, Line)> {
    let Ok((a, b)) = arc.ends() else {
        return Vec::new();
    };
    let Ok(length) = arc.length() else {
        return Vec::new();
    };
    [(End::Start, a, 0), (End::Finish, b, length)]
        .into_iter()
        .filter_map(|(end, p, s)| {
            let theta = if end == End::Start {
                arc.theta_at(s)
            } else {
                arc.theta_end()
            };
            let way = arc.way_at(&theta).ok()?;
            let way = match end {
                End::Start => way,
                End::Finish => [way[0].checked_neg()?, way[1].checked_neg()?],
            };
            let e = plus(p, at)?;
            Some((end, line(e, plus(e, along(way, PROBE)?)?)))
        })
        .collect()
}

/// How two walls of a level meet, from their lines alone, a curved one by its tangent stub at the
/// end that meets the other: what a command checks a joint's choice against.
#[must_use]
pub fn meeting_of(a: &Of, b: &Of) -> Option<construct_walls::Meeting> {
    let lines = |of: &Of| -> Vec<Line> {
        match of {
            Of::Straight(w) => vec![[w.start, w.end]],
            Of::Curved(c) => c.end_lines().into_iter().map(|(_, l)| l).collect(),
        }
    };
    let plain = |of: &Of, other: &[Line]| -> Option<PlanWall> {
        match of {
            Of::Straight(w) => Some(PlanWall::clone(w)),
            Of::Curved(c) => {
                let ends: Vec<End> = c
                    .end_lines()
                    .into_iter()
                    .filter(|(_, l)| other.iter().any(|o| lines_meet(*l, *o)))
                    .map(|(e, _)| e)
                    .collect();
                match ends.as_slice() {
                    [one] => c.plain_stub(*one),
                    _ => None,
                }
            }
        }
    };
    let (la, lb) = (lines(a), lines(b));
    let (pa, pb) = (plain(a, &lb)?, plain(b, &la)?);
    construct_walls::joins::meeting(&[pa, pb], 0, 1)
}

/// A plain wall of `of` for working out a curved wall's band at an end whose search line is
/// `probe`: a straight wall as it is, a curved one by its tangent stub at its end that meets it.
fn plain_of(of: &Of, probe: Line) -> Option<PlanWall> {
    match of {
        Of::Straight(wall) => {
            lines_meet([wall.start, wall.end], probe).then(|| PlanWall::clone(wall))
        }
        Of::Curved(c) => c
            .end_lines()
            .into_iter()
            .find(|(_, l)| lines_meet(*l, probe))
            .and_then(|(end, _)| c.plain_stub(end)),
    }
}

fn thickness_of(wall: &PlanWall) -> i64 {
    let faces = wall
        .layers
        .iter()
        .flat_map(|l| [l.exterior.steps(), l.interior.steps()]);
    let (lo, hi) = faces.fold((i64::MAX, i64::MIN), |(lo, hi), f| (lo.min(f), hi.max(f)));
    hi.saturating_sub(lo).max(0)
}

/// `walls` sorted by ID and the index of the wall of `id` among them.
fn sorted(mut walls: Vec<PlanWall>, id: &str) -> (Vec<PlanWall>, Option<usize>) {
    walls.sort_by(|a, b| a.id.cmp(&b.id));
    let at = walls.iter().position(|w| w.id == id);
    (walls, at)
}

/// What a curved wall's end makes with the walls that meet it: the stub the rule reads it as, its
/// cut, and the arc distance of the cut; `Ok(None)` when nothing joins or wraps there; the reason
/// when a joint there cannot be made on a curved wall.
type Stub = Result<Option<(PlanWall, Jamb, i64)>, String>;

/// The stub curved wall `c` is to the rule at `end`, among the level's walls `walls` (the module
/// header): its band found from the plain walls meeting that end.
fn stub_among(walls: &[Of], c: &Curved, end: End) -> Stub {
    let Some((_, probe)) = c.end_lines().into_iter().find(|(e, _)| *e == end) else {
        return Ok(None);
    };
    let others: Vec<PlanWall> = walls
        .iter()
        .filter(|of| of.id() != c.id)
        .filter_map(|of| plain_of(of, probe))
        .collect();
    let wraps = c.wall.wrap.as_ref().is_some_and(|w| w.ends != AtEnds::None);
    if others.is_empty() && !wraps {
        return Ok(None);
    }
    let thickest = others.iter().map(thickness_of).max().unwrap_or(0);
    let length = c
        .probe_length(thickest)
        .ok_or("its stub is beyond the grid")?;
    let tangent = c
        .tangent_stub(end, length)
        .ok_or("its stub is beyond the grid")?;
    let mut list = others.clone();
    list.push(tangent);
    let (list, at) = sorted(list, &c.id);
    let Some(at) = at else {
        return Ok(None);
    };
    let joined = join(&list, at);
    if joined.layers.is_empty() {
        return Ok(None);
    }
    let (e, way) = (
        c.end_point(end).ok_or("its end is beyond the grid")?,
        c.inward(end).ok_or("its end is beyond the grid")?,
    );
    let far = length.saturating_mul(3).checked_div(4).unwrap_or(0);
    let reached = joined
        .layers
        .iter()
        .flatten()
        .flatten()
        .filter_map(|p| reach(e, way, [p[0].steps(), p[1].steps()]))
        .filter(|&r| r < far)
        .max()
        .unwrap_or(0);
    // The cut is a radius, so on the wall's innermost face it is nearer the end by the ratio of
    // that face's radius to the reference arc's: the band reaches the joint there.
    let (a, b) = c.wall.outer();
    let inner = c
        .wall
        .arc
        .rho(a)
        .ok()
        .zip(c.wall.arc.rho(b).ok())
        .map_or(1, |(a, b)| a.min(b))
        .max(1);
    let radius = c.wall.arc.radius();
    let scaled = i128::from(reached.max(0))
        .saturating_mul(i128::from(radius))
        .saturating_add(i128::from(inner).saturating_sub(1))
        .checked_div(i128::from(inner))
        .and_then(|v| i64::try_from(v).ok())
        .unwrap_or(i64::MAX);
    let band = scaled.saturating_add(MARGIN);
    let half = c
        .wall
        .arc
        .length()
        .ok()
        .and_then(|l| l.checked_div(2))
        .unwrap_or(0);
    if band >= half {
        return Err(format!(
            "{} is a curved wall too short for the joint at its {}",
            c.id,
            if end == End::Start { "start" } else { "end" }
        ));
    }
    c.chord_stub(end, band)
        .map(Some)
        .ok_or_else(|| "its stub is beyond the grid".to_owned())
}

/// The walls the rule is handed for a straight wall whose line is `focus`, among the level's walls
/// `walls`: every straight wall as it is, and each curved one as its stub at the end that meets
/// `focus` (or, meeting none, at the one end that meets a straight wall of the level).
#[must_use]
pub fn rule_walls(walls: &[Of], focus: Line, skip: Option<&str>) -> Vec<PlanWall> {
    let straight: Vec<Line> = walls
        .iter()
        .filter_map(|of| match of {
            Of::Straight(w) => Some([w.start, w.end]),
            Of::Curved(_) => None,
        })
        .collect();
    let mut out = Vec::with_capacity(walls.len());
    for of in walls.iter().filter(|of| Some(of.id()) != skip) {
        match of {
            Of::Straight(wall) => out.push(PlanWall::clone(wall)),
            Of::Curved(c) => {
                let lines = c.end_lines();
                let pick = |hit: &dyn Fn(Line) -> bool| -> Option<End> {
                    let ends: Vec<End> = lines
                        .iter()
                        .filter(|(_, l)| hit(*l))
                        .map(|(e, _)| *e)
                        .collect();
                    match ends.as_slice() {
                        [one] => Some(*one),
                        _ => None,
                    }
                };
                let end = pick(&|l| lines_meet(l, focus))
                    .or_else(|| pick(&|l| straight.iter().any(|s| lines_meet(l, *s))));
                if let Some(end) = end
                    && let Ok(Some((stub, _, _))) = stub_among(walls, c, end)
                {
                    out.push(stub);
                }
            }
        }
    }
    out
}

/// `ring` cut by `cut`, the part `ahead` of it kept (or behind it), as a polygon: the clip of a
/// ring by a half-plane (each edge's corners on the kept side, and each crossing).
fn clip_ring(ring: &[[i64; 2]], cut: &Jamb, ahead: bool) -> Vec<[i64; 2]> {
    let keep = |p: [i64; 2]| cut.is_ahead(p) == ahead || cut.on(p);
    let n = ring.len();
    let mut out = Vec::with_capacity(n.saturating_add(2));
    for i in 0..n {
        let j = i.checked_add(1).and_then(|j| j.checked_rem(n)).unwrap_or(0);
        let (Some(&p), Some(&q)) = (ring.get(i), ring.get(j)) else {
            continue;
        };
        if keep(p) {
            out.push(p);
        }
        if keep(p) != keep(q)
            && !cut.on(p)
            && !cut.on(q)
            && let Some(c) = cut.cross(p, q)
        {
            out.push(c);
        }
    }
    out.dedup();
    out
}

/// The point of `points` nearest `p` within `slack` steps on each axis, else `p`.
fn snap(p: [i64; 2], points: &[[i64; 2]], slack: i64) -> [i64; 2] {
    points
        .iter()
        .copied()
        .find(|q| {
            q[0].abs_diff(p[0]) <= slack.unsigned_abs()
                && q[1].abs_diff(p[1]) <= slack.unsigned_abs()
        })
        .unwrap_or(p)
}

/// One end's share of a curved wall once its joint is made: each layer's pieces up to its cut and
/// the outline's part, in the model's plan, with the walls it is joined with and why others are not.
struct EndPart {
    layers: Vec<Vec<Vec<[i64; 2]>>>,
    outline: Vec<[i64; 2]>,
    s: i64,
    with: Vec<String>,
}

/// The joint of curved wall `c` at `end` among `walls`, cut on its band's radius; `None` when
/// none is made there; and the reasons for the walls that meet it there and are not joined.
fn end_part(walls: &[Of], c: &Curved, end: End) -> (Option<EndPart>, Vec<String>) {
    let (stub, cut, s) = match stub_among(walls, c, end) {
        Ok(Some(found)) => found,
        Ok(None) => return (None, Vec::new()),
        Err(why) => return (None, vec![why]),
    };
    let focus = [stub.start, stub.end];
    let mut list: Vec<PlanWall> = rule_walls(walls, focus, Some(&c.id));
    list.push(stub);
    let (list, at) = sorted(list, &c.id);
    let Some(at) = at else {
        return (None, Vec::new());
    };
    let joined: Joined = join(&list, at);
    if joined.layers.is_empty() {
        return (None, joined.unjoined);
    }
    let ahead = end == End::Finish;
    // The face arcs' own points at the cut, which the facets beyond it start on.
    let theta = c.angle_at(s);
    let mut faces = Vec::new();
    for strip in &c.wall.layers {
        for o in [strip.exterior, strip.interior] {
            if let Some(p) = c
                .wall
                .arc
                .rho(o)
                .ok()
                .and_then(|rho| c.wall.arc.point(rho, &theta).ok())
                .and_then(|p| plus(p, c.at))
            {
                faces.push(p);
            }
        }
    }
    let steps = |ring: &Vec<[Length; 2]>| -> Vec<[i64; 2]> {
        ring.iter().map(|p| [p[0].steps(), p[1].steps()]).collect()
    };
    let slack = 8;
    let mut layers = Vec::with_capacity(joined.layers.len());
    for pieces in &joined.layers {
        let mut kept = Vec::new();
        for piece in pieces {
            let ring = steps(piece);
            let (behind, front) = cut.split(&ring);
            let part = if ahead { front } else { behind };
            if let Some(part) = part {
                let part: Vec<[i64; 2]> = part
                    .into_iter()
                    .map(|p| {
                        if cut.on_or_near(p, slack) {
                            snap(p, &faces, slack)
                        } else {
                            p
                        }
                    })
                    .collect();
                if wall_plan::convex(&part) || wall_plan::convex(&reversed(&part)) {
                    kept.push(ccw(part));
                }
            }
        }
        layers.push(kept);
    }
    // Every joint corner lies on the joint's side of the cut, or the band did not hold it.
    let far = steps(&joined.outline);
    let outline: Vec<[i64; 2]> = clip_ring(&far, &cut, ahead)
        .into_iter()
        .map(|p| {
            if cut.on_or_near(p, slack) {
                snap(p, &faces, slack)
            } else {
                p
            }
        })
        .collect();
    (
        Some(EndPart {
            layers,
            outline,
            s,
            with: joined.with,
        }),
        joined.unjoined,
    )
}

fn reversed(ring: &[[i64; 2]]) -> Vec<[i64; 2]> {
    let mut out = ring.to_vec();
    out.reverse();
    out
}

fn ccw(ring: Vec<[i64; 2]>) -> Vec<[i64; 2]> {
    if area_twice(&ring) < 0 {
        reversed(&ring)
    } else {
        ring
    }
}

/// Two counter-clockwise rings that share one edge, run opposite ways, as one ring; `None` when
/// they share none.
fn merge(first: &[[i64; 2]], second: &[[i64; 2]]) -> Option<Vec<[i64; 2]>> {
    let (many, more) = (first.len(), second.len());
    let next = |at: usize, len: usize| at.checked_add(1).and_then(|n| n.checked_rem(len));
    for at in 0..many {
        let (from, to) = (*first.get(at)?, *first.get(next(at, many)?)?);
        for other in 0..more {
            let (back_from, back_to) = (*second.get(other)?, *second.get(next(other, more)?)?);
            if back_from == to && back_to == from {
                let mut out = Vec::with_capacity(many.saturating_add(more));
                // The first from `to` round to `from`, then the second from after `from` round
                // to before `to`.
                for step in 0..many {
                    let index = next(at, many)?.checked_add(step)?.checked_rem(many)?;
                    out.push(*first.get(index)?);
                }
                for step in 2..more {
                    out.push(*second.get(other.checked_add(step)?.checked_rem(more)?)?);
                }
                return Some(out);
            }
        }
    }
    None
}

/// What the join rule makes of curved wall `c` among the walls of its level `walls`: its layers'
/// pieces and outline in its own frame when a joint is made or an end wrapped (`None` builds it
/// from its facets alone), the walls it is joined with, and why each other wall meeting an end is
/// not joined with it.
#[must_use]
pub fn curved_joins(walls: &[Of], c: &Curved) -> (Option<Joints>, Vec<String>, Vec<String>) {
    let (start, mut unjoined) = end_part(walls, c, End::Start);
    let (finish, more) = end_part(walls, c, End::Finish);
    unjoined.extend(more);
    if start.is_none() && finish.is_none() {
        return (None, Vec::new(), unjoined);
    }
    let Ok(length) = c.wall.arc.length() else {
        return (None, Vec::new(), unjoined);
    };
    let s0 = start.as_ref().map_or(0, |p| p.s);
    let s1 = finish.as_ref().map_or(length, |p| p.s);
    let failed = |mut unjoined: Vec<String>| {
        unjoined.push(format!(
            "{}: its joints could not be laid out on the kernel's grid",
            c.id
        ));
        (None, Vec::new(), unjoined)
    };
    let Some(middle) = c.facets_between_along(s0, s1) else {
        return failed(unjoined);
    };
    let to_model = |ring: &[[i64; 2]]| -> Option<Vec<[i64; 2]>> {
        ring.iter().map(|&p| plus(p, c.at)).collect()
    };
    let mut layers = Vec::with_capacity(c.wall.layers.len());
    for (k, pieces) in middle.layers.iter().enumerate() {
        let mut all = Vec::new();
        if let Some(part) = &start {
            all.extend(part.layers.get(k).cloned().unwrap_or_default());
        }
        for piece in pieces {
            let Some(piece) = to_model(piece) else {
                return failed(unjoined);
            };
            all.push(piece);
        }
        if let Some(part) = &finish {
            all.extend(part.layers.get(k).cloned().unwrap_or_default());
        }
        layers.push(all);
    }
    let Some(mut outline) = to_model(&middle.outline) else {
        return failed(unjoined);
    };
    for part in [&start, &finish].into_iter().flatten() {
        match merge(&ccw(part.outline.clone()), &outline) {
            Some(merged) => outline = merged,
            None => return failed(unjoined),
        }
    }
    let mut with: Vec<String> = start
        .iter()
        .chain(finish.iter())
        .flat_map(|p| p.with.clone())
        .collect();
    with.sort();
    with.dedup();
    let back = |ring: &[[i64; 2]]| -> Option<Vec<[i64; 2]>> {
        ring.iter().map(|&p| less(p, c.at)).collect()
    };
    let framed: Option<Vec<Vec<Vec<[i64; 2]>>>> = layers
        .iter()
        .map(|pieces| pieces.iter().map(|p| back(p)).collect())
        .collect();
    let (Some(layers), Some(outline)) = (framed, back(&outline)) else {
        return failed(unjoined);
    };
    let pieces_ok = layers
        .iter()
        .zip(&c.wall.layers)
        .all(|(pieces, strip)| (strip.thickness() == 0) == pieces.is_empty());
    if !pieces_ok {
        return failed(unjoined);
    }
    (
        Some(Joints {
            layers,
            outline,
            top: None,
            solid: None,
            lines: None,
            bands: Vec::new(),
        }),
        with,
        unjoined,
    )
}

impl Curved {
    /// The facets between `s0` and `s1` along the wall, in its frame.
    fn facets_between_along(&self, s0: i64, s1: i64) -> Option<Joints> {
        let (from, to) = (self.angle_at(s0), self.angle_at(s1));
        let sweep = exact::sweep(&from, &to, self.wall.arc.left());
        let (a, b) = self.wall.outer();
        let rho = self.wall.arc.rho(a).ok()?.max(self.wall.arc.rho(b).ok()?);
        let n = exact::facets(&sweep, rho, super::FACET_TOLERANCE, super::MOST_FACETS);
        let angles: Vec<BigInt> = (0..=n)
            .map(|k| {
                if k == n {
                    to.clone()
                } else {
                    exact::on(&from, &exact::part(&sweep, k, n), self.wall.arc.left())
                }
            })
            .collect();
        self.wall.facets_between(&angles).ok()
    }
}
