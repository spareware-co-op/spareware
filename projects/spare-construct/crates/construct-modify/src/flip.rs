//! A wall flipped about its location line (plan job 25.5, CON-A3-F4-P2, piece A153): what the
//! page's flip arrows, and Space with a wall selected, do. Its `wall.flipped` turns over, so its
//! exterior goes to the other side of its location line; its ends and its location line stay as
//! they are. What it hosts on a face keeps that face, so it goes to the other side with it: each is
//! written again, unchanged, so the server seats it on the face where it now is (a placement is
//! worked out only for what a command writes). What is written is a [`Plan`]: the wall and what it
//! hosts on its faces, in the order of their IDs, and the wall as a host whose hosted elements must
//! still fit it (the server's command asks the builder's rules).
//!
//! Refused in words: anything that is not a layered wall.

use crate::error::ModifyError;
use crate::kinds::Sense;
use crate::select::Plan;
use construct_model::element::Element;
use construct_params::Value;
use construct_regen::hosting::{self, Hosting};
use construct_regen::wall_plan;
use kit_core::Id;
use std::collections::{BTreeMap, BTreeSet};

/// `wall` flipped about its location line (this module's header), its side read by `sense`.
///
/// # Errors
///
/// [`ModifyError::Missing`] for a wall not in the document; [`ModifyError::Refused`] for a record
/// that is not a layered wall, or whose side cannot be read.
pub fn flipped(
    document: &BTreeMap<Id, Element>,
    wall: &Id,
    sense: &dyn Sense,
) -> Result<Plan, ModifyError> {
    let record = document
        .get(wall)
        .ok_or_else(|| ModifyError::Missing(wall.clone()))?;
    let refused = |why: String| ModifyError::Refused {
        element: record.name.clone(),
        why,
    };
    if !wall_plan::is_layered(&record.recipe) {
        return Err(refused(
            "it is not a layered wall, which is what flip arrows flip".to_owned(),
        ));
    }
    let was = sense.flipped(record).map_err(refused)?;
    let mut out = record.clone();
    out.props.insert(
        construct_walls::FLIPPED.to_owned(),
        Value::YesNo(!was).stored(),
    );
    let mut changed = BTreeMap::from([(wall.clone(), out)]);
    for (id, on) in document {
        if let Ok(Some(Hosting::OnFace { host, .. })) = hosting::read(on)
            && host == *wall
        {
            changed.insert(id.clone(), on.clone());
        }
    }
    Ok(Plan {
        changed: changed.into_values().collect(),
        made: Vec::new(),
        hosts: BTreeSet::from([wall.clone()]),
    })
}
