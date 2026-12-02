//! A sloped glazing type (CON-A4-F6-P2, piece A124): a roof type of the roofs category whose roof
//! is glazed. Its block is a curtain wall type's, under the same owner tag [`OWNER`] and in the
//! same text ([`CurtainSpec::to_text`]), so a curtain grid reads the same wherever it is laid; a
//! roof of such a type is sloped glazing, each of its faces carrying the grid ([`crate::face`]).
//! Its grid may be turned in each face ([`CurtainSpec::with_turn`]); its panel is glazed, solid or
//! empty, never a door ([`CurtainError::DoorOnFace`]).

use crate::error::CurtainError;
use crate::spec::{CurtainSpec, PanelKind};
use crate::stored::OWNER;
use construct_categories::{CategoryTable, ROOFS};
use construct_types::{ElementType, SystemData};
use kit_core::Id;

/// A new sloped glazing type of the roofs category, with `spec` in its block.
///
/// # Errors
/// [`CurtainError::Type`] for a name construct-types refuses; [`with_glazing_spec`]'s refusals.
pub fn new_glazing_type(
    id: Id,
    name: &str,
    spec: &CurtainSpec,
    categories: &CategoryTable,
) -> Result<ElementType, CurtainError> {
    let ty = ElementType::new(id, name, ROOFS, categories)?;
    with_glazing_spec(ty, spec)
}

/// The same sloped glazing type with `spec` as its grid and parts.
///
/// # Errors
/// [`CurtainError::NotAFaceType`] for a type not of the roofs category;
/// [`CurtainError::DoorOnFace`] for a door panel; [`CurtainError::ProfileOnFace`] for a mullion
/// made from one of the document's profiles (a face's mullions are rectangles for now).
pub fn with_glazing_spec(ty: ElementType, spec: &CurtainSpec) -> Result<ElementType, CurtainError> {
    if ty.category() != ROOFS {
        return Err(CurtainError::NotAFaceType {
            category: ty.category(),
        });
    }
    if spec.panel().kind() == PanelKind::Door {
        return Err(CurtainError::DoorOnFace);
    }
    if let Some(id) = spec.profiles_named().into_iter().next() {
        return Err(CurtainError::ProfileOnFace(id));
    }
    let block = SystemData::new(OWNER, &spec.to_text()?)?;
    Ok(ty.with_system(block))
}

/// A sloped glazing type's grid and parts, read from its block.
///
/// # Errors
/// [`CurtainError::NotAFaceType`] for a type not of the roofs category;
/// [`CurtainError::NoCurtainBlock`] for one with no curtain block (a roof type of layers); the
/// refusals of [`CurtainSpec::from_text`].
pub fn glazing_spec_of(ty: &ElementType) -> Result<CurtainSpec, CurtainError> {
    if ty.category() != ROOFS {
        return Err(CurtainError::NotAFaceType {
            category: ty.category(),
        });
    }
    match ty.system() {
        Some(block) if block.owner() == OWNER => CurtainSpec::from_text(block.data()),
        _ => Err(CurtainError::NoCurtainBlock {
            ty: ty.id().clone(),
        }),
    }
}

/// Whether `ty` is a sloped glazing type: of the roofs category with a curtain block.
#[must_use]
pub fn is_glazing_type(ty: &ElementType) -> bool {
    ty.category() == ROOFS && ty.system().is_some_and(|block| block.owner() == OWNER)
}
