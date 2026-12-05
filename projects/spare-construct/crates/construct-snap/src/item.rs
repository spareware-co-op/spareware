//! What a snap looks at: the items of a view, each one shape ([`crate::Shape`]), part of something
//! ([`Of`]), perhaps of an element (the hovered one's snaps come first) and of a linked model
//! ([`Link`]: its snaps can be switched off and each snap says which link it came from); and the
//! tracking lines the page draws ([`Track`]). Each is checked once, where it is made, so that
//! every snap can trust it.

use crate::SnapError;
use crate::shape::{QUARTER, Shape, Shared, steps, turned};
use crate::shapes::Line;
use construct_grids::Point;
use construct_params::Angle;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::Arc;

/// What an item is part of, by name: each kind of snap that finds points along items says which
/// it looks at, so each can be turned off alone. The ends, middles, centres and crossings of every
/// item are found whatever it is part of. The names are open: a pack adds its own with the kind of
/// snap that looks at it (`kinds/grid.rs` is such a kind).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Of(Cow<'static, str>);

impl Of {
    /// Part of a model element: a wall's line or face, a floor's edge, a column's centre. The
    /// nearest snap looks at these.
    pub const ELEMENT: Self = Self(Cow::Borrowed("element"));
    /// A grid line.
    pub const GRID: Self = Self(Cow::Borrowed("grid"));
    /// A level, as a section or an elevation shows it.
    pub const LEVEL: Self = Self(Cow::Borrowed("level"));
    /// A reference plane, as a view shows it.
    pub const REFERENCE_PLANE: Self = Self(Cow::Borrowed("reference-plane"));

    /// What an item is part of, by a name of the caller's.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self(Cow::Owned(name.into()))
    }

    /// Its name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.0
    }
}

/// A linked model: its name, and how it is placed in the host, turned anticlockwise by `turn`
/// about its own origin, then moved by `by`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// The link's name, as the page knows it; a question can switch its snaps off by it.
    pub id: String,
    /// How far it is turned.
    pub turn: Angle,
    /// Where its origin is in the host.
    pub by: Point,
}

/// One thing a snap can find points on: an item of a view.
#[derive(Clone, Debug)]
pub struct Item {
    of: Of,
    shape: Shared,
    bounds: Option<[i64; 4]>,
    element: Option<String>,
    link: Option<String>,
}

impl Item {
    /// An item of a view: a shape, checked where it was made, part of `of`.
    #[must_use]
    pub fn new(of: Of, shape: impl Shape + 'static) -> Self {
        Self::shared(of, Arc::new(shape))
    }

    /// An item of a shape already shared.
    #[must_use]
    pub fn shared(of: Of, shape: Shared) -> Self {
        let bounds = shape.bounds();
        Self {
            of,
            shape,
            bounds,
            element: None,
            link: None,
        }
    }

    /// The same item, part of the element called `element`: when the pointer is over that
    /// element ([`crate::Ask::hovered`]), its snaps come first.
    #[must_use]
    pub fn of_element(self, element: impl Into<String>) -> Self {
        Self {
            element: Some(element.into()),
            ..self
        }
    }

    /// The same item, of the linked model `link`: its shape, given in the link's own
    /// coordinates, is placed in the host's ([`crate::Shape::placed`]), and its snaps say they
    /// came from the link.
    ///
    /// # Errors
    ///
    /// [`SnapError::OutOfRange`] for the link's origin past the kernel's limit; otherwise as
    /// [`crate::Shape::placed`].
    pub fn in_link(self, link: &Link) -> Result<Self, SnapError> {
        let shape = self.shape.placed(link.turn, steps(link.by)?)?;
        let bounds = shape.bounds();
        Ok(Self {
            shape,
            bounds,
            link: Some(link.id.clone()),
            ..self
        })
    }

    /// What it is part of.
    #[must_use]
    pub fn of(&self) -> &Of {
        &self.of
    }

    /// Its shape.
    #[must_use]
    pub fn shape(&self) -> &dyn Shape {
        self.shape.as_ref()
    }

    /// The element it is part of, if it was given one.
    #[must_use]
    pub fn element(&self) -> Option<&str> {
        self.element.as_deref()
    }

    /// The linked model it came from, if any.
    #[must_use]
    pub fn link(&self) -> Option<&str> {
        self.link.as_deref()
    }

    /// Its box, as its shape gives it.
    #[must_use]
    pub fn bounds(&self) -> Option<[i64; 4]> {
        self.bounds
    }
}

/// A tracking line: the whole straight line through a point, along a direction. The page draws one
/// through each point a person has paused on (across and up the view, and across and up the
/// point's own frame when it has one, such as a turned family's) and along each line they have
/// paused on, and the tracking snap finds points on them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Track {
    line: Line,
}

/// The size of the direction of a tracking line made at a turn: 2^39 steps, so its way is within
/// 2^-39 of a radian of the turn.
const TURNED_DIRECTION: i64 = 1 << 39;

impl Track {
    /// The tracking line through `through` running along `direction`, a vector of whole steps (only
    /// its direction counts).
    ///
    /// # Errors
    ///
    /// [`SnapError::OutOfRange`] for `through` past the kernel's limit or a part of `direction`
    /// past [`crate::MOST_DIRECTION`] in size; [`SnapError::ZeroLength`] for a zero `direction`.
    pub fn new(through: Point, direction: [i64; 2]) -> Result<Self, SnapError> {
        Ok(Self {
            line: Line::new(through, direction)?,
        })
    }

    /// The tracking line through `through` at `turn` from the view's x axis: its direction the
    /// nearest whole steps to a length of 2^39 at that angle (exact at whole quarter turns, and
    /// within 2^-39 of a radian of it otherwise).
    ///
    /// # Errors
    ///
    /// As [`Track::new`].
    pub fn at(through: Point, turn: Angle) -> Result<Self, SnapError> {
        let direction =
            turned([TURNED_DIRECTION, 0], turn.units(), [0, 0]).ok_or(SnapError::OutOfRange)?;
        Self::new(through, direction)
    }

    /// The tracking lines across and up a frame turned by `turn` from the view's x axis, through
    /// `through`: [`Track::at`] `turn` and a quarter turn more.
    ///
    /// # Errors
    ///
    /// As [`Track::new`].
    pub fn frame(through: Point, turn: Angle) -> Result<[Self; 2], SnapError> {
        let up = turn
            .units()
            .checked_add(QUARTER)
            .ok_or(SnapError::OutOfRange)?;
        Ok([
            Self::at(through, turn)?,
            Self::at(through, Angle::from_units(up))?,
        ])
    }

    /// The tracking line across the view through `through`.
    ///
    /// # Errors
    ///
    /// As [`Track::new`].
    pub fn across(through: Point) -> Result<Self, SnapError> {
        Self::new(through, [1, 0])
    }

    /// The tracking line up the view through `through`.
    ///
    /// # Errors
    ///
    /// As [`Track::new`].
    pub fn up(through: Point) -> Result<Self, SnapError> {
        Self::new(through, [0, 1])
    }

    /// The point it runs through.
    #[must_use]
    pub fn through(&self) -> Point {
        self.line.through()
    }

    /// The way it runs.
    #[must_use]
    pub fn direction(&self) -> [i64; 2] {
        self.line.direction()
    }

    /// Its line.
    #[must_use]
    pub fn line(&self) -> &Line {
        &self.line
    }
}
