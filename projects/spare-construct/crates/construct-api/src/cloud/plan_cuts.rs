//! `/plan-cuts`: every floor plan's cut plane, for what the page's plan draws at the cut plane of
//! the plan open rather than at an element's base: a slanted wall's cut (job 28.32, piece A253;
//! construct-standard 02-walls, "Slanted wall in plan", read from the other program's 2027: the
//! plan draws the wall where its cut plane crosses it, moved across by the cut's height above the
//! wall's base times tan of its angle). The page has each element's base height already
//! (app/core/view3d/heights.js).
//!
//! Depends on the views world (`crate::cloud::views`) and the stairs' plan cuts
//! (`crate::cloud::stairs`). Nothing here is interim.

use super::stairs::{PlanCutView, cuts_of};
use crate::cloud::views::read_world;
use kit_core::Id;
use kit_store::{Reader, StoreError};

/// Every floor plan's cut plane in `document`, above the project's zero; none when its views do
/// not read (the views list says why).
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn read_plan_cuts<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Vec<PlanCutView>, StoreError> {
    Ok(match read_world(reader, project, document).await? {
        Ok(world) => cuts_of(&world),
        Err(_) => Vec::new(),
    })
}
