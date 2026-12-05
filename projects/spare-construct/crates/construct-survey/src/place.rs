//! The groups a person keeps, put on the plan through the document's survey point.
//!
//! What it promises: every point of the kept groups, in the file's order, goes to the plan point
//! whose coordinates are its north and east ([`construct_dimensions::SurveyPoint::place_of`], the
//! nearest grid step), at its elevation. A point that lands beyond the model's reach, or whose
//! elevation is beyond a site's, is skipped with the site's words; a point at a place an earlier
//! line's point already stands is skipped, naming that line. What is left are a site's points,
//! checked as [`construct_site::Points::new`] checks them.
//!
//! Depends on construct-dimensions (the survey point) and construct-site (a site's points).
//! Nothing here is interim.

use crate::error::SurveyError;
use crate::survey::{Skipped, Survey};
use construct_dimensions::SurveyPoint;
use construct_site::{Point, Points, SitePoint};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

/// The points of the kept groups on the plan, and the lines left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// The points, as a site holds them.
    pub points: Points,
    /// The lines whose points were left out, and why, in the file's order.
    pub skipped: Vec<Skipped>,
}

/// The points of the groups of `survey` named in `keep`, put on the plan through `survey_point`.
///
/// # Errors
/// [`SurveyError::NoGroup`] for a name the survey has no group of, [`SurveyError::NoPoints`] when
/// no point is left, and [`SurveyError::Site`] should the points left not be a site's (they are
/// checked one by one first, so this is for a rule of construct-site's added later).
pub fn place(
    survey: &Survey,
    keep: &[&str],
    survey_point: &SurveyPoint,
) -> Result<Placed, SurveyError> {
    let mut shots = Vec::new();
    for name in keep {
        let group = survey.group(name).ok_or_else(|| SurveyError::NoGroup {
            name: (*name).to_owned(),
        })?;
        shots.extend(group.points.iter().copied());
    }
    shots.sort_by_key(|shot| shot.line);
    let mut taken: BTreeMap<(i64, i64), usize> = BTreeMap::new();
    let mut points = Vec::with_capacity(shots.len());
    let mut skipped = Vec::new();
    for shot in shots {
        let line = shot.line;
        let Ok((at, _)) = survey_point.place_of(shot.at.north, shot.at.east) else {
            skipped.push(Skipped {
                line,
                why: "its point is beyond the model's reach from the survey point".to_owned(),
            });
            continue;
        };
        let point = SitePoint {
            at: Point {
                x: at.x.steps(),
                y: at.y.steps(),
            },
            elevation: shot.at.elevation,
        };
        if let Err(why) = Points::new(vec![point]) {
            skipped.push(Skipped {
                line,
                why: why.to_string(),
            });
            continue;
        }
        match taken.entry((point.at.x, point.at.y)) {
            Entry::Occupied(first) => skipped.push(Skipped {
                line,
                why: format!(
                    "its point stands where the point of line {} does",
                    first.get()
                ),
            }),
            Entry::Vacant(slot) => {
                slot.insert(line);
                points.push(point);
            }
        }
    }
    if points.is_empty() {
        return Err(SurveyError::NoPoints);
    }
    let points = Points::new(points).map_err(|why| SurveyError::Site {
        why: why.to_string(),
    })?;
    Ok(Placed { points, skipped })
}
