//! What a kind of profile is, and the contract every kind keeps ([`Kind`]).
//!
//! Each kind is its own file under `kinds/` and its line in the one list there (`kinds::KINDS`):
//! the command layer's tool pattern (note A96, "The same rule in Rust"), a list of names in a
//! fixed order holding no logic, beside the `mod` line Rust needs anyway. Nothing else names a
//! kind: a [`Shape`](crate::Shape) holds any kind with its sizes, the stored text writes and reads
//! a kind's sizes by its [`Field`]s, and a command reads them by the same fields
//! ([`crate::fields`]). Why a list and not registration at link time is the note's: the linker's
//! order is not one the golden rules allow in anything compared, and the list costs the line the
//! `mod` declaration costs.
//!
//! A kind draws its rings from its sizes with the checks here, so every kind holds the same rules:
//! every length from [`LEAST_SIZE`] to [`MOST_SIZE`] ([`Given::steps`]), a length the outline
//! halves an even number of steps ([`Given::half`]), and every part at least [`LEAST_SIZE`] thick,
//! measured square to its faces ([`thick`], [`thick_on_diagonal`]).

use crate::error::ProfileError;
use crate::ring::{self, Steps};
use construct_params::Length;

/// The least any size of a profile may be, and the least any part of it may measure across, square
/// to its faces: 1 mm.
pub const LEAST_SIZE: Length = Length::from_mm(1);

/// The most any size of a profile may be, and the most its box may measure each way: 2 m.
pub const MOST_SIZE: Length = Length::from_mm(2_000);

/// The most corners a ring a person gives (their own outline) may have.
pub const MOST_CORNERS: usize = 256;

/// The least span, in steps along each axis, between two faces on the diagonals `u + v = c` that
/// leaves the part between them [`LEAST_SIZE`] thick: the least whole `s` with `s / sqrt 2` at
/// least 6,400 steps, which is 9,051 (`9051^2 = 81,920,601` is at least `2 * 6400^2 =
/// 81,920,000`, and `9050^2 = 81,902,500` is not; the kind's test checks both).
const LEAST_ON_DIAGONAL: i64 = 9_051;

/// What one of a kind's sizes holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    /// A length: stored in construct-params' stored spelling, typed as a length.
    Length,
    /// A ring of corners, each a `[u, v]` pair of lengths, in order.
    Corners,
}

impl Holds {
    /// What it holds, in words, for a refusal.
    pub(crate) fn words(self) -> &'static str {
        match self {
            Holds::Length => "a length",
            Holds::Corners => "a ring of corners",
        }
    }
}

/// One of a kind's sizes: its name, in the stored text and in a command, and what it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    /// Its name.
    pub name: &'static str,
    /// What it holds.
    pub holds: Holds,
}

impl Field {
    /// A length named `name`.
    pub(crate) const fn length(name: &'static str) -> Field {
        Field {
            name,
            holds: Holds::Length,
        }
    }

    /// A ring of corners named `name`.
    pub(crate) const fn corners(name: &'static str) -> Field {
        Field {
            name,
            holds: Holds::Corners,
        }
    }
}

/// One size as given: what a [`Field`] holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Size {
    /// A length.
    Length(Length),
    /// A ring of corners, each `[u, v]`.
    Corners(Vec<[Length; 2]>),
}

impl Size {
    /// What it holds.
    #[must_use]
    pub fn holds(&self) -> Holds {
        match self {
            Size::Length(_) => Holds::Length,
            Size::Corners(_) => Holds::Corners,
        }
    }
}

/// A kind of profile: its word, its sizes, and how it is drawn from them.
pub(crate) trait Kind: Sync {
    /// Its word, in the stored text and in a command; no two kinds share one.
    fn word(&self) -> &'static str;

    /// Its name, as a person reads it ("I section", "Own outline"); no two kinds share one.
    fn name(&self) -> &'static str;

    /// Its sizes, in the order they are written.
    fn fields(&self) -> &'static [Field];

    /// Whether it is drawn for a corner (`shape.rs`'s header). Most kinds are not.
    fn is_corner(&self) -> bool {
        false
    }

    /// Its rings from `sizes`, checked: one size for each of [`Kind::fields`], in that order, each
    /// holding what its field says ([`crate::Shape::new`] makes sure of that much); the kind
    /// checks their values with [`Given`], [`thick`] and [`thick_on_diagonal`].
    fn draw(&self, sizes: &[Size]) -> Result<Drawn, ProfileError>;
}

/// A kind's rings, drawn about its box's middle: the outer ring anticlockwise, any holes
/// clockwise, convex pieces (each anticlockwise) that cover it exactly, and its sizes as they are
/// kept when they are not kept as given (a person's own outline, settled).
pub(crate) struct Drawn {
    /// The outer ring.
    pub(crate) outer: Vec<Steps>,
    /// The holes.
    pub(crate) holes: Vec<Vec<Steps>>,
    /// The convex pieces.
    pub(crate) pieces: Vec<Vec<Steps>>,
    /// The sizes as kept, when not as given.
    pub(crate) kept: Option<Vec<Size>>,
}

impl Drawn {
    /// A solid outline, with no hole. Its corners on a straight line through are left out (they
    /// change nothing, and the kernel's interface does not promise to take them); its pieces are
    /// the ring itself when it is convex, its triangles when not.
    ///
    /// # Errors
    /// [`ProfileError::BadOutline`] for a ring that cannot be cut into triangles.
    pub(crate) fn solid(outer: &[Steps]) -> Result<Drawn, ProfileError> {
        let outer = ring::without_straight(outer);
        let pieces = if ring::is_convex(&outer) {
            vec![outer.clone()]
        } else {
            ring::triangles(&outer)?
                .into_iter()
                .map(|triangle| triangle.to_vec())
                .collect()
        };
        Ok(Drawn {
            outer,
            holes: Vec::new(),
            pieces,
            kept: None,
        })
    }

    /// An outline with holes, and the convex pieces that cover it as the kind cuts them.
    pub(crate) fn holed(
        outer: Vec<Steps>,
        holes: Vec<Vec<Steps>>,
        pieces: Vec<Vec<Steps>>,
    ) -> Drawn {
        Drawn {
            outer,
            holes,
            pieces,
            kept: None,
        }
    }

    /// The same, its sizes kept as `kept`.
    pub(crate) fn keeping(self, kept: Vec<Size>) -> Drawn {
        Drawn {
            kept: Some(kept),
            ..self
        }
    }
}

/// One length a kind was given, with its field's name for a refusal.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Given {
    what: &'static str,
    value: Length,
}

impl Given {
    /// `value`, named `what` in a refusal.
    pub(crate) fn new(what: &'static str, value: Length) -> Given {
        Given { what, value }
    }

    /// Its steps: refused below [`LEAST_SIZE`] or above [`MOST_SIZE`].
    ///
    /// # Errors
    /// [`ProfileError::TooSmall`] or [`ProfileError::TooLarge`], naming it.
    pub(crate) fn steps(self) -> Result<i64, ProfileError> {
        if self.value < LEAST_SIZE {
            return Err(ProfileError::TooSmall {
                what: self.what.to_owned(),
                value: self.value,
                least: LEAST_SIZE,
            });
        }
        if self.value > MOST_SIZE {
            return Err(ProfileError::TooLarge {
                what: self.what.to_owned(),
                value: self.value,
                most: MOST_SIZE,
            });
        }
        Ok(self.value.steps())
    }

    /// Half its steps, for a length the outline halves: [`Given::steps`], and an even number of
    /// them.
    ///
    /// # Errors
    /// [`Given::steps`]' refusals; [`ProfileError::OddSteps`], naming it.
    pub(crate) fn half(self) -> Result<i64, ProfileError> {
        let steps = self.steps()?;
        if steps.checked_rem(2) != Some(0) {
            return Err(ProfileError::OddSteps {
                what: self.what.to_owned(),
                value: self.value,
            });
        }
        steps.checked_div(2).ok_or(ProfileError::OutOfRange)
    }
}

/// The refusal of sizes that are not a kind's own: [`crate::Shape::new`] lets none through, so a
/// kind meets it only if its [`Kind::fields`] and its [`Kind::draw`] disagree.
fn not_its(fields: &[Field]) -> ProfileError {
    let names: Vec<&str> = fields.iter().map(|field| field.name).collect();
    ProfileError::WrongSizes(format!("it is given {}, in that order", names.join(", ")))
}

/// The `N` lengths a kind was given, each named by its field.
///
/// # Errors
/// [`ProfileError::WrongSizes`] for sizes that are not `N` lengths.
pub(crate) fn lengths<const N: usize>(
    fields: &[Field],
    sizes: &[Size],
) -> Result<[Given; N], ProfileError> {
    let mut out = [Given::new("", Length::from_steps(0)); N];
    if fields.len() != N || sizes.len() != N {
        return Err(not_its(fields));
    }
    for ((slot, field), size) in out.iter_mut().zip(fields).zip(sizes) {
        let Size::Length(value) = size else {
            return Err(not_its(fields));
        };
        *slot = Given::new(field.name, *value);
    }
    Ok(out)
}

/// The one ring of corners a kind was given, in steps: from 3 to [`MOST_CORNERS`] corners.
///
/// # Errors
/// [`ProfileError::BadOutline`] for fewer or more corners; [`ProfileError::WrongSizes`] for sizes
/// that are not one ring.
pub(crate) fn corners(fields: &[Field], sizes: &[Size]) -> Result<Vec<Steps>, ProfileError> {
    let [Size::Corners(given)] = sizes else {
        return Err(not_its(fields));
    };
    if given.len() < 3 {
        return Err(ProfileError::BadOutline(format!(
            "it has {} corners, and an outline has at least 3",
            given.len()
        )));
    }
    if given.len() > MOST_CORNERS {
        return Err(ProfileError::BadOutline(format!(
            "it has {} corners, and an outline has at most {MOST_CORNERS}",
            given.len()
        )));
    }
    Ok(given.iter().map(|[u, v]| [u.steps(), v.steps()]).collect())
}

/// That a part `across` steps across, square to its faces, is at least [`LEAST_SIZE`].
///
/// # Errors
/// [`ProfileError::DoesNotFit`] saying `why` when it is not.
pub(crate) fn thick(across: i64, why: &str) -> Result<(), ProfileError> {
    if across < LEAST_SIZE.steps() {
        return Err(ProfileError::DoesNotFit(why.to_owned()));
    }
    Ok(())
}

/// [`thick`] for a part between two faces on the diagonals `u + v = c` (a corner profile's faces
/// square to the corner's bisector), `span` steps apart along each axis: it is `span / sqrt 2`
/// across, so it is thick enough when `span` is at least [`LEAST_ON_DIAGONAL`], decided on whole
/// numbers.
///
/// # Errors
/// [`ProfileError::DoesNotFit`] saying `why` when it is not.
pub(crate) fn thick_on_diagonal(span: i64, why: &str) -> Result<(), ProfileError> {
    if span < LEAST_ON_DIAGONAL {
        return Err(ProfileError::DoesNotFit(why.to_owned()));
    }
    Ok(())
}

/// `a + b` on steps.
pub(crate) fn add(a: i64, b: i64) -> Result<i64, ProfileError> {
    a.checked_add(b).ok_or(ProfileError::OutOfRange)
}

/// `a - b` on steps.
pub(crate) fn sub(a: i64, b: i64) -> Result<i64, ProfileError> {
    a.checked_sub(b).ok_or(ProfileError::OutOfRange)
}

/// `-a` on steps.
pub(crate) fn neg(a: i64) -> Result<i64, ProfileError> {
    a.checked_neg().ok_or(ProfileError::OutOfRange)
}

/// A rectangle from `(u0, v0)` to `(u1, v1)`, anticlockwise.
pub(crate) fn rect(u0: i64, v0: i64, u1: i64, v1: i64) -> Vec<Steps> {
    vec![[u0, v0], [u1, v0], [u1, v1], [u0, v1]]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The least span on a diagonal is the least whole number of steps whose part is 1 mm thick.
    #[test]
    fn the_least_span_on_a_diagonal_is_one_millimetre_across() {
        let least = i128::from(LEAST_SIZE.steps());
        let span = i128::from(LEAST_ON_DIAGONAL);
        assert!(span * span >= 2 * least * least);
        assert!((span - 1) * (span - 1) < 2 * least * least);
        assert!(thick_on_diagonal(LEAST_ON_DIAGONAL, "x").is_ok());
        assert_eq!(
            thick_on_diagonal(LEAST_ON_DIAGONAL - 1, "x"),
            Err(ProfileError::DoesNotFit("x".to_owned()))
        );
    }

    /// Sizes that are not a kind's own are refused by name, never read as something else.
    #[test]
    fn sizes_not_a_kinds_own_are_refused() {
        let fields = [Field::length("width"), Field::length("depth")];
        let one = [Size::Length(LEAST_SIZE)];
        let two = [Size::Length(LEAST_SIZE), Size::Corners(Vec::new())];
        let said = Err(ProfileError::WrongSizes(
            "it is given width, depth, in that order".to_owned(),
        ));
        assert_eq!(lengths::<2>(&fields, &one).map(|_| ()), said);
        assert_eq!(lengths::<1>(&fields, &one).map(|_| ()), said);
        assert_eq!(lengths::<2>(&fields, &two).map(|_| ()), said);
        assert_eq!(corners(&fields, &one).map(|_| ()), said);
        let both = [Size::Length(LEAST_SIZE), Size::Length(MOST_SIZE)];
        let [width, depth] = lengths::<2>(&fields, &both).unwrap();
        assert_eq!(width.steps(), Ok(6_400));
        assert_eq!(depth.half(), Ok(6_400_000));
    }
}
