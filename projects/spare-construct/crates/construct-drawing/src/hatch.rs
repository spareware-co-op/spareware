//! Hatches: a region filled with a fill pattern's lines, clipped exactly to the region (note A12's
//! build-order step 4; chapter 14.6 of the geometry architecture).
//!
//! What it does: a fill pattern ([`construct_styles::FillPattern`], held in the project's table
//! [`FillPatterns`]) is made of families of parallel lines, each with an exact direction, an
//! origin, a shift, an offset and a cycle of dashes, gaps and dots (construct-styles' `fills`
//! module says exactly where the lines are). [`hatch`] lays every family over the region and keeps
//! each line's pieces inside it, exactly: a hole is not hatched, and a line along an edge or
//! touching a corner draws nothing. A family with marks is cut into its dashes and dots; a dot is
//! a segment of no length, written `[p, p]`, which an output draws as a round mark (a dot exactly
//! on the region's edge is not drawn). The lines are counted before they are made, over all the
//! families of the one hatch together, and a hatch of more than [`MOST_HATCH_LINES`] is refused
//! ([`DrawingError::Budget`]), never cut short. (What a whole picture does with a refused hatch is
//! [`crate::picture::picture`]'s: the region keeps its outline, unhatched, and the picture says so.)
//! Hatch lines are derived each time a drawing is printed and never stored.
//!
//! **Drafting patterns** are fixed to the paper: a length is printed micrometres, so on the
//! model's grid it is the micrometres times the scale's denominator times 6,400 steps a
//! millimetre over 1,000. Every family starts at the view's origin, so the hatches of neighbouring
//! regions line up and the pattern does not move with the element. **Model patterns** are fixed to
//! the model: a length is grid steps and is not scaled, and the pattern is laid in a [`Frame`], the
//! element's own origin and turn, so it moves and turns with the element ([`hatch_on`]).
//!
//! A [`Frame`]'s turn is an exact rotation held as whole numbers (`cos` and `sin` over one
//! denominator, with `cos^2 + sin^2 = den^2`), so a pattern keeps its shape. A quarter turn is
//! exact; any other direction is held as the rotation within 2^-19 of a radian of it (an integer
//! square root and one division; no float), the one rounding in a pattern's laying, and its lines
//! are then exact fractions of it as before. A number past 128 bits is [`DrawingError::TooBig`],
//! never a wrong line.
//!
//! Not yet: the island rule (every hole is left unhatched), and a line pattern printed along a
//! hatch line's pen (job 8.9).
//!
//! Interim: the clipping is the crate's own exact overlay (its private module `overlay`,
//! `src/overlay.rs`); the kernel's hatches (`geom-2d`, piece G210, with its pattern library G211)
//! replace it with the same lines.

use construct_params::Length;
use construct_styles::{FillBody, FillLength, FillPattern, LineFamily, Mark, Scale};

use crate::DrawingError;
use crate::drawing::ViewPoint;
use crate::overlay::{Overlay, Q};

pub use construct_styles::FillPatternTable as FillPatterns;

/// The most lines one hatch may draw, counted before any is made.
pub const MOST_HATCH_LINES: u64 = 100_000;

/// The pen the standard patterns print with: model pen 1, the thinnest.
pub const HATCH_PEN: u16 = 1;

/// 2^20: the half-tangent of a turn is held in these steps.
const HALF_TANGENT_ONE: i128 = 1 << 20;

/// The largest `|d|^2` a direction may have for a turn along it: 2^87.
const MOST_NORM_SQUARED: i128 = 1 << 87;

fn too_big() -> DrawingError {
    DrawingError::TooBig
}

fn mul(a: i128, b: i128) -> Result<i128, DrawingError> {
    a.checked_mul(b).ok_or_else(too_big)
}

fn add(a: i128, b: i128) -> Result<i128, DrawingError> {
    a.checked_add(b).ok_or_else(too_big)
}

fn sub(a: i128, b: i128) -> Result<i128, DrawingError> {
    a.checked_sub(b).ok_or_else(too_big)
}

fn neg(a: i128) -> Result<i128, DrawingError> {
    a.checked_neg().ok_or_else(too_big)
}

/// An exact rotation: `cos / den` and `sin / den`, with `cos^2 + sin^2 = den^2`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn {
    cos: i128,
    sin: i128,
    den: i128,
}

impl Turn {
    /// No turn.
    pub const NONE: Self = Self {
        cos: 1,
        sin: 0,
        den: 1,
    };

    /// The turn `cos / den`, `sin / den`.
    ///
    /// # Errors
    /// [`DrawingError::BadShape`] unless `den` is above zero and `cos^2 + sin^2 = den^2` exactly;
    /// [`DrawingError::TooBig`] when a square is past 128 bits.
    pub fn new(cos: i128, sin: i128, den: i128) -> Result<Self, DrawingError> {
        if den <= 0 {
            return Err(DrawingError::BadShape(
                "a turn whose cosine and sine do not square to one".to_owned(),
            ));
        }
        // A square past 128 bits is refused as too big, never compared: two overflows are not two
        // equal numbers.
        let sum = add(mul(cos, cos)?, mul(sin, sin)?)?;
        if sum != mul(den, den)? {
            return Err(DrawingError::BadShape(
                "a turn whose cosine and sine do not square to one".to_owned(),
            ));
        }
        Ok(Self { cos, sin, den })
    }

    /// The turn that takes the x axis to `direction`: exact for a direction along an axis, and
    /// otherwise the rotation within 2^-19 of a radian of it, by the half-tangent
    /// `t = dy / (|d| + dx)`, which is held to 2^-20 by an integer square root.
    ///
    /// # Errors
    /// [`DrawingError::BadShape`] for no direction, [`DrawingError::TooBig`] past 128 bits.
    pub fn along(direction: [i128; 2]) -> Result<Self, DrawingError> {
        let [dx, dy] = direction;
        if dx == 0 && dy == 0 {
            return Err(DrawingError::BadShape(
                "a turn along no direction".to_owned(),
            ));
        }
        // A direction to the left is the half turn of one to the right.
        if dx < 0 {
            let small = Self::along([neg(dx)?, neg(dy)?])?;
            return Ok(Self {
                cos: neg(small.cos)?,
                sin: neg(small.sin)?,
                den: small.den,
            });
        }
        if dy == 0 {
            return Ok(Self::NONE);
        }
        if dx == 0 {
            return Ok(Self {
                cos: 0,
                sin: dy.signum(),
                den: 1,
            });
        }
        // |d| times 2^20, rounded down, from the integer square root of |d|^2 times 2^40.
        let norm_squared = add(mul(dx, dx)?, mul(dy, dy)?)?;
        if norm_squared >= MOST_NORM_SQUARED {
            return Err(too_big());
        }
        let scaled = u128::try_from(mul(norm_squared, mul(HALF_TANGENT_ONE, HALF_TANGENT_ONE)?)?)
            .map_err(|_| too_big())?;
        let length = i128::try_from(scaled.isqrt()).map_err(|_| too_big())?;
        let bottom = add(length, mul(dx, HALF_TANGENT_ONE)?)?;
        let top = mul(dy, mul(HALF_TANGENT_ONE, HALF_TANGENT_ONE)?)?;
        // dx is at least zero, so the half-tangent is at most one in size: p / 2^20, |p| <= 2^20.
        let p = top.checked_div(bottom).ok_or_else(too_big)?;
        let one = mul(HALF_TANGENT_ONE, HALF_TANGENT_ONE)?;
        let p_squared = mul(p, p)?;
        // The rotation with that half-tangent: ((1 - t^2) / (1 + t^2), 2 t / (1 + t^2)).
        Self::new(
            sub(one, p_squared)?,
            mul(mul(2, p)?, HALF_TANGENT_ONE)?,
            add(one, p_squared)?,
        )
    }

    /// Whether this is no turn.
    #[must_use]
    pub fn is_none(&self) -> bool {
        self.cos == self.den && self.sin == 0
    }
}

/// Where a model pattern is laid: the point its origin is at, and how it is turned. An element's
/// own frame, so the pattern moves and turns with the element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The point of the view the pattern's origin lies on, in grid steps.
    pub origin: [i128; 2],
    /// How the pattern is turned about its origin.
    pub turn: Turn,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            origin: [0, 0],
            turn: Turn::NONE,
        }
    }
}

impl Frame {
    /// A point of the view as the pattern's own frame sees it.
    fn local(&self, p: ViewPoint) -> Result<ViewPoint, DrawingError> {
        let dx = sub(p.x, mul(self.origin[0], p.den)?)?;
        let dy = sub(p.y, mul(self.origin[1], p.den)?)?;
        let t = self.turn;
        ViewPoint::new(
            add(mul(t.cos, dx)?, mul(t.sin, dy)?)?,
            sub(mul(t.cos, dy)?, mul(t.sin, dx)?)?,
            mul(p.den, t.den)?,
        )
    }

    /// A point of the pattern's own frame as the view has it.
    fn view(&self, p: ViewPoint) -> Result<ViewPoint, DrawingError> {
        let t = self.turn;
        let den = mul(p.den, t.den)?;
        ViewPoint::new(
            add(
                sub(mul(t.cos, p.x)?, mul(t.sin, p.y)?)?,
                mul(self.origin[0], den)?,
            )?,
            add(
                add(mul(t.sin, p.x)?, mul(t.cos, p.y)?)?,
                mul(self.origin[1], den)?,
            )?,
            den,
        )
    }
}

/// The marks of a cycle, each with where it starts along the run axis and how long it is (a dot
/// has no length).
type Placed = Vec<(Mark<()>, Q, Q)>;

/// The dashes and dots of `piece` (from its lower end to its higher along the run axis), for a
/// family whose cycle starts at `anchor`.
fn cut(
    piece: [ViewPoint; 2],
    vertical: bool,
    anchor: &Q,
    cycle: &Q,
    marks: &Placed,
    spent: &mut u64,
    out: &mut Vec<[ViewPoint; 2]>,
) -> Result<(), DrawingError> {
    let at = |p: ViewPoint| -> Result<(Q, Q), DrawingError> {
        Ok((Q::fraction(p.x, p.den)?, Q::fraction(p.y, p.den)?))
    };
    let ((x0, y0), (x1, y1)) = (at(piece[0])?, at(piece[1])?);
    let (ta, tb) = if vertical {
        (y0.clone(), y1.clone())
    } else {
        (x0.clone(), x1.clone())
    };
    let first = ta.minus(anchor).over(cycle)?.floor()?;
    let last = tb.minus(anchor).over(cycle)?.ceil()?;
    let cycles = u64::try_from(sub(add(last, 1)?, first)?).map_err(|_| too_big())?;
    *spent =
        spent.saturating_add(cycles.saturating_mul(u64::try_from(marks.len()).unwrap_or(u64::MAX)));
    if *spent > MOST_HATCH_LINES {
        return Err(DrawingError::Budget {
            lines: *spent,
            most: MOST_HATCH_LINES,
        });
    }
    let span = tb.minus(&ta);
    let point = |t: &Q| -> Result<ViewPoint, DrawingError> {
        let u = t.minus(&ta).over(&span)?;
        Q::point(
            &x0.plus(&u.times(&x1.minus(&x0))),
            &y0.plus(&u.times(&y1.minus(&y0))),
        )
    };
    let mut n = first;
    while n <= last {
        let base = anchor.plus(&Q::whole(n).times(cycle));
        for (mark, offset, length) in marks {
            let start = base.plus(offset);
            match mark {
                Mark::Dash(()) => {
                    let from = start.clone().max(ta.clone());
                    let to = start.plus(length).min(tb.clone());
                    if from < to {
                        out.push([point(&from)?, point(&to)?]);
                    }
                }
                Mark::Dot => {
                    if start > ta && start < tb {
                        let p = point(&start)?;
                        out.push([p, p]);
                    }
                }
                Mark::Gap(()) => {}
            }
        }
        n = add(n, 1)?;
    }
    Ok(())
}

/// A stored length's value on the grid: `numerator / denominator` steps per whole stored unit.
type Unit = (i128, i128);

fn scaled(units: i128, unit: Unit) -> Result<(i128, i128), DrawingError> {
    Ok((mul(units, unit.0)?, unit.1))
}

/// The lines of `families` over `loops`, in the grid's steps, at `unit` steps per stored unit.
fn lay<L: FillLength>(
    loops: &[Vec<ViewPoint>],
    families: &[LineFamily<L>],
    unit: Unit,
) -> Result<Vec<[ViewPoint; 2]>, DrawingError> {
    let mut out = Vec::new();
    let mut spent: u64 = 0;
    for family in families {
        let [dx, dy] = family.direction.map(i128::from);
        let origin = [
            i128::from(family.origin[0].units()),
            i128::from(family.origin[1].units()),
        ];
        let cross = family
            .cross_step()
            .map_err(|why| DrawingError::BadShape(why.to_string()))?;
        // n . origin, with n = (-dy, dx): the cross coordinate of line 0.
        let first = sub(mul(dx, origin[1])?, mul(dy, origin[0])?)?;
        // The budget is the hatch's, not the family's: what the families before it made is spent.
        let lines = Overlay::family(
            loops,
            [dx, dy],
            scaled(first, unit)?,
            scaled(cross, unit)?,
            MOST_HATCH_LINES.saturating_sub(spent),
        )
        .map_err(|why| match why {
            DrawingError::Budget { lines, .. } => DrawingError::Budget {
                lines: spent.saturating_add(lines),
                most: MOST_HATCH_LINES,
            },
            other => other,
        })?;
        if family.marks.is_empty() {
            spent = spent.saturating_add(u64::try_from(lines.len()).unwrap_or(u64::MAX));
            if spent > MOST_HATCH_LINES {
                return Err(DrawingError::Budget {
                    lines: spent,
                    most: MOST_HATCH_LINES,
                });
            }
            out.extend(lines.into_iter().map(|(_, piece)| piece));
            continue;
        }
        let vertical = family.is_vertical();
        let run = if vertical { origin[1] } else { origin[0] };
        let shift = i128::from(family.shift.units());
        let to_steps = |units: i128| -> Result<Q, DrawingError> {
            let (n, d) = scaled(units, unit)?;
            Q::fraction(n, d)
        };
        let mut at = 0_i128;
        let mut marks: Placed = Vec::new();
        for mark in &family.marks {
            let (kind, length) = match mark {
                Mark::Dash(l) => (Mark::Dash(()), i128::from(l.units())),
                Mark::Gap(l) => (Mark::Gap(()), i128::from(l.units())),
                Mark::Dot => (Mark::Dot, 0),
            };
            marks.push((kind, to_steps(at)?, to_steps(length)?));
            at = add(at, length)?;
        }
        let cycle = to_steps(at)?;
        for (k, piece) in lines {
            let anchor = to_steps(add(run, mul(k, shift)?)?)?;
            cut(
                piece, vertical, &anchor, &cycle, &marks, &mut spent, &mut out,
            )?;
        }
    }
    Ok(out)
}

/// The lines of `pattern` inside the region bounded by `loops` (an outline counter-clockwise and
/// its holes clockwise, in view points) at `scale`, laid in the view's own frame: family by
/// family, line by line, each piece from its end lower along the family's direction, and a
/// family's dashes and dots in order along it. A drafting pattern is the paper's; a model pattern
/// here has its origin at the view's. The solid fill has no line: it gives none.
///
/// # Errors
///
/// As [`hatch_on`].
pub fn hatch(
    loops: &[Vec<ViewPoint>],
    pattern: &FillPattern,
    scale: Scale,
) -> Result<Vec<[ViewPoint; 2]>, DrawingError> {
    hatch_on(loops, pattern, scale, &Frame::default())
}

/// As [`hatch`], with a model pattern laid in `frame` (a drafting pattern ignores it: it is fixed
/// to the paper).
///
/// # Errors
///
/// [`DrawingError::Budget`] for a hatch of more than [`MOST_HATCH_LINES`] lines across the region
/// in all its families together, or marks that would make more; [`DrawingError::TooBig`] for a number past 128 bits;
/// [`DrawingError::BadShape`] for a family that cannot be laid.
pub fn hatch_on(
    loops: &[Vec<ViewPoint>],
    pattern: &FillPattern,
    scale: Scale,
    frame: &Frame,
) -> Result<Vec<[ViewPoint; 2]>, DrawingError> {
    match &pattern.body {
        FillBody::Drafting(families) => {
            // A micrometre is 6.4 steps on paper, and the model is `denominator` times larger.
            let unit = (
                mul(
                    i128::from(scale.denominator()),
                    i128::from(Length::STEPS_PER_MM),
                )?,
                1000,
            );
            lay(loops, families, unit)
        }
        FillBody::Model(families) => {
            if frame.origin == [0, 0] && frame.turn.is_none() {
                return lay(loops, families, (1, 1));
            }
            let local: Vec<Vec<ViewPoint>> = loops
                .iter()
                .map(|ring| ring.iter().map(|p| frame.local(*p)).collect())
                .collect::<Result<_, _>>()?;
            lay(&local, families, (1, 1))?
                .into_iter()
                .map(|[a, b]| Ok([frame.view(a)?, frame.view(b)?]))
                .collect()
        }
    }
}
