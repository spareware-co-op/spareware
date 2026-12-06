//! A curtain grid laid on a flat face that is not a straight wall's line: each sloped or level
//! face of a roof whose type is a sloped glazing type (CON-A4-F6-P2, piece A124). The grid, its
//! panels and its mullions are a curtain wall's ([`Curtain::grid`]), laid on the face's own plane
//! and cut to the face's edges; nothing here lays out a line of its own.
//!
//! **The face's frame** ([`FaceFrame`]). A face rises from a line in plan (a roof plane from its
//! eaves) at a slope, a level face at none. In its frame, `u` runs along that line the positive
//! way of its plan axis (so the faces either side of a ridge set out their lines from the same
//! end, and a gable's glazing bars meet at its ridge), and `v` runs up the face, both true lengths
//! in the face's plane. A face whose line runs off the plan's x and y axes is refused
//! ([`CurtainError::FaceOffAxis`]): there a point of the face is not one rounding from exact
//! values. The grid's own frame `(p, q)` is the face's turned by the type's turn
//! ([`CurtainSpec::turn`]) from `u` toward `v`: anticlockwise seen from outside where `v` lies to
//! the left of `u` in plan and clockwise where it lies to the right, so the two slopes of a gable
//! are turned as mirror images across its ridge. Its vertical lines stand at distances `p` and
//! run up the face (along `q`), its horizontal lines stand at heights `q`. A turn is taken as the whole vector [`construct_dimensions::trig::point_at`] gives at
//! `2^40` steps (a multiple of 45 degrees exactly), so the grid's direction is within `2^-40` of
//! a radian of the turn: under 0.006 of a step across a kilometre.
//!
//! **Onto the grid, once.** Each corner of the face (a grid point of the model, on its plane to
//! within half a step) is put into the grid's frame as the nearest step to its exact place there
//! (with a turn, its `v` first, so within a step and a quarter); every point the grid makes is a
//! whole step in that frame (a line's place exactly, where it crosses an edge the nearest step);
//! and each is put into the model once, each coordinate the nearest step to its exact place,
//! worked as `± sqrt(num / den)` of whole numbers (`crate::exact`), a half away from zero, as a
//! point at an angle is (note CON-A4-F3-P1-any-angle, decision 2). A face's own corner goes back
//! to the very grid point it came from.
//!
//! **The rules** ([`lay`]):
//!
//! - **Lines.** The face's outline in the grid's frame is boxed by its lowest and highest `p` and
//!   `q`; the type's layouts are laid on that box as on a curtain wall of its size
//!   ([`crate::Layout::lines`]), measured from its low corner: justified at the start, from the
//!   face's low end along it and from its eaves up it. Each interior line is drawn where it
//!   crosses the face.
//! - **Borders.** A face's borders are its own edges, not the box's. A **verge**, an edge that
//!   runs straight up the face in plan (square to its eaves), takes the type's border mullion at
//!   its start where it stands at the face's low end along its eaves (the outline, anticlockwise
//!   seen from outside, runs down it) and at its end where it stands at the high end (the outline
//!   runs up it); an edge the outline runs the positive way along (an eaves) takes its foot's,
//!   and any other edge (a ridge, a hip, at whatever angle) its head's, whichever way the grid is
//!   turned. A type whose borders are alike each way puts one profile on every verge and one on
//!   every other edge. Each border mullion stands inside the face on its edge, its
//!   width square to the edge, and two meet at a corner on its mitre: the line from the face's
//!   corner to where their inner faces meet. So at a **hip** or a **ridge** (and a valley) each
//!   face's border mullion stands inside its own face, and the two meet over the fold; one mullion
//!   across a fold is a corner mullion, job 14.1c. An edge whose inner face would run backwards
//!   (a ridge shorter than the hips' borders leave it, on a hip roof all but square) drops out:
//!   its neighbours meet below it and its border is the triangle up to it; where the edges left
//!   are fewer than three, or two neighbours run parallel, the face has no room inside.
//! - **Panels and interior mullions** are the curtain wall's on the box (crossings as its type
//!   says), each cut to the face inside its border mullions. A piece of a cell or of a mullion
//!   whose area is less than the model's tolerance (0.01 mm) times its longest side is no panel
//!   and no mullion. A door panel is refused ([`CurtainError::DoorOnFace`]), and so is a face
//!   whose outline holds no area ([`CurtainError::BadFace`]).
//! - **Solids** ([`FaceGrid::solids`]). Each glazed or solid panel and each mullion is its outline
//!   on the face, moved upright to its inner face and rising upright to its outer face, its
//!   thickness or depth square to the face carried upright as a roof's layers are (the nearest step
//!   to `t sqrt(1 + s^2)` for slope `s`, note CON-A4-F4-P3). So the solids of two faces meet in the
//!   upright plane over their fold and never overlap, and every face of a solid is flat: an
//!   outline whose corners, each rounded, are not on one plane is cut into triangles from its
//!   first corner, as a roof's pieces are. A mullion that runs up a slope is square to the glass;
//!   one that runs across it is cut plumb, its depth square to the glass its profile's. A piece
//!   whose corners, each rounded into the model, hold no area in plan is no solid.
//!
//! Everything is exact on construct-params' grid but for the roundings named; areas are exact
//! from the rounded corners. Depends on construct-dimensions (the turn's direction), num-bigint,
//! num-rational and num-traits. Nothing here is interim.

use crate::edits::Edits;
use crate::error::CurtainError;
use crate::exact::{self, big, frac, nearest, over_root, root, times_root};
use crate::grid::Direction;
use crate::layout::{Curtain, Part};
use crate::length::{self, TOLERANCE, ZERO};
use crate::spec::{CurtainSpec, Mullions, Panel, PanelKind, Profile, Slot};
use construct_materials::MaterialId;
use construct_params::{Angle, Area, Length, Slope};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::Signed;
use std::cmp::Ordering;

/// How long the whole vector of a turned grid's direction is, in steps: `2^40`.
const DIRECTION_RADIUS: i64 = 1 << 40;

/// Where a face lies in the model: the line it rises from and how steeply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceFrame {
    /// A grid point on the line the face rises from.
    origin: [i64; 3],
    /// The way `u` runs in plan: `+x` or `+y`.
    along: [i64; 2],
    /// The way the face rises in plan, square to `along`.
    up: [i64; 2],
    /// Its slope's rise, at or above zero.
    rise: i64,
    /// Its slope's run, above zero.
    run: i64,
}

/// `v` as a unit along a plan axis; `None` off the axes or of no length.
fn unit_axis(v: [i64; 2]) -> Option<[i64; 2]> {
    match v {
        [x, 0] if x != 0 => Some([x.signum(), 0]),
        [0, y] if y != 0 => Some([0, y.signum()]),
        _ => None,
    }
}

impl FaceFrame {
    /// The frame of a face that rises from the line through `origin` running along `eaves` in
    /// plan, toward `up` in plan (square to it), at `slope`; a level face for none.
    ///
    /// # Errors
    /// [`CurtainError::FaceOffAxis`] for an `eaves` or an `up` off the plan's axes;
    /// [`CurtainError::BadFace`] for an `up` not square to the eaves, or a slope that falls.
    pub fn new(
        origin: [i64; 3],
        eaves: [i64; 2],
        up: [i64; 2],
        slope: Option<Slope>,
    ) -> Result<FaceFrame, CurtainError> {
        let eaves = unit_axis(eaves).ok_or(CurtainError::FaceOffAxis)?;
        let up = unit_axis(up).ok_or(CurtainError::FaceOffAxis)?;
        let [ex, ey] = eaves;
        let along = [ex.abs(), ey.abs()];
        if (ex == 0) == (up[0] == 0) {
            return Err(CurtainError::BadFace(
                "the way it rises is not square to the line it rises from".to_owned(),
            ));
        }
        let (rise, run) = slope.map_or((0, 1), |s| (s.rise(), s.run()));
        if rise < 0 {
            return Err(CurtainError::BadFace(
                "a face rises from the line it is set out from".to_owned(),
            ));
        }
        Ok(FaceFrame {
            origin,
            along,
            up,
            rise,
            run,
        })
    }
}

/// A face a grid is laid on: its name (a roof's slope by the edge it rises from), its frame, and
/// its outline, a convex polygon of grid points anticlockwise seen from its outer side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    /// Its name, in keys and refusals.
    pub name: String,
    /// Its frame.
    pub frame: FaceFrame,
    /// Its corners.
    pub outline: Vec<[i64; 3]>,
}

/// A grid line of a face, where it crosses the face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceLine {
    /// Its direction.
    pub direction: Direction,
    /// Where it stands from the box's low corner, in the grid's frame.
    pub at: Length,
    /// Its two ends, where it leaves the face, in the model.
    pub ends: [[i64; 3]; 2],
}

/// A panel of a face: its cell cut to the face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FacePanel {
    /// Its key within the roof: `panel.<face>.<p>.<q>`, its cell's low corner in the grid's frame.
    pub key: String,
    /// Its cell's low corner from the box's low corner: along `p`, then `q`.
    pub at: [Length; 2],
    /// Its outline in the grid's frame, anticlockwise, in steps.
    pub outline: Vec<[i64; 2]>,
    /// Its area on the face.
    pub area: Area,
    /// What it holds.
    pub panel: Panel,
}

/// A mullion of a face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceMullion {
    /// Its key within the roof: `mullion.<face>.v.<p>.<from>`, `mullion.<face>.h.<q>.<from>` on a
    /// grid line, `mullion.<face>.edge.<k>` on the face's edge `k`.
    pub key: String,
    /// The direction of its grid line; `None` on a border.
    pub direction: Option<Direction>,
    /// Its outline in the grid's frame, anticlockwise, in steps.
    pub outline: Vec<[i64; 2]>,
    /// Its length: along its line inside the face, or its edge's.
    pub length: Length,
    /// Its profile.
    pub profile: Profile,
}

/// A solid of a face: its pieces, each a flat outline at its inner face in the model, and the
/// upright vector each rises by to its outer face; the pieces are united in their order, each
/// sharing a side with one before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceSolid {
    /// What it is.
    pub part: Part,
    /// Its key within the roof.
    pub key: String,
    /// Its material.
    pub material: MaterialId,
    /// Its flat pieces, each anticlockwise seen from above.
    pub pieces: Vec<Vec<[i64; 3]>>,
    /// What each piece rises by.
    pub by: [i64; 3],
    /// Its thickness or depth, square to the face.
    pub thickness: Length,
}

/// How a face's frame and its grid's turn put points into and out of the grid's frame.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Map {
    frame: FaceFrame,
    /// The grid's direction in the face's frame, a whole vector.
    turn: [i64; 2],
    /// Its square length.
    turn_square: BigInt,
    /// `rise^2 + run^2`.
    slope_square: BigInt,
}

/// The whole vector a turn is taken as: exact at 0 and 45 degrees either way.
fn direction(turn: Angle) -> Result<[i64; 2], CurtainError> {
    let units = turn.units();
    let eighth = Angle::UNITS_PER_DEGREE
        .checked_mul(45)
        .ok_or(CurtainError::OutOfRange)?;
    if units == 0 {
        return Ok([1, 0]);
    }
    if units.checked_rem(eighth) == Some(0) {
        return Ok([1, units.signum()]);
    }
    construct_dimensions::trig::point_at([0, 0], DIRECTION_RADIUS, units)
        .ok_or(CurtainError::OutOfRange)
}

/// `a - b` for points, checked.
fn minus(a: i64, b: i64) -> Result<i64, CurtainError> {
    a.checked_sub(b).ok_or(CurtainError::OutOfRange)
}

/// `a + b`, checked.
fn plus(a: i64, b: i64) -> Result<i64, CurtainError> {
    a.checked_add(b).ok_or(CurtainError::OutOfRange)
}

impl Map {
    fn new(frame: FaceFrame, turn: Angle) -> Result<Map, CurtainError> {
        let turn = direction(turn)?;
        let [cx, cy] = turn;
        let square = |a: i64, b: i64| {
            let (a, b) = (big(a), big(b));
            #[allow(
                clippy::arithmetic_side_effects,
                reason = "arbitrary-precision whole numbers, which never overflow"
            )]
            let sum = &a * &a + &b * &b;
            sum
        };
        Ok(Map {
            frame,
            turn,
            turn_square: square(cx, cy),
            slope_square: square(frame.rise, frame.run),
        })
    }

    /// Whether the grid is not turned: the grid's frame is the face's, exactly.
    fn straight(&self) -> bool {
        self.turn == [1, 0]
    }

    /// A model point's place in the grid's frame, each coordinate the nearest step.
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "arbitrary-precision whole numbers, which never overflow"
    )]
    fn to_grid(&self, point: [i64; 3]) -> Result<[i64; 2], CurtainError> {
        let FaceFrame {
            origin, along, up, ..
        } = self.frame;
        let rel = [minus(point[0], origin[0])?, minus(point[1], origin[1])?];
        let dot = |w: [i64; 2]| big(rel[0]) * big(w[0]) + big(rel[1]) * big(w[1]);
        let u = exact::small(&dot(along)).ok_or(CurtainError::OutOfRange)?;
        let v = times_root(&dot(up), &self.slope_square, &big(self.frame.run))
            .ok_or(CurtainError::OutOfRange)?;
        if self.straight() {
            return Ok([u, v]);
        }
        let [cx, cy] = self.turn;
        let p = big(u) * big(cx) + big(v) * big(cy);
        let q = big(v) * big(cx) - big(u) * big(cy);
        Ok([
            over_root(&p, &self.turn_square).ok_or(CurtainError::OutOfRange)?,
            over_root(&q, &self.turn_square).ok_or(CurtainError::OutOfRange)?,
        ])
    }

    /// A point of the grid's frame in the model, each coordinate the nearest step.
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "arbitrary-precision whole numbers, which never overflow"
    )]
    fn to_model(&self, at: [i64; 2]) -> Result<[i64; 3], CurtainError> {
        let FaceFrame {
            origin,
            along,
            up,
            rise,
            run,
        } = self.frame;
        let [p, q] = at;
        let [cx, cy] = self.turn;
        let u = big(p) * big(cx) - big(q) * big(cy);
        let v = big(p) * big(cy) + big(q) * big(cx);
        let out = || CurtainError::OutOfRange;
        let along_by = over_root(&u, &self.turn_square).ok_or_else(out)?;
        let across = &self.turn_square * &self.slope_square;
        let v_square = &v * &v;
        let up_by = root(v.sign(), &(&v_square * big(run) * big(run)), &across).ok_or_else(out)?;
        let rise_by =
            root(v.sign(), &(&v_square * big(rise) * big(rise)), &across).ok_or_else(out)?;
        let step = |o: i64, a: i64, b: i64| -> Result<i64, CurtainError> {
            let by = along_by
                .checked_mul(a)
                .and_then(|x| up_by.checked_mul(b).and_then(|y| x.checked_add(y)))
                .ok_or_else(out)?;
            plus(o, by)
        };
        Ok([
            step(origin[0], along[0], up[0])?,
            step(origin[1], along[1], up[1])?,
            plus(origin[2], rise_by)?,
        ])
    }

    /// How far upright a length square to the face is: `a sqrt(1 + s^2)`, the nearest step.
    fn lift(&self, a: Length) -> Result<i64, CurtainError> {
        times_root(&big(a.steps()), &self.slope_square, &big(self.frame.run))
            .ok_or(CurtainError::OutOfRange)
    }
}

/// Corner `k` of `n`, going round.
fn round_of(k: usize, n: usize) -> usize {
    k.checked_rem(n).unwrap_or(0)
}

/// The corner after `k` of `n`, going round.
fn next_of(k: usize, n: usize) -> usize {
    round_of(k.checked_add(1).unwrap_or(0), n)
}

/// The corner before `k` of `n`, going round.
fn before_of(k: usize, n: usize) -> usize {
    round_of(
        k.checked_add(n).and_then(|i| i.checked_sub(1)).unwrap_or(0),
        n,
    )
}

/// `(a - o) x (b - o)`, in 128 bits.
fn cross(o: [i64; 2], a: [i64; 2], b: [i64; 2]) -> Result<i128, CurtainError> {
    let d = |p: [i64; 2], k: usize| -> Result<i128, CurtainError> {
        let (p, o) = (
            p.get(k).copied().unwrap_or(0),
            o.get(k).copied().unwrap_or(0),
        );
        i128::from(p)
            .checked_sub(i128::from(o))
            .ok_or(CurtainError::OutOfRange)
    };
    let (ax, ay, bx, by) = (d(a, 0)?, d(a, 1)?, d(b, 0)?, d(b, 1)?);
    ax.checked_mul(by)
        .and_then(|l| ay.checked_mul(bx).and_then(|r| l.checked_sub(r)))
        .ok_or(CurtainError::OutOfRange)
}

/// Twice a polygon's area, anticlockwise positive.
fn twice_area(poly: &[[i64; 2]]) -> Result<i128, CurtainError> {
    let mut sum = 0_i128;
    for (a, b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        sum = sum
            .checked_add(cross([0, 0], *a, *b)?)
            .ok_or(CurtainError::OutOfRange)?;
    }
    Ok(sum)
}

/// A polygon without repeated corners and without corners on a straight line between their
/// neighbours.
fn cleaned(poly: Vec<[i64; 2]>) -> Result<Vec<[i64; 2]>, CurtainError> {
    let mut out = poly;
    loop {
        let n = out.len();
        if n < 3 {
            return Ok(out);
        }
        let mut drop = None;
        for k in 0..n {
            let prev = out.get(before_of(k, n)).copied();
            let here = out.get(k).copied();
            let next = out.get(next_of(k, n)).copied();
            let (Some(prev), Some(here), Some(next)) = (prev, here, next) else {
                continue;
            };
            if here == next || cross(prev, here, next)? == 0 {
                drop = Some(k);
                break;
            }
        }
        match drop {
            Some(k) => {
                out.remove(k);
            }
            None => return Ok(out),
        }
    }
}

/// Whether a piece is wide enough to keep: its area at least the model's tolerance times its
/// longest side.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision whole numbers, which never overflow"
)]
fn wide_enough(poly: &[[i64; 2]]) -> Result<bool, CurtainError> {
    let twice = twice_area(poly)?;
    if poly.len() < 3 || twice <= 0 {
        return Ok(false);
    }
    let mut longest = BigInt::from(0);
    for (a, b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        let dx = big(minus(b[0], a[0])?);
        let dy = big(minus(b[1], a[1])?);
        longest = longest.max(&dx * &dx + &dy * &dy);
    }
    let twice = BigInt::from(twice);
    let tol = big(TOLERANCE.steps());
    Ok(&twice * &twice >= BigInt::from(4) * &tol * &tol * longest)
}

/// A point of fractions.
type Exact = [BigRational; 2];

/// Which side of the line `from` to `to` a point is on: above zero on its left.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision fractions, which never overflow"
)]
fn side(from: [i64; 2], to: [i64; 2], x: &Exact) -> BigRational {
    let [fx, fy] = from.map(frac);
    let ex = frac(to[0]) - &fx;
    let ey = frac(to[1]) - &fy;
    let [px, py] = x;
    ex * (py - fy) - ey * (px - fx)
}

/// `a + (b - a) * t`.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision fractions, which never overflow"
)]
fn between(a: &Exact, b: &Exact, t: &BigRational) -> Exact {
    let [ax, ay] = a;
    let [bx, by] = b;
    [ax + (bx - ax) * t, ay + (by - ay) * t]
}

/// The part of a convex polygon `subject` on the left of every edge of the convex polygon
/// `window` (anticlockwise), exactly (Sutherland and Hodgman's clipping, 1974).
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision fractions, which never overflow; a crossing's sides differ"
)]
fn clipped(subject: Vec<Exact>, window: &[[i64; 2]]) -> Vec<Exact> {
    let mut out = subject;
    for (from, to) in window.iter().zip(window.iter().cycle().skip(1)) {
        let input = std::mem::take(&mut out);
        let Some(mut prev) = input.last().cloned() else {
            return out;
        };
        let mut side_prev = side(*from, *to, &prev);
        for here in input {
            let side_here = side(*from, *to, &here);
            let inside_here = !side_here.is_negative();
            let inside_prev = !side_prev.is_negative();
            if inside_here != inside_prev {
                let t = &side_prev / (&side_prev - &side_here);
                out.push(between(&prev, &here, &t));
            }
            if inside_here {
                out.push(here.clone());
            }
            prev = here;
            side_prev = side_here;
        }
    }
    out
}

/// The part of the segment `a` to `b` inside the convex polygon `window`, as the fractions of the
/// way along it where it enters and leaves; `None` outside.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision fractions, which never overflow; a crossing's sides differ"
)]
fn segment_in(a: &Exact, b: &Exact, window: &[[i64; 2]]) -> Option<[BigRational; 2]> {
    let mut low = frac(0);
    let mut high = frac(1);
    for (from, to) in window.iter().zip(window.iter().cycle().skip(1)) {
        let (sa, sb) = (side(*from, *to, a), side(*from, *to, b));
        match (sa.is_negative(), sb.is_negative()) {
            (true, true) => return None,
            (false, false) => {}
            (true, false) => low = low.max(&sa / (&sa - &sb)),
            (false, true) => high = high.min(&sa / (&sa - &sb)),
        }
    }
    (low < high).then_some([low, high])
}

/// An exact point to the nearest grid point.
fn rounded(x: &Exact) -> Result<[i64; 2], CurtainError> {
    let [a, b] = x;
    Ok([
        nearest(a).ok_or(CurtainError::OutOfRange)?,
        nearest(b).ok_or(CurtainError::OutOfRange)?,
    ])
}

/// A rectangle of the grid's frame cut to `window`, each corner the nearest step; `None` when
/// what is left is too narrow to keep.
fn cut(rect: [[i64; 2]; 2], window: &[[i64; 2]]) -> Result<Option<Vec<[i64; 2]>>, CurtainError> {
    let [[p0, p1], [q0, q1]] = rect;
    let subject: Vec<Exact> = [[p0, q0], [p1, q0], [p1, q1], [p0, q1]]
        .iter()
        .map(|c| c.map(frac))
        .collect();
    let exact = clipped(subject, window);
    let mut poly = Vec::with_capacity(exact.len());
    for x in &exact {
        poly.push(rounded(x)?);
    }
    let poly = cleaned(poly)?;
    Ok(wide_enough(&poly)?.then_some(poly))
}

/// A length in steps from a fraction of steps, the nearest step.
fn steps_of(q: &BigRational) -> Result<Length, CurtainError> {
    nearest(q)
        .map(Length::from_steps)
        .ok_or(CurtainError::OutOfRange)
}

/// The part `share` (from and to, as fractions of the way along) of a run from `run[0]` to
/// `run[1]`, the nearest step.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision fractions, which never overflow"
)]
fn part_of(run: [Length; 2], share: &[BigRational; 2]) -> Result<Length, CurtainError> {
    let [low, high] = run;
    let whole = frac(
        length::difference(high, low)
            .ok_or(CurtainError::OutOfRange)?
            .steps(),
    );
    let [t0, t1] = share;
    steps_of(&((t1 - t0) * whole))
}

/// A corner of a face: its place in the grid's frame and the model point it came from.
type Corner = ([i64; 2], [i64; 3]);

/// How far a polygon reaches along the way a line of `direction` runs: its highest `q` less its
/// lowest for a vertical line, its `p` for a horizontal one.
fn reach(poly: &[[i64; 2]], direction: Direction) -> Result<Length, CurtainError> {
    let along = |c: &[i64; 2]| match direction {
        Direction::Vertical => c[1],
        Direction::Horizontal => c[0],
    };
    let low = poly
        .iter()
        .map(along)
        .min()
        .ok_or(CurtainError::OutOfRange)?;
    let high = poly
        .iter()
        .map(along)
        .max()
        .ok_or(CurtainError::OutOfRange)?;
    Ok(Length::from_steps(minus(high, low)?))
}

/// The face's outline in the grid's frame, anticlockwise, with the model point each corner came
/// from.
fn outline_in_grid(face: &Face, map: &Map) -> Result<Vec<Corner>, CurtainError> {
    let mut corners: Vec<Corner> = Vec::with_capacity(face.outline.len());
    for point in &face.outline {
        let at = map.to_grid(*point)?;
        if corners.last().is_some_and(|(last, _)| *last == at) {
            continue;
        }
        corners.push((at, *point));
    }
    // A last corner that closes the outline on its first goes (one corner alone has no area
    // whether it goes or not).
    if corners.first().map(|c| c.0) == corners.last().map(|c| c.0) {
        corners.pop();
    }
    let bad = |why: &str| CurtainError::BadFace(format!("face {}: {why}", face.name));
    let flat: Vec<[i64; 2]> = corners.iter().map(|c| c.0).collect();
    match twice_area(&flat)?.cmp(&0) {
        Ordering::Less => corners.reverse(),
        Ordering::Equal => return Err(bad("it has no area")),
        Ordering::Greater => {}
    }
    // Corners on a straight line between their neighbours are not corners of the face.
    let kept = cleaned(corners.iter().map(|c| c.0).collect())?;
    corners.retain(|c| kept.contains(&c.0));
    if corners.len() < 3 {
        return Err(bad("it has no area"));
    }
    let flat: Vec<[i64; 2]> = corners.iter().map(|c| c.0).collect();
    let n = flat.len();
    for k in 0..n {
        let (Some(a), Some(b), Some(c)) = (
            flat.get(k),
            flat.get(next_of(k, n)),
            flat.get(next_of(next_of(k, n), n)),
        ) else {
            continue;
        };
        if cross(*a, *b, *c)? <= 0 {
            return Err(bad(
                "it is not convex (a roof plane with an inside corner is laid out later)",
            ));
        }
    }
    Ok(corners)
}

/// Where the inner faces of the border mullions on two neighbouring edges meet: the edges `a0` to
/// `a1` and `b0` to `b1`, each moved inside by its whole vector; `None` for parallel edges.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision fractions, which never overflow; the denominator is not zero"
)]
fn meeting(a: [[i64; 2]; 2], b: [[i64; 2]; 2]) -> Result<Option<[i64; 2]>, CurtainError> {
    let [a0, a1] = a.map(|p| p.map(frac));
    let [b0, b1] = b.map(|p| p.map(frac));
    let ea = [&a1[0] - &a0[0], &a1[1] - &a0[1]];
    let eb = [&b1[0] - &b0[0], &b1[1] - &b0[1]];
    let denominator = &ea[0] * &eb[1] - &ea[1] * &eb[0];
    if exact::is_zero(&denominator) {
        return Ok(None);
    }
    let gap = [&b0[0] - &a0[0], &b0[1] - &a0[1]];
    let s = (&gap[0] * &eb[1] - &gap[1] * &eb[0]) / denominator;
    rounded(&between(&a0, &a1, &s)).map(Some)
}

/// An edge of a polygon in the grid's frame: from one corner to the next.
type Edge = [[i64; 2]; 2];

/// Edge `k` of a polygon: from its corner `k` to the next.
fn edge_of(outline: &[[i64; 2]], k: usize) -> [[i64; 2]; 2] {
    let count = outline.len();
    let from = outline.get(round_of(k, count)).copied().unwrap_or_default();
    let to = outline.get(next_of(k, count)).copied().unwrap_or_default();
    [from, to]
}

/// The border each edge of a face takes, as the module header says: a verge (its corners in the
/// model at the same place along the face's eaves, so that in plan it runs straight up the face)
/// its start's or its end's, by the way the outline runs up or down it in plan; another edge its
/// foot's where the outline runs the positive way along the eaves, else its head's.
fn edge_slots(corners: &[Corner], frame: &FaceFrame) -> Result<Vec<Slot>, CurtainError> {
    let count = corners.len();
    let mut out = Vec::with_capacity(count);
    for k in 0..count {
        let (Some(from), Some(to)) = (corners.get(k), corners.get(next_of(k, count))) else {
            continue;
        };
        let (from, to) = (from.1, to.1);
        let run = [minus(to[0], from[0])?, minus(to[1], from[1])?];
        let along = i128::from(run[0])
            .checked_mul(i128::from(frame.along[0]))
            .and_then(|x| {
                i128::from(run[1])
                    .checked_mul(i128::from(frame.along[1]))
                    .and_then(|y| x.checked_add(y))
            })
            .ok_or(CurtainError::OutOfRange)?;
        let up = i128::from(run[0])
            .checked_mul(i128::from(frame.up[0]))
            .and_then(|x| {
                i128::from(run[1])
                    .checked_mul(i128::from(frame.up[1]))
                    .and_then(|y| x.checked_add(y))
            })
            .ok_or(CurtainError::OutOfRange)?;
        out.push(match (along.signum(), up.is_positive()) {
            (0, true) => Slot::BorderEnd,
            (0, false) => Slot::BorderStart,
            (1, _) => Slot::BorderFoot,
            _ => Slot::BorderHead,
        });
    }
    Ok(out)
}

/// Each edge's border profile, as the module header says (`slots`, the border each edge takes),
/// and the edge moved inside by its width, square to it, as a whole vector (each coordinate the
/// nearest step).
fn moved_edges(
    outline: &[[i64; 2]],
    slots: &[Slot],
    mullions: &Mullions,
) -> Result<(Vec<Option<Profile>>, Vec<Edge>), CurtainError> {
    let count = outline.len();
    let mut borders = Vec::with_capacity(count);
    let mut moved = Vec::with_capacity(count);
    for k in 0..count {
        let [from, to] = edge_of(outline, k);
        let run = [minus(to[0], from[0])?, minus(to[1], from[1])?];
        let profile = slots.get(k).and_then(|slot| mullions.get(*slot)).cloned();
        let width = big(profile.as_ref().map_or(ZERO, Profile::width).steps());
        #[allow(
            clippy::arithmetic_side_effects,
            reason = "arbitrary-precision whole numbers, which never overflow"
        )]
        let by = {
            let (rx, ry) = (big(run[0]), big(run[1]));
            let square = &rx * &rx + &ry * &ry;
            [
                over_root(&(-(&width * ry)), &square).ok_or(CurtainError::OutOfRange)?,
                over_root(&(&width * rx), &square).ok_or(CurtainError::OutOfRange)?,
            ]
        };
        moved.push([
            [plus(from[0], by[0])?, plus(from[1], by[1])?],
            [plus(to[0], by[0])?, plus(to[1], by[1])?],
        ]);
        borders.push(profile);
    }
    Ok((borders, moved))
}

/// The inside of a face's border mullions: for each corner of the outline, where the inner faces
/// of the edges kept round it meet (a corner of the face itself where neither moved, since two
/// unmoved edges meet there exactly), and the inside as a polygon, those places each once.
type Inside = (Vec<[i64; 2]>, Vec<[i64; 2]>);

/// The outline inside the border mullions, as the module header says: where each two neighbouring
/// moved edges meet, an edge whose inner edge does not run its way (with a length) dropped, the
/// first such each time, until every inner edge does. Refused when fewer than three edges are
/// left, two left neighbours are parallel, or the inside has no area.
fn inside_of(
    name: &str,
    outline: &[[i64; 2]],
    moved: &[[[i64; 2]; 2]],
) -> Result<Inside, CurtainError> {
    let no_room = || CurtainError::NoRoomOnFace {
        face: name.to_owned(),
    };
    let mut kept: Vec<usize> = (0..outline.len()).collect();
    loop {
        let n = kept.len();
        if n < 3 {
            return Err(no_room());
        }
        // Where each kept edge's inner edge starts: it meets the kept edge before it there.
        let mut starts = Vec::with_capacity(n);
        for i in 0..n {
            let (Some(before), Some(here)) = (kept.get(before_of(i, n)), kept.get(i)) else {
                continue;
            };
            let before = moved.get(*before).copied().unwrap_or_default();
            let here = moved.get(*here).copied().unwrap_or_default();
            starts.push(meeting(before, here)?.ok_or_else(no_room)?);
        }
        let mut backwards = None;
        for (i, k) in kept.iter().enumerate() {
            let [from, to] = edge_of(outline, *k);
            let [inner_from, inner_to] = edge_of(&starts, i);
            let along = i128::from(minus(to[0], from[0])?)
                .checked_mul(i128::from(minus(inner_to[0], inner_from[0])?))
                .and_then(|x| {
                    i128::from(minus(to[1], from[1]).ok()?)
                        .checked_mul(i128::from(minus(inner_to[1], inner_from[1]).ok()?))
                        .and_then(|y| x.checked_add(y))
                })
                .ok_or(CurtainError::OutOfRange)?;
            if along <= 0 {
                backwards = Some(i);
                break;
            }
        }
        if let Some(i) = backwards {
            kept.remove(i);
            continue;
        }
        if twice_area(&starts)? <= 0 {
            return Err(no_room());
        }
        // Each corner of the outline: the start of the first kept edge from it on.
        let mut corners = Vec::with_capacity(outline.len());
        for k in 0..outline.len() {
            let i = kept.iter().position(|e| *e >= k).unwrap_or(0);
            corners.push(starts.get(i).copied().unwrap_or_default());
        }
        return Ok((corners, starts));
    }
}

/// A face laid out: its grid's lines, panels and mullions, as the module header says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceGrid {
    /// The face's name.
    pub name: String,
    /// Its outline in the grid's frame, anticlockwise, in steps.
    pub outline: Vec<[i64; 2]>,
    /// The outline inside its border mullions.
    pub inside: Vec<[i64; 2]>,
    /// Its interior grid lines where they cross it: the vertical ones, then the horizontal.
    pub lines: Vec<FaceLine>,
    /// Its panels, by their cell's corner.
    pub panels: Vec<FacePanel>,
    /// Its mullions: those on grid lines in the curtain wall's order, then its borders by edge.
    pub mullions: Vec<FaceMullion>,
    /// Its area, the outline's.
    pub area: Area,
    map: Map,
    corners: Vec<Corner>,
}

/// The face `face` laid out with the grid and parts `spec`, as the module header says.
///
/// # Errors
/// [`CurtainError::DoorOnFace`] for a type whose panel is a door; [`CurtainError::ProfileOnFace`]
/// for one with a mullion made from one of the document's profiles; [`CurtainError::BadFace`] for a
/// face with no area or not convex; [`CurtainError::NoRoomOnFace`] where its border mullions
/// leave it no room; the refusals of [`Curtain::new`] and [`Curtain::grid`] for its box;
/// [`CurtainError::OutOfRange`] for a point beyond what a length holds.
#[allow(
    clippy::too_many_lines,
    reason = "the outline, the borders, the panels, the mullions and the lines, in the order they depend on each other"
)]
pub fn lay(face: &Face, spec: &CurtainSpec) -> Result<FaceGrid, CurtainError> {
    if spec.panel().kind() == PanelKind::Door {
        return Err(CurtainError::DoorOnFace);
    }
    if let Some(id) = spec.profiles_named().into_iter().next() {
        return Err(CurtainError::ProfileOnFace(id));
    }
    let map = Map::new(face.frame, spec.turn())?;
    let corners = outline_in_grid(face, &map)?;
    let outline: Vec<[i64; 2]> = corners.iter().map(|c| c.0).collect();
    let low = [
        outline.iter().map(|c| c[0]).min().unwrap_or(0),
        outline.iter().map(|c| c[1]).min().unwrap_or(0),
    ];
    let high = [
        outline.iter().map(|c| c[0]).max().unwrap_or(0),
        outline.iter().map(|c| c[1]).max().unwrap_or(0),
    ];
    let size = [minus(high[0], low[0])?, minus(high[1], low[1])?].map(Length::from_steps);
    let mullions = spec.mullions().clone();
    let inner = Mullions::paired(
        mullions.interior_vertical.clone(),
        mullions.interior_horizontal.clone(),
        None,
        None,
    );
    let boxed = spec
        .clone()
        .with_turn(Angle::from_units(0))?
        .with_mullions(inner);
    let grid = Curtain::new(size[0], size[1], boxed, Edits::new())?.grid()?;
    // The border mullions: each edge's profile, its width moved inside square to it.
    let (borders, moved) = moved_edges(&outline, &edge_slots(&corners, &face.frame)?, &mullions)?;
    let (inner_corners, inside) = inside_of(&face.name, &outline, &moved)?;
    // Panels: each cell cut to the inside.
    let mut panels = Vec::with_capacity(grid.panels.len());
    for place in &grid.panels {
        let [[a0, a1], [b0, b1]] = place.extent;
        let rect = [
            [plus(low[0], a0.steps())?, plus(low[0], a1.steps())?],
            [plus(low[1], b0.steps())?, plus(low[1], b1.steps())?],
        ];
        let Some(poly) = cut(rect, &inside)? else {
            continue;
        };
        let [along, up] = place.at;
        panels.push(FacePanel {
            key: format!(
                "panel.{}.{}.{}",
                face.name,
                plus(low[0], along.steps())?,
                plus(low[1], up.steps())?
            ),
            at: place.at,
            area: Area::from_half_square_steps(twice_area(&poly)?),
            outline: poly,
            panel: place.panel.clone(),
        });
    }
    // Mullions on grid lines: each cut to the inside; its length its line's inside it.
    let mut out_mullions = Vec::new();
    for place in &grid.mullions {
        let (rect, letter) = match place.direction {
            Direction::Vertical => ([place.band, place.run], "v"),
            Direction::Horizontal => ([place.run, place.band], "h"),
        };
        let [[a0, a1], [b0, b1]] = rect;
        let rect = [
            [plus(low[0], a0.steps())?, plus(low[0], a1.steps())?],
            [plus(low[1], b0.steps())?, plus(low[1], b1.steps())?],
        ];
        let Some(poly) = cut(rect, &inside)? else {
            continue;
        };
        let (start, end) = match place.direction {
            Direction::Vertical => {
                let at = plus(low[0], place.at.steps())?;
                (
                    [at, plus(low[1], place.run[0].steps())?],
                    [at, plus(low[1], place.run[1].steps())?],
                )
            }
            Direction::Horizontal => {
                let at = plus(low[1], place.at.steps())?;
                (
                    [plus(low[0], place.run[0].steps())?, at],
                    [plus(low[0], place.run[1].steps())?, at],
                )
            }
        };
        let (start, end) = (start.map(frac), end.map(frac));
        // Its length is its centre line's inside the face; a piece of a mullion that the centre
        // line misses (a corner of the face's inside cutting one side of its band) is as long as
        // it reaches along its line.
        let length = match segment_in(&start, &end, &inside) {
            Some(share) => part_of(place.run, &share)?,
            None => reach(&poly, place.direction)?,
        };
        out_mullions.push(FaceMullion {
            key: format!(
                "mullion.{}.{letter}.{}.{}",
                face.name,
                plus(
                    match place.direction {
                        Direction::Vertical => low[0],
                        Direction::Horizontal => low[1],
                    },
                    place.at.steps()
                )?,
                plus(
                    match place.direction {
                        Direction::Vertical => low[1],
                        Direction::Horizontal => low[0],
                    },
                    place.from.steps()
                )?
            ),
            direction: Some(place.direction),
            outline: poly,
            length,
            profile: place.profile.clone(),
        });
    }
    // Border mullions: each edge's, from the edge to the inside, mitred at its corners.
    for (k, profile) in borders.iter().enumerate() {
        let Some(profile) = profile else {
            continue;
        };
        let [from, to] = edge_of(&outline, k);
        let [inner_from, inner_to] = edge_of(&inner_corners, k);
        let poly = cleaned(vec![from, to, inner_to, inner_from])?;
        if !wide_enough(&poly)? {
            continue;
        }
        let length = length::hypot(minus(to[0], from[0])?, minus(to[1], from[1])?)
            .ok_or(CurtainError::OutOfRange)?;
        out_mullions.push(FaceMullion {
            key: format!("mullion.{}.edge.{k}", face.name),
            direction: None,
            outline: poly,
            length,
            profile: profile.clone(),
        });
    }
    // The lines where they cross the face, for a drawing.
    let mut lines = Vec::new();
    for line in grid.vertical.iter().chain(&grid.horizontal) {
        if line.border {
            continue;
        }
        let (from, to) = match line.direction {
            Direction::Vertical => {
                let at = plus(low[0], line.at.steps())?;
                ([at, low[1]], [at, high[1]])
            }
            Direction::Horizontal => {
                let at = plus(low[1], line.at.steps())?;
                ([low[0], at], [high[0], at])
            }
        };
        let (from, to) = (from.map(frac), to.map(frac));
        let Some([enter, leave]) = segment_in(&from, &to, &outline) else {
            continue;
        };
        let ends = [
            map.to_model(rounded(&between(&from, &to, &enter))?)?,
            map.to_model(rounded(&between(&from, &to, &leave))?)?,
        ];
        lines.push(FaceLine {
            direction: line.direction,
            at: line.at,
            ends,
        });
    }
    Ok(FaceGrid {
        name: face.name.clone(),
        area: Area::from_half_square_steps(twice_area(&outline)?),
        outline,
        inside,
        lines,
        panels,
        mullions: out_mullions,
        map,
        corners,
    })
}

/// Whether model points all lie on one plane.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision whole numbers, which never overflow"
)]
fn flat(points: &[[i64; 3]]) -> bool {
    let all: Vec<[BigInt; 3]> = points.iter().map(|point| point.map(big)).collect();
    let Some(origin) = all.first() else {
        return true;
    };
    let less = |a: &[BigInt; 3]| [&a[0] - &origin[0], &a[1] - &origin[1], &a[2] - &origin[2]];
    let mut normal: Option<[BigInt; 3]> = None;
    for pair in all.windows(2).skip(1) {
        let (Some(first), Some(second)) = (pair.first(), pair.get(1)) else {
            continue;
        };
        let (one, two) = (less(first), less(second));
        let across = [
            &one[1] * &two[2] - &one[2] * &two[1],
            &one[2] * &two[0] - &one[0] * &two[2],
            &one[0] * &two[1] - &one[1] * &two[0],
        ];
        if across.iter().any(|c| !num_traits::Zero::is_zero(c)) {
            normal = Some(across);
            break;
        }
    }
    let Some(normal) = normal else {
        return true;
    };
    all.iter().all(|point| {
        let off = less(point);
        num_traits::Zero::is_zero(
            &(&normal[0] * &off[0] + &normal[1] * &off[1] + &normal[2] * &off[2]),
        )
    })
}

/// A model outline as flat pieces: itself when flat, else triangles from its first corner; none
/// for fewer than three corners.
fn pieces(points: Vec<[i64; 3]>) -> Vec<Vec<[i64; 3]>> {
    if points.len() < 3 {
        return Vec::new();
    }
    if flat(&points) {
        return vec![points];
    }
    let Some(first) = points.first().copied() else {
        return Vec::new();
    };
    points
        .windows(2)
        .skip(1)
        .filter_map(|pair| match pair {
            [a, b] => Some(vec![first, *a, *b]),
            _ => None,
        })
        .collect()
}

impl FaceGrid {
    /// A point of the grid's frame in the model: a corner of the face is the grid point it came
    /// from, any other the nearest grid point to its place on the face.
    ///
    /// # Errors
    /// [`CurtainError::OutOfRange`] for a point beyond what a length holds.
    pub fn to_model(&self, at: [i64; 2]) -> Result<[i64; 3], CurtainError> {
        match self.corners.iter().find(|c| c.0 == at) {
            Some((_, point)) => Ok(*point),
            None => self.map.to_model(at),
        }
    }

    /// How far upright a length square to the face is, the nearest step.
    ///
    /// # Errors
    /// [`CurtainError::OutOfRange`] for a length beyond what a step holds.
    pub fn lift(&self, a: Length) -> Result<i64, CurtainError> {
        self.map.lift(a)
    }

    /// A solid on the face: `outline` in the grid's frame, between `across` square to the face;
    /// none when its corners, each rounded into the model, hold no area in plan.
    fn solid(
        &self,
        part: Part,
        key: &str,
        material: &MaterialId,
        outline: &[[i64; 2]],
        across: [Length; 2],
    ) -> Result<Option<FaceSolid>, CurtainError> {
        let [a0, a1] = across;
        let (z0, z1) = (self.lift(a0)?, self.lift(a1)?);
        let mut points = Vec::with_capacity(outline.len());
        for at in outline {
            let [x, y, z] = self.to_model(*at)?;
            points.push([x, y, plus(z, z0)?]);
        }
        let plan: Vec<[i64; 2]> = points.iter().map(|&[x, y, _]| [x, y]).collect();
        match twice_area(&plan)?.cmp(&0) {
            Ordering::Less => points.reverse(),
            Ordering::Equal => return Ok(None),
            Ordering::Greater => {}
        }
        Ok(Some(FaceSolid {
            part,
            key: key.to_owned(),
            material: material.clone(),
            pieces: pieces(points),
            by: [0, 0, minus(z1, z0)?],
            thickness: length::difference(a1, a0).ok_or(CurtainError::OutOfRange)?,
        }))
    }

    /// Every solid of the face: each glazed or solid panel, then each mullion, in order. An empty
    /// panel has none.
    ///
    /// # Errors
    /// [`CurtainError::OutOfRange`] for a point beyond what a length holds.
    pub fn solids(&self) -> Result<Vec<FaceSolid>, CurtainError> {
        let mut out = Vec::new();
        for panel in &self.panels {
            let Some(infill) = panel.panel.infill() else {
                continue;
            };
            out.extend(self.solid(
                Part::Panel(panel.panel.kind()),
                &panel.key,
                infill.material(),
                &panel.outline,
                infill.across()?,
            )?);
        }
        for mullion in &self.mullions {
            out.extend(self.solid(
                Part::Mullion,
                &mullion.key,
                mullion.profile.material(),
                &mullion.outline,
                mullion.profile.across()?,
            )?);
        }
        Ok(out)
    }
}

/// What the faces of one roof read back together, worked out each time and never stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceQuantities {
    /// The faces' area, each its outline's.
    pub area: Area,
    /// How many panels.
    pub panels: u64,
    /// Their area, each its own.
    pub panel_area: Area,
    /// The glazed panels' area.
    pub glazed_area: Area,
    /// How many mullions.
    pub mullions: u64,
    /// Their length, all together.
    pub mullion_length: Length,
}

/// What the faces `grids` read back together.
///
/// # Errors
/// [`CurtainError::OutOfRange`] when a sum does not fit.
pub fn face_quantities(grids: &[FaceGrid]) -> Result<FaceQuantities, CurtainError> {
    let out = || CurtainError::OutOfRange;
    let mut q = FaceQuantities {
        area: Area::from_square_steps(0),
        panels: 0,
        panel_area: Area::from_square_steps(0),
        glazed_area: Area::from_square_steps(0),
        mullions: 0,
        mullion_length: ZERO,
    };
    for grid in grids {
        q.area = q.area.checked_add(grid.area).ok_or_else(out)?;
        for panel in &grid.panels {
            q.panels = q.panels.checked_add(1).ok_or_else(out)?;
            q.panel_area = q.panel_area.checked_add(panel.area).ok_or_else(out)?;
            if panel.panel.kind() == PanelKind::Glazed {
                q.glazed_area = q.glazed_area.checked_add(panel.area).ok_or_else(out)?;
            }
        }
        for mullion in &grid.mullions {
            q.mullions = q.mullions.checked_add(1).ok_or_else(out)?;
            q.mullion_length = length::sum(q.mullion_length, mullion.length).ok_or_else(out)?;
        }
    }
    Ok(q)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::*;

    fn q(n: i64, d: i64) -> BigRational {
        BigRational::new(big(n), big(d))
    }

    /// A plan way along an axis is its unit; anything else is none.
    #[test]
    fn a_way_along_an_axis_is_its_unit() {
        assert_eq!(unit_axis([3, 0]), Some([1, 0]));
        assert_eq!(unit_axis([-3, 0]), Some([-1, 0]));
        assert_eq!(unit_axis([0, -2]), Some([0, -1]));
        assert_eq!(unit_axis([0, 7]), Some([0, 1]));
        assert_eq!(unit_axis([1, 1]), None);
        assert_eq!(unit_axis([0, 0]), None);
    }

    /// A turn's whole vector: exact at none and at 45 degrees either way, at 30 degrees the point
    /// on the circle of 2^40 steps (its sine a half exactly), each the nearest step.
    #[test]
    fn a_turn_is_a_whole_vector() {
        let deg = |d: i64| Angle::from_units(d * Angle::UNITS_PER_DEGREE);
        assert_eq!(direction(deg(0)).unwrap(), [1, 0]);
        assert_eq!(direction(deg(45)).unwrap(), [1, 1]);
        assert_eq!(direction(deg(-45)).unwrap(), [1, -1]);
        let [x, y] = direction(deg(30)).unwrap();
        assert_eq!(y, 1 << 39);
        // x is the nearest step to 2^40 cos 30: x^2 + y^2 is within one step of 2^40 squared.
        let r = i128::from(DIRECTION_RADIUS);
        let len = i128::from(x) * i128::from(x) + i128::from(y) * i128::from(y);
        assert!((len - r * r).abs() <= 2 * r, "{x} {y}");
        let [x, y] = direction(deg(-30)).unwrap();
        assert_eq!(y, -(1 << 39));
        assert!(x > 0);
    }

    /// A frame along -x runs along +x; along y runs along +y.
    #[test]
    fn a_frame_runs_the_positive_way_of_its_axis() {
        let f = FaceFrame::new([1, 2, 3], [-5, 0], [0, -1], Slope::new(3, 4)).unwrap();
        assert_eq!((f.along, f.up, f.rise, f.run), ([1, 0], [0, -1], 3, 4));
        let level = FaceFrame::new([0, 0, 0], [0, 9], [-1, 0], None).unwrap();
        assert_eq!(
            (level.along, level.up, level.rise, level.run),
            ([0, 1], [-1, 0], 0, 1)
        );
        assert_eq!(
            FaceFrame::new([0, 0, 0], [0, 9], [0, 1], None),
            Err(CurtainError::BadFace(
                "the way it rises is not square to the line it rises from".to_owned()
            ))
        );
    }

    /// On a 3 in 4 slope a point is put into the face's frame and back exactly where 5 divides;
    /// a thickness square to the face stands 5/4 of it upright.
    #[test]
    fn a_point_goes_into_the_face_and_back() {
        let frame = FaceFrame::new([10, 20, 30], [1, 0], [0, 1], Slope::new(3, 4)).unwrap();
        let map = Map::new(frame, Angle::from_units(0)).unwrap();
        assert!(map.straight());
        assert_eq!(map.to_grid([110, 420, 330]).unwrap(), [100, 500]);
        assert_eq!(map.to_model([100, 500]).unwrap(), [110, 420, 330]);
        assert_eq!(map.to_model([-100, -500]).unwrap(), [-90, -380, -270]);
        assert_eq!(map.lift(Length::from_steps(40)).unwrap(), 50);
        assert_eq!(map.lift(Length::from_steps(-40)).unwrap(), -50);
        // Rising toward -y from the line: up runs -y in plan.
        let back = FaceFrame::new([0, 0, 0], [1, 0], [0, -1], Slope::new(3, 4)).unwrap();
        let map = Map::new(back, Angle::from_units(0)).unwrap();
        assert_eq!(map.to_grid([7, -400, 300]).unwrap(), [7, 500]);
        assert_eq!(map.to_model([7, 500]).unwrap(), [7, -400, 300]);
        // Turned 45 degrees on a level face: (p, q) = ((u + v), (v - u)) / sqrt 2.
        let level = FaceFrame::new([0, 0, 0], [1, 0], [0, 1], None).unwrap();
        let turned = Map::new(level, Angle::from_units(45 * Angle::UNITS_PER_DEGREE)).unwrap();
        assert!(!turned.straight());
        assert_eq!(turned.to_grid([1000, 0, 0]).unwrap(), [707, -707]);
        assert_eq!(turned.to_grid([0, 1000, 0]).unwrap(), [707, 707]);
        assert_eq!(turned.to_model([1000, 0]).unwrap(), [707, 707, 0]);
        assert_eq!(turned.to_model([0, 1000]).unwrap(), [-707, 707, 0]);
        // Turned 30 degrees: (p, q) = (u cos 30 + v sin 30, v cos 30 - u sin 30).
        let thirty = Map::new(level, Angle::from_units(30 * Angle::UNITS_PER_DEGREE)).unwrap();
        assert_eq!(thirty.to_grid([1000, 0, 0]).unwrap(), [866, -500]);
        assert_eq!(thirty.to_grid([0, 1000, 0]).unwrap(), [500, 866]);
        assert_eq!(thirty.to_model([1000, 0]).unwrap(), [866, 500, 0]);
        assert_eq!(thirty.to_model([0, 1000]).unwrap(), [-500, 866, 0]);
    }

    /// Cross products, areas and a polygon's clean-up, by hand.
    #[test]
    fn polygons_are_cleaned_and_measured() {
        assert_eq!(cross([0, 0], [2, 0], [0, 3]).unwrap(), 6);
        assert_eq!(cross([1, 1], [3, 1], [1, 4]).unwrap(), 6);
        assert_eq!(cross([0, 0], [0, 3], [2, 0]).unwrap(), -6);
        assert_eq!(twice_area(&[[0, 0], [4, 0], [4, 3], [0, 3]]).unwrap(), 24);
        assert_eq!(twice_area(&[[0, 0], [0, 3], [4, 3], [4, 0]]).unwrap(), -24);
        assert_eq!(
            cleaned(vec![[0, 0], [2, 0], [4, 0], [4, 0], [4, 3], [0, 3], [0, 0]]).unwrap(),
            vec![[4, 0], [4, 3], [0, 3], [0, 0]]
        );
        assert_eq!(cleaned(vec![[0, 0], [1, 0]]).unwrap(), vec![[0, 0], [1, 0]]);
        assert_eq!(cleaned(vec![[0, 0], [1, 0], [2, 0]]).unwrap().len(), 2);
        assert_eq!(round_of(5, 4), 1);
        assert_eq!(next_of(3, 4), 0);
        assert_eq!(before_of(0, 4), 3);
        assert_eq!(round_of(3, 0), 0);
    }

    /// A piece is kept when its area is at least the tolerance (64 steps) times its longest side.
    #[test]
    fn a_piece_narrower_than_the_tolerance_is_none() {
        let tol = TOLERANCE.steps();
        assert!(wide_enough(&[[0, 0], [1000, 0], [1000, tol], [0, tol]]).unwrap());
        assert!(!wide_enough(&[[0, 0], [1000, 0], [1000, tol - 1], [0, tol - 1]]).unwrap());
        assert!(!wide_enough(&[[0, 0], [1000, 0]]).unwrap());
        assert!(!wide_enough(&[[0, 0], [0, tol], [1000, tol], [1000, 0]]).unwrap());
        // Its longest side up the plan's y.
        assert!(wide_enough(&[[0, 0], [tol, 0], [tol, 1000], [0, 1000]]).unwrap());
        assert!(!wide_enough(&[[0, 0], [tol - 1, 0], [tol - 1, 1000], [0, 1000]]).unwrap());
        // A triangle's longest side is its slope: 1000 by 128 holds 64 000 square steps, under 64
        // times its 1008-step hypotenuse; 1000 by 130 holds 65 000, over 64 times its 1008.4.
        assert!(!wide_enough(&[[0, 0], [1000, 0], [0, 2 * tol]]).unwrap());
        assert!(wide_enough(&[[0, 0], [1000, 0], [0, 130]]).unwrap());
    }

    /// A segment through a square enters a quarter of the way along and leaves at three quarters;
    /// one outside it is none; one along an edge is inside.
    #[test]
    fn a_segment_is_cut_to_a_window() {
        let window = [[0, 0], [4, 0], [4, 4], [0, 4]];
        let at = |x: i64, y: i64| [frac(x), frac(y)];
        assert_eq!(
            segment_in(&at(-2, 2), &at(6, 2), &window),
            Some([q(1, 4), q(3, 4)])
        );
        assert_eq!(
            segment_in(&at(6, 2), &at(-2, 2), &window),
            Some([q(1, 4), q(3, 4)])
        );
        assert_eq!(segment_in(&at(-2, 5), &at(6, 5), &window), None);
        assert_eq!(segment_in(&at(5, 0), &at(9, 0), &window), None);
        // Touching a corner only: no part inside.
        assert_eq!(segment_in(&at(3, 5), &at(5, 3), &window), None);
        assert_eq!(
            segment_in(&at(1, 1), &at(3, 3), &window),
            Some([q(0, 1), q(1, 1)])
        );
        assert_eq!(
            part_of(
                [Length::from_steps(10), Length::from_steps(50)],
                &[q(1, 4), q(3, 4)]
            )
            .unwrap(),
            Length::from_steps(20)
        );
        assert_eq!(steps_of(&q(5, 2)).unwrap(), Length::from_steps(3));
    }

    /// A rectangle cut to a triangle keeps the triangle's part, each corner the nearest step.
    #[test]
    fn a_rectangle_is_cut_to_a_window() {
        let tri = [[0, 0], [1000, 0], [0, 1000]];
        let cut_once = cut([[0, 600], [0, 600]], &tri).unwrap().unwrap();
        assert_eq!(
            cut_once,
            vec![[0, 0], [600, 0], [600, 400], [400, 600], [0, 600]]
        );
        assert_eq!(
            twice_area(&cut_once).unwrap(),
            2 * (600 * 600 - 200 * 200 / 2)
        );
        // Outside: nothing kept.
        assert_eq!(cut([[2000, 3000], [0, 100]], &tri).unwrap(), None);
        // Exact fractions: a square cut on a line from (0, 3) to (3, 0) keeps its crossings exactly.
        let exact = clipped(
            vec![
                [frac(0), frac(0)],
                [frac(2), frac(0)],
                [frac(2), frac(2)],
                [frac(0), frac(2)],
            ],
            &[[0, 0], [3, 0], [0, 3]],
        );
        assert!(exact.contains(&[frac(2), frac(1)]) && exact.contains(&[frac(1), frac(2)]));
        assert!(!exact.contains(&[frac(2), frac(2)]));
        assert_eq!(rounded(&[q(1, 3), q(5, 3)]).unwrap(), [0, 2]);
        assert_eq!(rounded(&[q(-1, 2), q(1, 2)]).unwrap(), [-1, 1]);
    }

    /// Two edges of a square each moved inside by 10 meet 10 in from their corner; parallel edges
    /// are refused.
    #[test]
    fn moved_edges_meet_at_the_mitre() {
        let a = [[0, 10], [100, 10]];
        let b = [[90, 0], [90, 100]];
        assert_eq!(meeting(a, b).unwrap(), Some([90, 10]));
        assert_eq!(meeting(a, [[0, 20], [100, 20]]), Ok(None));
        let (borders, moved) = moved_edges(
            &[[0, 0], [100, 0], [100, 50], [0, 50]],
            &[
                Slot::BorderFoot,
                Slot::BorderEnd,
                Slot::BorderHead,
                Slot::BorderStart,
            ],
            &Mullions::default(),
        )
        .unwrap();
        assert!(borders.iter().all(Option::is_none));
        assert_eq!(moved[0], [[0, 0], [100, 0]]);
        let square = vec![[0, 0], [100, 0], [100, 50], [0, 50]];
        assert_eq!(
            inside_of("f", &square, &moved).unwrap(),
            (square.clone(), square)
        );
    }

    /// A top edge whose inner face would lie above where its neighbours' inner faces meet drops
    /// out: its two corners go to that meeting, and the inside is the triangle of the three edges
    /// left, wherever in the outline the dropped edge is; two edges left are no room.
    #[test]
    fn an_edge_whose_inside_runs_backwards_drops_out() {
        let bottom = [[0, 10], [100, 10]];
        let right = [[90, 0], [42, 48]];
        let top = [[52, 44], [48, 44]];
        let left = [[58, 48], [10, 0]];
        let outline = [[0, 0], [100, 0], [52, 48], [48, 48]];
        assert_eq!(
            inside_of("f", &outline, &[bottom, right, top, left]).unwrap(),
            (
                vec![[20, 10], [80, 10], [50, 40], [50, 40]],
                vec![[20, 10], [80, 10], [50, 40]]
            )
        );
        let outline = [[48, 48], [0, 0], [100, 0], [52, 48]];
        assert_eq!(
            inside_of("f", &outline, &[left, bottom, right, top]).unwrap(),
            (
                vec![[50, 40], [20, 10], [80, 10], [50, 40]],
                vec![[50, 40], [20, 10], [80, 10]]
            )
        );
        // A strip whose ends drop out leaves its two long edges parallel: no room.
        let strip = [[0, 0], [100, 0], [100, 8], [0, 8]];
        let moved = [
            [[0, 5], [100, 5]],
            [[95, 0], [95, 8]],
            [[100, 3], [0, 3]],
            [[5, 8], [5, 0]],
        ];
        assert_eq!(
            inside_of("s", &strip, &moved),
            Err(CurtainError::NoRoomOnFace {
                face: "s".to_owned()
            })
        );
    }

    /// A mullion's reach along its line: its highest less its lowest along the way it runs.
    #[test]
    fn a_reach_is_along_its_line() {
        let poly = [[5, 10], [40, 12], [30, 90]];
        assert_eq!(
            reach(&poly, Direction::Vertical).unwrap(),
            Length::from_steps(80)
        );
        assert_eq!(
            reach(&poly, Direction::Horizontal).unwrap(),
            Length::from_steps(35)
        );
        assert_eq!(
            reach(&[], Direction::Vertical),
            Err(CurtainError::OutOfRange)
        );
    }

    /// Flat points stay one piece; four not on one plane are two triangles from the first corner.
    #[test]
    fn a_creased_outline_is_cut_into_triangles() {
        let flat_quad = vec![[0, 0, 0], [10, 0, 0], [10, 10, 5], [0, 10, 5]];
        assert!(flat(&flat_quad));
        assert_eq!(pieces(flat_quad.clone()), vec![flat_quad]);
        let creased = vec![[0, 0, 0], [10, 0, 0], [10, 10, 5], [0, 10, 6]];
        assert!(!flat(&creased));
        assert_eq!(
            pieces(creased),
            vec![
                vec![[0, 0, 0], [10, 0, 0], [10, 10, 5]],
                vec![[0, 0, 0], [10, 10, 5], [0, 10, 6]],
            ]
        );
        assert!(flat(&[[1, 2, 3], [4, 5, 6], [7, 8, 9]]));
        // Away from the origin, and with its first three corners on a line.
        let moved = |p: [i64; 3]| [p[0] + 5, p[1] + 7, p[2] + 11];
        assert!(flat(
            &[[0, 0, 0], [10, 0, 0], [10, 10, 5], [0, 10, 5]].map(moved)
        ));
        assert!(!flat(
            &[[0, 0, 0], [10, 0, 0], [10, 10, 5], [0, 10, 6]].map(moved)
        ));
        assert!(!flat(&[
            [0, 0, 0],
            [5, 0, 0],
            [10, 0, 0],
            [10, 10, 5],
            [0, 10, 6]
        ]));
        // On the plane x + 2y + 3z = 0, its normal across every axis, moved off the origin.
        let general = [[0, 0, 0], [3, 0, -1], [6, 3, -4], [0, 3, -2]].map(moved);
        assert!(flat(&general));
        assert!(!flat(
            &[[0, 0, 0], [3, 0, -1], [6, 3, -4], [0, 3, -1]].map(moved)
        ));
        let triangle = vec![[0, 0, 0], [10, 0, 0], [0, 10, 3]];
        assert_eq!(pieces(triangle.clone()), vec![triangle]);
        assert!(flat(&[]));
        assert_eq!(pieces(Vec::new()), Vec::<Vec<[i64; 3]>>::new());
        assert_eq!(
            pieces(vec![[0, 0, 0], [1, 0, 0]]),
            Vec::<Vec<[i64; 3]>>::new()
        );
    }

    /// A piece whose corners hold no area in plan is no solid; one either way round is a solid
    /// anticlockwise in plan.
    #[test]
    fn a_piece_with_no_area_in_plan_is_no_solid() {
        let face = Face {
            name: "f".to_owned(),
            frame: FaceFrame::new([0, 0, 0], [1, 0], [0, 1], Slope::new(3, 4)).unwrap(),
            outline: vec![[0, 0, 0], [4000, 0, 0], [4000, 4000, 3000], [0, 4000, 3000]],
        };
        let spec = CurtainSpec::new(
            crate::grid::Layout::None,
            crate::grid::Layout::None,
            Panel::Empty,
            Mullions::default(),
            crate::spec::Crossing::Vertical,
        )
        .unwrap();
        let grid = lay(&face, &spec).unwrap();
        let glass = MaterialId::parse("glass-plate").unwrap();
        let across = [Length::from_steps(-12), Length::from_steps(12)];
        let solid = |outline: &[[i64; 2]]| grid.solid(Part::Mullion, "m", &glass, outline, across);
        assert_eq!(solid(&[[0, 0], [1000, 0], [2000, 0]]), Ok(None));
        assert_eq!(solid(&[[0, 0], [1000, 0]]), Ok(None));
        assert_eq!(solid(&[]), Ok(None));
        let square = [[0, 0], [1000, 0], [1000, 1000], [0, 1000]];
        let mut backwards = square;
        backwards.reverse();
        for outline in [square, backwards] {
            let made = solid(&outline).unwrap().unwrap();
            assert_eq!(made.by, [0, 0, 30]);
            assert_eq!(made.pieces.len(), 1);
            let piece = made.pieces.first().unwrap();
            let plan: Vec<[i64; 2]> = piece.iter().map(|&[x, y, _]| [x, y]).collect();
            assert_eq!(twice_area(&plan), Ok(2 * 1000 * 800));
        }
    }
}
