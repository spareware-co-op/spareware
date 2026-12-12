//! Floors whose solids share some volume (piece A249; construct-standard 04, K, read from the
//! other program's 2027 on 12 Dec 2026 through its own interface for code): it warns
//! "Highlighted floors overlap." for each such pair, both floors named, whatever their levels.
//! Two floors over one area with their heights apart, or sharing only an edge or a face, are not
//! warned of; 1 mm of shared thickness is.
//!
//! A floor's solid is its area in plan (its filled recipe's loops, construct-regen's
//! [`FloorPlan`]) between its lowest and its highest points, so two floors overlap when their
//! areas do (construct-slabs' [`areas_overlap`], exact on the grid) and their heights do (each
//! the lower's top above the other's underside). For a flat floor those heights are its solid's
//! own: its top at its tied height ([`placed`]), its layers' total below. A sloped or
//! shape-edited floor's are the whole range of its top and the deepest of its underside, so two
//! of those close above one another can be warned of where their solids only nearly meet
//! (construct-standard 04 lists it as not yet as the other program's). A floor that does not
//! build is not there.

use construct_regen::floor_plan::FloorPlan;
use construct_regen::levels::{placed, recipe_at};
use construct_regen::parameters::At;
use construct_regen::rooms::of_kind;
use construct_slabs::{FLOOR_KIND, Point, areas_overlap};
use construct_warnings::{FLOOR_OVERLAP, Warning};
use kit_core::Id;
use kit_store::{Reader, StoreError};

/// The other program's words for the warning.
pub const WORDS: &str = "Highlighted floors overlap.";

/// One floor as the test reads it: its area, and its lowest and highest heights in grid steps.
struct Solid {
    id: Id,
    area: Vec<Vec<Point>>,
    low: i128,
    high: i128,
}

/// The lowest and highest heights of a floor whose top face stands at `top`, in grid steps.
fn heights(plan: &FloorPlan, top: i64) -> (i128, i128) {
    let top = i128::from(top);
    let total: i128 = plan
        .layers
        .iter()
        .map(|layer| i128::from(layer.thickness))
        .sum();
    let flat = (top.saturating_sub(total), top);
    if !plan.faces.is_empty() {
        // Shape-edited: each corner of the top, and the deepest face that follows it under there;
        // with a variable layer the underside stays where the plain floor's is.
        let mut range = plan.variable.map_or((i128::MAX, i128::MIN), |_| flat);
        for (face, depths) in plan.faces.iter().zip(&plan.face_depths) {
            for (corner, depth) in face.iter().zip(depths) {
                let z = top.saturating_add(i128::from(corner[2]));
                let under = depth.last().map_or(z, |d| z.saturating_sub(i128::from(*d)));
                range = (range.0.min(under), range.1.max(z));
            }
        }
        return if range.0 <= range.1 { range } else { flat };
    }
    if !plan.tops.is_empty() {
        // Sloped: the top's corners, and the underside the bottom face's plumb depth below them.
        let corners = plan
            .tops
            .iter()
            .flatten()
            .map(|z| top.saturating_add(i128::from(*z)));
        let (lowest, highest) =
            corners.fold((i128::MAX, i128::MIN), |(lo, hi), z| (lo.min(z), hi.max(z)));
        let bottom = plan.depths.last().map_or(total, |d| i128::from(*d));
        return if lowest <= highest {
            (lowest.saturating_sub(bottom), highest)
        } else {
            flat
        };
    }
    flat
}

/// Every pair of floors whose solids share some volume, as the warnings list reads them
/// ([`FLOOR_OVERLAP`]): its elements the two floors, by ID, the lower ID first.
///
/// # Errors
/// A store error.
pub async fn overlap_warnings<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Vec<Warning>, StoreError> {
    let at = At::Now;
    let mut solids = Vec::new();
    let mut floors = of_kind(reader, project, document, FLOOR_KIND, at).await?;
    floors.sort_by(|a, b| a.id.cmp(&b.id));
    for floor in floors {
        let Ok(recipe) = recipe_at(reader, project, document, &floor, at).await? else {
            continue;
        };
        let Ok(plan) = FloorPlan::of(&recipe) else {
            continue;
        };
        let Some(top) = placed(reader, project, document, &floor, at)
            .await?
            .ok()
            .and_then(|placed| placed.elevation)
        else {
            continue;
        };
        let area = plan
            .loops
            .iter()
            .map(|ring| {
                ring.iter()
                    .map(|corner| Point {
                        x: corner.at[0],
                        y: corner.at[1],
                    })
                    .collect()
            })
            .collect();
        let (low, high) = heights(&plan, top.steps());
        solids.push(Solid {
            id: floor.id.clone(),
            area,
            low,
            high,
        });
    }
    let mut found = Vec::new();
    for (at, one) in solids.iter().enumerate() {
        for other in solids.iter().skip(at.saturating_add(1)) {
            if one.low < other.high && other.low < one.high && areas_overlap(&one.area, &other.area)
            {
                found.push(Warning {
                    kind: FLOOR_OVERLAP.kind,
                    severity: FLOOR_OVERLAP.severity,
                    elements: vec![one.id.clone(), other.id.clone()],
                    words: WORDS.to_owned(),
                });
            }
        }
    }
    Ok(found)
}
