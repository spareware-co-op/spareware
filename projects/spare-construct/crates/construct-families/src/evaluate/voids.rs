//! A family's voids at one type's values (CON-A7-F3-P2, piece A141, job 14.17): what the recipe's
//! `voids` declare, each solved as a step's sketch is solved, for a builder to cut from the floor,
//! ceiling or face the family is hosted on and from every element it is told to cut.
//!
//! A void is written as an extrusion is (FORMAT.md, "Voids"): a closed loop of lines in a sketch,
//! swept along the sketch plane's normal between two heights measured from the plane. Here its
//! sketch is solved at the type's values exactly as `sketch.rs` solves a step's sketch (from where
//! it is stored, the least change, on the grid, the same on every run, within the same
//! [`Limits`]), and it is read back as a [`SolvedVoid`]: its outline's corners in loop order in
//! the sketch's two coordinates, and the two heights it lies between along the plane's normal, in
//! the family's own frame (the plane's offset added), the lower first. No engine is asked, and
//! nothing is drawn: a void has no solid of its own.
//!
//! **Upright prisms** ([`SolvedVoid::upright`], [`Prism`]). What a builder cuts is never the void
//! as written but the upright prisms it is made of, each a level outline between two heights:
//!
//! - a void on a level (`xy`) plane is one prism, its outline between its two heights;
//! - a void on an upright plane (`xz` or `yz`) whose every edge runs along one of its sketch's
//!   axes is cut into upright boxes exactly as a seated solid's upright profile is (the build
//!   module's `cells`: an upright line through every corner, each stretch's heights inside the
//!   outline in runs), each box a level rectangle, as deep as the void, between its run's heights.
//!
//! Why prisms: a prism standing upright keeps every face flat wherever its corners are put, so a
//! family seated at any angle ([`Seat`]) has each corner of each prism rounded once to the grid
//! ([`Prism::seated`]), and cut from layers whose faces are level it leaves only corners that are
//! grid points: the prism's own. The engine meshes no other vertex (the build module's header).
//! A void on an upright plane with a sloped edge has no such prisms and is refused
//! ([`Reason::VoidNotSquare`]). Interim: the kernel's `Engine` interface cannot turn a solid once
//! it is made, and its engine today keeps no vertex off the grid; an engine that does both (a
//! later kernel piece, with the exact kernel) cuts every void as it is written, and this rule
//! goes with the build module's.
//!
//! A prism's outline runs anticlockwise seen from above, whichever way its loop was drawn, and
//! turning or seating it keeps that. An outline with no area is refused ([`Reason::NoArea`]).
//! Whether an outline crosses itself is asked where it is cut, by the host's own boundary check,
//! which every loop cut in it passes; an upright outline that does is cut by the even-odd rule,
//! as a profile's cells are.
//!
//! Each void's prisms are worked out as it is solved, within the same [`Limits`]: a void's corners
//! count against the result-size limit as a profile's do, and an upright void's cells four each,
//! as a seated upright profile's boxes do; cutting an upright outline into cells is counted before
//! it is done (the cell-tests limit), so an outline of thousands of corners is refused at once.
//! A builder reads the prisms ([`SolvedVoid::upright`]) and works out nothing more.
//!
//! Refused, each as an [`EvalError`] at [`super::Place::Void`] unless the sketch names its own place: a
//! key two voids share, a void that starts and ends at the same height, an outline that is not
//! one closed loop, an outline with no area, an upright void with a sloped edge, and whatever
//! refuses the sketch itself (a missing sketch, a value or formula refused, a sketch the solver
//! cannot solve at these values, a limit reached).

use super::build::{cells, square};
use super::error::{EvalError, Reason};
use super::limits::{Limits, Meter, Used};
use super::seat::Seat;
use super::sketch::{Drawn, resolve};
use super::symbols::Point2;
use super::turn::Turn;
use super::values::{TypeValues, work_out};
use crate::check::Sort;
use crate::model::{Base, Key, Recipe};
use construct_params::Length;
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// One of a family's voids at one type's values, in the family's own frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolvedVoid {
    /// The void's key.
    pub key: Key,
    /// The family plane its sketch's plane is parallel to: its outline is in that plane's two
    /// coordinates, and it runs along that plane's normal.
    pub base: Base,
    /// Its outline's corners in loop order, from the start of the loop's first line, in the
    /// sketch's two coordinates.
    pub outline: Vec<Point2>,
    /// Where it starts along the plane's normal, in the family's frame: the lower of its two
    /// heights, the plane's offset added.
    pub low: Length,
    /// Where it ends: the higher of the two.
    pub high: Length,
    /// The upright prisms it is cut as, worked out as it was solved, within its limits.
    prisms: Vec<Prism>,
}

/// A recipe's voids at one type's values, with what solving them used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolvedVoids {
    /// Every void, in recipe order.
    pub voids: Vec<SolvedVoid>,
    /// What solving them used, counted as evaluation's limits count.
    pub used: Used,
}

/// An upright prism: a level outline between two heights. In the family's own frame as
/// [`SolvedVoid::upright`] gives it; where the family stands once [`Prism::turned`] or
/// [`Prism::seated`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prism {
    /// Its outline in plan, `[x, y]`, anticlockwise seen from above.
    pub plan: Vec<Point2>,
    /// The height of its lower face.
    pub low: Length,
    /// The height of its upper face.
    pub high: Length,
}

/// The voids `recipe` declares, solved for the type whose values are `values`, within the default
/// limits ([`Limits::DEFAULT`]). A recipe with no voids gives none.
///
/// # Errors
///
/// As this module's header: an [`EvalError`] naming the place and the [`Reason`].
pub fn voids(recipe: &Recipe, values: &TypeValues) -> Result<SolvedVoids, EvalError> {
    voids_within(recipe, values, Limits::DEFAULT)
}

/// As [`voids()`], within `limits`.
///
/// # Errors
///
/// As [`voids()`].
pub fn voids_within(
    recipe: &Recipe,
    values: &TypeValues,
    limits: Limits,
) -> Result<SolvedVoids, EvalError> {
    let mut meter = Meter::new(limits);
    let worked = work_out(recipe, values, &mut meter)?;
    let mut sketches: BTreeMap<Key, Drawn> = BTreeMap::new();
    let mut out: Vec<SolvedVoid> = Vec::with_capacity(recipe.voids.len());
    for void in &recipe.voids {
        let at = |reason| EvalError::at_void(&void.key, reason);
        if out.iter().any(|solved| solved.key == void.key) {
            return Err(at(Reason::Duplicate {
                key: void.key.as_str().to_owned(),
            }));
        }
        if !sketches.contains_key(&void.sketch) {
            let drawn = resolve(recipe, &void.sketch, &worked, &mut meter)?;
            sketches.insert(void.sketch.clone(), drawn);
        }
        let drawn = sketches.get(&void.sketch).ok_or_else(|| {
            at(Reason::Missing {
                sort: Sort::Sketch,
                key: void.sketch.as_str().to_owned(),
            })
        })?;
        let start = worked.length(&void.start, &mut meter).map_err(at)?;
        let end = worked.length(&void.end, &mut meter).map_err(at)?;
        if start == end {
            return Err(at(Reason::NoThickness));
        }
        let from_plane = |height: Length| {
            drawn
                .offset()
                .checked_add(height)
                .ok_or_else(|| at(Reason::OutOfRange))
        };
        let outline = drawn.outline(&void.profile).map_err(at)?;
        meter.corners(outline.len()).map_err(at)?;
        let (base, low, high) = (
            drawn.base(),
            from_plane(start.min(end))?,
            from_plane(start.max(end))?,
        );
        let prisms = upright(base, &outline, [low, high], &mut meter).map_err(at)?;
        out.push(SolvedVoid {
            key: void.key.clone(),
            base,
            outline,
            low,
            high,
            prisms,
        });
    }
    Ok(SolvedVoids {
        voids: out,
        used: meter.used(),
    })
}

/// Twice the area a ring of grid steps holds, above zero when it runs anticlockwise; `None`
/// beyond a 128-bit number (a ring within the engine's range is far inside it).
fn twice_area(ring: &[[i64; 2]]) -> Option<i128> {
    let mut sum: i128 = 0;
    for (i, a) in ring.iter().enumerate() {
        let next = i.checked_add(1)?.checked_rem(ring.len())?;
        let b = ring.get(next)?;
        let (ax, ay) = (i128::from(a[0]), i128::from(a[1]));
        let (bx, by) = (i128::from(b[0]), i128::from(b[1]));
        let cross = ax.checked_mul(by)?.checked_sub(bx.checked_mul(ay)?)?;
        sum = sum.checked_add(cross)?;
    }
    Some(sum)
}

impl SolvedVoid {
    /// The void as the upright prisms it is cut as, in the family's own frame (this module's
    /// header): one for a void on a level plane; for one on an upright plane, an upright box for
    /// each cell of its outline, in the cells' order, each sharing part of a side with one before
    /// it. Worked out, and counted against the limits, when the void was solved.
    #[must_use]
    pub fn upright(&self) -> &[Prism] {
        &self.prisms
    }
}

/// The upright prisms of a void on a `base` plane with corners `outline` between `heights`
/// (`[low, high]`), each upright void's cells counted by `meter` ([`SolvedVoid::upright`]).
///
/// # Errors
///
/// [`Reason::NoArea`] for an outline with no area, [`Reason::VoidNotSquare`] for a void on an
/// upright plane with an edge along neither of its sketch's axes, [`Reason::OutOfRange`] beyond
/// the numbers a ring within the engine's range has, and [`Reason::LimitReached`] for cells past
/// the limits.
fn upright(
    base: Base,
    outline: &[Point2],
    [low, high]: [Length; 2],
    meter: &mut Meter,
) -> Result<Vec<Prism>, Reason> {
    let ring: Vec<[i64; 2]> = outline
        .iter()
        .map(|p| [p[0].steps(), p[1].steps()])
        .collect();
    let clockwise = match twice_area(&ring).ok_or(Reason::OutOfRange)?.cmp(&0) {
        Ordering::Equal => return Err(Reason::NoArea),
        Ordering::Less => true,
        Ordering::Greater => false,
    };
    let side = match base {
        Base::Xy => {
            let mut plan = outline.to_vec();
            if clockwise {
                plan.reverse();
            }
            return Ok(vec![Prism { plan, low, high }]);
        }
        Base::Xz => false,
        Base::Yz => true,
    };
    if !square(&ring) {
        return Err(Reason::VoidNotSquare);
    }
    Ok(cells(&[ring.as_slice()], meter)?
        .into_iter()
        .map(|[u0, u1, v0, v1]| {
            let (u0, u1) = (Length::from_steps(u0), Length::from_steps(u1));
            // Anticlockwise from above: the sketch's first coordinate is the family's x on an xz
            // plane and its y on a yz plane, and the void runs along the other.
            let plan = if side {
                vec![[low, u0], [high, u0], [high, u1], [low, u1]]
            } else {
                vec![[u0, low], [u1, low], [u1, high], [u0, high]]
            };
            Prism {
                plan,
                low: Length::from_steps(v0),
                high: Length::from_steps(v1),
            }
        })
        .collect())
}

impl Prism {
    /// The prism as the family stands turned by `turn` about its z axis: every corner turned,
    /// exactly, its heights kept.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfRange`] where a coordinate has no negative.
    pub fn turned(&self, turn: Turn) -> Result<Prism, Reason> {
        self.put(|p| turn.plan(p))
    }

    /// The prism as the family stands seated by `seat` (piece A83): every corner put through the
    /// seat, each the nearest grid step to where the exact turn puts it, rounded once; its
    /// heights raised by the seat's lift ([`Seat::lift`]). Its faces stay flat and its outline
    /// anticlockwise whatever the seat.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfRange`] beyond a 64-bit number of steps.
    pub fn seated(&self, seat: &Seat) -> Result<Prism, Reason> {
        let mut seated = self.put(|p| seat.plan(p))?;
        let lift = Length::from_steps(seat.lift());
        seated.low = seated.low.checked_add(lift).ok_or(Reason::OutOfRange)?;
        seated.high = seated.high.checked_add(lift).ok_or(Reason::OutOfRange)?;
        Ok(seated)
    }

    /// The prism with every corner of its plan put through `put`.
    fn put(&self, put: impl Fn([i64; 2]) -> Option<[i64; 2]>) -> Result<Prism, Reason> {
        let plan = self
            .plan
            .iter()
            .map(|p| {
                put([p[0].steps(), p[1].steps()])
                    .map(|[x, y]| [Length::from_steps(x), Length::from_steps(y)])
                    .ok_or(Reason::OutOfRange)
            })
            .collect::<Result<Vec<Point2>, Reason>>()?;
        Ok(Prism {
            plan,
            low: self.low,
            high: self.high,
        })
    }
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, reason = "tests; whole numbers")]
mod tests {
    use super::*;

    /// Twice a ring's area is above zero anticlockwise, below zero clockwise and zero along a
    /// line: a 4 by 3 rectangle holds 12, so 24 either way.
    #[test]
    fn twice_the_area_of_a_ring_is_signed_by_the_way_it_runs() {
        let anticlockwise = [[0, 0], [4, 0], [4, 3], [0, 3]];
        let clockwise = [[0, 0], [0, 3], [4, 3], [4, 0]];
        assert_eq!(twice_area(&anticlockwise), Some(24));
        assert_eq!(twice_area(&clockwise), Some(-24));
        assert_eq!(twice_area(&[[0, 0], [2, 2], [5, 5]]), Some(0));
        assert_eq!(twice_area(&[]), Some(0));
        // At the far corners of the engine's range the sum still fits.
        let far = (1_i64 << 40) - 1;
        let ring = [[-far, -far], [far, -far], [far, far], [-far, far]];
        assert_eq!(
            twice_area(&ring),
            Some(8 * i128::from(far) * i128::from(far))
        );
    }
}
