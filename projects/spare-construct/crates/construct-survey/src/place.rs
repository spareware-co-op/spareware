//! The groups a person keeps, put on the plan through the document's survey point.
//!
//! What it promises: every point of the kept groups, in the file's order, goes to the plan point
//! whose coordinates are its north and east ([`construct_dimensions::SurveyPoint::place_of`], the
//! nearest grid step), at its elevation. A point that lands beyond the model's reach, or whose
//! elevation is beyond a site's, is skipped with the site's words; a point at a place an earlier
//! line's point already stands, at another elevation, is skipped, naming that line (or entity, in a
//! drawing); at the same elevation it is the same point (two lines of a drawing meeting, two groups
//! sharing a point), passed over without a word. What is left are a site's points, checked as
//! [`construct_site::Points::new`] checks them.
//!
//! [`place_ground`] puts the kept groups' breaklines on the plan too (note CON-A17-F1-P4): each
//! corner as a point is, a corner where no point stands becoming one; each segment from one
//! corner to the next kept as construct-site keeps a breakline's, between two of the points. A
//! corner beyond the model's reach or a site's elevations, or where a point stands at another
//! elevation, is named and its segments left out; a segment that meets one kept before it other
//! than at an end they share, or passes over a point that is not one of its ends, is left out with
//! construct-site's words; the same segment twice, or two corners in a row at one place, is passed
//! over without a word. Breaklines are taken in the kept groups' order, each group's in the file's.
//!
//! Depends on construct-dimensions (the survey point) and construct-site (a site's points and
//! breaklines, and their checks). Nothing here is interim.

use crate::error::SurveyError;
use crate::survey::{Group, LandPoint, Numbering, Skipped, Survey};
use construct_dimensions::SurveyPoint;
use construct_params::Length;
use construct_site::{
    Breaks, Checker, DEFAULT_CELL, Point, Points, Segment, SitePoint, place as at_words, segment,
};
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

/// The points of the kept groups on the plan, and the lines left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// The points, as a site holds them.
    pub points: Points,
    /// The lines whose points were left out, and why, in the file's order.
    pub skipped: Vec<Skipped>,
}

/// The kept groups' points and breaklines on the plan, as a site's ground holds them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ground {
    /// The points, the breaklines' corners among them.
    pub points: Points,
    /// The breaklines' segments, each from one of the points to another.
    pub breaks: Breaks,
    /// The lines whose points were left out, and why, in the file's order.
    pub skipped: Vec<Skipped>,
    /// The breaklines left out in part or whole, and why, in the order they were taken.
    pub lines_skipped: Vec<LineSkipped>,
}

/// A breakline left out in part or whole, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineSkipped {
    /// The name of its group.
    pub group: String,
    /// Which of its group's breaklines, from 1, in the file's order.
    pub breakline: usize,
    /// Why, in words.
    pub why: String,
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
    let groups = kept(survey, keep)?;
    let (points, skipped) = points_of(&groups, survey.numbering(), survey_point);
    if points.is_empty() {
        return Err(SurveyError::NoPoints);
    }
    let points = Points::new(points).map_err(|why| SurveyError::Site {
        why: why.to_string(),
    })?;
    Ok(Placed { points, skipped })
}

/// The points and breaklines of the groups of `survey` named in `keep`, put on the plan through
/// `survey_point`: the points as [`place`] puts them, the breaklines as this module says.
///
/// # Errors
/// As [`place`]'s, [`SurveyError::NoPoints`] when neither a point nor a corner is left.
pub fn place_ground(
    survey: &Survey,
    keep: &[&str],
    survey_point: &SurveyPoint,
) -> Result<Ground, SurveyError> {
    let groups = kept(survey, keep)?;
    let (mut points, skipped) = points_of(&groups, survey.numbering(), survey_point);
    let mut taken: BTreeMap<(i64, i64), Length> = points
        .iter()
        .map(|p| ((p.at.x, p.at.y), p.elevation))
        .collect();
    let mut lines_skipped = Vec::new();
    let mut segments = Vec::new();
    for (g, group) in groups.iter().enumerate() {
        for (n, corners) in group.lines.iter().enumerate() {
            let breakline = n.saturating_add(1);
            let mut ends = Vec::with_capacity(corners.len());
            for (k, corner) in corners.iter().enumerate() {
                let end = match corner_of(*corner, k.saturating_add(1), survey_point) {
                    Err(why) => {
                        lines_skipped.push((g, breakline, why));
                        None
                    }
                    Ok(point) => match taken.entry((point.at.x, point.at.y)) {
                        Entry::Occupied(stands) if *stands.get() != point.elevation => {
                            lines_skipped.push((
                                g,
                                breakline,
                                format!(
                                    "its corner {} stands where a point does, at another elevation",
                                    at_words(point.at)
                                ),
                            ));
                            None
                        }
                        Entry::Occupied(_) => Some(point.corner()),
                        Entry::Vacant(slot) => {
                            slot.insert(point.elevation);
                            points.push(point);
                            Some(point.corner())
                        }
                    },
                };
                ends.push(end);
            }
            for pair in ends.windows(2) {
                if let [Some(p), Some(q)] = pair
                    && (p[0], p[1]) != (q[0], q[1])
                {
                    segments.push((g, breakline, segment(*p, *q)));
                }
            }
        }
    }
    if points.is_empty() {
        return Err(SurveyError::NoPoints);
    }
    let points = Points::new(points).map_err(|why| SurveyError::Site {
        why: why.to_string(),
    })?;
    let corners: Vec<[i64; 3]> = points.points().iter().map(SitePoint::corner).collect();
    let mut checker = Checker::new(&[], &corners, DEFAULT_CELL.steps());
    let mut seen: BTreeSet<Segment> = BTreeSet::new();
    let mut kept_segments = Vec::new();
    for (g, breakline, s) in segments {
        if !seen.insert(s) {
            continue;
        }
        match checker.add(s) {
            Ok(()) => kept_segments.push(s),
            Err(why) => lines_skipped.push((g, breakline, why.to_string())),
        }
    }
    let breaks = Breaks::new(kept_segments).map_err(|why| SurveyError::Site {
        why: why.to_string(),
    })?;
    lines_skipped.sort_by_key(|(g, breakline, _)| (*g, *breakline));
    let lines_skipped = lines_skipped
        .into_iter()
        .filter_map(|(g, breakline, why)| {
            groups.get(g).map(|group| LineSkipped {
                group: group.name.clone(),
                breakline,
                why,
            })
        })
        .collect();
    Ok(Ground {
        points,
        breaks,
        skipped,
        lines_skipped,
    })
}

/// The groups of `survey` named in `keep`, in its order.
fn kept<'a>(survey: &'a Survey, keep: &[&str]) -> Result<Vec<&'a Group>, SurveyError> {
    keep.iter()
        .map(|name| {
            survey.group(name).ok_or_else(|| SurveyError::NoGroup {
                name: (*name).to_owned(),
            })
        })
        .collect()
}

/// The breakline corner `at`, the `k`th of its line, on the plan through `survey_point`, checked
/// as a site's point; else why not, in words.
fn corner_of(at: LandPoint, k: usize, survey_point: &SurveyPoint) -> Result<SitePoint, String> {
    let Ok((on_plan, _)) = survey_point.place_of(at.north, at.east) else {
        return Err(format!(
            "its corner {k} is beyond the model's reach from the survey point"
        ));
    };
    let point = SitePoint {
        at: Point {
            x: on_plan.x.steps(),
            y: on_plan.y.steps(),
        },
        elevation: at.elevation,
    };
    match Points::new(vec![point]) {
        Ok(_) => Ok(point),
        Err(why) => Err(format!("its corner {k}: {why}")),
    }
}

/// The points of `groups` on the plan through `survey_point`, in the file's order (lines numbered
/// by `numbering`), and the lines left out; see the module's words.
fn points_of(
    groups: &[&Group],
    numbering: Numbering,
    survey_point: &SurveyPoint,
) -> (Vec<SitePoint>, Vec<Skipped>) {
    let mut shots = Vec::new();
    for group in groups {
        shots.extend(group.points.iter().copied());
    }
    shots.sort_by_key(|shot| shot.line);
    let word = numbering.word();
    let mut taken: BTreeMap<(i64, i64), (usize, Length)> = BTreeMap::new();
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
            Entry::Occupied(first) => {
                let (first, elevation) = *first.get();
                if elevation != point.elevation {
                    let why = if first == line {
                        "another of its points stands at the same place, at another elevation"
                            .to_owned()
                    } else {
                        format!("its point stands where the point of {word} {first} does")
                    };
                    skipped.push(Skipped { line, why });
                }
            }
            Entry::Vacant(slot) => {
                slot.insert((line, point.elevation));
                points.push(point);
            }
        }
    }
    (points, skipped)
}
