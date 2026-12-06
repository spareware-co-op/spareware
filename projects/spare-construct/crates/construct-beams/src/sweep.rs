//! Where a beam's section stands in space, and what it sweeps: the exact arithmetic between a
//! beam's line and the corners a builder extrudes.
//!
//! **The line** ([`Line`]): from its start to its end in grid steps, x and y where they stand in
//! plan and z above the beam's base (its start's height before it is cut back). It runs some way
//! across in plan ([`BeamError::NoRun`] otherwise), at most [`MOST_LENGTH`] end to end, and
//! rises at most 60 degrees ([`BeamError::TooSteep`]: rise squared at most three times the plan
//! run squared).
//!
//! **The section** ([`Sweep::of`]): the profile stands in the upright plane through the line's
//! start square to its run in plan, `u` across (toward the left of the run) and `v` up, the top of
//! its box on the line and the middle of its box across on it (the line is the beam's top, along
//! its middle: the usual setting out of a beam). On a sloping beam each `v` is stretched by the
//! slope's `length / run in plan`, so the section square to the beam is the profile's and the ends
//! are cut plumb. The section is then swept along the line's run, start to end, so every corner at
//! the end is a corner at the start moved by the same whole steps, and every face is flat.
//!
//! **Exact, then rounded once.** A run along the grid's x or y axis puts every `u` on the grid as
//! it is. At another angle a corner's place across is `u` times the run's square-to-it direction,
//! a square root, and each `v` on a slope is stretched by a square root: each is rounded once to
//! the nearest step, halves away from zero, decided in whole numbers (the root is never taken in
//! floating point), so within half a step of where it would be. At an angle in plan a section's
//! corners are flat only when they stand at two places across at most (a rectangle's two sides):
//! any other is refused by name ([`BeamError::NotFlat`]), as a curtain wall's mullions off the
//! grid's axes are.

use crate::beam::MOST_LENGTH;
use crate::error::BeamError;
use construct_params::Length;
use construct_profiles::Profile;

/// A beam's line, in grid steps (the module header).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// Its start: x, y, and z above the beam's base.
    pub start: [i64; 3],
    /// Its end.
    pub end: [i64; 3],
}

/// `a - b`, each coordinate, if it fits.
fn minus3(a: [i64; 3], b: [i64; 3]) -> Result<[i64; 3], BeamError> {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    Ok([
        ax.checked_sub(bx).ok_or(BeamError::OutOfRange)?,
        ay.checked_sub(by).ok_or(BeamError::OutOfRange)?,
        az.checked_sub(bz).ok_or(BeamError::OutOfRange)?,
    ])
}

/// `x * x + y * y (+ z * z)` in 128 bits, if it fits.
fn square_sum(values: &[i64]) -> Result<i128, BeamError> {
    values.iter().try_fold(0_i128, |sum, &v| {
        i128::from(v)
            .checked_mul(i128::from(v))
            .and_then(|sq| sum.checked_add(sq))
            .ok_or(BeamError::OutOfRange)
    })
}

/// The whole number nearest `b * sqrt(num / den)`, halves away from zero, with no root taken in
/// floating point: `num` not below zero and `den` above zero (else [`BeamError::OutOfRange`]).
/// `|x| = sqrt(q)` for `q = b² num / den`; its whole part is the integer root of `q`'s whole part,
/// and it rounds up when `4 b² num` is at least `(2 f + 1)² den`.
fn times_root(b: i128, num: i128, den: i128) -> Result<i64, BeamError> {
    let wide = |v: i128| u128::try_from(v).map_err(|_| BeamError::OutOfRange);
    let (num, den) = (wide(num)?, wide(den)?);
    let square = b.unsigned_abs().checked_mul(b.unsigned_abs());
    let top = square
        .and_then(|sq| sq.checked_mul(num))
        .ok_or(BeamError::OutOfRange)?;
    let whole = top.checked_div(den).ok_or(BeamError::OutOfRange)?.isqrt();
    let odd = whole
        .checked_mul(2)
        .and_then(|w| w.checked_add(1))
        .ok_or(BeamError::OutOfRange)?;
    let up = top
        .checked_mul(4)
        .zip(odd.checked_mul(odd).and_then(|o| o.checked_mul(den)))
        .map(|(lhs, rhs)| lhs >= rhs)
        .ok_or(BeamError::OutOfRange)?;
    let magnitude = if up {
        whole.checked_add(1).ok_or(BeamError::OutOfRange)?
    } else {
        whole
    };
    let magnitude = i64::try_from(magnitude).map_err(|_| BeamError::OutOfRange)?;
    Ok(if b.is_negative() {
        magnitude.wrapping_neg()
    } else {
        magnitude
    })
}

impl Line {
    /// From its start to its end.
    ///
    /// # Errors
    /// [`BeamError::OutOfRange`] for a difference past what a step count holds.
    pub fn run(&self) -> Result<[i64; 3], BeamError> {
        minus3(self.end, self.start)
    }

    /// Its length end to end, to the nearest step (halves up), decided in whole numbers.
    ///
    /// # Errors
    /// [`BeamError::OutOfRange`] for a line past what a length holds.
    pub fn length(&self) -> Result<Length, BeamError> {
        let [dx, dy, dz] = self.run()?;
        let square = square_sum(&[dx, dy, dz])?;
        Ok(Length::from_steps(times_root(1, square, 1)?))
    }

    /// The line checked: some run across in plan, at most [`MOST_LENGTH`] long, at most 60
    /// degrees steep.
    ///
    /// # Errors
    /// [`BeamError::NoRun`], [`BeamError::TooLong`], [`BeamError::TooSteep`];
    /// [`BeamError::OutOfRange`] for a line past what a step count holds.
    pub fn check(&self) -> Result<(), BeamError> {
        let [dx, dy, dz] = self.run()?;
        let plan = square_sum(&[dx, dy])?;
        if plan == 0 {
            return Err(BeamError::NoRun);
        }
        let whole = square_sum(&[dx, dy, dz])?;
        let most = square_sum(&[MOST_LENGTH.steps()])?;
        if whole > most {
            return Err(BeamError::TooLong {
                length: self.length()?,
            });
        }
        let steep = square_sum(&[dz])?;
        if steep > plan.checked_mul(3).ok_or(BeamError::OutOfRange)? {
            return Err(BeamError::TooSteep);
        }
        Ok(())
    }
}

/// A beam's section stood at its line's start, and the run it is swept along (the module header).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sweep {
    /// The section's outer ring at the start, `[x, y, z]` in grid steps, turning anticlockwise
    /// seen from ahead along the run looking back (so its normal points along the run).
    pub outer: Vec<[i64; 3]>,
    /// Its holes, each turning the other way.
    pub holes: Vec<Vec<[i64; 3]>>,
    /// Convex pieces covering it exactly, each turning as the outer ring does.
    pub pieces: Vec<Vec<[i64; 3]>>,
    /// The run it is swept along: the line's, start to end.
    pub by: [i64; 3],
    /// Its outline in plan: the right side's start and end, the left side's end and start
    /// (anticlockwise from above).
    pub footprint: [[i64; 2]; 4],
    /// How far below the line its section reaches, straight down: its depth stretched by the
    /// slope, rounded once.
    pub below: i64,
}

/// How the profile's `u` and `v` are stood in space for a run `[dx, dy, dz]`.
struct Frame {
    run: [i64; 3],
    /// The run's plan length squared.
    plan: i128,
    /// Its whole length squared.
    whole: i128,
}

impl Frame {
    /// Where `u` across stands from the line, in plan: `u` times the run's left-hand direction.
    fn across(&self, u: i64) -> Result<[i64; 2], BeamError> {
        let [dx, dy, _] = self.run;
        let u = i128::from(u);
        let x = u
            .checked_mul(i128::from(dy))
            .and_then(i128::checked_neg)
            .ok_or(BeamError::OutOfRange)?;
        let y = u.checked_mul(i128::from(dx)).ok_or(BeamError::OutOfRange)?;
        Ok([times_root(x, 1, self.plan)?, times_root(y, 1, self.plan)?])
    }

    /// How far a point `b` below the box's top in the profile stands below the line, straight
    /// down: `b` stretched by the slope.
    fn down(&self, b: i64) -> Result<i64, BeamError> {
        times_root(i128::from(b), self.whole, self.plan)
    }
}

/// `a + b` in plan, if it fits.
fn plus2(a: [i64; 2], b: [i64; 2]) -> Result<[i64; 2], BeamError> {
    let [ax, ay] = a;
    let [bx, by] = b;
    Ok([
        ax.checked_add(bx).ok_or(BeamError::OutOfRange)?,
        ay.checked_add(by).ok_or(BeamError::OutOfRange)?,
    ])
}

impl Sweep {
    /// `profile` stood at `line`'s start and swept along it (the module header).
    ///
    /// # Errors
    /// The line's refusals ([`Line::check`]); [`BeamError::NotFlat`] for a section of more than
    /// two places across on a run at an angle to the grid's axes; [`BeamError::OutOfRange`] for a
    /// corner past what a step count holds.
    pub fn of(line: &Line, profile: &Profile) -> Result<Sweep, BeamError> {
        line.check()?;
        let run = line.run()?;
        let [dx, dy, dz] = run;
        let frame = Frame {
            run,
            plan: square_sum(&[dx, dy])?,
            whole: square_sum(&[dx, dy, dz])?,
        };
        let outline = profile.outline();
        let rings = || {
            std::iter::once(outline.outer())
                .chain(outline.holes().iter().map(Vec::as_slice))
                .chain(outline.pieces().iter().map(Vec::as_slice))
        };
        let mut places: Vec<i64> = rings().flatten().map(|[u, _]| u.steps()).collect();
        places.sort_unstable();
        places.dedup();
        if dx != 0 && dy != 0 && places.len() > 2 {
            return Err(BeamError::NotFlat {
                shape: profile.shape().word().to_owned(),
            });
        }
        let top = outline
            .outer()
            .iter()
            .map(|[_, v]| v.steps())
            .max()
            .ok_or(BeamError::OutOfRange)?;
        let [sx, sy, sz] = line.start;
        let place = |[u, v]: &[Length; 2]| -> Result<[i64; 3], BeamError> {
            let [ox, oy] = frame.across(u.steps())?;
            let down = frame.down(v.steps().checked_sub(top).ok_or(BeamError::OutOfRange)?)?;
            Ok([
                sx.checked_add(ox).ok_or(BeamError::OutOfRange)?,
                sy.checked_add(oy).ok_or(BeamError::OutOfRange)?,
                sz.checked_add(down).ok_or(BeamError::OutOfRange)?,
            ])
        };
        let stand = |ring: &[[Length; 2]]| ring.iter().map(place).collect::<Result<Vec<_>, _>>();
        let outer = stand(outline.outer())?;
        let holes = outline
            .holes()
            .iter()
            .map(|h| stand(h))
            .collect::<Result<_, _>>()?;
        let pieces = outline
            .pieces()
            .iter()
            .map(|p| stand(p))
            .collect::<Result<_, _>>()?;
        let below = outer
            .iter()
            .map(|&[_, _, z]| sz.checked_sub(z))
            .try_fold(0_i64, |most, b| b.map(|b| most.max(b)))
            .ok_or(BeamError::OutOfRange)?;
        let (Some(&left), Some(&right)) = (places.last(), places.first()) else {
            return Err(BeamError::OutOfRange);
        };
        let at_start = |u: i64| plus2([sx, sy], frame.across(u)?);
        let (left_start, right_start) = (at_start(left)?, at_start(right)?);
        let [dx, dy, _] = run;
        Ok(Sweep {
            outer,
            holes,
            pieces,
            by: run,
            footprint: [
                right_start,
                plus2(right_start, [dx, dy])?,
                plus2(left_start, [dx, dy])?,
                left_start,
            ],
            below,
        })
    }

    /// How high it stands at the line's start (`end` false) or end (`end` true): from `below`
    /// under the line up to the line, z above the beam's base.
    ///
    /// # Errors
    /// [`BeamError::OutOfRange`] for a height past what a step count holds.
    pub fn span_at(&self, line: &Line, end: bool) -> Result<[i64; 2], BeamError> {
        let [_, _, z] = if end { line.end } else { line.start };
        Ok([z.checked_sub(self.below).ok_or(BeamError::OutOfRange)?, z])
    }
}
