//! Room bounding, yes or no, on every element that can enclose space (job 6.3b, CON-A4-F7-P1).
//!
//! A room is found among the elements of its level that bound rooms; an element that does not
//! bound (a low partition, a column standing free in an open plan, a floor a person leaves out of
//! a room's volume) is passed over as if it were not there. Whether an element bounds is read, in
//! order, from:
//!
//! 1. its own choice: `@room_bounding` on its record, `yes` or `no` ([`own_of`], [`with_own`]);
//! 2. its type's: construct-types' room bounding on its type record, when a person set it there;
//! 3. its category's default, as the tool that makes its elements declares it ([`Bounding`]).
//!
//! The defaults are not a list kept here. Each tool of the command layer declares, through its
//! own `Tool` (construct-api's tool contract, its `ROOM_BOUNDING`), the categories of the
//! elements it makes that can bound a room and whether they do unless a person says otherwise;
//! the tools' one list hands every declaration over as [`Bounds`], and a reader of rooms is handed
//! that. An element of a category no tool declares bounds nothing and has no choice to make
//! ([`Bounds::setting`] is `None`): a room separation line always bounds and is no such element.
//!
//! How each kind is read once it bounds is its reader's (construct-regen's `rooms`): a wall by its
//! outline, a curtain wall by its line, a column by its section, a floor in a room's volume.
//! Depends on construct-categories (the category), construct-model (the record) and
//! construct-types (the key and its spelling). Nothing here is interim.

use crate::error::RoomError;
use construct_categories::CategoryId;
use construct_model::element::Element;
use construct_types::{read_yes_no, write_yes_no};

pub use construct_types::ROOM_BOUNDING_KEY as BOUNDING_KEY;

/// What a tool declares of one category of the elements it makes: that they can bound a room, and
/// whether they do unless a person says otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounding {
    /// The category.
    pub category: CategoryId,
    /// Whether its elements bound rooms when neither they nor their type say.
    pub default: bool,
}

/// Every tool's declarations, by the tool's name, in the order of the tools' list: what a reader
/// of rooms is handed. One category is one tool's, which the list's own test checks
/// ([`Bounds::twice`]); were one declared twice, the first declaration would answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    declared: &'static [(&'static str, &'static [Bounding])],
}

/// Where an element's room bounding comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Its own record.
    Element,
    /// Its type.
    Type,
    /// Its category's default, as its tool declares it.
    Category,
}

impl Source {
    /// The word a page, a script or an AI reads it by: `element`, `type` or `category`.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Element => "element",
            Self::Type => "type",
            Self::Category => "category",
        }
    }
}

/// Whether an element bounds rooms, and where that comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    /// Whether it bounds rooms.
    pub bounds: bool,
    /// Where that comes from.
    pub from: Source,
}

impl Bounds {
    /// No declarations: nothing bounds a room but room separation lines.
    pub const NONE: Self = Self { declared: &[] };

    /// The tools' declarations, each tool's name with its own.
    #[must_use]
    pub const fn new(declared: &'static [(&'static str, &'static [Bounding])]) -> Self {
        Self { declared }
    }

    /// Every declaration, with the name of the tool that made it, in the list's order.
    pub fn declared(&self) -> impl Iterator<Item = (&'static str, Bounding)> {
        self.declared
            .iter()
            .flat_map(|(tool, list)| list.iter().map(|bounding| (*tool, *bounding)))
    }

    /// The default of `category`, when a tool declares it.
    #[must_use]
    pub fn default_of(&self, category: CategoryId) -> Option<bool> {
        self.declared()
            .find(|(_, bounding)| bounding.category == category)
            .map(|(_, bounding)| bounding.default)
    }

    /// Whether elements of `category` can bound rooms at all.
    #[must_use]
    pub fn declares(&self, category: CategoryId) -> bool {
        self.default_of(category).is_some()
    }

    /// The first category declared twice, with the two tools that declare it: none in a list
    /// as it should be.
    #[must_use]
    pub fn twice(&self) -> Option<(CategoryId, &'static str, &'static str)> {
        let all: Vec<(&'static str, Bounding)> = self.declared().collect();
        all.iter().enumerate().find_map(|(k, (first, a))| {
            all.iter()
                .skip(k.saturating_add(1))
                .find(|(_, b)| b.category == a.category)
                .map(|(second, _)| (a.category, *first, *second))
        })
    }

    /// Whether an element of `category` bounds rooms, from its own choice `own`, its type's
    /// `of_type` and its category's default, in that order; `None` for a category no tool
    /// declares (or an element whose category is unknown), which bounds nothing.
    #[must_use]
    pub fn setting(
        &self,
        category: Option<CategoryId>,
        own: Option<bool>,
        of_type: Option<bool>,
    ) -> Option<Setting> {
        let default = self.default_of(category?)?;
        Some(match (own, of_type) {
            (Some(bounds), _) => Setting {
                bounds,
                from: Source::Element,
            },
            (None, Some(bounds)) => Setting {
                bounds,
                from: Source::Type,
            },
            (None, None) => Setting {
                bounds: default,
                from: Source::Category,
            },
        })
    }

    /// Whether an element of `category` bounds rooms ([`Bounds::setting`]): `false` for one no
    /// tool declares.
    #[must_use]
    pub fn bounds(
        &self,
        category: Option<CategoryId>,
        own: Option<bool>,
        of_type: Option<bool>,
    ) -> bool {
        self.setting(category, own, of_type)
            .is_some_and(|setting| setting.bounds)
    }
}

/// An element's own room bounding: `None` when its record says nothing.
///
/// # Errors
/// [`RoomError::Malformed`] for a value that is not `yes` or `no`.
pub fn own_of(element: &Element) -> Result<Option<bool>, RoomError> {
    match element.props.get(BOUNDING_KEY) {
        None => Ok(None),
        Some(text) => read_yes_no(text).map(Some).ok_or_else(|| {
            RoomError::Malformed(format!(
                "{}'s room bounding is {text:?}, not yes or no",
                element.id
            ))
        }),
    }
}

/// The element's record with its own room bounding set to `value`, or taken out (`None`) so that
/// it reads its type's or its category's again.
#[must_use]
pub fn with_own(element: &Element, value: Option<bool>) -> Element {
    let mut record = element.clone();
    match value {
        Some(value) => {
            record
                .props
                .insert(BOUNDING_KEY.to_owned(), write_yes_no(value).to_owned());
        }
        None => {
            record.props.remove(BOUNDING_KEY);
        }
    }
    record
}
