//! The height a room is found at, and what stands there (job 6.3c, CON-A4-F7-P1).
//!
//! A room is found in plan, but a building is not one plane: a wall may rise from the level below
//! through a room's level (a stair core, a tall wall of a double-height space), an upstand may
//! stop short of a person's waist, a bulkhead may hang from the ceiling over a doorway. A room is
//! therefore found at one height above its level, its **computation height**: the elements that
//! stand at that height bound it, whatever level they are based on, and those that stop below it
//! or start above it do not. Every room of a level is found at the same height, the level's own
//! (construct-levels' `Level::computation_height`, a person's setting on the level record), so
//! two rooms of one level always read the same elements.
//!
//! What it promises:
//! - [`COMPUTATION_HEIGHT`], 1200 mm, is the height of a level a person has not set: above the
//!   upstands, kerbs, benches, sills and barriers a room is open over (a barrier is commonly
//!   1000 to 1100 mm high), below the door heads and bulkheads it passes under. A person sets
//!   another on the level, 0 included (the level itself).
//! - [`plane_of`] is the height above the project's zero a level's rooms are found at: its
//!   elevation plus its computation height.
//! - [`Span`] is how high an element stands, from its base to its top above the project's zero;
//!   [`Span::stands_at`] says whether it stands at a height, base included and top not: a wall
//!   based at the height stands there, and one whose top is at it does not, so at a computation
//!   height of 0 a wall from the level below that ends at the level does not bound its rooms, and
//!   a wall on the level does.
//!
//! Depends on construct-levels (the level) and construct-params (lengths). Nothing here is
//! interim; which elements have a span, and how it is read, is construct-regen's `rooms`.

use construct_levels::Level;
use construct_params::Length;

/// The computation height of a level whose own a person has not set: 1200 mm (the module header
/// says why).
pub const COMPUTATION_HEIGHT: Length = Length::from_mm(1200);

/// How far above `level` its rooms are found: its own computation height, else
/// [`COMPUTATION_HEIGHT`].
#[must_use]
pub fn computation_height_of(level: &Level) -> Length {
    level.computation_height().unwrap_or(COMPUTATION_HEIGHT)
}

/// The height above the project's zero the rooms of `level` are found at: its elevation plus its
/// computation height; `None` beyond what a length holds.
#[must_use]
pub fn plane_of(level: &Level) -> Option<Length> {
    level.elevation().checked_add(computation_height_of(level))
}

/// How high an element stands: its base and its top, above the project's zero, the top above the
/// base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    base: Length,
    top: Length,
}

impl Span {
    /// The span from `base` up `height`; `None` for a height at or below zero, or a top beyond
    /// what a length holds.
    #[must_use]
    pub fn up(base: Length, height: Length) -> Option<Self> {
        let top = base.checked_add(height)?;
        (top > base).then_some(Self { base, top })
    }

    /// Its base.
    #[must_use]
    pub fn base(self) -> Length {
        self.base
    }

    /// Its top.
    #[must_use]
    pub fn top(self) -> Length {
        self.top
    }

    /// Whether it stands at `height`: its base at or below it and its top above it.
    #[must_use]
    pub fn stands_at(self, height: Length) -> bool {
        self.base <= height && height < self.top
    }
}
