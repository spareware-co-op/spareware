//! A profile: what it is ([`Shape`], its kind and the sizes a person gives) and its exact outline
//! ([`Outline`]) in its own frame, checked once when it is made ([`Profile::new`]). The kinds are
//! each their own file (`kind.rs`, `kinds/`); nothing here names one.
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
use crate::kind::{Drawn, Kind, Size};
use crate::kinds;
use crate::ring::{self, Steps};
use construct_params::{Area, Length};
use std::fmt;

/// What a profile is: its kind and the sizes a person gives it, one for each of the kind's
/// [`Field`](crate::Field)s. [`Shape::new`] checks that the sizes are the kind's; only
/// [`Profile::new`] checks their values.
#[derive(Clone)]
pub struct Shape {
    kind: &'static dyn Kind,
    sizes: Vec<Size>,
}

impl PartialEq for Shape {
    fn eq(&self, other: &Shape) -> bool {
        self.word() == other.word() && self.sizes == other.sizes
    }
}

impl Eq for Shape {}

impl fmt::Debug for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Shape")
            .field("kind", &self.word())
            .field("sizes", &self.sizes)
            .finish()
    }
}

impl Shape {
    /// A shape of the kind whose word is `word`, given `sizes`: each of the kind's fields by its
    /// name, in the kind's order, holding what the field holds.
    ///
    /// # Errors
    /// [`ProfileError::UnknownShape`] for a word no kind has; [`ProfileError::WrongSizes`] for
    /// sizes that are not the kind's, in its order, each holding what it holds.
    pub fn new(word: &str, sizes: Vec<(&str, Size)>) -> Result<Shape, ProfileError> {
        let kind = kinds::named(word).ok_or_else(|| ProfileError::UnknownShape(word.to_owned()))?;
        let fields = kind.fields();
        let given: Vec<&str> = sizes.iter().map(|(name, _)| *name).collect();
        let names: Vec<&str> = fields.iter().map(|field| field.name).collect();
        if given != names {
            return Err(ProfileError::WrongSizes(format!(
                "the {word} shape is given {}, in that order",
                names.join(", ")
            )));
        }
        for ((name, size), field) in sizes.iter().zip(fields) {
            if size.holds() != field.holds {
                return Err(ProfileError::WrongSizes(format!(
                    "the {word} shape's {name} is {}",
                    field.holds.words()
                )));
            }
        }
        Ok(Shape {
            kind,
            sizes: sizes.into_iter().map(|(_, size)| size).collect(),
        })
    }

    /// [`Shape::new`] for a kind whose every size is a length, each given as `(name, length)`.
    ///
    /// # Errors
    /// [`Shape::new`]'s.
    pub fn of_lengths(word: &str, sizes: &[(&str, Length)]) -> Result<Shape, ProfileError> {
        Shape::new(
            word,
            sizes
                .iter()
                .map(|&(name, length)| (name, Size::Length(length)))
                .collect(),
        )
    }

    /// Its kind's word, in the stored text and in a command.
    #[must_use]
    pub fn word(&self) -> &'static str {
        self.kind.word()
    }

    /// Its sizes, each with its field's name, in its kind's order.
    pub fn sizes(&self) -> impl Iterator<Item = (&'static str, &Size)> {
        self.kind
            .fields()
            .iter()
            .map(|field| field.name)
            .zip(&self.sizes)
    }

    /// The size named `name`; none for a name its kind does not have.
    #[must_use]
    pub fn size(&self, name: &str) -> Option<&Size> {
        self.sizes()
            .find(|(field, _)| *field == name)
            .map(|(_, size)| size)
    }

    /// Whether it is drawn for a corner (the module header).
    #[must_use]
    pub fn is_corner(&self) -> bool {
        self.kind.is_corner()
    }
}

/// A profile's outline, exactly, in its frame: the outer ring anticlockwise, any holes clockwise,
/// and convex pieces that cover it exactly (each anticlockwise, no two overlapping), for a builder
/// that takes convex rings only. No corner of a ring is on a straight line through its neighbours.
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
    /// An outline from rings a kind drew: `outer` anticlockwise, `holes` clockwise, `pieces`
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
    /// [`ProfileError::OutOfRange`] never, for an outline within [`crate::MOST_SIZE`].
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
    /// [`ProfileError::OutOfRange`] never, for an outline within [`crate::MOST_SIZE`].
    pub fn mirrored(&self) -> Result<Outline, ProfileError> {
        self.reflected(0)
    }

    /// The same outline mirrored across `u` (each `v` the other way), every ring kept the way it
    /// turns: a corner profile where the corner turns toward high `v`.
    ///
    /// # Errors
    /// [`ProfileError::OutOfRange`] never, for an outline within [`crate::MOST_SIZE`].
    pub fn flipped(&self) -> Result<Outline, ProfileError> {
        self.reflected(1)
    }

    /// The same outline with each point's coordinate `axis` (0 for `u`, 1 for `v`) the other way,
    /// every ring reversed so it turns as before.
    fn reflected(&self, axis: usize) -> Result<Outline, ProfileError> {
        let flip = |ring: &[[Length; 2]]| -> Result<Vec<[Length; 2]>, ProfileError> {
            let mut out = ring
                .iter()
                .map(|&point| {
                    let mut point = point;
                    let slot = point.get_mut(axis).ok_or(ProfileError::OutOfRange)?;
                    *slot = Length::from_steps(0)
                        .checked_sub(*slot)
                        .ok_or(ProfileError::OutOfRange)?;
                    Ok(point)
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

impl Profile {
    /// A profile of `shape`, checked by its kind, with its outline worked out.
    ///
    /// # Errors
    /// [`ProfileError::TooSmall`] or [`ProfileError::TooLarge`] for a size below
    /// [`crate::LEAST_SIZE`] or above [`crate::MOST_SIZE`]; [`ProfileError::OddSteps`] for a size
    /// the outline halves that does not halve on the grid; [`ProfileError::DoesNotFit`] for a part
    /// less than [`crate::LEAST_SIZE`] thick (a leg as thick as its angle is wide, flanges that
    /// meet, a flange standing less than that past its web); [`ProfileError::BadOutline`] for a
    /// person's own outline that is not a simple polygon of 3 to [`crate::MOST_CORNERS`] corners.
    pub fn new(shape: Shape) -> Result<Profile, ProfileError> {
        let Drawn {
            outer,
            holes,
            pieces,
            kept,
        } = shape.kind.draw(&shape.sizes)?;
        let outline = Outline::of(&outer, &holes, &pieces);
        let shape = match kept {
            Some(sizes) => Shape {
                kind: shape.kind,
                sizes,
            },
            None => shape,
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
            Length::from_steps(hu.checked_sub(lu).ok_or(ProfileError::OutOfRange)?),
            Length::from_steps(hv.checked_sub(lv).ok_or(ProfileError::OutOfRange)?),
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

    /// Whether it fills its box, as a solid rectangle does, whatever kind drew it: its area is its
    /// box's (an outline inside its box with the box's area is the box).
    #[must_use]
    pub fn is_rectangle(&self) -> bool {
        let [width, depth] = self.box_size.map(|l| i128::from(l.steps()));
        let whole = width.checked_mul(depth).and_then(|a| a.checked_mul(2));
        whole.is_some_and(|twice| {
            self.outline
                .area()
                .is_ok_and(|area| area.half_square_steps() == twice)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mm(v: i32) -> Length {
        Length::from_mm(v)
    }

    /// A corner angle and an angle are the same L turned half a turn about the box's middle.
    #[test]
    fn a_corner_angle_is_an_angle_turned_half_a_turn() {
        let sizes = [("width", mm(100)), ("depth", mm(60)), ("thickness", mm(10))];
        let plain = Profile::new(Shape::of_lengths("angle", &sizes).unwrap()).unwrap();
        let corner = Profile::new(Shape::of_lengths("corner-angle", &sizes).unwrap()).unwrap();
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
        let shape =
            Shape::of_lengths("corner-trapezoid", &[("size", mm(80)), ("cut", mm(20))]).unwrap();
        let corner = Profile::new(shape).unwrap();
        let mirrored = corner.outline().mirrored().unwrap();
        let twice = |r: &[[Length; 2]]| ring::twice_area(&steps_of(r)).unwrap();
        assert_eq!(twice(mirrored.outer()), twice(corner.outline().outer()));
        assert!(mirrored.outer().contains(&[mm(-40), mm(20)]));
        assert!(corner.outline().outer().contains(&[mm(40), mm(20)]));
        assert_eq!(mirrored.area().unwrap(), corner.outline().area().unwrap());
    }

    /// The flip keeps every ring's turn and moves the corner to the low `v` side: a corner angle
    /// flipped is the one drawn mirrored, turned half a turn.
    #[test]
    fn a_flip_keeps_the_turn() {
        let sizes = [("width", mm(100)), ("depth", mm(60)), ("thickness", mm(10))];
        let corner = Profile::new(Shape::of_lengths("corner-angle", &sizes).unwrap()).unwrap();
        let flipped = corner.outline().flipped().unwrap();
        let twice = |r: &[[Length; 2]]| ring::twice_area(&steps_of(r)).unwrap();
        assert_eq!(twice(flipped.outer()), twice(corner.outline().outer()));
        assert!(twice(flipped.outer()) > 0);
        assert!(flipped.outer().contains(&[mm(-50), mm(-30)]));
        assert!(!flipped.outer().contains(&[mm(-50), mm(30)]));
        assert!(corner.outline().outer().contains(&[mm(-50), mm(30)]));
        let mut turned: Vec<[Length; 2]> = corner
            .outline()
            .mirrored()
            .unwrap()
            .outer()
            .iter()
            .map(|&[u, v]| {
                [
                    Length::from_steps(-u.steps()),
                    Length::from_steps(-v.steps()),
                ]
            })
            .collect();
        let mut kept = flipped.outer().to_vec();
        turned.sort();
        kept.sort();
        assert_eq!(turned, kept);
        assert_eq!(flipped.area().unwrap(), corner.outline().area().unwrap());
        assert_eq!(flipped.pieces().len(), corner.outline().pieces().len());
        for piece in flipped.pieces() {
            assert!(twice(piece) > 0);
        }
    }

    /// A shape is its kind's word and sizes: two of different kinds with the same sizes differ,
    /// and it reads in words as both.
    #[test]
    fn a_shape_is_its_kind_and_sizes() {
        let sizes = [("width", mm(100)), ("depth", mm(60)), ("thickness", mm(10))];
        let plain = Shape::of_lengths("angle", &sizes).unwrap();
        let corner = Shape::of_lengths("corner-angle", &sizes).unwrap();
        assert_ne!(plain, corner);
        assert_eq!(plain, plain.clone());
        let [width, depth, _] = sizes;
        let thinner = Shape::of_lengths("angle", &[width, depth, ("thickness", mm(9))]);
        assert_ne!(Ok(plain.clone()), thinner);
        assert_eq!(
            format!("{plain:?}"),
            format!("Shape {{ kind: \"angle\", sizes: {:?} }}", plain.sizes)
        );
        assert_eq!(plain.size("depth"), Some(&Size::Length(mm(60))));
        assert_eq!(plain.size("web"), None);
    }
}
