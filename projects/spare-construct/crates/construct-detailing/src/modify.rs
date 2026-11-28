//! A detail item under the modify tools: moved, turned, mirrored, copied and arrayed with the
//! same exact motion every element takes (construct-modify's [`Motion`]), so a view's detail
//! moves with a person's selection and is one undo step with it.
//!
//! [`moved`] reads an item's record, moves each of its points once (the nearest grid step to where
//! the motion takes it, the modify tools' rule), and writes the record the item's own writer would
//! write: a line's ends or an arc's centre and ends, a region's corners, a placed component's
//! origin and turn, a repeating component's line and turn, a spot slope's point. An item stays in
//! its view, and a slope stays on the face it reads (the listing says so when the face is no longer
//! under it, as it says for any slope).
//!
//! Mirrored: a line, a region and a spot slope mirror exactly (an arc keeps running anticlockwise
//! from its start to its end, so a mirror swaps the two ends). A placed or repeating component is
//! not mirrored: its drawing would face the wrong way, and a mirrored component is not one of a
//! recipe's own (the crate's header says where it is kept for later). It is refused by name.
//!
//! The motions are construct-modify's and the writers are this crate's, so nothing is worked out
//! twice; each refusal is a whole sentence naming the item.

use crate::component::Library;
use crate::line::{Curve, DetailLine, LINE_KIND};
use crate::num::from_steps;
use crate::placed::{COMPONENT_KIND, DetailComponent, DetailRepeat, REPEAT_KIND};
use crate::region::{MASKING_KIND, REGION_KIND, Region};
use crate::slope::{SLOPE_KIND, SpotSlope};
use construct_grids::Point;
use construct_model::element::Element;
use construct_modify::Motion;

/// Whether `record` is an item [`moved`] moves: a line, a region (filled or masking), a placed or
/// repeating component or a spot slope (not a line style, which belongs to no view).
#[must_use]
pub fn is_item(record: &Element) -> bool {
    [
        LINE_KIND,
        REGION_KIND,
        MASKING_KIND,
        COMPONENT_KIND,
        REPEAT_KIND,
        SLOPE_KIND,
    ]
    .contains(&record.kind.as_str())
}

/// Where `motion` takes `p`, rounded once to the nearest grid step.
fn point(motion: &Motion, p: Point, name: &str) -> Result<Point, String> {
    motion
        .apply([p.x.steps(), p.y.steps()])
        .map(from_steps)
        .ok_or_else(|| format!("{name} would go past the model's limit."))
}

fn why(name: &str, error: impl std::fmt::Display) -> String {
    format!("{name}: {error}")
}

/// The record `record` becomes under `motion`.
///
/// # Errors
/// A whole sentence naming the item: a point past the model's limit, a record that does not read,
/// a placed or repeating component under a mirror, a component turned by a direction pair that
/// is no whole number of angle units, and what the item's own writer refuses of the result.
pub fn moved(record: &Element, motion: &Motion) -> Result<Element, String> {
    let name = record.name.as_str();
    let mine = |e: crate::error::DetailError| why(name, e);
    match record.kind.as_str() {
        LINE_KIND => {
            let line = DetailLine::from_record(record).map_err(mine)?;
            let at = |p: Point| point(motion, p, name);
            let curve = match *line.curve() {
                Curve::Straight { start, end } => {
                    let (start, end) = (at(start)?, at(end)?);
                    Curve::straight(start, end)
                }
                Curve::Arc { centre, start, end } => {
                    let (centre, start, end) = (at(centre)?, at(start)?, at(end)?);
                    // A mirror turns the arc over: anticlockwise from end to start is what it was.
                    if motion.is_mirror() {
                        Curve::arc(centre, end, start)
                    } else {
                        Curve::arc(centre, start, end)
                    }
                }
            }
            .map_err(mine)?;
            Ok(line.with_curve(curve).to_record(&record.document))
        }
        REGION_KIND | MASKING_KIND => {
            let region = Region::from_record(record).map_err(mine)?;
            let corners = region
                .outline()
                .iter()
                .map(|p| point(motion, *p, name))
                .collect::<Result<Vec<_>, _>>()?;
            let region = region.with_outline(corners).map_err(mine)?;
            Ok(region.to_record(&record.document))
        }
        COMPONENT_KIND | REPEAT_KIND => {
            if motion.is_mirror() {
                return Err(format!(
                    "{name} is a detail component: it is turned and moved, not mirrored, so it \
                     never faces the wrong way."
                ));
            }
            let library = Library::built_in().map_err(mine)?;
            let Some(angles) = motion.angles() else {
                return Err(format!(
                    "{name} cannot be turned by that: a detail component turns by a whole number \
                     of angle units, as an angle typed turns it."
                ));
            };
            if record.kind == COMPONENT_KIND {
                let component = DetailComponent::from_record(record, &library).map_err(mine)?;
                let (at, rotation) = (
                    point(motion, component.position(), name)?,
                    angles.angle(component.rotation()),
                );
                let component = component
                    .with_placement(&library, at, rotation)
                    .map_err(mine)?;
                Ok(component.to_record(&record.document))
            } else {
                let repeat = DetailRepeat::from_record(record, &library).map_err(mine)?;
                let (from, to) = repeat.line();
                let line = (point(motion, from, name)?, point(motion, to, name)?);
                let (spacing, rotation) = (repeat.spacing(), angles.angle(repeat.rotation()));
                let repeat = repeat
                    .with_line(&library, line)
                    .and_then(|r| r.with_spacing(&library, spacing, rotation))
                    .map_err(mine)?;
                Ok(repeat.to_record(&record.document))
            }
        }
        SLOPE_KIND => {
            let slope = SpotSlope::from_record(record).map_err(mine)?;
            let at = point(motion, slope.at(), name)?;
            let slope = slope.with_point(at).map_err(mine)?;
            Ok(slope.to_record(&record.document))
        }
        other => Err(format!("{name} is a {other}: it is not moved.")),
    }
}
