//! A document's saved selections, by ID, with their names unique.

use crate::error::SelectionError;
use crate::set::{SET_KIND, SelectionSet, clean_name};
use construct_model::element::Element;
use kit_core::Id;
use std::collections::BTreeMap;

/// A document's saved selections by ID. Two never share a name (compared exactly, as kept).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionSets {
    sets: BTreeMap<Id, SelectionSet>,
}

impl SelectionSets {
    /// The saved selections among a document's records; records of other kinds are passed over.
    ///
    /// # Errors
    /// [`SelectionError::Malformed`] for a record of [`SET_KIND`] not as written, and
    /// [`SelectionError::NameTaken`] or [`SelectionError::DuplicateSet`] for two that clash.
    pub fn from_records<'a>(
        records: impl IntoIterator<Item = &'a Element>,
    ) -> Result<Self, SelectionError> {
        let mut sets = Self::default();
        for record in records {
            if record.kind == SET_KIND {
                sets.add(SelectionSet::from_record(record)?)?;
            }
        }
        Ok(sets)
    }

    /// The saved selection with this ID.
    #[must_use]
    pub fn get(&self, id: &Id) -> Option<&SelectionSet> {
        self.sets.get(id)
    }

    /// The saved selection with this name, as kept (trimmed), if any.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&SelectionSet> {
        let name = name.trim();
        self.sets.values().find(|set| set.name() == name)
    }

    /// Every saved selection, by ID.
    pub fn iter(&self) -> impl Iterator<Item = &SelectionSet> {
        self.sets.values()
    }

    /// How many there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.sets.len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }

    /// Refuses `name` when a saved selection other than `except` has it.
    fn free_name(&self, name: &str, except: Option<&Id>) -> Result<(), SelectionError> {
        match self.named(name) {
            Some(other) if Some(other.id()) != except => {
                Err(SelectionError::NameTaken(other.name().to_owned()))
            }
            _ => Ok(()),
        }
    }

    /// Adds a new saved selection.
    ///
    /// # Errors
    /// [`SelectionError::DuplicateSet`] for an ID already here, [`SelectionError::NameTaken`]
    /// for a name already here; nothing changes.
    pub fn add(&mut self, set: SelectionSet) -> Result<(), SelectionError> {
        if self.sets.contains_key(set.id()) {
            return Err(SelectionError::DuplicateSet(set.id().clone()));
        }
        self.free_name(set.name(), None)?;
        self.sets.insert(set.id().clone(), set);
        Ok(())
    }

    /// Renames one. Its own name again is no clash.
    ///
    /// # Errors
    /// [`SelectionError::UnknownSet`], [`SelectionError::EmptyName`] or
    /// [`SelectionError::NameTaken`]; nothing changes.
    pub fn rename(&mut self, id: &Id, name: &str) -> Result<&SelectionSet, SelectionError> {
        if !self.sets.contains_key(id) {
            return Err(SelectionError::UnknownSet(id.clone()));
        }
        let name = clean_name(name)?;
        self.free_name(&name, Some(id))?;
        let set = self
            .sets
            .get_mut(id)
            .ok_or_else(|| SelectionError::UnknownSet(id.clone()))?;
        set.rename(&name)?;
        Ok(set)
    }

    /// Makes these elements one's members, in place of the ones it held; none is allowed
    /// ([`SelectionSet::set_members`]).
    ///
    /// # Errors
    /// [`SelectionError::UnknownSet`]; nothing changes.
    pub fn set_members(
        &mut self,
        id: &Id,
        members: impl IntoIterator<Item = Id>,
    ) -> Result<&SelectionSet, SelectionError> {
        let set = self
            .sets
            .get_mut(id)
            .ok_or_else(|| SelectionError::UnknownSet(id.clone()))?;
        set.set_members(members);
        Ok(set)
    }

    /// Takes one away and gives it back.
    ///
    /// # Errors
    /// [`SelectionError::UnknownSet`]; nothing changes.
    pub fn remove(&mut self, id: &Id) -> Result<SelectionSet, SelectionError> {
        self.sets
            .remove(id)
            .ok_or_else(|| SelectionError::UnknownSet(id.clone()))
    }
}
