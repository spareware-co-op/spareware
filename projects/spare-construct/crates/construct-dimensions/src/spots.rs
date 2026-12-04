//! A document's spots and its survey point, with the lookups a command needs.

use crate::error::DimensionError;
use crate::spot::{Spot, SpotKind};
use crate::survey::{SURVEY_KIND, SurveyPoint};
use construct_model::element::Element;
use kit_core::Id;
use std::collections::BTreeMap;

/// A document's spot elevations and spot coordinates, by ID, and its survey point.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spots {
    all: BTreeMap<Id, Spot>,
    survey: Option<SurveyPoint>,
}

impl Spots {
    /// The spots and the survey point among `records` (the document's records of every kind:
    /// others are left).
    ///
    /// # Errors
    /// [`DimensionError::Malformed`] for a spot or survey point record that is not as written.
    pub fn from_records<'a>(
        records: impl IntoIterator<Item = &'a Element>,
    ) -> Result<Self, DimensionError> {
        let mut found = Self::default();
        for record in records {
            if SpotKind::of_record_kind(&record.kind).is_some() {
                let spot = Spot::from_record(record)?;
                found.all.insert(spot.id().clone(), spot);
            } else if record.kind == SURVEY_KIND {
                found.survey = Some(SurveyPoint::from_record(record)?);
            }
        }
        Ok(found)
    }

    /// The spot with this ID.
    #[must_use]
    pub fn get(&self, id: &Id) -> Option<&Spot> {
        self.all.get(id)
    }

    /// Every spot, by ID.
    #[must_use]
    pub fn all(&self) -> Vec<&Spot> {
        self.all.values().collect()
    }

    /// The spots in a view, by ID.
    #[must_use]
    pub fn of_view(&self, view: &Id) -> Vec<&Spot> {
        self.all.values().filter(|s| s.view() == view).collect()
    }

    /// The document's survey point: its record's, or [`SurveyPoint::origin`] when it has none.
    #[must_use]
    pub fn survey(&self) -> SurveyPoint {
        self.survey.unwrap_or_else(SurveyPoint::origin)
    }

    /// Whether the document has a survey point record (a person set it).
    #[must_use]
    pub fn has_survey(&self) -> bool {
        self.survey.is_some()
    }
}
