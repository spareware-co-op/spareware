//! A beam type as an element type of construct-types: of the beams category, its section and
//! material in its system block under the owner tag [`OWNER`]. The section is the type's: every
//! beam of the type reads it, and changing the type's section changes every beam of it. A beam
//! holds no size of its own; what it reads back (length, area, volume, mass) is worked out
//! ([`crate::read_only`]), never stored.

use crate::error::BeamError;
use crate::stored::{BeamSpec, OWNER};
use construct_categories::{BEAMS, CategoryTable};
use construct_types::{ElementType, SystemData};
use kit_core::Id;

/// A new beam type of the beams category, with `spec` in its system block.
///
/// # Errors
/// [`BeamError::Type`] for a name construct-types refuses.
pub fn new_beam_type(
    id: Id,
    name: &str,
    spec: &BeamSpec,
    categories: &CategoryTable,
) -> Result<ElementType, BeamError> {
    let ty = ElementType::new(id, name, BEAMS, categories)?;
    with_spec(ty, spec)
}

/// The same beam type with `spec`: how a changed type's result is kept.
///
/// # Errors
/// [`BeamError::NotABeamType`] if `ty` is not of the beams category.
pub fn with_spec(ty: ElementType, spec: &BeamSpec) -> Result<ElementType, BeamError> {
    if ty.category() != BEAMS {
        return Err(BeamError::NotABeamType {
            category: ty.category(),
        });
    }
    let block = SystemData::new(OWNER, &spec.to_text()?)?;
    Ok(ty.with_system(block))
}

/// A beam type's section and material, read from its system block.
///
/// # Errors
/// [`BeamError::NotABeamType`] if `ty` is not of the beams category; [`BeamError::NoBeamSection`]
/// if it has no beam block; [`BeamError::Malformed`] if the text is not in its one spelling; a
/// rectangle's sizes' refusals.
pub fn spec_of(ty: &ElementType) -> Result<BeamSpec, BeamError> {
    if ty.category() != BEAMS {
        return Err(BeamError::NotABeamType {
            category: ty.category(),
        });
    }
    match ty.system() {
        Some(block) if block.owner() == OWNER => BeamSpec::from_text(block.data()),
        _ => Err(BeamError::NoBeamSection {
            ty: ty.id().clone(),
        }),
    }
}
