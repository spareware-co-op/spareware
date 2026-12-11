//! Spare Construct: saved selections (piece A234; construct-standard, the page's sheet, section 4).
//!
//! A saved selection is a named set of elements a person chose and kept, so that they can choose
//! them all again later: the real program's selection filter (Manage > Selection: Save, Load and
//! Edit). It is a record of the model, so everyone working in the model sees the same ones, and
//! saving, renaming, changing and deleting one are edits through the log, undone as any edit is.
//! Map: projects/spare-construct/ARCHITECTURE.md, "Data model"; the stored form is in
//! FORMAT.md beside this crate.
//!
//! - [`SelectionSet`]: its permanent ID, its name (trimmed, never empty) and its members, the
//!   elements' IDs, kept sorted and once each (a new one has at least one; all can go later); written as an element record of kind
//!   [`SET_KIND`], with no shape and no category (the real program gives a selection filter none),
//!   and read back strictly.
//! - [`SelectionSets`]: a document's saved selections by ID, their names unique (compared exactly).
//! - A member deleted later stays in the record. The real program drops a deleted element from the
//!   set and keeps the set (read 11 Dec); the page does the same by choosing only the members still
//!   in the model, so undoing the delete brings the element back into the set, as there.
//! - [`SelectionError`]: every refusal, as a value whose words are what a person sees.

mod error;
mod set;
mod sets;

pub use error::SelectionError;
pub use set::{MEMBERS_KEY, SET_KIND, SelectionSet, set_recipe};
pub use sets::SelectionSets;
