//! What a survey file or drawing holds: groups of points on the land, and the lines it skipped.
//!
//! What it promises: a [`Survey`] has at least one point; its groups are in their names' order,
//! each group's points and lines in the file's order, and every skipped line in the file's order,
//! so the same file gives the same survey. A file's points are numbered by its lines, a drawing's by
//! its entities ([`Numbering`]).
//!
//! Depends on construct-params' lengths. Nothing here is interim.

use crate::error::SurveyError;
use construct_params::Length;
use std::collections::BTreeMap;

/// A point on the land, in the survey's own coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LandPoint {
    /// How far east of the survey's origin.
    pub east: Length,
    /// How far north.
    pub north: Length,
    /// Its elevation, from the survey's datum.
    pub elevation: Length,
}

/// A surveyed point and the line of the file it was read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shot {
    /// The point.
    pub at: LandPoint,
    /// Its line in the file, or its entity in a drawing, from 1 ([`Survey::numbering`]).
    pub line: usize,
}

/// What a survey's points are numbered by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Numbering {
    /// A file's lines, from 1.
    Lines,
    /// A drawing's entities, in its model space's order, from 1.
    Entities,
}

impl Numbering {
    /// The word for one of them: `line` or `entity`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Lines => "line",
            Self::Entities => "entity",
        }
    }
}

/// Points of a survey a person keeps or leaves out together: a code, a surface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    /// Its name, as the file gives it.
    pub name: String,
    /// Its points, in the file's order.
    pub points: Vec<Shot>,
    /// Its breaklines, each the points of a line the ground's triangles must follow.
    pub lines: Vec<Vec<LandPoint>>,
}

/// A line of the file, or an entity of a drawing, that was not read, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The line, or the entity, from 1.
    pub line: usize,
    /// Why, in words.
    pub why: String,
}

/// What a survey file holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Survey {
    groups: Vec<Group>,
    skipped: Vec<Skipped>,
    numbering: Numbering,
}

impl Survey {
    /// The survey of these groups, by name, and skipped lines.
    ///
    /// # Errors
    /// [`SurveyError::NoPoints`] when no group has a point.
    pub(crate) fn new(
        groups: BTreeMap<String, Group>,
        skipped: Vec<Skipped>,
    ) -> Result<Self, SurveyError> {
        Self::numbered(groups, skipped, Numbering::Lines)
    }

    /// The survey of these groups, by name, and skipped lines or entities, as `numbering` numbers
    /// them.
    ///
    /// # Errors
    /// [`SurveyError::NoPoints`] when no group has a point.
    pub(crate) fn numbered(
        groups: BTreeMap<String, Group>,
        mut skipped: Vec<Skipped>,
        numbering: Numbering,
    ) -> Result<Self, SurveyError> {
        if groups.values().all(|group| group.points.is_empty()) {
            return Err(SurveyError::NoPoints);
        }
        skipped.sort_by_key(|skip| skip.line);
        Ok(Self {
            groups: groups.into_values().collect(),
            skipped,
            numbering,
        })
    }

    /// What its points are numbered by: a file's lines, or a drawing's entities.
    #[must_use]
    pub const fn numbering(&self) -> Numbering {
        self.numbering
    }

    /// Its groups, by name.
    #[must_use]
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// The group named `name`.
    #[must_use]
    pub fn group(&self, name: &str) -> Option<&Group> {
        self.groups.iter().find(|group| group.name == name)
    }

    /// The lines not read, in the file's order.
    #[must_use]
    pub fn skipped(&self) -> &[Skipped] {
        &self.skipped
    }

    /// How many points it has, in every group.
    #[must_use]
    pub fn len(&self) -> usize {
        self.groups.iter().map(|group| group.points.len()).sum()
    }

    /// Whether it has no point; never, by a [`Survey`]'s promise.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The group named `name` in `groups`, made empty if it is not there.
pub(crate) fn group_named<'a>(
    groups: &'a mut BTreeMap<String, Group>,
    name: &str,
) -> &'a mut Group {
    groups.entry(name.to_owned()).or_insert_with(|| Group {
        name: name.to_owned(),
        ..Group::default()
    })
}
