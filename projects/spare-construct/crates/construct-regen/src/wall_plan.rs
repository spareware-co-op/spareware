//! A layered wall in plan (job 4.1, CON-A4-F2-P1): where each of its layer faces lies on the
//! kernel's grid, read from the filled recipe of a `wall.layered`. Both builders ([`crate::kernel`]
//! and [`crate::stand_in`]) and hosting ([`crate::hosting`]) read a layered wall through this one
//! module, so they cannot disagree on where a face is.
//!
//! The wall's reference line runs from `start` to `end`, in grid steps of the element's frame
//! (the model's plan less its placement). Walking it that way, its exterior is on the right, as
//! for the old box. A face `o` steps to the right of the line (to the left when `o` is negative)
//! runs from `start + R(o)` to `end + R(o)`, where `R(o)` is the true offset
//! `o * (dy, -dx) / L` (`L` the line's length) with each coordinate rounded to the nearest grid
//! step, a half away from zero ([`Plan::across`]).
//!
//! That is the one place a corner is rounded, and each face is rounded once: both its ends move by
//! the same whole vector, so the face stays exactly parallel to the line, two layers that meet
//! share their face bit for bit, and every layer's strip is a parallelogram on grid points. A
//! parallelogram with an area is strictly convex, so the kernel's exact prism takes its extrusion
//! (geom-solidcore's `extrude`: a hole-free, level, straight-up, strictly convex profile goes to
//! `make.prism`). The bound: each coordinate of a corner is within half a step (78.125 nm) of the
//! true point; the tests pin it. A wall along an axis has no rounding at all.
//!
//! Numbers: exact integers throughout. The nearest step to `o * c / L` is found by comparing
//! squares, `(2m - 1)^2 * L^2` against `(2 * o * c)^2`, in 256-bit products of two 128-bit
//! numbers; no float is used. Every coordinate and offset is within the kernel's grid,
//! `2^40 - 1` steps of the origin ([`LIMIT`]), which keeps every product in range.
//!
//! The filled recipe ([`Layered::of`]): `start` and `end`, each `[x, y]` as construct-params'
//! stored lengths; `height`, a stored length (a whole number of millimetres also reads, as a
//! top tie the old box way); `layers`, from the exterior face to the interior face, each with its
//! `function`, `material`, and its two faces' offsets from the reference line, `exterior` and
//! `interior`, as stored lengths, positive toward the exterior side. The regenerator fills them
//! from the wall's type (construct-regen's `walls`). When the wall meets others, `joins` too
//! ([`Joints`], derived from construct-walls' join rule by construct-regen's `joins`, job 5.1):
//! each layer's pieces once its joints are made, which the kernel builder extrudes in place of the
//! layer's strip, and the whole wall's outline. Every corner there is the crossing of two layer
//! faces: along the plan's axes, or on whole ratios, a grid point with no rounding; at any other
//! angle (job 6.1) the true crossing rounded once to the grid.
//!
//! A layer may say `extends` (`top`, `bottom` or `both`, construct-walls' [`Extends`]): it runs past
//! the wall's top or base by the wall's own `extension` (`{"base":<length>,"top":<length>}`, each
//! a stored length, left out at 0: the other program's Base and Top Extension Distance, job
//! 28.35), which the builders read as [`Extension`]. A layer that extends nowhere, or a wall with
//! no extension, is built from its base to its top as before.
//!
//! When it wraps (job 6.1), `wrap` too ([`Wrap`], filled by construct-regen's `walls` from the
//! wall type and the wall's own choice): its wrapping at free ends and at inserts, each layer's
//! wraps flag and the core's two boundaries. The free ends' turned layers are among the joined
//! pieces; the builder turns the layers at inserts.
//!
//! Depends on construct-model (recipes), construct-params (the stored length) and
//! construct-walls (the wrapping choices). Nothing here is interim: the rounding rule is the
//! kernel's grid's, and an exact kernel takes the same corners.

use construct_model::geometry::{GeometryError, Recipe};
use construct_params::{Length, Value};
use construct_walls::{AtEnds, AtInserts, Extends, WallEnd};
use serde_json::Value as Json;

/// The operation of a layered wall.
pub const OP: &str = "wall.layered";

/// The farthest a coordinate or an offset may be from the origin, in grid steps: the kernel's
/// grid, `2^40 - 1` steps (171.8 km on `Q0`).
pub const LIMIT: i64 = 1_099_511_627_775;

/// The owner of Spare Construct's own operations.
const OWN: &str = "construct";

fn fault(code: &str, message: impl Into<String>) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message: message.into(),
    }
}

fn too_big() -> GeometryError {
    fault("TooBig", "a length is beyond the kernel's grid")
}

/// `steps` of the building grid to the nearest whole millimetre, a half away from zero, and
/// whether that is exact: how a placement or a display in whole millimetres holds a corner of a
/// layered wall, which need not lie on one.
#[must_use]
pub fn nearest_mm(steps: i64) -> (i64, bool) {
    let per = Length::STEPS_PER_MM;
    let floor = steps.checked_div_euclid(per).unwrap_or(0);
    let rest = steps.checked_rem_euclid(per).unwrap_or(0);
    // 0 <= rest < 6,400, so twice it is well within an i64.
    let twice = rest.saturating_mul(2);
    let up = twice > per || (twice == per && floor >= 0);
    (if up { floor.saturating_add(1) } else { floor }, rest == 0)
}

/// Whether `recipe` is a layered wall's.
#[must_use]
pub fn is_layered(recipe: &Recipe) -> bool {
    recipe.owner == OWN && recipe.op == OP
}

/// A layered wall's line as its record holds it, `start` and `end` in grid steps of its frame,
/// read without filling anything: how the walls that meet are found.
#[must_use]
pub fn line_of(recipe: &Recipe) -> Option<([i64; 2], [i64; 2])> {
    if !is_layered(recipe) {
        return None;
    }
    let args = &recipe.args;
    Some((
        point(args.get("start"), "start").ok()?,
        point(args.get("end"), "end").ok()?,
    ))
}

/// The 256-bit product of two 128-bit numbers, as its high and low halves.
fn wide(a: u128, b: u128) -> (u128, u128) {
    const LOW: u128 = u64::MAX as u128;
    let (a1, a0) = (a.wrapping_shr(64), a & LOW);
    let (b1, b0) = (b.wrapping_shr(64), b & LOW);
    // Each partial product is of two numbers under 2^64, so under 2^128; each sum below is of
    // three numbers under 2^64, or of a number under 2^128 less what was carried out of it.
    let (p00, p01, p10, p11) = (
        a0.wrapping_mul(b0),
        a0.wrapping_mul(b1),
        a1.wrapping_mul(b0),
        a1.wrapping_mul(b1),
    );
    let mid = p00
        .wrapping_shr(64)
        .wrapping_add(p01 & LOW)
        .wrapping_add(p10 & LOW);
    let low = (p00 & LOW) | (mid & LOW).wrapping_shl(64);
    let high = p11
        .wrapping_add(p01.wrapping_shr(64))
        .wrapping_add(p10.wrapping_shr(64))
        .wrapping_add(mid.wrapping_shr(64));
    (high, low)
}

/// Whether `m - 1/2 <= q / sqrt(dd)`, asked of the squares: `(2m - 1)^2 * dd <= (2q)^2`, where
/// `target` is `(2q)^2`. Every `m` here is at most `2^40 + 1`, so `(2m - 1)^2` is under `2^84`.
fn reached(m: u128, dd: u128, target: (u128, u128)) -> bool {
    if m == 0 {
        return true;
    }
    let x = m.wrapping_mul(2).wrapping_sub(1);
    wide(x.wrapping_mul(x), dd) <= target
}

/// The nearest whole number to `o * c / sqrt(dd)`, a half away from zero, where `c * c <= dd`
/// (so the answer is at most `|o|` in size) and `|o|`, `|c|` are within [`LIMIT`].
pub(crate) fn nearest(o: i64, c: i64, dd: u128) -> i64 {
    let q = u128::from(o.unsigned_abs()).wrapping_mul(u128::from(c.unsigned_abs()));
    let two_q = q.wrapping_mul(2);
    let target = wide(two_q, two_q);
    // `reached(lo)` holds and `reached(hi)` does not: the answer is at most |o|.
    let (mut lo, mut hi) = (0_u128, u128::from(o.unsigned_abs()).wrapping_add(1));
    while hi.wrapping_sub(lo) > 1 {
        let mid = lo.wrapping_add(hi.wrapping_sub(lo).wrapping_shr(1));
        if reached(mid, dd, target) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    // At most |o|, which is within LIMIT, so it is an i64.
    let size = i64::try_from(lo).unwrap_or(i64::MAX);
    if (o < 0) == (c < 0) || size == 0 {
        size
    } else {
        size.wrapping_neg()
    }
}

pub(crate) fn within(value: i64) -> Result<i64, GeometryError> {
    if value.unsigned_abs() > LIMIT.unsigned_abs() {
        return Err(too_big());
    }
    Ok(value)
}

pub(crate) fn add2(a: [i64; 2], b: [i64; 2]) -> Result<[i64; 2], GeometryError> {
    let [ax, ay] = a;
    let [bx, by] = b;
    Ok([
        within(ax.checked_add(bx).ok_or_else(too_big)?)?,
        within(ay.checked_add(by).ok_or_else(too_big)?)?,
    ])
}

pub(crate) fn less2(a: [i64; 2], b: [i64; 2]) -> Result<[i64; 2], GeometryError> {
    let [ax, ay] = a;
    let [bx, by] = b;
    Ok([
        ax.checked_sub(bx).ok_or_else(too_big)?,
        ay.checked_sub(by).ok_or_else(too_big)?,
    ])
}

/// `a . b`, the dot product of two plan vectors, each within twice [`LIMIT`].
pub(crate) fn dot(a: [i64; 2], b: [i64; 2]) -> i128 {
    let [ax, ay] = a;
    let [bx, by] = b;
    // Each product is under 2^82 in size, so the sum is an i128.
    i128::from(ax)
        .wrapping_mul(i128::from(bx))
        .wrapping_add(i128::from(ay).wrapping_mul(i128::from(by)))
}

/// `a x b`, the cross product of two plan vectors, each within twice [`LIMIT`].
pub(crate) fn cross(a: [i64; 2], b: [i64; 2]) -> i128 {
    let [ax, ay] = a;
    let [bx, by] = b;
    // Each product is under 2^82 in size, so the difference is an i128.
    i128::from(ax)
        .wrapping_mul(i128::from(by))
        .wrapping_sub(i128::from(ay).wrapping_mul(i128::from(bx)))
}

/// Which way a wall along an axis runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Along +x.
    PlusX,
    /// Along -x.
    MinusX,
    /// Along +y.
    PlusY,
    /// Along -y.
    MinusY,
}

impl Axis {
    /// Its unit direction.
    #[must_use]
    pub fn unit(self) -> [i64; 2] {
        match self {
            Axis::PlusX => [1, 0],
            Axis::MinusX => [-1, 0],
            Axis::PlusY => [0, 1],
            Axis::MinusY => [0, -1],
        }
    }

    /// The plan's axis it runs along: 0 for x, 1 for y.
    #[must_use]
    pub fn index(self) -> usize {
        match self {
            Axis::PlusX | Axis::MinusX => 0,
            Axis::PlusY | Axis::MinusY => 1,
        }
    }
}

/// A wall's reference line in plan, from its start to its end, in grid steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    start: [i64; 2],
    end: [i64; 2],
    d: [i64; 2],
    dd: u128,
}

impl Plan {
    /// The line from `start` to `end`.
    ///
    /// # Errors
    ///
    /// `ZeroLength` when they are the same point; `TooBig` for a point beyond the grid.
    pub fn new(start: [i64; 2], end: [i64; 2]) -> Result<Plan, GeometryError> {
        for c in start.into_iter().chain(end) {
            within(c)?;
        }
        let d = less2(end, start)?;
        if d == [0, 0] {
            return Err(fault(
                "ZeroLength",
                "a wall's start and end are the same point: it has no length",
            ));
        }
        let [dx, dy] = d;
        let square =
            |v: i64| u128::from(v.unsigned_abs()).wrapping_mul(u128::from(v.unsigned_abs()));
        // Each square is under 2^82, so their sum is a u128.
        let dd = square(dx).wrapping_add(square(dy));
        Ok(Plan { start, end, d, dd })
    }

    /// Where it starts.
    #[must_use]
    pub fn start(&self) -> [i64; 2] {
        self.start
    }

    /// Where it ends.
    #[must_use]
    pub fn end(&self) -> [i64; 2] {
        self.end
    }

    /// The vector from its start to its end.
    #[must_use]
    pub fn direction(&self) -> [i64; 2] {
        self.d
    }

    /// The axis it runs along, when it runs along one.
    #[must_use]
    pub fn axis(&self) -> Option<Axis> {
        match self.d {
            [x, 0] if x > 0 => Some(Axis::PlusX),
            [x, 0] if x < 0 => Some(Axis::MinusX),
            [0, y] if y > 0 => Some(Axis::PlusY),
            [0, y] if y < 0 => Some(Axis::MinusY),
            _ => None,
        }
    }

    /// Its length in steps, when it runs along an axis (then it is whole).
    #[must_use]
    pub fn axis_length(&self) -> Option<i64> {
        self.axis().map(|_| {
            let [x, y] = self.d;
            x.unsigned_abs()
                .max(y.unsigned_abs())
                .try_into()
                .unwrap_or(i64::MAX)
        })
    }

    /// `R(o)`: the true offset of a face `offset` steps to the right of the line, each coordinate
    /// rounded to the nearest step, a half away from zero. The one place a corner is rounded.
    ///
    /// # Errors
    ///
    /// `TooBig` for an offset beyond the grid.
    pub fn across(&self, offset: i64) -> Result<[i64; 2], GeometryError> {
        within(offset)?;
        let [dx, dy] = self.d;
        Ok([
            nearest(offset, dy, self.dd),
            nearest(offset, dx.checked_neg().ok_or_else(too_big)?, self.dd),
        ])
    }

    /// The face `offset` steps to the right of the line: from its start's corner to its end's.
    ///
    /// # Errors
    ///
    /// `TooBig` for a corner beyond the grid.
    pub fn face(&self, offset: i64) -> Result<[[i64; 2]; 2], GeometryError> {
        let r = self.across(offset)?;
        Ok([add2(self.start, r)?, add2(self.end, r)?])
    }

    /// The strip between the faces `a` and `b` steps to the right of the line, its four corners
    /// counter-clockwise seen from above, and its area in square steps, exactly: a parallelogram's
    /// area is the size of the cross product of its sides.
    ///
    /// # Errors
    ///
    /// `Degenerate` for a strip with no area on the grid (its two faces round to one line), and
    /// `TooBig` for a corner beyond the grid.
    pub fn strip(&self, a: i64, b: i64) -> Result<([[i64; 2]; 4], u128), GeometryError> {
        let (ra, rb) = (self.across(a)?, self.across(b)?);
        let side = less2(rb, ra)?;
        let turn = cross(self.d, side);
        let corners = [
            add2(self.start, ra)?,
            add2(self.end, ra)?,
            add2(self.end, rb)?,
            add2(self.start, rb)?,
        ];
        let corners = match turn.signum() {
            1 => corners,
            -1 => {
                let [p0, p1, p2, p3] = corners;
                [p0, p3, p2, p1]
            }
            _ => {
                return Err(fault(
                    "Degenerate",
                    "a layer is too thin to have an area on the kernel's grid at this angle",
                ));
            }
        };
        Ok((corners, turn.unsigned_abs()))
    }
}

/// One layer of a layered wall, as its filled recipe gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strip {
    /// What it does, in construct-walls' words (`structure`, `finish`, ...).
    pub function: String,
    /// What it is made of, by material ID.
    pub material: String,
    /// Its exterior face's offset from the reference line, in steps, positive toward the exterior.
    pub exterior: i64,
    /// Its interior face's offset, the same way.
    pub interior: i64,
    /// Its own join priority where it is not its function's (construct-walls'
    /// [`construct_walls::Layer::priority`]); `None`: its function's.
    pub priority: Option<u8>,
    /// Where it runs past the wall's top or base by the wall's [`Extension`].
    pub extends: Extends,
}

impl Strip {
    /// Its priority at a join: its own where it has one, else its function's; none for a
    /// membrane, or a function construct-walls does not name.
    #[must_use]
    pub fn join_priority(&self) -> Option<u8> {
        let function: Option<construct_walls::Function> =
            serde_json::from_value(Json::String(self.function.clone())).ok();
        self.priority
            .or(function.and_then(construct_walls::Function::priority))
    }

    /// How thick it is, in steps.
    #[must_use]
    pub fn thickness(&self) -> u64 {
        self.exterior.abs_diff(self.interior)
    }
}

/// A layered wall, as its filled recipe gives it: its line, its height and its layers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layered {
    /// Its reference line.
    pub plan: Plan,
    /// How tall it is, from its base, in steps; above zero.
    pub height: i64,
    /// Its layers, from the exterior face to the interior face; one face of each is the next's.
    pub layers: Vec<Strip>,
    /// Its layers' shapes once its joints with the walls it meets are made, when any is
    /// ([`Joints`]); `None` builds each layer as its strip.
    pub joined: Option<Joints>,
    /// Its wrapping, when it wraps anything ([`Wrap`]).
    pub wrap: Option<Wrap>,
    /// Where the elements its top and base are attached to reach over it, when any is
    /// ([`Attachments`]); `None` builds it from its own base to its own top.
    pub attached: Option<Attachments>,
    /// How far its extending layers run past its top and its base ([`Extension`]).
    pub extension: Extension,
    /// Its Angle From Vertical, in angle units ([`SLANT`]); 0 upright.
    pub slant: i64,
    /// How far its base is above the level it turns about, in steps ([`SLANT_LIFT`]); 0 when it
    /// is upright or stands on the level.
    pub lift: i64,
    /// Where its type's layers change up its height (job 28.35), its regions
    /// ([`crate::wall_regions`]); none where each layer runs its whole height.
    pub regions: Vec<crate::wall_regions::Region>,
}

/// The recipe argument a wall's Angle From Vertical is kept in (job 28.32): a stored angle
/// (`angle:<units>`, construct-params' units of 1/9,000,000 of a degree), strictly between -90
/// and 90 degrees, left out for an upright wall. Read from the other program's 2027 (12 Dec 2026):
/// a positive angle leans the wall's top toward its interior, a negative one toward its exterior;
/// every level cut is the upright cut widened across by 1/cos(angle) from the location line, which
/// stays put at the base, and moved across by its height times tan(angle).
pub const SLANT: &str = "slant";

/// The argument the rebuild fills a slanted wall's recipe with (never stored): how far its base is
/// above the level it turns about, its Base Offset, a stored length. The other program turns a
/// slanted wall about its location line where it meets its base level, so a base 500 up at 10
/// degrees sits 88.2 across (read 12 Dec 2026 in its 2027); left out, the base is on the level.
pub const SLANT_LIFT: &str = "slant_lift";

/// A wall's Angle From Vertical from its recipe's [`SLANT`] argument, in angle units: 0 when it
/// is left out.
///
/// # Errors
///
/// `BadSlant` for anything but a stored angle strictly between -90 and 90 degrees, in the other
/// program's words for the range.
pub fn slant_of(value: Option<&Json>) -> Result<i64, GeometryError> {
    let Some(value) = value else {
        return Ok(0);
    };
    let quarter = construct_dimensions::trig::HALF_TURN / 2;
    match value.as_str().and_then(Value::from_stored) {
        Some(Value::Angle(angle)) if angle.units().unsigned_abs() < quarter.unsigned_abs() => {
            Ok(angle.units())
        }
        _ => Err(fault(
            "BadSlant",
            "slant is a stored angle: please enter a value between -90.0° and 90.0°",
        )),
    }
}

/// The recipe argument a wall's Base and Top Extension Distance are kept in (job 28.35):
/// `{"base":<length>,"top":<length>}`, each a stored length, left out at 0, and the argument left
/// out when both are. Stored with the wall, as its own values.
pub const EXTENSION: &str = "extension";

/// How far a wall's extending layers run past its top and its base, in steps: the other program's
/// Top and Base Extension Distance (read from its 2027, 12 Dec 2026). A layer unlocked at its top
/// ([`Extends::top`]) has its top `top` higher (lower where negative), one unlocked at its bottom
/// its bottom `base` higher; any value is taken, and a layer whose top comes to or below its
/// bottom is not built (it is gone, and nothing fills where it was).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extension {
    /// How far an extending layer's bottom is raised (lowered where negative).
    pub base: i64,
    /// How far an extending layer's top is raised (lowered where negative).
    pub top: i64,
}

impl Extension {
    /// How far `layer`'s bottom and top are raised: this wall's distances at the edges it is
    /// unlocked at, else 0.
    #[must_use]
    pub const fn of(&self, layer: &Strip) -> (i64, i64) {
        (
            if layer.extends.bottom() { self.base } else { 0 },
            if layer.extends.top() { self.top } else { 0 },
        )
    }

    /// A wall's extension from its recipe's [`EXTENSION`] argument: none when it is left out.
    ///
    /// # Errors
    ///
    /// `BadExtension` for anything but an object of `base` and `top`, each a stored length.
    pub fn read(value: Option<&Json>) -> Result<Self, GeometryError> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        let bad = || {
            fault(
                "BadExtension",
                "extension is {\"base\":<length>,\"top\":<length>}, each a stored length",
            )
        };
        let object = value.as_object().ok_or_else(bad)?;
        if object.keys().any(|key| key != "base" && key != "top") {
            return Err(bad());
        }
        let edge = |key: &str| match object.get(key) {
            None => Ok(0),
            Some(given) => stored_length(Some(given), "an extension distance"),
        };
        Ok(Self {
            base: edge("base")?,
            top: edge("top")?,
        })
    }
}

/// The filled recipe's argument listing where the elements a wall's top is attached to reach over
/// it (construct-regen's `attach` fills it).
pub const TOPS: &str = "tops";

/// The filled recipe's argument listing where the elements a wall's base is attached to reach
/// over it.
pub const BASES: &str = "bases";

/// Where the elements a wall's top and base are attached to reach over it (job 28.4), as its
/// filled recipe gives them (`tops` and `bases`, which construct-regen's `attach` fills from the
/// elements its record names): each element's outline and holes in plan, in grid steps of the
/// wall's frame, and the height it gives the wall there, in steps up from the wall's base. Each is
/// written `{"at":<stored length>,"holes":[[[x,y],...],...],"outline":[[x,y],...]}`, every
/// coordinate a stored length; `holes` only when it has one. A sloped face (a roof's underside)
/// gives its height as the plane through three points in place of `at`:
/// `"through":[[x,y,z],[x,y,z],[x,y,z]]`, each `z` up from the wall's base (piece A238).
/// construct-walls' `parts` parts each layer piece by them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachments {
    /// Each element the top is attached to, where it reaches.
    pub tops: Vec<construct_walls::Reach>,
    /// Each element the base is attached to, where it reaches.
    pub bases: Vec<construct_walls::Reach>,
}

/// The reaches of a filled `tops` or `bases` argument.
fn reaches(value: Option<&Json>, what: &str) -> Result<Vec<construct_walls::Reach>, GeometryError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let bad = |why: &str| fault("MissingArgument", format!("{what}: {why}"));
    let listed = value.as_array().ok_or_else(|| bad("not a list"))?;
    let ring = |value: Option<&Json>| -> Result<Vec<[i64; 2]>, GeometryError> {
        let corners = value
            .and_then(Json::as_array)
            .ok_or_else(|| bad("an outline is not a list of points"))?;
        if corners.len() < 3 {
            return Err(bad("an outline has fewer than three corners"));
        }
        corners
            .iter()
            .map(|corner| point(Some(corner), what))
            .collect()
    };
    let mut out = Vec::with_capacity(listed.len());
    for reach in listed {
        let object = reach
            .as_object()
            .ok_or_else(|| bad("a reach is not an object"))?;
        let holes = match object.get("holes") {
            None => Vec::new(),
            Some(Json::Array(holes)) => holes
                .iter()
                .map(|hole| ring(Some(hole)))
                .collect::<Result<_, _>>()?,
            Some(_) => return Err(bad("holes is not a list")),
        };
        let at = match object.get("through") {
            None => construct_walls::Height::Flat(stored_length(object.get("at"), what)?),
            Some(through) => {
                let points = through
                    .as_array()
                    .filter(|points| points.len() == 3)
                    .ok_or_else(|| bad("through is not three points"))?
                    .iter()
                    .map(|p| {
                        let xyz = p
                            .as_array()
                            .filter(|xyz| xyz.len() == 3)
                            .ok_or_else(|| bad("a point of through is not [x, y, z]"))?;
                        let mut out = [0_i64; 3];
                        for (slot, value) in out.iter_mut().zip(xyz) {
                            *slot = stored_length(Some(value), what)?;
                        }
                        Ok(out)
                    })
                    .collect::<Result<Vec<_>, GeometryError>>()?;
                let [a, b, c] = <[[i64; 3]; 3]>::try_from(points)
                    .map_err(|_| bad("through is not three points"))?;
                construct_walls::Height::plane([a, b, c])
                    .ok_or_else(|| bad("through's points lie on one upright plane"))?
            }
        };
        out.push(construct_walls::Reach {
            outer: ring(object.get("outline"))?,
            holes,
            at,
        });
    }
    Ok(out)
}

/// The attachments of a filled wall recipe, `None` when it has neither `tops` nor `bases`.
fn attachments_of(
    args: &std::collections::BTreeMap<String, Json>,
) -> Result<Option<Attachments>, GeometryError> {
    let tops = reaches(args.get(TOPS), "tops")?;
    let bases = reaches(args.get(BASES), "bases")?;
    Ok((!(tops.is_empty() && bases.is_empty())).then_some(Attachments { tops, bases }))
}

/// A layered wall's joints, as its filled recipe gives them (`joins`, which the regenerator fills
/// from construct-walls' join rule, job 5.1): each layer's pieces in plan and the whole wall's
/// outline, in grid steps of the element's frame. Each piece is strictly convex, counter-clockwise
/// seen from above, its corners on the grid; a layer with no thickness has none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joints {
    /// Each layer's pieces, from the exterior.
    pub layers: Vec<Vec<Vec<[i64; 2]>>>,
    /// The whole wall's outline, counter-clockwise.
    pub outline: Vec<[i64; 2]>,
    /// Among slanted walls (job 28.32, piece A254): the same at its top, where the walls' faces
    /// stand there, each piece's corners in the order of the same piece's at its base; `None` for
    /// joints among upright walls, the same at every height.
    pub top: Option<Box<Joints>>,
    /// Its solids' joints (job 28.1, piece A259): plain butts, as the other program builds a
    /// wall's solids and quantities (construct-walls' `solids`), where these joints are its
    /// plan's, cleaned by layer priority; `None` where they are the same as these (a curved wall).
    pub solid: Option<Box<Joints>>,
    /// The lines its plan strokes (piece A259, construct-walls' `plan_lines`): `None` where every
    /// edge is drawn (a slanted wall's, piece A259d; a curved wall's).
    pub lines: Option<Lines>,
    /// Where a wall of its joints has regions (job 28.35, piece A261), its joints band by band up
    /// its height ([`Band`], [`BANDS`]), the bands from its base to its top; none otherwise.
    pub bands: Vec<Band>,
}

/// One band of a wall's joints among walls whose type's layers change up their height (piece
/// A261): between two heights where no region of the walls at its joints begins or ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Band {
    /// Its bottom above the wall's base, in steps.
    pub from: i64,
    /// Its top above the wall's base, in steps; above its bottom.
    pub to: i64,
    /// What each of the wall's layers in the band is, from its exterior face: a region's index
    /// among the wall's regions, or for a wall without regions a layer's index.
    pub slots: Vec<usize>,
    /// Its joints in the band, one list of pieces for each of its slots, with its solids' and its
    /// plan's lines.
    pub joints: Joints,
}

/// One line the plan strokes, from one point to the other, in grid steps of the wall's frame.
pub type Stroke = [[i64; 2]; 2];

/// The lines a joined wall's plan strokes ([`LINES`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lines {
    /// For each layer, each of its pieces' strokes, in the order of [`Joints::layers`].
    pub layers: Vec<Vec<Vec<Stroke>>>,
    /// The whole outline's strokes: none between it and a wall joined to it.
    pub outline: Vec<Stroke>,
}

impl Joints {
    /// The joints its solids are built from: its [`Joints::solid`], else these.
    #[must_use]
    pub fn solids(&self) -> &Joints {
        self.solid.as_deref().unwrap_or(self)
    }
}

/// The argument a regenerator fills with a layered wall's joints. Derived, never stored.
pub const JOINS: &str = "joins";

/// Under [`JOINS`], the lines its plan strokes ([`Lines`]): `{"layers":[[[<stroke>...]...]...],
/// "outline":[<stroke>...]}`, each stroke two points. Derived, never stored.
pub const LINES: &str = "lines";

/// Under [`JOINS`], a wall's joints as its solids are joined ([`Joints::solid`]): `{"layers":
/// [[<piece>...]...],"outline":<polygon>}`, with its own [`TOP_JOINS`] among slanted walls.
/// Derived, never stored.
pub const SOLID_JOINS: &str = "solid";

/// Under [`JOINS`], a wall's joints at its top among slanted walls ([`Joints::top`]): `{"layers":
/// [[<piece>...]...],"outline":<polygon>}`. Derived, never stored.
pub const TOP_JOINS: &str = "top";

/// Under [`JOINS`], a wall's joints band by band where a wall of its joints has regions
/// ([`Joints::bands`], piece A261): `[{"from":<length>,"to":<length>,"slots":[k...],"layers":
/// [[<piece>...]...],"outline":<polygon>,"solid":...,"lines":...}...]`, each band's bottom and
/// top above the wall's base, the first from 0 and each from the one before's top to the wall's
/// height. Derived, never stored.
pub const BANDS: &str = "bands";

/// The argument a regenerator fills with a layered wall's wrapping, when it wraps anything:
/// `{"core":[e,i],"ends":<choice>,"inserts":<choice>,"layers":[<wraps>...],"off":[<end>...]}`,
/// `off` (the ends its wrapping is switched off at, start first) only when there are any and its
/// type wraps at ends. Derived, never stored.
pub const WRAP: &str = "wrap";

/// A layered wall's wrapping, as its filled recipe gives it ([`WRAP`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrap {
    /// At its free ends.
    pub ends: AtEnds,
    /// At its inserts.
    pub inserts: AtInserts,
    /// Each layer's flag: whether it wraps where its side wraps.
    pub layers: Vec<bool>,
    /// Its core: the layers `core.0..core.1`.
    pub core: (usize, usize),
    /// Its wrapping switched off at its start and at its end.
    pub off: [bool; 2],
}

/// The wrapping a filled `wrap` argument gives, checked against the wall's `count` layers.
fn wrap_of(value: Option<&Json>, count: usize) -> Result<Option<Wrap>, GeometryError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let bad = || {
        fault(
            "BadWrap",
            "its wrapping is not as its filled recipe writes it",
        )
    };
    let key = |name: &str| value.get(name).and_then(Json::as_str);
    let ends = key("ends").and_then(AtEnds::from_key).ok_or_else(bad)?;
    let inserts = key("inserts")
        .and_then(AtInserts::from_key)
        .ok_or_else(bad)?;
    let layers = value
        .get("layers")
        .and_then(Json::as_array)
        .ok_or_else(bad)?
        .iter()
        .map(Json::as_bool)
        .collect::<Option<Vec<bool>>>()
        .ok_or_else(bad)?;
    let core = match value
        .get("core")
        .and_then(Json::as_array)
        .map(Vec::as_slice)
    {
        Some([a, b]) => (
            usize::try_from(a.as_u64().ok_or_else(bad)?).map_err(|_| bad())?,
            usize::try_from(b.as_u64().ok_or_else(bad)?).map_err(|_| bad())?,
        ),
        _ => return Err(bad()),
    };
    if layers.len() != count || core.0 >= core.1 || core.1 > count {
        return Err(bad());
    }
    // The ends switched off, each once and start first, as the fill writes them.
    let mut off = [false; 2];
    if let Some(listed) = value.get("off") {
        let listed = listed.as_array().ok_or_else(bad)?;
        let mut last = None;
        for key in listed {
            let end = key.as_str().and_then(WallEnd::from_key).ok_or_else(bad)?;
            if listed.is_empty()
                || last.is_some_and(|before: WallEnd| before.index() >= end.index())
            {
                return Err(bad());
            }
            if let Some(slot) = off.get_mut(end.index()) {
                *slot = true;
            }
            last = Some(end);
        }
        if last.is_none() {
            return Err(bad());
        }
    }
    Ok(Some(Wrap {
        ends,
        inserts,
        layers,
        core,
        off,
    }))
}

/// Whether every corner of `corners` turns left: a strictly convex polygon, counter-clockwise.
pub(crate) fn convex(corners: &[[i64; 2]]) -> bool {
    let n = corners.len();
    n >= 3
        && (0..n).all(|at| {
            let pick = |k: usize| {
                at.checked_add(k)
                    .and_then(|i| i.checked_rem(n))
                    .and_then(|i| corners.get(i))
                    .copied()
            };
            match (pick(0), pick(1), pick(2)) {
                (Some(a), Some(b), Some(c)) => match (less2(b, a), less2(c, b)) {
                    (Ok(ab), Ok(bc)) => cross(ab, bc) > 0,
                    _ => false,
                },
                _ => false,
            }
        })
}

/// A polygon, a list of `[x, y]` points as stored lengths.
fn polygon(value: &Json, what: &str) -> Result<Vec<[i64; 2]>, GeometryError> {
    let listed = value.as_array().ok_or_else(|| {
        fault(
            "MissingArgument",
            format!("{what} must list its corners, each [x, y] as two stored lengths"),
        )
    })?;
    listed.iter().map(|p| point(Some(p), what)).collect()
}

/// The joints a filled `joins` argument gives, checked: one list of pieces per layer, none for a
/// layer with no thickness, each piece strictly convex and counter-clockwise; `None` for a wall
/// whose joins only say why it is not joined.
fn joints(value: Option<&Json>, layers: &[Strip]) -> Result<Option<Joints>, GeometryError> {
    let Some(listed) = value.and_then(|v| v.get("layers")) else {
        return Ok(None);
    };
    let bad = |why: String| fault("BadJoins", why);
    let listed = listed
        .as_array()
        .ok_or_else(|| bad("its joined layers must be a list".to_owned()))?;
    if listed.len() != layers.len() {
        return Err(bad(format!(
            "it has {} layers and {} joined",
            layers.len(),
            listed.len()
        )));
    }
    let mut out = Vec::with_capacity(listed.len());
    for (at, (pieces, layer)) in listed.iter().zip(layers).enumerate() {
        let pieces = pieces
            .as_array()
            .ok_or_else(|| bad(format!("layer {at}'s pieces must be a list")))?;
        let pieces = pieces
            .iter()
            .map(|p| polygon(p, "a joined layer's piece"))
            .collect::<Result<Vec<_>, _>>()?;
        if (layer.thickness() == 0) != pieces.is_empty() || !pieces.iter().all(|p| convex(p)) {
            return Err(bad(format!(
                "layer {at}'s pieces are not strictly convex polygons of a layer with a thickness"
            )));
        }
        out.push(pieces);
    }
    let outline = value
        .and_then(|v| v.get("outline"))
        .ok_or_else(|| bad("its joins have no outline".to_owned()))
        .and_then(|v| polygon(v, "a joined wall's outline"))?;
    if outline.len() < 3 {
        return Err(bad("its outline has fewer than three corners".to_owned()));
    }
    let top = match value.and_then(|v| v.get(TOP_JOINS)) {
        Some(top) => {
            Some(Box::new(joints(Some(top), layers)?.ok_or_else(|| {
                bad("its joints at its top have no layers".to_owned())
            })?))
        }
        None => None,
    };
    let solid = match value.and_then(|v| v.get(SOLID_JOINS)) {
        Some(solid) => {
            Some(Box::new(joints(Some(solid), layers)?.ok_or_else(|| {
                bad("its solids' joints have no layers".to_owned())
            })?))
        }
        None => None,
    };
    let lines = match value.and_then(|v| v.get(LINES)) {
        Some(listed) => Some(lines(listed, &out)?),
        None => None,
    };
    Ok(Some(Joints {
        layers: out,
        outline,
        top,
        solid,
        lines,
        bands: Vec::new(),
    }))
}

/// The [`Band`]s a filled `bands` argument gives (none where it is left out), checked: each band's
/// slots name a region of `regions`, or a layer of `layers` for a wall without regions, each once;
/// its joints are of those, as [`joints`] checks them; the bands run from 0 to `height`, each from
/// the one before's top.
fn bands(
    value: Option<&Json>,
    layers: &[Strip],
    regions: &[crate::wall_regions::Region],
    height: i64,
) -> Result<Vec<Band>, GeometryError> {
    let Some(listed) = value else {
        return Ok(Vec::new());
    };
    let bad = |why: String| fault("BadJoins", format!("its joints band by band: {why}"));
    let listed = listed
        .as_array()
        .ok_or_else(|| bad("they must be a list".to_owned()))?;
    let mut out: Vec<Band> = Vec::with_capacity(listed.len());
    for (at, band) in listed.iter().enumerate() {
        let from = stored_length(band.get("from"), "a band's bottom")?;
        let to = stored_length(band.get("to"), "a band's top")?;
        let follows = out.last().map_or(0, |before| before.to);
        if from != follows || to <= from || to > height {
            return Err(bad(format!(
                "band {at} does not run on from the one before, up the wall"
            )));
        }
        let slots = band
            .get("slots")
            .and_then(Json::as_array)
            .ok_or_else(|| bad(format!("band {at} has no slots")))?
            .iter()
            .map(|k| {
                k.as_u64()
                    .and_then(|k| usize::try_from(k).ok())
                    .ok_or_else(|| bad(format!("band {at}'s slots must be indices")))
            })
            .collect::<Result<Vec<usize>, _>>()?;
        let strips = slots
            .iter()
            .map(|&k| {
                if regions.is_empty() {
                    layers.get(k).cloned()
                } else {
                    regions.get(k).map(|r| r.strip.clone())
                }
                .ok_or_else(|| bad(format!("band {at} names slot {k}, which the wall has not")))
            })
            .collect::<Result<Vec<Strip>, _>>()?;
        let mut seen = slots.clone();
        seen.sort_unstable();
        seen.dedup();
        if seen.len() != slots.len() {
            return Err(bad(format!("band {at} names a slot twice")));
        }
        let joints =
            joints(Some(band), &strips)?.ok_or_else(|| bad(format!("band {at} has no layers")))?;
        out.push(Band {
            from,
            to,
            slots,
            joints,
        });
    }
    if out.last().is_some_and(|last| last.to != height) {
        return Err(bad("they do not reach the wall's top".to_owned()));
    }
    Ok(out)
}

/// The [`Lines`] a filled `lines` argument gives, checked against the joints' `pieces`: one list
/// per layer, one list of strokes per piece, each stroke two points.
fn lines(value: &Json, pieces: &[Vec<Vec<[i64; 2]>>]) -> Result<Lines, GeometryError> {
    let bad = |why: &str| fault("BadJoins", format!("its plan's lines: {why}"));
    let strokes = |v: &Json| -> Result<Vec<Stroke>, GeometryError> {
        v.as_array()
            .ok_or_else(|| bad("strokes must be a list"))?
            .iter()
            .map(|s| match polygon(s, "a stroke")?.as_slice() {
                &[a, b] => Ok([a, b]),
                _ => Err(bad("a stroke is two points")),
            })
            .collect()
    };
    let listed = value
        .get("layers")
        .and_then(Json::as_array)
        .ok_or_else(|| bad("no layers"))?;
    if listed.len() != pieces.len() {
        return Err(bad("not one list per layer"));
    }
    let mut layers = Vec::with_capacity(listed.len());
    for (per, mine) in listed.iter().zip(pieces) {
        let per = per
            .as_array()
            .ok_or_else(|| bad("a layer's must be a list"))?;
        if per.len() != mine.len() {
            return Err(bad("not one list per piece"));
        }
        layers.push(per.iter().map(strokes).collect::<Result<Vec<_>, _>>()?);
    }
    let outline = strokes(value.get("outline").ok_or_else(|| bad("no outline"))?)?;
    Ok(Lines { layers, outline })
}

/// A stored length's steps.
pub(crate) fn stored_length(value: Option<&Json>, what: &str) -> Result<i64, GeometryError> {
    let text = value.and_then(Json::as_str).ok_or_else(|| {
        fault(
            "MissingArgument",
            format!("{what} must be a stored length (length:q0:<steps>)"),
        )
    })?;
    match Value::from_stored(text) {
        Some(Value::Length(length)) => within(length.steps()),
        _ => Err(fault(
            "MissingArgument",
            format!("{what} is {text}, not a stored length"),
        )),
    }
}

/// A point, `[x, y]` as two stored lengths.
pub(crate) fn point(value: Option<&Json>, what: &str) -> Result<[i64; 2], GeometryError> {
    match value.and_then(Json::as_array).map(Vec::as_slice) {
        Some([x, y]) => Ok([stored_length(Some(x), what)?, stored_length(Some(y), what)?]),
        _ => Err(fault(
            "MissingArgument",
            format!("{what} must be a point: [x, y] as two stored lengths"),
        )),
    }
}

/// A height: a stored length, or a whole number of millimetres.
pub(crate) fn height(value: Option<&Json>) -> Result<i64, GeometryError> {
    let steps = match value {
        Some(Json::Number(mm)) => {
            let mm = mm.as_i64().ok_or_else(|| {
                fault(
                    "MissingArgument",
                    "height must be a whole number of millimetres",
                )
            })?;
            Length::checked_from_mm(mm).ok_or_else(too_big)?.steps()
        }
        other => stored_length(other, "height")?,
    };
    if steps <= 0 {
        return Err(fault(
            "TopBelowBase",
            "its top is at or below its base: a wall needs a height above zero",
        ));
    }
    within(steps)
}

fn text(
    object: &serde_json::Map<String, Json>,
    key: &str,
    at: usize,
) -> Result<String, GeometryError> {
    object
        .get(key)
        .and_then(Json::as_str)
        .map(str::to_owned)
        .ok_or_else(|| fault("MissingArgument", format!("layer {at} has no {key}")))
}

impl Layered {
    /// The layered wall a filled `wall.layered` recipe makes.
    ///
    /// # Errors
    ///
    /// `MissingArgument` for an argument that is not as the module header says, `Unfilled` for
    /// layers not yet read from the wall's type, `ZeroLength` for a line with no length,
    /// `TopBelowBase` for a height at or below zero, `BadLayers` for layers that do not run
    /// face to face one way across the wall or have no thickness between them, and `TooBig`
    /// beyond the grid.
    pub fn of(recipe: &Recipe) -> Result<Layered, GeometryError> {
        let args = &recipe.args;
        let plan = Plan::new(
            point(args.get("start"), "start")?,
            point(args.get("end"), "end")?,
        )?;
        let Body {
            height,
            layers,
            joined,
            wrap,
            extension,
            slant,
        } = Body::of(recipe)?;
        let attached = attachments_of(args)?;
        let lift = match args.get(SLANT_LIFT) {
            Some(lift) => stored_length(Some(lift), SLANT_LIFT)?,
            None => 0,
        };
        let regions = crate::wall_regions::read(args.get(crate::wall_regions::REGIONS), &layers)?;
        let mut joined = joined;
        if let Some(joints) = &mut joined {
            joints.bands = bands(
                args.get(JOINS).and_then(|j| j.get(BANDS)),
                &layers,
                &regions,
                height,
            )?;
        }
        let wall = Layered {
            plan,
            height,
            layers,
            joined,
            wrap,
            attached,
            extension,
            slant,
            lift,
            regions,
        };
        crate::wall_regions::holds(&wall)?;
        Ok(wall)
    }

    /// Where a face `offset` from its line upright cuts its base once it is slanted ([`SLANT`]):
    /// widened across by 1/cos of the angle about the line, which stays put where it meets the
    /// level the wall turns about, then, for a base lifted above that level ([`SLANT_LIFT`]),
    /// moved across by the lift times tan of the angle, toward the interior (less) for a positive
    /// one. The offset itself for an upright wall.
    ///
    /// # Errors
    ///
    /// `TooBig` beyond 64 bits.
    pub fn widened(&self, offset: i64) -> Result<i64, GeometryError> {
        if self.slant == 0 {
            return Ok(offset);
        }
        let (over, _) =
            construct_dimensions::trig::slant(offset, self.slant).ok_or_else(too_big)?;
        let (_, lifted) =
            construct_dimensions::trig::slant(self.lift, self.slant).ok_or_else(too_big)?;
        over.checked_sub(lifted).ok_or_else(too_big)
    }

    /// How far its top is moved across from its base in plan, in steps: its height times the
    /// tangent of its slant, toward its interior (left of its line) for a positive angle, as the
    /// other program's (read 12 Dec 2026); none for an upright wall.
    ///
    /// # Errors
    ///
    /// `TooBig` beyond the grid.
    pub fn lean(&self) -> Result<[i64; 2], GeometryError> {
        if self.slant == 0 {
            return Ok([0, 0]);
        }
        let (_, lean) =
            construct_dimensions::trig::slant(self.height, self.slant).ok_or_else(too_big)?;
        self.plan.across(lean.checked_neg().ok_or_else(too_big)?)
    }

    /// `ring`, in steps, moved across by the wall's [`Layered::lean`]: where a ring at its base is
    /// at its top, for a slanted wall joined with nothing (job 28.32).
    ///
    /// # Errors
    ///
    /// `TooBig` beyond the grid.
    pub fn leaned(&self, ring: &[[i64; 2]]) -> Result<Vec<[i64; 2]>, GeometryError> {
        let [dx, dy] = self.lean()?;
        ring.iter()
            .map(|&[x, y]| {
                Ok([
                    x.checked_add(dx).ok_or_else(too_big)?,
                    y.checked_add(dy).ok_or_else(too_big)?,
                ])
            })
            .collect()
    }

    /// What a slanted wall cannot have yet (job 28.32), refused in words naming the piece that
    /// builds it: hosting doors, windows or openings (`hosts`, A255), its top or base attached, or
    /// layers run past its top or base (A258). Nothing for an upright wall.
    ///
    /// # Errors
    ///
    /// `BadSlant` for any of those.
    pub fn slant_holds(&self, hosts: bool) -> Result<(), GeometryError> {
        if self.slant == 0 {
            return Ok(());
        }
        let refuse = |what: &str, piece: &str| {
            Err(fault(
                "BadSlant",
                format!("a slanted wall cannot have {what} yet (job 28.32, piece {piece})"),
            ))
        };
        if hosts {
            return refuse("doors, windows or openings", "A255");
        }
        if self.attached.is_some() {
            return refuse("its top or base attached", "A258");
        }
        if self.extension != Extension::default() {
            return refuse("layers run past its top or base", "A258");
        }
        Ok(())
    }

    /// The offsets of its two finish faces: the exterior face of its first layer and the interior
    /// face of its last.
    #[must_use]
    pub fn outer(&self) -> (i64, i64) {
        outer_of(&self.layers)
    }

    /// The line a slab's edge picked from this wall, or tied to it, runs along (Pick Walls, piece
    /// A244; a wall tie, piece A173): on its exterior side (`exterior`) or its interior one, on the
    /// core's face there (`on_core`, Extend into wall; `core` is its type's two core boundaries
    /// `[exterior, interior]` as layer indices, 0 the exterior finish face) or on the finish face,
    /// moved `offset` steps away from the wall, into the slab; from its start's end to its end's,
    /// in its own frame.
    ///
    /// # Errors
    ///
    /// `NoFace` for a core boundary its layers do not have; [`Plan::face`]'s.
    pub fn tied_face(
        &self,
        core: [usize; 2],
        exterior: bool,
        on_core: bool,
        offset: i64,
    ) -> Result<[[i64; 2]; 2], GeometryError> {
        let boundary = |at: usize| match self.layers.get(at) {
            Some(layer) => Some(layer.exterior),
            None => self.layers.last().map(|layer| layer.interior),
        };
        let (exterior_face, interior_face) = self.outer();
        let face = match (exterior, on_core) {
            (false, true) => boundary(core[1]),
            (false, false) => Some(interior_face),
            (true, true) => boundary(core[0]),
            (true, false) => Some(exterior_face),
        };
        // Away from the wall: toward the exterior (up the offsets) on the exterior side.
        let moved = face.and_then(|at| {
            if exterior {
                at.checked_add(offset)
            } else {
                at.checked_sub(offset)
            }
        });
        let at = moved.ok_or_else(|| fault("NoFace", "The wall has no face there."))?;
        self.plan.face(at)
    }

    /// The face `offset` steps to the right of its line as its joints shape it (CON-A4-F6-P2): from
    /// the first to the last corner of its joined outline within a step of that face's line, along
    /// the line, so a joint that lengthens or shortens the face at a corner does the same to it;
    /// the bare face ([`Plan::face`]) when it is not joined or fewer than two corners lie on it.
    ///
    /// # Errors
    ///
    /// `TooBig` for a corner beyond the grid.
    pub fn joined_face(&self, offset: i64) -> Result<[[i64; 2]; 2], GeometryError> {
        let bare = self.plan.face(offset)?;
        let Some(joints) = &self.joined else {
            return Ok(bare);
        };
        let [start, end] = bare;
        let d = less2(end, start)?;
        let reach = u128::from(d[0].unsigned_abs().max(d[1].unsigned_abs()));
        let mut first: Option<(i128, [i64; 2])> = None;
        let mut last: Option<(i128, [i64; 2])> = None;
        for corner in &joints.outline {
            let from_start = less2(*corner, start)?;
            if cross(d, from_start).unsigned_abs() > reach {
                continue;
            }
            let along = dot(d, from_start);
            if first.is_none_or(|(least, _)| along < least) {
                first = Some((along, *corner));
            }
            if last.is_none_or(|(most, _)| along > most) {
                last = Some((along, *corner));
            }
        }
        match (first, last) {
            (Some((from, near)), Some((to, far))) if from < to => Ok([near, far]),
            _ => Ok(bare),
        }
    }

    /// How thick it is, in steps.
    #[must_use]
    pub fn thickness(&self) -> u64 {
        let (a, b) = self.outer();
        a.abs_diff(b)
    }
}

/// The offsets of the two finish faces of `layers`: the exterior face of the first and the
/// interior face of the last.
#[must_use]
pub fn outer_of(layers: &[Strip]) -> (i64, i64) {
    (
        layers.first().map_or(0, |l| l.exterior),
        layers.last().map_or(0, |l| l.interior),
    )
}

/// What a filled wall recipe holds besides its line: its height, its layers, its joined pieces
/// and its wrapping, read and checked as [`Layered::of`] reads them. The curved wall
/// ([`crate::arc`]) reads its own the same way, so the two cannot differ on a layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
    /// How tall it is, from its base, in steps; above zero.
    pub height: i64,
    /// Its layers, from the exterior face to the interior face.
    pub layers: Vec<Strip>,
    /// Its layers' joined pieces, when filled.
    pub joined: Option<Joints>,
    /// Its wrapping, when it wraps anything.
    pub wrap: Option<Wrap>,
    /// How far its extending layers run past its top and its base.
    pub extension: Extension,
    /// Its Angle From Vertical, in angle units; 0 upright.
    pub slant: i64,
}

impl Body {
    /// The height, layers, joined pieces and wrapping of a filled wall recipe.
    ///
    /// # Errors
    ///
    /// As [`Layered::of`], for everything but the line.
    pub fn of(recipe: &Recipe) -> Result<Body, GeometryError> {
        let args = &recipe.args;
        let height = height(args.get("height"))?;
        let listed = match args.get("layers") {
            Some(Json::Array(listed)) => listed,
            Some(Json::Object(_)) => {
                return Err(fault(
                    "Unfilled",
                    "its layers are read from its wall type, which was not read before building",
                ));
            }
            _ => {
                return Err(fault(
                    "MissingArgument",
                    "layers must list the wall's layers",
                ));
            }
        };
        let mut layers = Vec::with_capacity(listed.len());
        for (at, layer) in listed.iter().enumerate() {
            let object = layer
                .as_object()
                .ok_or_else(|| fault("MissingArgument", format!("layer {at} is not an object")))?;
            layers.push(Strip {
                function: text(object, "function", at)?,
                material: text(object, "material", at)?,
                exterior: stored_length(object.get("exterior"), "a layer's exterior")?,
                interior: stored_length(object.get("interior"), "a layer's interior")?,
                priority: match object.get("priority") {
                    None => None,
                    Some(given) => Some(
                        given
                            .as_u64()
                            .and_then(|p| u8::try_from(p).ok())
                            .filter(|p| (1..=5).contains(p))
                            .ok_or_else(|| {
                                fault("BadLayers", format!("layer {at}'s priority is not 1 to 5"))
                            })?,
                    ),
                },
                extends: match object.get("extends") {
                    None => Extends::None,
                    Some(given) => given
                        .as_str()
                        .and_then(Extends::from_key)
                        .filter(|extends| !extends.is_none())
                        .ok_or_else(|| {
                            fault(
                                "BadLayers",
                                format!("layer {at}'s extends is not top, bottom or both"),
                            )
                        })?,
                },
            });
        }
        let bad = |why: String| fault("BadLayers", why);
        let (Some(first), Some(last)) = (layers.first(), layers.last()) else {
            return Err(bad("a wall has at least one layer".to_owned()));
        };
        if first.exterior == last.interior {
            return Err(bad("its layers have no thickness between them".to_owned()));
        }
        let outward = first.exterior > last.interior;
        for (at, layer) in layers.iter().enumerate() {
            let one_way = if outward {
                layer.exterior >= layer.interior
            } else {
                layer.exterior <= layer.interior
            };
            if !one_way {
                return Err(bad(format!(
                    "layer {at} runs the other way across the wall"
                )));
            }
            if let Some(next) = layers.get(at.saturating_add(1))
                && next.exterior != layer.interior
            {
                return Err(bad(format!(
                    "layer {} does not start where layer {at} ends",
                    at.saturating_add(1)
                )));
            }
        }
        let joined = joints(args.get(JOINS), &layers)?;
        let wrap = wrap_of(args.get(WRAP), layers.len())?;
        let extension = Extension::read(args.get(EXTENSION))?;
        let slant = slant_of(args.get(SLANT))?;
        Ok(Body {
            height,
            layers,
            joined,
            wrap,
            extension,
            slant,
        })
    }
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
    use serde_json::json;

    /// A joined face runs from the first to the last corner of the joined outline within a step
    /// of the face's line, along it: the corners in any order, the first listed of two level
    /// along it kept, a corner a step off counted, and the bare face where one corner or none
    /// lies on it.
    #[test]
    fn a_joined_face_runs_between_the_outlines_corners_on_it() {
        let face = |outline: Vec<[i64; 2]>| {
            let wall = Layered {
                plan: Plan::new([0, 0], [1000, 0]).unwrap(),
                height: 10,
                layers: Vec::new(),
                joined: Some(Joints {
                    layers: Vec::new(),
                    outline,
                    top: None,
                    solid: None,
                    lines: None,
                    bands: Vec::new(),
                }),
                wrap: None,
                attached: None,
                extension: Extension::default(),
                slant: 0,
                lift: 0,
                regions: Vec::new(),
            };
            // 100 steps right of a line along +x: y = -100.
            wall.joined_face(100).unwrap()
        };
        let (start, end) = ([-50, -100], [1100, -100]);
        // The last corner along it listed first.
        assert_eq!(
            face(vec![end, [1100, 100], [-50, 100], start]),
            [start, end]
        );
        // Two corners level along it at each end: the first listed of each.
        assert_eq!(
            face(vec![start, [-50, -101], end, [1100, -99]]),
            [start, end]
        );
        // A corner a step off the line is on it.
        assert_eq!(
            face(vec![start, [1100, -99], [1100, 100]]),
            [start, [1100, -99]]
        );
        // One corner on it, or none: the bare face.
        let bare = [[0, -100], [1000, -100]];
        assert_eq!(face(vec![[500, -100], [1000, 100], [0, 100]]), bare);
        assert_eq!(face(vec![[0, 100], [1000, 100]]), bare);
    }

    /// A 3-4-5 wall's faces are exact: the offsets are whole steps.
    #[test]
    fn a_face_of_a_wall_on_whole_ratios_is_exact() {
        let plan = Plan::new([0, 0], [3000, 4000]).unwrap();
        // The right of (3, 4) is (4, -3) / 5.
        assert_eq!(plan.across(500).unwrap(), [400, -300]);
        assert_eq!(plan.across(-500).unwrap(), [-400, 300]);
        assert_eq!(plan.face(500).unwrap(), [[400, -300], [3400, 3700]]);
    }

    /// Along an axis, a face is the line moved by its offset exactly: to the right of +x is -y.
    #[test]
    fn a_face_of_a_wall_along_an_axis_is_its_offset() {
        let x = Plan::new([100, 200], [10_100, 200]).unwrap();
        assert_eq!(x.axis(), Some(Axis::PlusX));
        assert_eq!(x.axis_length(), Some(10_000));
        assert_eq!(x.across(80_000).unwrap(), [0, -80_000]);
        let minus_y = Plan::new([0, 0], [0, -7]).unwrap();
        assert_eq!(minus_y.axis(), Some(Axis::MinusY));
        assert_eq!(minus_y.across(3).unwrap(), [-3, 0]);
        assert_eq!(Plan::new([0, 0], [1, 1]).unwrap().axis(), None);
    }

    /// The bound: every corner is within half a step of the true point, on every direction tried,
    /// and a half rounds away from zero.
    #[test]
    fn a_corner_is_within_half_a_step_of_the_true_point() {
        let directions = [
            [1, 1],
            [7, 3],
            [-5, 11],
            [6_400_000, 1],
            [-1_234_567, -7_654_321],
            [123_456_789, 98_765],
            [1, -1_000_000_000],
        ];
        for d in directions {
            let plan = Plan::new([0, 0], d).unwrap();
            let length = ((d[0] as f64).powi(2) + (d[1] as f64).powi(2)).sqrt();
            for offset in [1_i64, 2, 3, 80_000, 576_000, -737_280, 64_000_000] {
                let [x, y] = plan.across(offset).unwrap();
                let tx = offset as f64 * d[1] as f64 / length;
                let ty = -(offset as f64) * d[0] as f64 / length;
                assert!(
                    (x as f64 - tx).abs() <= 0.5 + 1e-6,
                    "{d:?} {offset}: {x} vs {tx}"
                );
                assert!(
                    (y as f64 - ty).abs() <= 0.5 + 1e-6,
                    "{d:?} {offset}: {y} vs {ty}"
                );
            }
        }
        // On (6, 8), R(1) is (0.8, -0.6): each to its nearest step, (1, -1).
        let plan = Plan::new([0, 0], [6, 8]).unwrap();
        assert_eq!(plan.across(1).unwrap(), [1, -1]);
        assert_eq!(plan.across(-1).unwrap(), [-1, 1]);
        // (1, 1) at offset 1: (0.7071, -0.7071) -> (1, -1).
        let plan = Plan::new([0, 0], [1, 1]).unwrap();
        assert_eq!(plan.across(1).unwrap(), [1, -1]);
    }

    /// Neighbouring strips share their face exactly, each is a parallelogram counter-clockwise
    /// from above, and the areas add up to the whole strip's.
    #[test]
    fn strips_share_their_faces_and_their_areas_add_up() {
        let plan = Plan::new([1000, -2000], [64_001_000, 25_598_000]).unwrap();
        let faces = [368_000_i64, 288_000, 32_000, -288_000, -368_000];
        let mut sum = 0_u128;
        for pair in faces.windows(2) {
            let (corners, area) = plan.strip(pair[0], pair[1]).unwrap();
            let [p0, p1, p2, p3] = corners;
            assert_eq!(less2(p1, p0).unwrap(), less2(p2, p3).unwrap());
            assert!(cross(less2(p1, p0).unwrap(), less2(p2, p1).unwrap()) > 0);
            sum += area;
        }
        let (_, whole) = plan.strip(faces[0], faces[4]).unwrap();
        assert_eq!(sum, whole);
        let (corners, _) = plan.strip(288_000, 32_000).unwrap();
        let (next, _) = plan.strip(32_000, -288_000).unwrap();
        let shared = plan.face(32_000).unwrap();
        assert!(corners.contains(&shared[0]) && corners.contains(&shared[1]));
        assert!(next.contains(&shared[0]) && next.contains(&shared[1]));
    }

    #[test]
    fn a_line_with_no_length_or_off_the_grid_is_refused() {
        assert_eq!(Plan::new([5, 5], [5, 5]).unwrap_err().code, "ZeroLength");
        assert_eq!(
            Plan::new([0, 0], [LIMIT + 1, 0]).unwrap_err().code,
            "TooBig"
        );
        let plan = Plan::new([0, 0], [LIMIT, LIMIT]).unwrap();
        assert_eq!(plan.across(LIMIT + 1).unwrap_err().code, "TooBig");
        assert!(plan.across(LIMIT).is_ok());
        let thin = Plan::new([0, 0], [1, 1]).unwrap();
        assert_eq!(thin.strip(1, 1).unwrap_err().code, "Degenerate");
    }

    fn recipe(args: serde_json::Value) -> Recipe {
        Recipe::construct(OP, serde_json::from_value(args).unwrap())
    }

    fn q0(steps: i64) -> String {
        Value::Length(Length::from_steps(steps)).stored()
    }

    /// A filled recipe reads as written; layers must run face to face, one way across.
    #[test]
    fn a_filled_recipe_reads_its_line_height_and_layers() {
        let layer = |f: &str, a: i64, b: i64| json!({ "function": f, "material": "m", "exterior": q0(a), "interior": q0(b) });
        let args = json!({
            "start": [q0(0), q0(0)],
            "end": [q0(25_600_000), q0(0)],
            "height": q0(17_280_000),
            "layers": [layer("finish", 368_000, 288_000), layer("structure", 288_000, -368_000)],
        });
        let wall = Layered::of(&recipe(args.clone())).unwrap();
        assert_eq!(wall.height, 17_280_000);
        assert_eq!(wall.layers.len(), 2);
        assert_eq!(wall.outer(), (368_000, -368_000));
        assert_eq!(wall.thickness(), 736_000);
        let mut mm = args.clone();
        mm["height"] = json!(2700);
        assert_eq!(Layered::of(&recipe(mm)).unwrap().height, 17_280_000);
        let mut low = args.clone();
        low["height"] = json!(q0(0));
        assert_eq!(Layered::of(&recipe(low)).unwrap_err().code, "TopBelowBase");
        let mut unfilled = args.clone();
        unfilled["layers"] = json!({ "wall": "type" });
        assert_eq!(Layered::of(&recipe(unfilled)).unwrap_err().code, "Unfilled");
        let mut gap = args.clone();
        gap["layers"] = json!([
            layer("finish", 368_000, 288_000),
            layer("structure", 280_000, 0)
        ]);
        assert_eq!(Layered::of(&recipe(gap)).unwrap_err().code, "BadLayers");
        let mut back = args;
        back["layers"] = json!([layer("finish", 0, 10), layer("structure", 10, -20)]);
        assert_eq!(Layered::of(&recipe(back)).unwrap_err().code, "BadLayers");
    }

    /// A layer's `extends` and the wall's `extension` (job 28.35) are read as written, each
    /// distance left out at 0, and anything else is refused; a layer moves only at the edges it
    /// is unlocked at.
    #[test]
    fn a_layers_extends_and_the_walls_extension_are_read() {
        let layer = |f: &str, a: i64, b: i64| json!({ "function": f, "material": "m", "exterior": q0(a), "interior": q0(b) });
        let mut args = json!({
            "start": [q0(0), q0(0)],
            "end": [q0(25_600_000), q0(0)],
            "height": q0(17_280_000),
            "layers": [layer("finish", 100, 50), layer("structure", 50, -50), layer("finish", -50, -100)],
        });
        let plain = Layered::of(&recipe(args.clone())).unwrap();
        assert_eq!(plain.extension, Extension::default());
        assert!(plain.layers.iter().all(|l| l.extends == Extends::None));
        args["layers"][0]["extends"] = json!("top");
        args["layers"][1]["extends"] = json!("both");
        args["layers"][2]["extends"] = json!("bottom");
        args["extension"] = json!({ "base": q0(-300), "top": q0(400) });
        let wall = Layered::of(&recipe(args.clone())).unwrap();
        assert_eq!(
            wall.extension,
            Extension {
                base: -300,
                top: 400
            }
        );
        let lifts: Vec<(i64, i64)> = wall.layers.iter().map(|l| wall.extension.of(l)).collect();
        assert_eq!(lifts, [(0, 400), (-300, 400), (-300, 0)]);
        assert_eq!(plain.extension.of(&wall.layers[1]), (0, 0));
        let mut top_only = args.clone();
        top_only["extension"] = json!({ "top": q0(7) });
        assert_eq!(
            Layered::of(&recipe(top_only)).unwrap().extension,
            Extension { base: 0, top: 7 }
        );
        for bad in [json!("none"), json!("up"), json!(true)] {
            let mut wrong = args.clone();
            wrong["layers"][0]["extends"] = bad.clone();
            let refused = Layered::of(&recipe(wrong)).unwrap_err();
            assert_eq!(refused.code, "BadLayers", "{bad}");
            assert_eq!(
                refused.message,
                "layer 0's extends is not top, bottom or both"
            );
        }
        for bad in [
            json!(5),
            json!([q0(1)]),
            json!({ "side": q0(1) }),
            json!({ "top": q0(1), "up": q0(1) }),
        ] {
            let mut wrong = args.clone();
            wrong["extension"] = bad.clone();
            assert_eq!(
                Layered::of(&recipe(wrong)).unwrap_err().code,
                "BadExtension",
                "{bad}"
            );
        }
        let mut wrong = args;
        wrong["extension"] = json!({ "top": "400" });
        assert_eq!(
            Layered::of(&recipe(wrong)).unwrap_err().code,
            "MissingArgument"
        );
    }
}
