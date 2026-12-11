//! One saved selection: its permanent ID, its name and its members, written as an element record
//! with no shape and read back.

use crate::error::SelectionError;
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use kit_core::Id;
use std::collections::{BTreeMap, BTreeSet};

/// The `kind` of every saved selection's record, and its recipe's operation.
pub const SET_KIND: &str = "selection-set";
/// The members' IDs, sorted, each once, joined by [`SEPARATOR`].
pub const MEMBERS_KEY: &str = "@members";
/// What joins the members' IDs in the record: an ID is letters, digits, `.`, `_` and `-` only
/// (kit-core's `Id::parse`), so it never holds one.
const SEPARATOR: char = ';';
/// Where a saved selection's record sits: it has no shape, so nowhere.
const NO_PLACEMENT: Placement = Placement { x: 0, y: 0, z: 0 };

/// The recipe of a saved selection's record: Spare Construct's own operation `selection-set`,
/// version 1, with no arguments. It builds no shape. Its version is the record's format version.
#[must_use]
pub fn set_recipe() -> Recipe {
    Recipe::construct(SET_KIND, BTreeMap::new())
}

/// A saved selection: a name, and the elements it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionSet {
    id: Id,
    name: String,
    members: BTreeSet<Id>,
}

/// A name as kept: trimmed, and never empty.
pub(crate) fn clean_name(name: &str) -> Result<String, SelectionError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(SelectionError::EmptyName);
    }
    Ok(name.to_owned())
}

impl SelectionSet {
    /// A saved selection of these elements under this name: the real program's Save, greyed while
    /// nothing is chosen, so a new one holds at least one element. Its members can later all go
    /// (by [`SelectionSet::set_members`], as the real program's Edit Selection Set mode can).
    ///
    /// # Errors
    /// [`SelectionError::EmptyName`] for a name of nothing but spaces;
    /// [`SelectionError::NoMembers`] for no elements.
    pub fn new(
        id: Id,
        name: &str,
        members: impl IntoIterator<Item = Id>,
    ) -> Result<Self, SelectionError> {
        let set = Self::kept(id, name, members)?;
        if set.members.is_empty() {
            return Err(SelectionError::NoMembers);
        }
        Ok(set)
    }

    /// One as kept: the name trimmed, the members sorted and each once, perhaps none.
    fn kept(
        id: Id,
        name: &str,
        members: impl IntoIterator<Item = Id>,
    ) -> Result<Self, SelectionError> {
        Ok(Self {
            id,
            name: clean_name(name)?,
            members: members.into_iter().collect(),
        })
    }

    /// Its permanent ID.
    #[must_use]
    pub fn id(&self) -> &Id {
        &self.id
    }

    /// Its name, as kept.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The elements it holds, sorted.
    #[must_use]
    pub fn members(&self) -> &BTreeSet<Id> {
        &self.members
    }

    /// Gives it a new name. The names of the document's others are [`crate::SelectionSets`]' to check.
    ///
    /// # Errors
    /// [`SelectionError::EmptyName`]; nothing changes.
    pub fn rename(&mut self, name: &str) -> Result<(), SelectionError> {
        self.name = clean_name(name)?;
        Ok(())
    }

    /// Makes these elements its members, in place of the ones it held; none is allowed, and the
    /// saved selection stays (read in the real program on 11 Dec: Remove from Selection on both
    /// members of a saved selection and Finish kept it, with no members, listed by Load).
    pub fn set_members(&mut self, members: impl IntoIterator<Item = Id>) {
        self.members = members.into_iter().collect();
    }

    /// Its element record in `document`: kind [`SET_KIND`], its name, no level, no placement, no
    /// references, and one property, [`MEMBERS_KEY`].
    #[must_use]
    pub fn to_record(&self, document: &Id) -> Element {
        let members: Vec<&str> = self.members.iter().map(Id::as_str).collect();
        let mut props = BTreeMap::new();
        props.insert(MEMBERS_KEY.to_owned(), members.join(&SEPARATOR.to_string()));
        Element {
            id: self.id.clone(),
            document: document.clone(),
            kind: SET_KIND.to_owned(),
            name: self.name.clone(),
            level: 0,
            placement: NO_PLACEMENT,
            recipe: set_recipe(),
            props,
            references: Vec::new(),
        }
    }

    /// Reads a saved selection from its element record. Anything [`SelectionSet::to_record`]
    /// would not write is refused, never repaired, so one saved selection has one byte string.
    ///
    /// # Errors
    /// [`SelectionError::Malformed`], naming the record, for a record that is not a saved
    /// selection's as written.
    pub fn from_record(record: &Element) -> Result<Self, SelectionError> {
        let malformed = |why: &str| {
            SelectionError::Malformed(format!("The saved selection record {} {why}.", record.id))
        };
        if record.kind != SET_KIND || record.recipe != set_recipe() {
            return Err(malformed("is not of kind selection-set, with its recipe"));
        }
        let Some(listed) = record.props.get(MEMBERS_KEY) else {
            return Err(malformed("has no list of members"));
        };
        // No members is written as nothing; otherwise each member is an ID.
        let members = if listed.is_empty() {
            Vec::new()
        } else {
            listed
                .split(SEPARATOR)
                .map(Id::parse)
                .collect::<Result<Vec<Id>, _>>()
                .map_err(|_| malformed("lists a member that is not an ID"))?
        };
        let set = Self::kept(record.id.clone(), &record.name, members)
            .map_err(|e| malformed(&format!("can't be read: {e}")))?;
        if set.to_record(&record.document) != *record {
            return Err(malformed("is not as a saved selection's record is written"));
        }
        Ok(set)
    }
}
