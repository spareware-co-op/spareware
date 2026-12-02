//! A profile: what it is ([`Shape`], the sizes a person gives) and its exact outline ([`Outline`])
//! in its own frame, checked once when it is made ([`Profile::new`]).
//!
//! The frame: `u` across the member one way and `v` the other, both through the middle of the
//! profile's box (the box round its outline), so a profile is placed by its box as a rectangle of
//! the same width (along `u`) and depth (along `v`) would be. A mullion's `u` is along the face it
//! stands on and its `v` across the wall, toward its exterior.
//!
//! Every corner is a whole grid step: a size the outline halves (a width, a depth, a diameter, a
//! web) must halve on the grid. A round profile's arc is interim ([`crate::round`]).
//!
//! **Corner profiles** stand where two members meet at a right angle (a curtain wall's end, where
//! the next one turns away from it). Each is drawn for a member that ends at the corner on its
//! high `u` side, the corner turning toward low `v`: its outside corner is the box's high `u`,
//! high `v` corner, and the faces that meet the two members are its low `u` and low `v` sides. At
//! a member's other end the outline is mirrored ([`Outline::mirrored`]).

use crate::error::ProfileError;
use crate::ring::{self, Steps};
use crate::round;
use construct_params::{Area, Length};

/// The least any size of a profile may be: 1 mm.
pub const LEAST_SIZE: Length = Length::from_mm(1);

/// The most any size of a profile may be, and the most its box may measure each way: 2 m.
pub const MOST_SIZE: Length = Length::from_mm(2_000);

/// The most corners a person's own outline may have.
pub const MOST_CORNERS: usize = 256;

/// What a profile is: its kind and the sizes a person gives it. Only [`Profile::new`] checks them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A solid rectangle, `width` along `u` by `depth` along `v`.
    Rectangle {
        /// Along `u`.
        width: Length,
        /// Along `v`.
        depth: Length,
    },
    /// A solid round of `diameter`.
    Circle {
        /// Across.
        diameter: Length,
    },
    /// An angle: two legs of one `thickness` at a right angle, one along the box's low `v` side
    /// (`width` long) and one up its low `u` side (`depth` long).
    Angle {
        /// Along `u`.
        width: Length,
        /// Along `v`.
        depth: Length,
        /// Of each leg.
        thickness: Length,
    },
    /// A tee: a `flange` thick across the box's high `v` side, `width` long, and a `web` thick
    /// centred on `u` below it, the whole `depth` deep.
    Tee {
        /// Along `u`: the flange's length.
        width: Length,
        /// Along `v`: the whole tee.
        depth: Length,
        /// The flange's thickness.
        flange: Length,
        /// The web's thickness.
        web: Length,
    },
    /// An I: a `flange` thick across each of the box's low and high `v` sides, joined by a `web`
    /// centred on `u`.
    I {
        /// Along `u`: each flange's length.
        width: Length,
        /// Along `v`: the whole section.
        depth: Length,
        /// Each flange's thickness.
        flange: Length,
        /// The web's thickness.
        web: Length,
    },
    /// A hollow box: a rectangle with walls `wall` thick all round.
    Hollow {
        /// Along `u`.
        width: Length,
        /// Along `v`.
        depth: Length,
        /// Each side's thickness.
        wall: Length,
    },
    /// A person's own closed outline: its corners in order, either way round, anywhere; the
    /// profile keeps it anticlockwise and moved so its box's middle is the origin.
    Own {
        /// The corners.
        outline: Vec<[Length; 2]>,
    },
    /// A corner angle: legs of one `thickness` along the box's high `v` side (`width` long) and
    /// down its high `u` side (`depth` long), meeting at the outside corner.
    CornerAngle {
        /// Along `u`.
        width: Length,
        /// Along `v`.
        depth: Length,
        /// Of each leg.
        thickness: Length,
    },
    /// A corner V: two legs `size` long and `thickness` thick at the outside corner, as a corner
    /// angle's, each end cut square to the corner's bisector.
    CornerV {
        /// Along `u` and along `v`.
        size: Length,
        /// Of each leg.
        thickness: Length,
    },
    /// A corner trapezoid: the box `size` square with its outside corner cut off `cut` back along
    /// each side and its inside half cut away along the diagonal, so its outer and inner faces are
    /// square to the corner's bisector and its sides lie along the box's high `u` and high `v`
    /// sides.
    CornerTrapezoid {
        /// Along `u` and along `v`.
        size: Length,
        /// How far the outside face cuts back along each side.
        cut: Length,
    },
    /// A corner quarter round: a quarter disc of `radius` about the box's low `u`, low `v` corner,
    /// its arc round the outside corner.
    CornerRound {
        /// Along `u` and along `v`.
        radius: Length,
    },
}

impl Shape {
    /// Its word in the stored text and in a command.
    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            Shape::Rectangle { .. } => "rectangle",
            Shape::Circle { .. } => "circle",
            Shape::Angle { .. } => "angle",
            Shape::Tee { .. } => "tee",
            Shape::I { .. } => "i",
            Shape::Hollow { .. } => "box",
            Shape::Own { .. } => "own",
            Shape::CornerAngle { .. } => "corner-angle",
            Shape::CornerV { .. } => "corner-v",
            Shape::CornerTrapezoid { .. } => "corner-trapezoid",
            Shape::CornerRound { .. } => "corner-round",
        }
    }

    /// Whether it is drawn for a corner (the module header).
    #[must_use]
    pub fn is_corner(&self) -> bool {
        matches!(
            self,
            Shape::CornerAngle { .. }
                | Shape::CornerV { .. }
                | Shape::CornerTrapezoid { .. }
                | Shape::CornerRound { .. }
        )
    }
}

/// A profile's outline, exactly, in its frame: the outer ring anticlockwise, any holes clockwise,
/// and convex pieces that cover it exactly (each anticlockwise, no two overlapping), for a builder
/// that takes convex rings only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outline {
    outer: Vec<[Length; 2]>,
    holes: Vec<Vec<[Length; 2]>>,
    pieces: Vec<Vec<[Length; 2]>>,
}

/// Steps as lengths.
fn lengths(ring: &[Steps]) -> Vec<[Length; 2]> {
    ring.iter()
        .map(|&[u, v]| [Length::from_steps(u), Length::from_steps(v)])
        .collect()
}

/// Lengths as steps.
fn steps_of(ring: &[[Length; 2]]) -> Vec<Steps> {
    ring.iter().map(|[u, v]| [u.steps(), v.steps()]).collect()
}

impl Outline {
    /// An outline from rings this module made: `outer` anticlockwise, `holes` clockwise, `pieces`
    /// convex and anticlockwise.
    fn of(outer: &[Steps], holes: &[Vec<Steps>], pieces: &[Vec<Steps>]) -> Outline {
        Outline {
            outer: lengths(outer),
            holes: holes.iter().map(|h| lengths(h)).collect(),
            pieces: pieces.iter().map(|p| lengths(p)).collect(),
        }
    }

    /// Its outer ring, anticlockwise.
    #[must_use]
    pub fn outer(&self) -> &[[Length; 2]] {
        &self.outer
    }

    /// Its holes, each clockwise.
    #[must_use]
    pub fn holes(&self) -> &[Vec<[Length; 2]>] {
        &self.holes
    }

    /// Convex pieces covering it exactly, each anticlockwise.
    #[must_use]
    pub fn pieces(&self) -> &[Vec<[Length; 2]>] {
        &self.pieces
    }

    /// Its area, exactly: the outer ring's less its holes'.
    ///
    /// # Errors
    /// [`ProfileError::OutOfRange`] never, for an outline within [`MOST_SIZE`].
    pub fn area(&self) -> Result<Area, ProfileError> {
        let mut twice = 0_i128;
        for ring in std::iter::once(&self.outer).chain(&self.holes) {
            let part = ring::twice_area(&steps_of(ring)).ok_or(ProfileError::OutOfRange)?;
            twice = twice.checked_add(part).ok_or(ProfileError::OutOfRange)?;
        }
        Ok(Area::from_half_square_steps(twice))
    }

    /// The same outline mirrored across `v` (each `u` the other way), every ring kept the way it
    /// turns: a corner profile at a member's other end.
    ///
    /// # Errors
    /// [`ProfileError::OutOfRange`] never, for an outline within [`MOST_SIZE`].
    pub fn mirrored(&self) -> Result<Outline, ProfileError> {
        let flip = |ring: &[[Length; 2]]| -> Result<Vec<[Length; 2]>, ProfileError> {
            let mut out = ring
                .iter()
                .map(|&[u, v]| {
                    Length::from_steps(0)
                        .checked_sub(u)
                        .map(|u| [u, v])
                        .ok_or(ProfileError::OutOfRange)
                })
                .collect::<Result<Vec<_>, _>>()?;
            out.reverse();
            Ok(out)
        };
        Ok(Outline {
            outer: flip(&self.outer)?,
            holes: self
                .holes
                .iter()
                .map(|h| flip(h))
                .collect::<Result<_, _>>()?,
            pieces: self
                .pieces
                .iter()
                .map(|p| flip(p))
                .collect::<Result<_, _>>()?,
        })
    }
}

/// A profile: its [`Shape`] and its [`Outline`], checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    shape: Shape,
    outline: Outline,
    box_size: [Length; 2],
}

/// Checks one size: at least [`LEAST_SIZE`], at most [`MOST_SIZE`]; its steps.
fn size(what: &str, value: Length) -> Result<i64, ProfileError> {
    if value < LEAST_SIZE {
        return Err(ProfileError::TooSmall {
            what: what.to_owned(),
            value,
            least: LEAST_SIZE,
        });
    }
    if value > MOST_SIZE {
        return Err(ProfileError::TooLarge {
            what: what.to_owned(),
            value,
            most: MOST_SIZE,
        });
    }
    Ok(value.steps())
}

/// Checks a size the outline halves: [`size`], and an even number of steps; its half.
fn halved(what: &str, value: Length) -> Result<i64, ProfileError> {
    let steps = size(what, value)?;
    if steps.checked_rem(2) != Some(0) {
        return Err(ProfileError::OddSteps {
            what: what.to_owned(),
            value,
        });
    }
    steps.checked_div(2).ok_or(ProfileError::OutOfRange)
}

/// Checks that `part` taken `times` leaves at least [`LEAST_SIZE`] of `whole`.
fn fits(part: i64, times: i64, whole: i64, why: &str) -> Result<(), ProfileError> {
    let used = part.checked_mul(times).ok_or(ProfileError::OutOfRange)?;
    let left = whole.checked_sub(used).ok_or(ProfileError::OutOfRange)?;
    if left < LEAST_SIZE.steps() {
        return Err(ProfileError::DoesNotFit(why.to_owned()));
    }
    Ok(())
}

/// `a + b` on steps.
fn add(a: i64, b: i64) -> Result<i64, ProfileError> {
    a.checked_add(b).ok_or(ProfileError::OutOfRange)
}

/// `a - b` on steps.
fn sub(a: i64, b: i64) -> Result<i64, ProfileError> {
    a.checked_sub(b).ok_or(ProfileError::OutOfRange)
}

/// `-a` on steps.
fn neg(a: i64) -> Result<i64, ProfileError> {
    a.checked_neg().ok_or(ProfileError::OutOfRange)
}

/// A rectangle from `(u0, v0)` to `(u1, v1)`, anticlockwise.
fn rect(u0: i64, v0: i64, u1: i64, v1: i64) -> Vec<Steps> {
    vec![[u0, v0], [u1, v0], [u1, v1], [u0, v1]]
}

/// The rings of a shape, checked: the outer ring anticlockwise and the holes clockwise, about the
/// box's middle.
type Rings = (Vec<Steps>, Vec<Vec<Steps>>);

#[expect(
    clippy::too_many_lines,
    reason = "one arm per shape, each its checks and its corners in the order they are drawn"
)]
fn rings(shape: &Shape) -> Result<Rings, ProfileError> {
    Ok(match shape {
        Shape::Rectangle { width, depth } => {
            let (hw, hd) = (halved("width", *width)?, halved("depth", *depth)?);
            (rect(neg(hw)?, neg(hd)?, hw, hd), Vec::new())
        }
        Shape::Circle { diameter } => {
            let r = halved("diameter", *diameter)?;
            (
                round::circle(r).ok_or(ProfileError::OutOfRange)?,
                Vec::new(),
            )
        }
        Shape::Angle {
            width,
            depth,
            thickness,
        } => {
            let (hw, hd) = (halved("width", *width)?, halved("depth", *depth)?);
            let t = size("thickness", *thickness)?;
            fits(
                t,
                1,
                width.steps(),
                "each leg must be thinner than the angle is wide",
            )?;
            fits(
                t,
                1,
                depth.steps(),
                "each leg must be thinner than the angle is deep",
            )?;
            let (u0, v0) = (neg(hw)?, neg(hd)?);
            let (ut, vt) = (add(u0, t)?, add(v0, t)?);
            (
                vec![[u0, v0], [hw, v0], [hw, vt], [ut, vt], [ut, hd], [u0, hd]],
                Vec::new(),
            )
        }
        Shape::Tee {
            width,
            depth,
            flange,
            web,
        } => {
            let (hw, hd) = (halved("width", *width)?, halved("depth", *depth)?);
            let f = size("flange", *flange)?;
            let hweb = halved("web", *web)?;
            fits(
                f,
                1,
                depth.steps(),
                "the flange must be thinner than the tee is deep",
            )?;
            fits(
                web.steps(),
                1,
                width.steps(),
                "the web must be thinner than the flange is long",
            )?;
            let below = sub(hd, f)?;
            (
                vec![
                    [neg(hweb)?, neg(hd)?],
                    [hweb, neg(hd)?],
                    [hweb, below],
                    [hw, below],
                    [hw, hd],
                    [neg(hw)?, hd],
                    [neg(hw)?, below],
                    [neg(hweb)?, below],
                ],
                Vec::new(),
            )
        }
        Shape::I {
            width,
            depth,
            flange,
            web,
        } => {
            let (hw, hd) = (halved("width", *width)?, halved("depth", *depth)?);
            let f = size("flange", *flange)?;
            let hweb = halved("web", *web)?;
            fits(
                f,
                2,
                depth.steps(),
                "the two flanges must leave room for the web between them",
            )?;
            fits(
                web.steps(),
                1,
                width.steps(),
                "the web must be thinner than the flanges are long",
            )?;
            let (low, high) = (add(neg(hd)?, f)?, sub(hd, f)?);
            let (uw0, uw1) = (neg(hweb)?, hweb);
            (
                vec![
                    [neg(hw)?, neg(hd)?],
                    [hw, neg(hd)?],
                    [hw, low],
                    [uw1, low],
                    [uw1, high],
                    [hw, high],
                    [hw, hd],
                    [neg(hw)?, hd],
                    [neg(hw)?, high],
                    [uw0, high],
                    [uw0, low],
                    [neg(hw)?, low],
                ],
                Vec::new(),
            )
        }
        Shape::Hollow { width, depth, wall } => {
            let (hw, hd) = (halved("width", *width)?, halved("depth", *depth)?);
            let t = size("wall", *wall)?;
            fits(
                t,
                2,
                width.steps(),
                "the two side walls must leave a hollow between them",
            )?;
            fits(
                t,
                2,
                depth.steps(),
                "the top and bottom walls must leave a hollow between them",
            )?;
            let (iu, iv) = (sub(hw, t)?, sub(hd, t)?);
            let mut hole = rect(neg(iu)?, neg(iv)?, iu, iv);
            hole.reverse();
            (rect(neg(hw)?, neg(hd)?, hw, hd), vec![hole])
        }
        Shape::Own { outline } => (own(outline)?, Vec::new()),
        Shape::CornerAngle {
            width,
            depth,
            thickness,
        } => {
            let (hw, hd) = (halved("width", *width)?, halved("depth", *depth)?);
            let t = size("thickness", *thickness)?;
            fits(
                t,
                1,
                width.steps(),
                "each leg must be thinner than the angle is wide",
            )?;
            fits(
                t,
                1,
                depth.steps(),
                "each leg must be thinner than the angle is deep",
            )?;
            let (ut, vt) = (sub(hw, t)?, sub(hd, t)?);
            (
                vec![
                    [hw, neg(hd)?],
                    [hw, hd],
                    [neg(hw)?, hd],
                    [neg(hw)?, vt],
                    [ut, vt],
                    [ut, neg(hd)?],
                ],
                Vec::new(),
            )
        }
        Shape::CornerV {
            size: leg,
            thickness,
        } => {
            let h = halved("size", *leg)?;
            let t = size("thickness", *thickness)?;
            fits(
                t,
                2,
                leg.steps(),
                "the legs must be thinner than half their length",
            )?;
            let inner = sub(h, t)?;
            let tip = add(neg(h)?, t)?;
            (
                vec![
                    [h, neg(h)?],
                    [h, h],
                    [neg(h)?, h],
                    [tip, inner],
                    [inner, inner],
                    [inner, tip],
                ],
                Vec::new(),
            )
        }
        Shape::CornerTrapezoid { size: side, cut } => {
            let h = halved("size", *side)?;
            let c = size("cut", *cut)?;
            fits(c, 1, side.steps(), "the cut must be shorter than the side")?;
            let back = sub(h, c)?;
            (
                vec![[h, neg(h)?], [h, back], [back, h], [neg(h)?, h]],
                Vec::new(),
            )
        }
        Shape::CornerRound { radius } => {
            let h = halved("radius", *radius)?;
            let r = radius.steps();
            let centre = [neg(h)?, neg(h)?];
            (
                round::quarter(centre, r).ok_or(ProfileError::OutOfRange)?,
                Vec::new(),
            )
        }
    })
}

/// A person's own outline checked and settled: between 3 and [`MOST_CORNERS`] corners, a simple
/// polygon of some area, within [`MOST_SIZE`] each way, anticlockwise, and moved so its box's
/// middle is the origin (its box's width and depth must halve on the grid).
fn own(outline: &[[Length; 2]]) -> Result<Vec<Steps>, ProfileError> {
    if outline.len() < 3 {
        return Err(ProfileError::BadOutline(format!(
            "it has {} corners, and an outline has at least 3",
            outline.len()
        )));
    }
    if outline.len() > MOST_CORNERS {
        return Err(ProfileError::BadOutline(format!(
            "it has {} corners, and an outline has at most {MOST_CORNERS}",
            outline.len()
        )));
    }
    let mut ring = steps_of(outline);
    let (mut low, mut high) = ([i64::MAX; 2], [i64::MIN; 2]);
    for p in &ring {
        for axis in 0..2 {
            let c = p.get(axis).copied().ok_or(ProfileError::OutOfRange)?;
            if let (Some(l), Some(h)) = (low.get_mut(axis), high.get_mut(axis)) {
                *l = (*l).min(c);
                *h = (*h).max(c);
            }
        }
    }
    let mut middle = [0_i64; 2];
    for (axis, what) in ["width", "depth"].into_iter().enumerate() {
        let (Some(&l), Some(&h)) = (low.get(axis), high.get(axis)) else {
            return Err(ProfileError::OutOfRange);
        };
        // A coordinate past MOST_SIZE either way is refused before the box is worked out, so the
        // difference stays far inside 64 bits.
        for c in [l, h] {
            let size = Length::from_steps(c.checked_abs().ok_or(ProfileError::OutOfRange)?);
            if size > MOST_SIZE {
                return Err(ProfileError::TooLarge {
                    what: "outline's reach from its origin".to_owned(),
                    value: size,
                    most: MOST_SIZE,
                });
            }
        }
        let across = sub(h, l)?;
        let half = halved(&format!("outline's {what}"), Length::from_steps(across))?;
        if let Some(m) = middle.get_mut(axis) {
            *m = add(l, half)?;
        }
    }
    if let Some(why) = ring::not_simple(&ring) {
        return Err(ProfileError::BadOutline(why));
    }
    let twice = ring::twice_area(&ring).ok_or(ProfileError::OutOfRange)?;
    if twice < 0 {
        ring.reverse();
    }
    let [mu, mv] = middle;
    ring.iter()
        .map(|&[u, v]| Ok([sub(u, mu)?, sub(v, mv)?]))
        .collect()
}

/// Convex pieces that cover the rings exactly: the outer ring alone when it is convex and has no
/// hole; a hollow box's four sides; otherwise the outer ring cut into triangles.
fn pieces_of(
    shape: &Shape,
    outer: &[Steps],
    holes: &[Vec<Steps>],
) -> Result<Vec<Vec<Steps>>, ProfileError> {
    if holes.is_empty() && ring::is_convex(outer) {
        return Ok(vec![outer.to_vec()]);
    }
    if let Shape::Hollow { width, depth, wall } = shape {
        let (hw, hd, t) = (
            halved("width", *width)?,
            halved("depth", *depth)?,
            wall.steps(),
        );
        let (u0, v0) = (neg(hw)?, neg(hd)?);
        let (vt, vb) = (add(v0, t)?, sub(hd, t)?);
        return Ok(vec![
            rect(u0, v0, hw, vt),
            rect(u0, vb, hw, hd),
            rect(u0, vt, add(u0, t)?, vb),
            rect(sub(hw, t)?, vt, hw, vb),
        ]);
    }
    Ok(ring::triangles(outer)?
        .into_iter()
        .map(|t| t.to_vec())
        .collect())
}

impl Profile {
    /// A profile of `shape`, checked, with its outline worked out.
    ///
    /// # Errors
    /// [`ProfileError::TooSmall`] or [`ProfileError::TooLarge`] for a size below [`LEAST_SIZE`] or
    /// above [`MOST_SIZE`]; [`ProfileError::OddSteps`] for a size the outline halves that does not
    /// halve on the grid; [`ProfileError::DoesNotFit`] for parts that leave no room (a leg as
    /// thick as its angle is wide, flanges that meet); [`ProfileError::BadOutline`] for a person's
    /// own outline that is not a simple polygon of 3 to [`MOST_CORNERS`] corners.
    pub fn new(shape: Shape) -> Result<Profile, ProfileError> {
        let (outer, holes) = rings(&shape)?;
        let pieces = pieces_of(&shape, &outer, &holes)?;
        let outline = Outline::of(&outer, &holes, &pieces);
        let shape = match shape {
            Shape::Own { .. } => Shape::Own {
                outline: lengths(&outer),
            },
            other => other,
        };
        let (mut low, mut high) = ([i64::MAX; 2], [i64::MIN; 2]);
        for &[u, v] in &outer {
            let ([lu, lv], [hu, hv]) = (&mut low, &mut high);
            *lu = (*lu).min(u);
            *lv = (*lv).min(v);
            *hu = (*hu).max(u);
            *hv = (*hv).max(v);
        }
        let [lu, lv] = low;
        let [hu, hv] = high;
        let box_size = [
            Length::from_steps(sub(hu, lu)?),
            Length::from_steps(sub(hv, lv)?),
        ];
        Ok(Profile {
            shape,
            outline,
            box_size,
        })
    }

    /// What it is, with its sizes; a person's own outline as it is kept (anticlockwise, its box's
    /// middle the origin).
    #[must_use]
    pub fn shape(&self) -> &Shape {
        &self.shape
    }

    /// Its outline.
    #[must_use]
    pub fn outline(&self) -> &Outline {
        &self.outline
    }

    /// Its box's width, along `u`.
    #[must_use]
    pub fn width(&self) -> Length {
        let [width, _] = self.box_size;
        width
    }

    /// Its box's depth, along `v`.
    #[must_use]
    pub fn depth(&self) -> Length {
        let [_, depth] = self.box_size;
        depth
    }

    /// Whether it is drawn for a corner ([`Shape::is_corner`]).
    #[must_use]
    pub fn is_corner(&self) -> bool {
        self.shape.is_corner()
    }

    /// Whether it is a solid rectangle, which fills its box.
    #[must_use]
    pub fn is_rectangle(&self) -> bool {
        matches!(self.shape, Shape::Rectangle { .. })
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, reason = "test code")]
mod tests {
    use super::*;

    fn mm(v: i32) -> Length {
        Length::from_mm(v)
    }

    /// A corner angle and an angle are the same L turned half a turn about the box's middle.
    #[test]
    fn a_corner_angle_is_an_angle_turned_half_a_turn() {
        let plain = Profile::new(Shape::Angle {
            width: mm(100),
            depth: mm(60),
            thickness: mm(10),
        })
        .unwrap();
        let corner = Profile::new(Shape::CornerAngle {
            width: mm(100),
            depth: mm(60),
            thickness: mm(10),
        })
        .unwrap();
        let mut turned: Vec<[Length; 2]> = plain
            .outline()
            .outer()
            .iter()
            .map(|&[u, v]| {
                [
                    Length::from_steps(-u.steps()),
                    Length::from_steps(-v.steps()),
                ]
            })
            .collect();
        let mut kept = corner.outline().outer().to_vec();
        turned.sort();
        kept.sort();
        assert_eq!(turned, kept);
        assert!(corner.is_corner());
        assert!(!plain.is_corner());
    }

    /// The mirror keeps every ring's turn and moves the corner to the other side.
    #[test]
    fn a_mirror_keeps_the_turn() {
        let corner = Profile::new(Shape::CornerTrapezoid {
            size: mm(80),
            cut: mm(20),
        })
        .unwrap();
        let mirrored = corner.outline().mirrored().unwrap();
        let twice = |r: &[[Length; 2]]| ring::twice_area(&steps_of(r)).unwrap();
        assert_eq!(twice(mirrored.outer()), twice(corner.outline().outer()));
        assert!(mirrored.outer().contains(&[mm(-40), mm(20)]));
        assert!(corner.outline().outer().contains(&[mm(40), mm(20)]));
        assert_eq!(mirrored.area().unwrap(), corner.outline().area().unwrap());
    }
}
