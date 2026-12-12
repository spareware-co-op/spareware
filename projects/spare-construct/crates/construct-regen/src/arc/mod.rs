//! A curved wall (`wall.arc`, piece A102, CON-A4-F2-P3): a layered wall whose reference line is an
//! arc of a circle, its layers concentric arcs, read from its filled recipe. Both builders
//! ([`crate::kernel`] and [`crate::stand_in`]), hosting ([`seat`]), rooms and quantities read a
//! curved wall through this module, so they cannot disagree on where a face is. Note
//! CON-A4-F2-P3-curved-walls says why it is made so.
//!
//! **What is stored, exactly.** The recipe holds the circle's `centre` (`[x, y]`, two stored
//! lengths, a grid point) and `radius` (a stored length, a whole number of grid steps), the
//! wall's `start` and `end` (`[x, y]`, the points it was drawn from and to, each within the
//! model's tolerance of the circle) and its `turn`: `left` when it runs anticlockwise from its
//! start to its end (the centre on its left as one walks it), `right` when clockwise. Its end
//! angles are the directions of `start` and `end` from the centre: exact rationals of whole
//! steps. Its height, layers, wrapping and joins are a layered wall's
//! ([`crate::wall_plan::Body`]). Walking from start to end, the exterior is on the right, as for
//! every wall: a face `o` steps to the right of the reference line is the arc of radius
//! `radius + o` for a wall that turns left, `radius - o` for one that turns right.
//!
//! **What is derived, rounded once.** Every point on a face is the point at its angle on that
//! face's circle, each coordinate the nearest even number of grid steps to the true one, within a
//! step and radius (1/2 + 2^-70) / 2^40 of a step more (`exact::lattice_point`, on `trig`'s
//! bound): the two-step lattice, so that a room's loop against the wall has an area of whole square steps. Distances along the wall are along its reference arc:
//! a point `s` along it is at the start angle turned by `s / radius`. The wall's length is its
//! radius times its sweep, the nearest step.
//!
//! **Interim: the facets.** The kernel's engine seam takes straight-sided profiles only, so each
//! layer is built as facets: the sweep cut into equal angles, each layer between two of them the
//! quadrilateral on its two faces' points there ([`ArcWall::facetted`]). The count is the least
//! that keeps every chord within [`FACET_TOLERANCE`] of its arc on the wall's outermost face
//! (`n^2 >= r sweep^2 / (8 t)`), at most [`MOST_FACETS`]. Neighbouring facets and neighbouring
//! layers share their corners exactly. The interim register's row names what replaces them: the
//! engine's exact circular faces (an extrusion of a profile with arc edges), when the exact kernel
//! takes one; the facets are only ever made here, so that change is in this one place.
//!
//! Depends on construct-model (recipes), construct-params (stored lengths), construct-dimensions'
//! `trig` (angles and points in whole numbers) and num-bigint, and this crate's [`wall_plan`]
//! (layers, joins and the one rounding of a line's offsets).

pub(crate) mod cells;
pub(crate) mod exact;
pub mod joins;
pub mod seat;
pub mod stand_in;

use crate::wall_plan::{self, Body, Joints, Layered, Plan, Strip, Wrap};
use construct_model::geometry::{GeometryError, Recipe};
use construct_params::{Length, Value};
use num_bigint::BigInt;
use serde_json::{Value as Json, json};

/// The operation of a curved wall.
pub const OP: &str = "wall.arc";

/// The owner of Spare Construct's own operations.
const OWN: &str = "construct";

/// How far a facet's chord may stray from its arc on the wall's outermost face: 1 mm, in grid
/// steps. Interim (the module header).
pub const FACET_TOLERANCE: i64 = 6_400;

/// The most facets one curved wall is cut into, so a wall of a great radius stays cheap to build;
/// past it a chord strays more than [`FACET_TOLERANCE`].
pub const MOST_FACETS: u64 = 256;

/// How near the circle a curved wall's recorded end points must be: the model's tolerance, 0.01 mm.
pub const ON_CIRCLE: i64 = 64;

/// How far before and after a hosted element its frame's line reaches ([`ArcWall::tangent_wall`]):
/// 5 m, in grid steps, so every door and window narrower than 10 m lies inside it.
pub const BACK: i64 = 32_000_000;

/// The length of the whole vector a tangent's way is written as: `2^30` steps.
const WAY: i64 = 1 << 30;

fn fault(code: &str, message: impl Into<String>) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message: message.into(),
    }
}

fn too_big() -> GeometryError {
    fault("TooBig", "a curved wall is beyond the kernel's grid")
}

/// Whether `recipe` is a curved wall's.
#[must_use]
pub fn is_arc(recipe: &Recipe) -> bool {
    recipe.owner == OWN && recipe.op == OP
}

/// Whether `recipe` is a layered wall's, straight or curved: what a wall type's layers are read
/// for, and what meets other walls.
#[must_use]
pub fn is_wall(recipe: &Recipe) -> bool {
    wall_plan::is_layered(recipe) || is_arc(recipe)
}

/// Which way a curved wall turns, walking from its start to its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Anticlockwise: its centre on its left.
    Left,
    /// Clockwise: its centre on its right.
    Right,
}

impl Turn {
    /// The stored word.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Turn::Left => "left",
            Turn::Right => "right",
        }
    }

    /// The turn a stored word names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Turn> {
        match key {
            "left" => Some(Turn::Left),
            "right" => Some(Turn::Right),
            _ => None,
        }
    }
}

/// `a - b` of two plan points as wide numbers.
fn wide_less(a: [i64; 2], b: [i64; 2]) -> [i128; 2] {
    [
        i128::from(a[0]).saturating_sub(i128::from(b[0])),
        i128::from(a[1]).saturating_sub(i128::from(b[1])),
    ]
}

/// The square of a plan vector's length, exact.
fn square(v: [i128; 2]) -> Option<i128> {
    v[0].checked_mul(v[0])?.checked_add(v[1].checked_mul(v[1])?)
}

/// The nearest whole number to `n / d`, a half away from zero; `d` above zero.
fn round_div(n: i128, d: i128) -> Option<i128> {
    // round(n / d) = floor((2n + d) / 2d) for n at or above zero, and its mirror below zero.
    let (size, negative) = (n.checked_abs()?, n < 0);
    let rounded = size
        .checked_mul(2)?
        .checked_add(d)?
        .checked_div(d.checked_mul(2)?)?;
    Some(if negative {
        rounded.checked_neg()?
    } else {
        rounded
    })
}

/// The nearest whole number to the square root of `n`, `n` at or above zero.
fn round_sqrt(n: i128) -> Option<i64> {
    let n = u128::try_from(n).ok()?;
    let root = n.isqrt();
    let above = n.checked_sub(root.checked_mul(root)?)? > root;
    let rounded = if above { root.checked_add(1)? } else { root };
    i64::try_from(rounded).ok()
}

/// A curved wall's reference line: an arc of the circle about `centre` of `radius` grid steps,
/// from the direction of its start to the direction of its end, the way it turns. Its angles are
/// held exactly (`exact`); every point it gives is rounded once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArcLine {
    centre: [i64; 2],
    radius: i64,
    turn: Turn,
    start: [i64; 2],
    end: [i64; 2],
    from: BigInt,
    sweep: BigInt,
}

impl ArcLine {
    /// The arc about `centre` of `radius` steps from the direction of `start` to the direction of
    /// `end`, turning `turn`.
    ///
    /// # Errors
    ///
    /// `ZeroRadius` for a radius at or below zero; `NotOnCircle` for an end point farther than the
    /// model's tolerance from the circle, or at its centre; `NoSweep` when the two ends are in one
    /// direction from the centre (a curved wall is never a whole circle); `TooBig` past the grid.
    pub fn new(
        centre: [i64; 2],
        radius: i64,
        (start, end): ([i64; 2], [i64; 2]),
        turn: Turn,
    ) -> Result<ArcLine, GeometryError> {
        if radius <= 0 {
            return Err(fault(
                "ZeroRadius",
                "a curved wall's radius is at or below zero",
            ));
        }
        for c in centre.into_iter().chain(start).chain(end) {
            wall_plan::within(c)?;
        }
        let reach = |c: i64| {
            c.unsigned_abs()
                .checked_add(radius.unsigned_abs())
                .is_some_and(|r| r <= wall_plan::LIMIT.unsigned_abs())
        };
        if !centre.into_iter().all(reach) {
            return Err(too_big());
        }
        let (lo, hi) = (
            i128::from(radius.saturating_sub(ON_CIRCLE).max(0)),
            i128::from(radius.saturating_add(ON_CIRCLE)),
        );
        for (point, what) in [(start, "start"), (end, "end")] {
            let d = square(wide_less(point, centre)).ok_or_else(too_big)?;
            let near = lo.checked_mul(lo).is_some_and(|l| l <= d)
                && hi.checked_mul(hi).is_some_and(|h| d <= h);
            if d == 0 || !near {
                return Err(fault(
                    "NotOnCircle",
                    format!(
                        "a curved wall's {what} is not on its circle: it must be its radius from its \
                         centre, within the model's tolerance"
                    ),
                ));
            }
        }
        let direction = |p: [i64; 2]| {
            let [x, y] = wide_less(p, centre);
            let x = i64::try_from(x).map_err(|_| too_big())?;
            let y = i64::try_from(y).map_err(|_| too_big())?;
            exact::direction([x, y]).ok_or_else(too_big)
        };
        let from = direction(start)?;
        let to = direction(end)?;
        let sweep = exact::sweep(&from, &to, turn == Turn::Left);
        if sweep == BigInt::ZERO {
            return Err(fault(
                "NoSweep",
                "a curved wall's start and end are in one direction from its centre: it has no length",
            ));
        }
        Ok(ArcLine {
            centre,
            radius,
            turn,
            start,
            end,
            from,
            sweep,
        })
    }

    /// The arc a curved wall's recipe holds (the module header).
    ///
    /// # Errors
    ///
    /// `MissingArgument` for an argument that is not as stored, and [`ArcLine::new`]'s.
    pub fn of(recipe: &Recipe) -> Result<ArcLine, GeometryError> {
        let args = &recipe.args;
        let turn = args
            .get("turn")
            .and_then(Json::as_str)
            .and_then(Turn::from_key)
            .ok_or_else(|| fault("MissingArgument", "turn must be left or right"))?;
        ArcLine::new(
            wall_plan::point(args.get("centre"), "centre")?,
            wall_plan::stored_length(args.get("radius"), "radius")?,
            (
                wall_plan::point(args.get("start"), "start")?,
                wall_plan::point(args.get("end"), "end")?,
            ),
            turn,
        )
    }

    /// Its centre.
    #[must_use]
    pub fn centre(&self) -> [i64; 2] {
        self.centre
    }

    /// Its radius, in steps.
    #[must_use]
    pub fn radius(&self) -> i64 {
        self.radius
    }

    /// Which way it turns.
    #[must_use]
    pub fn turn(&self) -> Turn {
        self.turn
    }

    /// Whether it turns anticlockwise.
    #[must_use]
    pub fn left(&self) -> bool {
        self.turn == Turn::Left
    }

    /// The point its record says it starts from, and ends at.
    #[must_use]
    pub fn drawn(&self) -> ([i64; 2], [i64; 2]) {
        (self.start, self.end)
    }

    /// Its start angle, in the working's fixed point.
    pub(crate) fn from(&self) -> &BigInt {
        &self.from
    }

    /// Its sweep, in the working's fixed point.
    pub(crate) fn sweep(&self) -> &BigInt {
        &self.sweep
    }

    /// The radius of the face `offset` steps to the right of the reference line.
    ///
    /// # Errors
    ///
    /// `TooTight` when that face would be at or past the centre.
    pub fn rho(&self, offset: i64) -> Result<i64, GeometryError> {
        let rho = match self.turn {
            Turn::Left => self.radius.checked_add(offset),
            Turn::Right => self.radius.checked_sub(offset),
        }
        .ok_or_else(too_big)?;
        if rho <= 0 {
            return Err(fault(
                "TooTight",
                "a face of the curved wall would reach its centre: its radius is less than its \
                 thickness on that side",
            ));
        }
        Ok(rho)
    }

    /// Its length along the reference line, the nearest step.
    ///
    /// # Errors
    ///
    /// `TooBig` past 64 bits.
    pub fn length(&self) -> Result<i64, GeometryError> {
        exact::distance_of(&self.sweep, self.radius).ok_or_else(too_big)
    }

    /// The angle `along` steps along the reference line from the start.
    pub(crate) fn theta_at(&self, along: i64) -> BigInt {
        exact::on(
            &self.from,
            &exact::of_distance(along, self.radius),
            self.left(),
        )
    }

    /// The angle of the end.
    pub(crate) fn theta_end(&self) -> BigInt {
        exact::on(&self.from, &self.sweep, self.left())
    }

    /// The point at `theta` on the face of radius `rho`, rounded once.
    ///
    /// # Errors
    ///
    /// `TooBig` past the grid.
    pub(crate) fn point(&self, rho: i64, theta: &BigInt) -> Result<[i64; 2], GeometryError> {
        let p = exact::lattice_point(self.centre, rho, theta).ok_or_else(too_big)?;
        for c in p {
            wall_plan::within(c)?;
        }
        Ok(p)
    }

    /// The point `along` steps along the reference line from the start, on the face `offset` steps
    /// to its right, rounded once.
    ///
    /// # Errors
    ///
    /// As [`ArcLine::rho`] and `TooBig`.
    pub fn at(&self, along: i64, offset: i64) -> Result<[i64; 2], GeometryError> {
        self.point(self.rho(offset)?, &self.theta_at(along))
    }

    /// Its two end points on the reference line, rounded once.
    ///
    /// # Errors
    ///
    /// `TooBig` past the grid.
    pub fn ends(&self) -> Result<([i64; 2], [i64; 2]), GeometryError> {
        Ok((
            self.point(self.radius, &self.from)?,
            self.point(self.radius, &self.theta_end())?,
        ))
    }

    /// The way it runs at `theta`, a whole vector `2^30` steps long to the nearest step, along
    /// its tangent the way the wall is walked.
    ///
    /// # Errors
    ///
    /// `TooBig` past 64 bits.
    pub(crate) fn way_at(&self, theta: &BigInt) -> Result<[i64; 2], GeometryError> {
        let [x, y] = exact::point([0, 0], WAY, theta).ok_or_else(too_big)?;
        let (nx, ny) = (
            x.checked_neg().ok_or_else(too_big)?,
            y.checked_neg().ok_or_else(too_big)?,
        );
        Ok(match self.turn {
            Turn::Left => [ny, x],
            Turn::Right => [y, nx],
        })
    }

    /// The angle of a plan point from the centre, and how far round from the start, the way the
    /// wall turns; `None` at the centre.
    pub(crate) fn angle_of(&self, p: [i64; 2]) -> Option<(BigInt, BigInt)> {
        let [x, y] = wide_less(p, self.centre);
        let theta = exact::direction([i64::try_from(x).ok()?, i64::try_from(y).ok()?])?;
        let round = exact::sweep(&self.from, &theta, self.left());
        Some((theta, round))
    }

    /// The facets' angles, from the start to the end, for a wall whose outermost face has radius
    /// `rho_max` ([`FACET_TOLERANCE`]).
    pub(crate) fn facet_angles(&self, rho_max: i64) -> Vec<BigInt> {
        let n = exact::facets(&self.sweep, rho_max, FACET_TOLERANCE, MOST_FACETS);
        (0..=n)
            .map(|k| {
                if k == n {
                    self.theta_end()
                } else {
                    exact::on(&self.from, &exact::part(&self.sweep, k, n), self.left())
                }
            })
            .collect()
    }
}

/// The record arguments of a curved wall drawn from `start` round `centre` to the direction of
/// `end`, turning `turn`: its radius is the nearest step to the start's distance from the centre,
/// and its end the point on the circle in the end's direction, rounded once.
///
/// # Errors
///
/// `NotOnCircle` for a start or end at the centre, and [`ArcLine::new`]'s.
pub fn from_centre(
    centre: [i64; 2],
    start: [i64; 2],
    end: [i64; 2],
    turn: Turn,
) -> Result<ArcLine, GeometryError> {
    let radius = square(wide_less(start, centre))
        .and_then(round_sqrt)
        .ok_or_else(too_big)?;
    let [x, y] = wide_less(end, centre);
    let toward = exact::direction([
        i64::try_from(x).map_err(|_| too_big())?,
        i64::try_from(y).map_err(|_| too_big())?,
    ])
    .ok_or_else(|| fault("NotOnCircle", "a curved wall's end is at its centre"))?;
    let end = exact::point(centre, radius, &toward).ok_or_else(too_big)?;
    ArcLine::new(centre, radius, (start, end), turn)
}

/// The record arguments of a curved wall drawn through three points: from `start` through
/// `through` to `end`. Its centre is the nearest grid point to the circle's true centre, its
/// radius the nearest step to the start's distance from it, and it turns the way the three points
/// do.
///
/// # Errors
///
/// `InLine` for three points in a line, and [`ArcLine::new`]'s.
pub fn through(
    start: [i64; 2],
    through: [i64; 2],
    end: [i64; 2],
) -> Result<ArcLine, GeometryError> {
    let m = wide_less(through, start);
    let e = wide_less(end, start);
    let cross = m[0]
        .checked_mul(e[1])
        .and_then(|a| m[1].checked_mul(e[0]).and_then(|b| a.checked_sub(b)))
        .ok_or_else(too_big)?;
    if cross == 0 {
        return Err(fault(
            "InLine",
            "three points in a line make no curved wall: pick a point off the line from the start \
             to the end",
        ));
    }
    let (mm, ee) = (
        square(m).ok_or_else(too_big)?,
        square(e).ok_or_else(too_big)?,
    );
    let d = cross.checked_mul(2).ok_or_else(too_big)?;
    let cx = mm
        .checked_mul(e[1])
        .and_then(|a| ee.checked_mul(m[1]).and_then(|b| a.checked_sub(b)))
        .ok_or_else(too_big)?;
    let cy = ee
        .checked_mul(m[0])
        .and_then(|a| mm.checked_mul(e[0]).and_then(|b| a.checked_sub(b)))
        .ok_or_else(too_big)?;
    let (cx, cy) = if d > 0 {
        (round_div(cx, d), round_div(cy, d))
    } else {
        (
            round_div(
                cx.checked_neg().ok_or_else(too_big)?,
                d.checked_neg().ok_or_else(too_big)?,
            ),
            round_div(
                cy.checked_neg().ok_or_else(too_big)?,
                d.checked_neg().ok_or_else(too_big)?,
            ),
        )
    };
    let centre = [
        cx.and_then(|c| c.checked_add(i128::from(start[0])))
            .and_then(|c| i64::try_from(c).ok())
            .ok_or_else(too_big)?,
        cy.and_then(|c| c.checked_add(i128::from(start[1])))
            .and_then(|c| i64::try_from(c).ok())
            .ok_or_else(too_big)?,
    ];
    let turn = if cross > 0 { Turn::Left } else { Turn::Right };
    let radius = square(wide_less(start, centre))
        .and_then(round_sqrt)
        .ok_or_else(too_big)?;
    ArcLine::new(centre, radius, (start, end), turn)
}

/// A length in its stored spelling.
fn stored(steps: i64) -> Json {
    Json::String(Value::Length(Length::from_steps(steps)).stored())
}

/// A point as a recipe holds it.
fn stored_point([x, y]: [i64; 2]) -> Json {
    json!([stored(x), stored(y)])
}

impl ArcLine {
    /// The recipe arguments that hold it (the module header): `centre`, `radius`, `start`, `end`
    /// and `turn`.
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, Json)> {
        vec![
            ("centre", stored_point(self.centre)),
            ("radius", stored(self.radius)),
            ("start", stored_point(self.start)),
            ("end", stored_point(self.end)),
            ("turn", Json::String(self.turn.key().to_owned())),
        ]
    }
}

/// A curved wall, as its filled recipe gives it: its arc, its height and its layers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArcWall {
    /// Its reference line.
    pub arc: ArcLine,
    /// How tall it is, from its base, in steps; above zero.
    pub height: i64,
    /// Its layers, from the exterior face to the interior face; one face of each is the next's.
    pub layers: Vec<Strip>,
    /// Its layers' pieces as the regenerator filled them, its joints with the walls it meets
    /// made ([`crate::arc::joins`]); `None` builds them as [`ArcWall::facetted`] makes them.
    pub joined: Option<Joints>,
    /// Its wrapping, when it wraps anything.
    pub wrap: Option<Wrap>,
    /// How far its extending layers run past its top and its base
    /// ([`crate::wall_plan::Extension`]).
    pub extension: crate::wall_plan::Extension,
}

impl ArcWall {
    /// The curved wall a filled `wall.arc` recipe makes.
    ///
    /// # Errors
    ///
    /// [`ArcLine::of`]'s, [`Body::of`]'s, and `TooTight` for a face at or past the centre.
    pub fn of(recipe: &Recipe) -> Result<ArcWall, GeometryError> {
        let arc = ArcLine::of(recipe)?;
        let Body {
            height,
            layers,
            joined,
            wrap,
            extension,
            slant,
        } = Body::of(recipe)?;
        if recipe.args.contains_key(crate::wall_regions::REGIONS) {
            return Err(fault(
                "RegionsNotYet",
                "a curved wall whose type's layers change up its height is not built yet (job \
                 28.35)",
            ));
        }
        if slant != 0 {
            // The other program slants a curved wall too (read 12 Dec 2026); built in piece A257.
            return Err(fault(
                "BadSlant",
                "a curved wall cannot be slanted yet (job 28.32, piece A257)",
            ));
        }
        let wall = ArcWall {
            arc,
            height,
            layers,
            joined,
            wrap,
            extension,
        };
        let (exterior, interior) = wall.outer();
        wall.arc.rho(exterior)?;
        wall.arc.rho(interior)?;
        Ok(wall)
    }

    /// The offsets of its two finish faces.
    #[must_use]
    pub fn outer(&self) -> (i64, i64) {
        wall_plan::outer_of(&self.layers)
    }

    /// How thick it is, in steps.
    #[must_use]
    pub fn thickness(&self) -> u64 {
        let (a, b) = self.outer();
        a.abs_diff(b)
    }

    /// The radius of its outermost face.
    fn rho_max(&self) -> Result<i64, GeometryError> {
        let (a, b) = self.outer();
        Ok(self.arc.rho(a)?.max(self.arc.rho(b)?))
    }

    /// Its layers' pieces in plan: as filled with its joints, else [`ArcWall::facetted`].
    ///
    /// # Errors
    ///
    /// As [`ArcWall::facetted`].
    pub fn pieces(&self) -> Result<Joints, GeometryError> {
        match &self.joined {
            Some(joints) => Ok(joints.clone()),
            None => self.facetted(),
        }
    }

    /// Its layers as facets, with square ends on the radii through its two end points (the module
    /// header): each layer with a thickness the quadrilaterals between its two faces' points at
    /// every facet's angles, counter-clockwise seen from above; and the whole wall's outline, its
    /// exterior face's points then its interior face's back. Interim.
    ///
    /// # Errors
    ///
    /// `TooTight`, `TooBig`, and `Degenerate` for a layer too thin to have an area on the grid.
    pub fn facetted(&self) -> Result<Joints, GeometryError> {
        let angles = self.arc.facet_angles(self.rho_max()?);
        self.facets_between(&angles)
    }

    /// The facets of every layer between the angles `angles`, in order, and the outline.
    pub(crate) fn facets_between(&self, angles: &[BigInt]) -> Result<Joints, GeometryError> {
        let face = |offset: i64| -> Result<Vec<[i64; 2]>, GeometryError> {
            let rho = self.arc.rho(offset)?;
            angles.iter().map(|t| self.arc.point(rho, t)).collect()
        };
        let mut layers = Vec::with_capacity(self.layers.len());
        for (at, layer) in self.layers.iter().enumerate() {
            if layer.thickness() == 0 {
                layers.push(Vec::new());
                continue;
            }
            let (a, b) = (face(layer.exterior)?, face(layer.interior)?);
            let mut pieces = Vec::with_capacity(angles.len());
            for k in 0..angles.len().saturating_sub(1) {
                let next = k.saturating_add(1);
                let corners = [a.get(k), a.get(next), b.get(next), b.get(k)];
                let corners: Vec<[i64; 2]> = corners.into_iter().flatten().copied().collect();
                pieces.push(ccw(corners, at)?);
            }
            layers.push(pieces);
        }
        let (exterior, interior) = self.outer();
        let mut outline = face(exterior)?;
        let mut back = face(interior)?;
        back.reverse();
        outline.extend(back);
        if cells::area_twice(&outline) < 0 {
            outline.reverse();
        }
        Ok(Joints {
            layers,
            outline,
            top: None,
            solid: None,
            lines: None,
            bands: Vec::new(),
        })
    }

    /// The straight wall a hosted element's frame is (piece A83's frame at any angle): the tangent
    /// to the reference line at the point `centre` steps along it, reaching `back` steps before
    /// that point and as far after it, with this wall's layers and height. An element hosted
    /// there `back` steps along this frame stands with its middle (for a box, `back` less half
    /// its width: its near jamb) at that point, square to the arc there.
    ///
    /// # Errors
    ///
    /// `TooBig` past the grid.
    pub fn tangent_wall(&self, centre: i64, back: i64) -> Result<Layered, GeometryError> {
        let theta = self.arc.theta_at(centre);
        let at = self.arc.point(self.arc.radius(), &theta)?;
        let way = self.arc.way_at(&theta)?;
        let dd = square([i128::from(way[0]), i128::from(way[1])])
            .and_then(|d| u128::try_from(d).ok())
            .ok_or_else(too_big)?;
        let off = |by: i64| -> Result<[i64; 2], GeometryError> {
            wall_plan::add2(
                at,
                [
                    wall_plan::nearest(by, way[0], dd),
                    wall_plan::nearest(by, way[1], dd),
                ],
            )
        };
        let plan = Plan::new(off(back.checked_neg().ok_or_else(too_big)?)?, off(back)?)?;
        Ok(Layered {
            plan,
            height: self.height,
            layers: self.layers.clone(),
            joined: None,
            wrap: None,
            attached: None,
            extension: self.extension,
            slant: 0,
            lift: 0,
            regions: Vec::new(),
        })
    }
}

/// `corners` counter-clockwise seen from above, checked strictly convex.
fn ccw(mut corners: Vec<[i64; 2]>, at: usize) -> Result<Vec<[i64; 2]>, GeometryError> {
    if cells::area_twice(&corners) < 0 {
        corners.reverse();
    }
    if !wall_plan::convex(&corners) {
        return Err(fault(
            "Degenerate",
            format!(
                "layer {at} of the curved wall is too thin to have an area on the kernel's grid"
            ),
        ));
    }
    Ok(corners)
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "tests; f64 only to check a bound against, never to make a value"
)]
mod tests {
    use super::*;

    const MM: i64 = 6_400;

    /// A quarter circle of 3 m about the origin from +x to +y: its length is the quarter of
    /// 2 pi 3000 mm, 4712.389 mm, the nearest step.
    #[test]
    fn a_quarter_circle_is_as_long_as_a_quarter_of_its_circle() {
        let arc = ArcLine::new(
            [0, 0],
            3_000 * MM,
            ([3_000 * MM, 0], [0, 3_000 * MM]),
            Turn::Left,
        )
        .unwrap();
        let true_length = std::f64::consts::PI * 3_000.0 * 6_400.0 / 2.0;
        assert!((arc.length().unwrap() as f64 - true_length).abs() <= 0.5 + 1e-6);
        // Exactly on the axes, the ends are the drawn points.
        assert_eq!(arc.ends().unwrap(), ([3_000 * MM, 0], [0, 3_000 * MM]));
        // Its middle is at 45 degrees.
        let mid = arc.at(arc.length().unwrap() / 2, 0).unwrap();
        let r = 3_000.0 * 6_400.0 / std::f64::consts::SQRT_2;
        assert!((mid[0] as f64 - r).abs() <= 1.0 && (mid[1] as f64 - r).abs() <= 1.0);
        // The other way round it is three quarters.
        let back = ArcLine::new(
            [0, 0],
            3_000 * MM,
            ([3_000 * MM, 0], [0, 3_000 * MM]),
            Turn::Right,
        )
        .unwrap();
        assert!((back.length().unwrap() as f64 - 3.0 * true_length).abs() <= 0.5 + 1e-6);
    }

    #[test]
    fn three_points_find_their_circle() {
        let arc = through([3_000 * MM, 0], [0, 3_000 * MM], [-3_000 * MM, 0]).unwrap();
        assert_eq!(arc.centre(), [0, 0]);
        assert_eq!(arc.radius(), 3_000 * MM);
        assert_eq!(arc.turn(), Turn::Left);
        let clockwise = through([-3_000 * MM, 0], [0, 3_000 * MM], [3_000 * MM, 0]).unwrap();
        assert_eq!(clockwise.turn(), Turn::Right);
        assert_eq!(through([0, 0], [1, 1], [2, 2]).unwrap_err().code, "InLine");
    }

    #[test]
    fn an_end_off_the_circle_or_no_sweep_is_refused() {
        let off = ArcLine::new(
            [0, 0],
            1_000 * MM,
            ([1_000 * MM, 0], [0, 900 * MM]),
            Turn::Left,
        );
        assert_eq!(off.unwrap_err().code, "NotOnCircle");
        let none = ArcLine::new(
            [0, 0],
            1_000 * MM,
            ([1_000 * MM, 0], [1_000 * MM, 0]),
            Turn::Left,
        );
        assert_eq!(none.unwrap_err().code, "NoSweep");
        let centre = from_centre([0, 0], [1_000 * MM, 0], [0, 5 * MM], Turn::Left).unwrap();
        assert_eq!(centre.drawn().1, [0, 1_000 * MM]);
    }

    /// The facets' chords stray at most the stated tolerance from the arc of the outermost face,
    /// and neighbouring facets share their corners.
    #[test]
    fn facets_keep_within_the_tolerance_and_share_corners() {
        let arc = ArcLine::new(
            [0, 0],
            5_000 * MM,
            ([5_000 * MM, 0], [0, 5_000 * MM]),
            Turn::Left,
        )
        .unwrap();
        let rho = 5_150 * MM;
        let angles = arc.facet_angles(rho);
        let n = angles.len() - 1;
        // n^2 >= r sweep^2 / (8 t): 5150 (pi/2)^2 / 8 = 1588.2, so 40 facets.
        assert_eq!(n, 40);
        let points: Vec<[i64; 2]> = angles.iter().map(|t| arc.point(rho, t).unwrap()).collect();
        for pair in points.windows(2) {
            let mid = [
                (pair[0][0] + pair[1][0]) as f64 / 2.0,
                (pair[0][1] + pair[1][1]) as f64 / 2.0,
            ];
            let stray = rho as f64 - mid[0].hypot(mid[1]);
            assert!(stray <= FACET_TOLERANCE as f64 + 1.0, "{stray}");
        }
    }

    /// The nearest even step rounds below zero as above: just either side of each odd step and
    /// of each half step, below zero and above, and a tie (an odd step exactly) a half up.
    #[test]
    fn the_nearest_even_step_is_the_same_below_zero_as_above() {
        const BITS: u32 = 40;
        let whole = 1_i64 << BITS;
        let tenth = whole / 10;
        // (n in 2^-40 of a step, the nearest even step)
        let cases = [
            (-3 * whole - tenth, -4),
            (-3 * whole + tenth, -2),
            (-3 * whole, -2),
            (-2 * whole - tenth, -2),
            (-2 * whole + tenth, -2),
            (-whole - tenth, -2),
            (-whole + tenth, 0),
            (-whole, 0),
            (-whole / 2 - tenth, 0),
            (-whole / 2, 0),
            (-whole / 2 + tenth, 0),
            (-tenth, 0),
            (tenth, 0),
            (whole / 2 - tenth, 0),
            (whole / 2, 0),
            (whole / 2 + tenth, 0),
            (whole - tenth, 0),
            (whole, 2),
            (whole + tenth, 2),
            (3 * whole / 2 - tenth, 2),
            (3 * whole / 2, 2),
            (3 * whole / 2 + tenth, 2),
            (5 * whole / 2 - tenth, 2),
            (5 * whole / 2, 2),
            (5 * whole / 2 + tenth, 2),
            (3 * whole - tenth, 2),
            (3 * whole, 4),
            (3 * whole + tenth, 4),
            // The same half steps below zero: exactly -1.5 and -2.5 steps.
            (-3 * whole / 2 - tenth, -2),
            (-3 * whole / 2, -2),
            (-3 * whole / 2 + tenth, -2),
            (-5 * whole / 2 - tenth, -2),
            (-5 * whole / 2, -2),
            (-5 * whole / 2 + tenth, -2),
        ];
        for (n, even) in cases {
            assert_eq!(
                exact::nearest_even(&BigInt::from(n), BITS),
                BigInt::from(even),
                "{n}"
            );
        }
    }

    /// The angle of a distance along a circle is rounded down for every sign, as its header says:
    /// the floor of `steps 2^WORK / radius`, found here by the two bounds that define it (never by
    /// a division), exactly on a whole number of units and a half step, and a third.
    #[test]
    fn an_angle_of_a_distance_is_rounded_down_below_zero_as_above() {
        let one = BigInt::from(1);
        let unit = &one << construct_dimensions::trig::WORK;
        // Exact: no rounding, the same size either side of zero.
        for (steps, radius, want) in [
            (0, 5, BigInt::from(0)),
            (3, 3, unit.clone()),
            (-3, 3, -unit.clone()),
            (1, 2, &unit >> 1u32),
            (-1, 2, -(&unit >> 1u32)),
            (-6, 4, -((&unit >> 1u32) * BigInt::from(3))),
        ] {
            assert_eq!(
                exact::of_distance(steps, radius),
                want,
                "{steps} / {radius}"
            );
        }
        // Inexact: a third of a unit one way is a third of a unit the other way, so the floor is
        // one more below zero in magnitude: below, and not above.
        let third = &unit / BigInt::from(3);
        assert_eq!(exact::of_distance(1, 3), third);
        assert_eq!(exact::of_distance(-1, 3), -&third - &one);
        assert_eq!(exact::of_distance(2, 3), &third * BigInt::from(2));
        assert_eq!(
            exact::of_distance(-2, 3),
            -(&third * BigInt::from(2)) - &one
        );
        // The bounds, either side of zero and across radii that divide, half divide and do not
        // divide a step's worth: `r * radius <= steps 2^WORK < (r + 1) * radius`.
        for radius in [
            1_i64,
            2,
            3,
            5,
            7,
            64,
            6_400,
            19_200_000,
            (1 << 62) + 1,
            i64::MAX,
        ] {
            for steps in (-40_i64..=40).chain([i64::MIN + 1, -(1 << 40), 1 << 40, i64::MAX]) {
                let r = exact::of_distance(steps, radius);
                let whole = BigInt::from(steps) << construct_dimensions::trig::WORK;
                let radius = BigInt::from(radius);
                assert!(&r * &radius <= whole, "{steps}: {r} too high");
                assert!(whole < (&r + &one) * &radius, "{steps}: {r} too low");
            }
        }
        // A radius below one is read as one.
        for radius in [0, -5, i64::MIN] {
            assert_eq!(exact::of_distance(-2, radius), exact::of_distance(-2, 1));
        }
    }

    /// A distance before the start of an arc reaches the angle rounding through `ArcLine`: a
    /// negative `along` is a valid value there (the point on the circle before the start; an
    /// opening is refused for it later, by `seat_on_arc`), and the angles of `s` and `-s` along a
    /// wall add up to the start angle twice less one unit of the working's fixed point when the
    /// radius does not divide `s`, the floor, and to exactly twice the start when it does.
    #[test]
    fn a_curved_wall_rounds_a_distance_before_its_start_down() {
        let unit = BigInt::from(1);
        let radius = 3_000 * MM;
        for (turn, sign) in [(Turn::Left, 1), (Turn::Right, -1)] {
            let end = match turn {
                Turn::Left => [0, radius],
                Turn::Right => [0, -radius],
            };
            let arc = ArcLine::new([0, 0], radius, ([radius, 0], end), turn).unwrap();
            // The radius is 2^11 * 9375 steps: a distance not a multiple of 9375 is inexact.
            for (s, inexact) in [(1_i64, true), (7, true), (9_375, false), (4 * 9_375, false)] {
                let ahead = arc.theta_at(s);
                let behind = arc.theta_at(-s);
                // Both are the start angle, 0, moved by the distance's angle, either way round.
                let sum = exact::normal(&(&ahead + &behind));
                let want = match (inexact, sign) {
                    (false, _) => BigInt::from(0),
                    // Left: -(d) + (-d - 1) = -1 (mod a turn), right: +1.
                    (true, 1) => exact::turn() - &unit,
                    (true, _) => unit.clone(),
                };
                assert_eq!(sum, want, "{turn:?} {s}");
            }
        }
        // And the point it gives is the true one: an eighth of a turn before the start of a
        // quarter circle is at minus 45 degrees, within the lattice's bound.
        let arc = ArcLine::new([0, 0], radius, ([radius, 0], [0, radius]), Turn::Left).unwrap();
        let back = arc.length().unwrap() / 2;
        let p = arc.at(-back, 0).unwrap();
        let t = -(back as f64) / radius as f64;
        let (x, y) = (radius as f64 * t.cos(), radius as f64 * t.sin());
        assert!(
            (p[0] as f64 - x).abs() <= 1.0 + 1e-3 && (p[1] as f64 - y).abs() <= 1.0 + 1e-3,
            "{p:?} against ({x}, {y})"
        );
        assert!(p[0] % 2 == 0 && p[1] % 2 == 0, "{p:?}");
    }

    /// A curved wall in each of the four quadrants about a centre below and left of zero, and one
    /// about a centre above and right of it: every facet corner on its face is on the two-step
    /// lattice and within a step and radius (1/2 + 2^-70) / 2^40 of a step more of the true point
    /// on each axis (`exact::lattice_point`), coordinates below zero as above.
    #[test]
    fn curved_walls_in_every_quadrant_put_their_corners_on_the_nearest_even_step() {
        let quarter = std::f64::consts::FRAC_PI_2;
        for centre in [[-20_000 * MM, -30_000 * MM], [7_000 * MM, 9_000 * MM]] {
            let r = 5_000 * MM;
            let on_axis = |q: usize| -> [i64; 2] {
                let [x, y] = [[r, 0], [0, r], [-r, 0], [0, -r]][q % 4];
                [centre[0] + x, centre[1] + y]
            };
            for q in 0..4 {
                let arc =
                    ArcLine::new(centre, r, (on_axis(q), on_axis(q + 1)), Turn::Left).unwrap();
                let rho = 5_150 * MM;
                let angles = arc.facet_angles(rho);
                let n = angles.len() - 1;
                // The bound, read in floating point only to check it: a step, rho 2^-41 and its
                // 2^-110, and a millionth of a step for the check's own cosine.
                let bound = 1.0 + rho as f64 * (0.5 + 2.0_f64.powi(-70)) / 2.0_f64.powi(40) + 1e-6;
                for (k, theta) in angles.iter().enumerate() {
                    let p = arc.point(rho, theta).unwrap();
                    assert!(p[0] % 2 == 0 && p[1] % 2 == 0, "{p:?}");
                    let t = q as f64 * quarter + k as f64 * quarter / n as f64;
                    let true_x = centre[0] as f64 + rho as f64 * t.cos();
                    let true_y = centre[1] as f64 + rho as f64 * t.sin();
                    assert!(
                        (p[0] as f64 - true_x).abs() <= bound
                            && (p[1] as f64 - true_y).abs() <= bound,
                        "quadrant {q}, corner {k}: {p:?} against ({true_x}, {true_y})"
                    );
                }
            }
        }
    }
}
