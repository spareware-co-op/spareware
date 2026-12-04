//! A curtain wall in plan (job 14.1, CON-A4-F6-P1, piece A84): every solid of a filled
//! `wall.curtain` recipe as a quadrilateral on the kernel's grid and the heights it rises between,
//! and every door panel where its family stands. Both builders ([`crate::kernel`] and
//! [`crate::stand_in`]) read a curtain wall through this one module, so they cannot disagree.
//!
//! The layout is construct-curtain's ([`construct_curtain::Grid`]): each solid a box in the wall's
//! frame, along its line from its start, across it toward its exterior (the right walking from the
//! start to the end) and up from its base, exactly. Here a frame point `(u, w)` goes into the plan
//! as `start + A(u) + R(w)`: `A(u)` is `(end - start) * u / L`, `L` the line's length to the nearest
//! step (so `A(L)` is exactly `end - start`), and `R(w)` is [`crate::wall_plan`]'s offset across,
//! each coordinate of each rounded to the nearest step, a half away from zero. That is each corner
//! rounded once along and once across: two solids that share a place along the wall, or a face
//! across it, share its corners bit for bit, and every box's plan is a parallelogram on grid
//! points. A wall along an axis has no rounding at all. Each solid rises straight up between two
//! heights, exactly; the base is the element's frame's `z = 0`.
//!
//! A mullion made from one of the document's profiles other than a rectangle (job 14.1c) keeps its
//! box's quadrilateral and heights, and carries its cross-section swept along it ([`Swept`]),
//! which both builders build in its place: a vertical one's outline put into the plan by the same
//! rule as a box's corners and swept up, a horizontal one's put on the wall's frame at its run's
//! start and swept along the wall (only in a wall along x or y: elsewhere its outline would not be
//! flat once rounded, refused by name).
//!
//! A door panel ([`PlanDoor`]): its family stands on its panel's foot, its origin at the panel's
//! middle on the wall's line, turned by quarter turns so that its `+y` points out of the wall's
//! exterior and its `+x` a quarter turn clockwise from that (a turn, never a mirror), as a family
//! hosted in a wall stands ([`crate::hosting`]); its family's `width` and `height` parameters are
//! set to its panel's. Only a curtain wall along x or y holds one: a family is turned by quarter
//! turns only (`DoorAtAngle`).
//!
//! Depends on construct-model (recipes), construct-params (lengths), construct-curtain (the layout)
//! and construct-families (a door's turn). Nothing here is interim: the rounding rule is the
//! kernel's grid's, and an exact kernel takes the same corners.

use crate::stand_in::{dot, newell};
use crate::wall_plan::Plan;
use construct_curtain::{
    CurtainError, Direction, DoorPanel, Filled, FrameBox, Grid, MullionSection, Solid,
};
use construct_families::Turn;
use construct_model::geometry::{GeometryError, Recipe};
use construct_params::Length;

/// The operation of a curtain wall.
pub const OP: &str = construct_curtain::OP;

/// The key of the family parameter a door panel's width is set to.
pub const DOOR_WIDTH: &str = "width";

/// The key of the family parameter a door panel's height is set to.
pub const DOOR_HEIGHT: &str = "height";

fn fault(code: &str, message: impl Into<String>) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message: message.into(),
    }
}

fn too_big() -> GeometryError {
    fault("TooBig", "a length is beyond the kernel's grid")
}

/// Whether `recipe` is a curtain wall's.
#[must_use]
pub fn is_curtain(recipe: &Recipe) -> bool {
    construct_curtain::is_curtain(recipe)
}

/// One solid in plan: its key, what it does, its material, its four corners anticlockwise seen
/// from above (grid steps, the element's frame) and the heights it rises between (grid steps).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanSolid {
    /// Its key within the wall.
    pub key: String,
    /// What it is: `panel.glazed`, `panel.solid` or `mullion`.
    pub function: &'static str,
    /// Its material's ID.
    pub material: String,
    /// Its plan, anticlockwise from above: the box round it.
    pub corners: [[i64; 2]; 4],
    /// From and to, up.
    pub z: [i64; 2],
    /// A mullion made from one of the document's profiles other than a rectangle (job 14.1c): its
    /// cross-section swept along it, which a builder builds in place of the box.
    pub swept: Option<Swept>,
}

/// A mullion's cross-section where it starts, swept along it: every corner a grid point of the
/// element's frame (grid steps), each ring turning anticlockwise seen from where `by` points (so a
/// builder makes its caps and sides as it does a box's), the holes the other way round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Swept {
    /// The outer ring.
    pub outer: Vec<[i64; 3]>,
    /// The holes.
    pub holes: Vec<Vec<[i64; 3]>>,
    /// Convex pieces covering it exactly, for a builder that takes convex rings only.
    pub pieces: Vec<Vec<[i64; 3]>>,
    /// How far, and which way, it is swept: up a vertical mullion, along a horizontal one.
    pub by: [i64; 3],
}

/// One door panel, as its family is placed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanDoor {
    /// Its key within the wall.
    pub key: String,
    /// The family and type.
    pub door: DoorPanel,
    /// The width its family is set to.
    pub width: Length,
    /// The height its family is set to.
    pub height: Length,
    /// Where its family's origin stands: grid steps, the element's frame.
    pub origin: [i64; 3],
    /// How it is turned.
    pub turn: Turn,
}

/// A curtain wall in plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurtainPlan {
    /// Its line.
    pub line: Plan,
    /// Its layout.
    pub grid: Grid,
    /// Its solids, in the layout's order.
    pub solids: Vec<PlanSolid>,
    /// Its door panels.
    pub doors: Vec<PlanDoor>,
    /// The box round everything it holds in its frame, in plan, anticlockwise from above.
    pub outline: [[i64; 2]; 4],
    /// Its height, in grid steps.
    pub height: i64,
}

/// The nearest whole number to `a / b`, a half away from zero, for `b` above zero.
fn nearest(a: i128, b: i128) -> Option<i64> {
    let twice = a.checked_mul(2)?;
    let q = if a >= 0 {
        twice.checked_add(b)?.checked_div(b.checked_mul(2)?)?
    } else {
        twice.checked_sub(b)?.checked_div(b.checked_mul(2)?)?
    };
    i64::try_from(q).ok()
}

/// How the wall's frame goes into the plan.
struct Frame {
    line: Plan,
    length: i64,
}

impl Frame {
    /// `A(u)`: the point `u` along the line, from its start, before the start is added.
    fn along(&self, u: Length) -> Result<[i64; 2], GeometryError> {
        let [dx, dy] = self.line.direction();
        let (u, l) = (i128::from(u.steps()), i128::from(self.length));
        let a = |d: i64| {
            i128::from(d)
                .checked_mul(u)
                .and_then(|n| nearest(n, l))
                .ok_or_else(too_big)
        };
        Ok([a(dx)?, a(dy)?])
    }

    /// The plan point of the frame point `u` along and `w` across.
    fn point(&self, u: Length, w: Length) -> Result<[i64; 2], GeometryError> {
        let [ax, ay] = self.along(u)?;
        let [rx, ry] = self.line.across(w.steps())?;
        let [sx, sy] = self.line.start();
        let add3 = |s: i64, a: i64, r: i64| s.checked_add(a)?.checked_add(r);
        Ok([
            add3(sx, ax, rx).ok_or_else(too_big)?,
            add3(sy, ay, ry).ok_or_else(too_big)?,
        ])
    }

    /// The plan of a box from `along` and `across`, anticlockwise seen from above.
    fn quad(
        &self,
        along: [Length; 2],
        across: [Length; 2],
    ) -> Result<[[i64; 2]; 4], GeometryError> {
        let [u0, u1] = along;
        let [w0, w1] = across;
        let corners = [
            self.point(u0, w0)?,
            self.point(u1, w0)?,
            self.point(u1, w1)?,
            self.point(u0, w1)?,
        ];
        Ok(anticlockwise(corners))
    }
}

/// Where a profiled mullion's cross-section stands, in the wall's frame: the middle of its box
/// across, and along (a vertical mullion, standing on its foot) or up (a horizontal one, from its
/// run's start).
enum Seat {
    /// A vertical mullion: its middle along and across, and its foot.
    Standing {
        along: Length,
        across: Length,
        foot: i64,
    },
    /// A horizontal mullion: its run's start, and its middle across and up.
    Lying {
        start: Length,
        across: Length,
        up: Length,
    },
}

impl Frame {
    /// The grid point of the cross-section's point `(u, v)` seated as `seat` says.
    fn seated(&self, seat: &Seat, [u, v]: [Length; 2]) -> Result<[i64; 3], GeometryError> {
        let plus = |a: Length, b: Length| a.checked_add(b).ok_or_else(too_big);
        match *seat {
            Seat::Standing {
                along,
                across,
                foot,
            } => {
                let [x, y] = self.point(plus(along, u)?, plus(across, v)?)?;
                Ok([x, y, foot])
            }
            Seat::Lying { start, across, up } => {
                let [x, y] = self.point(start, plus(across, v)?)?;
                Ok([x, y, steps(plus(up, u)?)])
            }
        }
    }

    /// A mullion's cross-section swept along it, as [`Swept`] says: its `u` along the wall for a
    /// vertical mullion (swept up from its foot), up it for a horizontal one (swept along the
    /// wall from its run's start), its `v` across, both about the middle of its box. A vertical
    /// one's corners are each rounded once, as a box's are; a horizontal one is laid out only in
    /// a wall along x or y, where nothing is rounded.
    fn swept(&self, frame: &FrameBox, section: &MullionSection) -> Result<Swept, GeometryError> {
        let middle = |[a, b]: [Length; 2]| {
            let twice = a.steps().checked_add(b.steps()).ok_or_else(too_big)?;
            if twice.checked_rem(2) != Some(0) {
                return Err(fault(
                    "BadCurtain",
                    "a mullion's box has no middle on the grid",
                ));
            }
            twice
                .checked_div(2)
                .map(Length::from_steps)
                .ok_or_else(too_big)
        };
        let across = middle(frame.across)?;
        let [z0, z1] = frame.up.map(steps);
        let (seat, by) = match section.direction {
            Direction::Vertical => (
                Seat::Standing {
                    along: middle(frame.along)?,
                    across,
                    foot: z0,
                },
                [0, 0, z1.checked_sub(z0).ok_or_else(too_big)?],
            ),
            Direction::Horizontal => {
                if self.line.axis().is_none() {
                    return Err(fault(
                        "BadCurtain",
                        CurtainError::ProfileAtAngle(section.profile.clone()).to_string(),
                    ));
                }
                let [r0, r1] = frame.along;
                let [ax0, ay0] = self.along(r0)?;
                let [ax1, ay1] = self.along(r1)?;
                (
                    Seat::Lying {
                        start: r0,
                        across,
                        up: middle(frame.up)?,
                    },
                    [
                        ax1.checked_sub(ax0).ok_or_else(too_big)?,
                        ay1.checked_sub(ay0).ok_or_else(too_big)?,
                        0,
                    ],
                )
            }
        };
        let ring = |points: &[[Length; 2]]| -> Result<Vec<[i64; 3]>, GeometryError> {
            points.iter().map(|&p| self.seated(&seat, p)).collect()
        };
        let outline = &section.outline;
        let mut outer = ring(outline.outer())?;
        let mut holes = outline
            .holes()
            .iter()
            .map(|h| ring(h))
            .collect::<Result<Vec<_>, _>>()?;
        let mut pieces = outline
            .pieces()
            .iter()
            .map(|p| ring(p))
            .collect::<Result<Vec<_>, _>>()?;
        // Put into the plan (across is the line's right), a ring may turn the other way seen from
        // where it is swept: then every ring is turned round.
        if dot(newell(&outer), by) < 0 {
            outer.reverse();
            for r in holes.iter_mut().chain(pieces.iter_mut()) {
                r.reverse();
            }
        }
        Ok(Swept {
            outer,
            holes,
            pieces,
            by,
        })
    }
}

/// Four corners in the order that turns anticlockwise seen from above.
fn anticlockwise(corners: [[i64; 2]; 4]) -> [[i64; 2]; 4] {
    let [p0, p1, _, p3] = corners;
    let (ax, ay) = (
        i128::from(p1[0]).saturating_sub(i128::from(p0[0])),
        i128::from(p1[1]).saturating_sub(i128::from(p0[1])),
    );
    let (bx, by) = (
        i128::from(p3[0]).saturating_sub(i128::from(p0[0])),
        i128::from(p3[1]).saturating_sub(i128::from(p0[1])),
    );
    let turn = ax.saturating_mul(by).saturating_sub(ay.saturating_mul(bx));
    if turn >= 0 {
        corners
    } else {
        let [c0, c1, c2, c3] = corners;
        [c0, c3, c2, c1]
    }
}

/// A grid point's coordinate from a length.
fn steps(l: Length) -> i64 {
    l.steps()
}

impl CurtainPlan {
    /// A curtain wall's plan, read from its filled recipe.
    ///
    /// # Errors
    ///
    /// `BadCurtain` for a recipe or a layout construct-curtain refuses, in its words; `DoorAtAngle`
    /// for a door panel in a wall that runs at an angle; `ZeroLength` and `TooBig` for a line the
    /// grid cannot hold.
    pub fn of(recipe: &Recipe) -> Result<CurtainPlan, GeometryError> {
        let bad = |e: construct_curtain::CurtainError| fault("BadCurtain", e.to_string());
        let filled = Filled::of(recipe).map_err(bad)?;
        let grid = filled.curtain.grid().map_err(bad)?;
        let [start, end] = [filled.start, filled.end].map(|[x, y]| [steps(x), steps(y)]);
        let line = Plan::new(start, end)?;
        let frame = Frame {
            line,
            length: steps(filled.curtain.length()),
        };
        let solids = grid
            .solids()
            .map_err(bad)?
            .iter()
            .map(|solid: &Solid| {
                Ok(PlanSolid {
                    key: solid.key.clone(),
                    function: solid.part.word(),
                    material: solid.material.as_str().to_owned(),
                    corners: frame.quad(solid.frame.along, solid.frame.across)?,
                    z: solid.frame.up.map(steps),
                    swept: solid
                        .section
                        .as_ref()
                        .map(|section| frame.swept(&solid.frame, section))
                        .transpose()?,
                })
            })
            .collect::<Result<Vec<_>, GeometryError>>()?;
        let places = grid.doors().map_err(bad)?;
        let mut doors = Vec::with_capacity(places.len());
        if !places.is_empty() {
            let axis = line.axis().ok_or_else(|| {
                fault(
                    "DoorAtAngle",
                    "a door panel stands only in a curtain wall along x or y, until a family \
                     can be turned by any angle",
                )
            })?;
            let [ux, uy] = axis.unit();
            // +y out of the exterior, the line's right: (uy, -ux); +x then takes (-ux, -uy).
            let neg = |v: i64| v.checked_neg().ok_or_else(too_big);
            let turn = Turn::taking_x_to([neg(ux)?, neg(uy)?]).ok_or_else(too_big)?;
            for place in places {
                let [x, y] = frame.point(place.middle, Length::from_steps(0))?;
                doors.push(PlanDoor {
                    key: place.key,
                    door: place.door,
                    width: place.width,
                    height: place.height,
                    origin: [x, y, steps(place.foot)],
                    turn,
                });
            }
        }
        // The box round every solid and door across, for the whole length and past it where a
        // corner member stands beyond the wall's end (construct-curtain's corners).
        let mut low = Length::from_steps(0);
        let mut high = Length::from_steps(0);
        let mut first = Length::from_steps(0);
        let mut last = filled.curtain.length();
        for solid in grid.solids().map_err(bad)? {
            let [a, b] = solid.frame.across;
            low = low.min(a);
            high = high.max(b);
            let [s, e] = solid.frame.along;
            first = first.min(s);
            last = last.max(e);
        }
        let outline = frame.quad([first, last], [low, high])?;
        Ok(CurtainPlan {
            line,
            grid,
            solids,
            doors,
            outline,
            height: steps(filled.curtain.height()),
        })
    }
}
