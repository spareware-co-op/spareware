//! A small default metric set of beam types for the tests and the first users, each made up from
//! common building practice, not taken from any list: a 300 by 600 mm concrete beam, a 400 by 800
//! mm concrete beam and a 90 by 290 mm timber beam. Each is a rectangle of its own sizes, so it
//! builds in a document that holds no profiles; a type made from one of the document's profiles (an
//! I, a hollow box) is a person's to make.
//!
//! Materials are construct-materials' default IDs.

use crate::beam_type::new_beam_type;
use crate::error::BeamError;
use crate::section::BeamSection;
use crate::stored::BeamSpec;
use construct_categories::CategoryTable;
use construct_materials::MaterialId;
use construct_params::Length;
use construct_types::ElementType;
use kit_core::Id;

/// Concrete, construct-materials' ID.
pub const CONCRETE: &str = "concrete-regular";
/// Framing timber, construct-materials' ID.
pub const TIMBER: &str = "timber-douglas-fir";

/// One default beam type: the ID it is made under, its name and what it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultBeam {
    /// The type's permanent ID.
    pub id: &'static str,
    /// The name people see.
    pub name: &'static str,
    /// Its section and material.
    pub spec: BeamSpec,
}

fn rectangle(
    id: &'static str,
    name: &'static str,
    [width, depth]: [i32; 2],
    material: &str,
) -> Result<DefaultBeam, BeamError> {
    Ok(DefaultBeam {
        id,
        name,
        spec: BeamSpec {
            section: BeamSection::rectangle(Length::from_mm(width), Length::from_mm(depth))?,
            material: MaterialId::parse(material)?,
        },
    })
}

/// The default beam types, in the order they are listed.
///
/// # Errors
/// A refusal of a size or an ID, which these constants never meet.
pub fn default_beams() -> Result<Vec<DefaultBeam>, BeamError> {
    Ok(vec![
        rectangle(
            "beam-concrete-300x600",
            "Concrete 300 x 600",
            [300, 600],
            CONCRETE,
        )?,
        rectangle(
            "beam-concrete-400x800",
            "Concrete 400 x 800",
            [400, 800],
            CONCRETE,
        )?,
        rectangle("beam-timber-90x290", "Timber 90 x 290", [90, 290], TIMBER)?,
    ])
}

/// The default beam types as element types of the beams category.
///
/// # Errors
/// [`BeamError::Type`] for a name construct-types refuses.
pub fn default_beam_types(categories: &CategoryTable) -> Result<Vec<ElementType>, BeamError> {
    default_beams()?
        .into_iter()
        .map(|beam| {
            let id = Id::parse(beam.id)
                .map_err(|_| BeamError::Malformed(format!("{:?} is not an id", beam.id)))?;
            new_beam_type(id, beam.name, &beam.spec, categories)
        })
        .collect()
}
