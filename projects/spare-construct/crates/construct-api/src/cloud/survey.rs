//! A survey file or drawing read for the page (plan job 14.16, piece A134, CON-A17-F1-P4): what it
//! holds, and the points of the groups a person keeps, put on the plan through the document's
//! survey point, for the page to make a site of with `site.create` and `site.points`.
//!
//! What it promises: [`read`] works out the file's kind from its bytes (a DXF or DWG drawing, a
//! `LandXML` file, else columns of delimited text) and reads it with construct-survey as the
//! person's [`Choices`] say; it writes nothing, so the page can ask again with other choices, and
//! the same file and choices give the same answer. Columns are read once the east, north and
//! elevation columns are picked; until then the answer is the first rows to pick them from. Kept
//! groups are counted before they are placed, and more than [`MOST_PLACED`] points, or breakline
//! corners, are refused. The kept groups' breaklines are placed with their points (construct-
//! survey's `place_ground`): each segment between two of the placed points, those left out named
//! with why, for the page to send with `site.breaklines` once the site is made.
//! With a longest side kept chosen, the answer also holds the edge the site's ground would have,
//! its breaklines followed (construct-site's `kept_edge`, note CON-A17-F1-P4), for the page to
//! draw while the person
//! tightens or loosens it, up to [`MOST_EDGE_SHOWN`] sides, else only how many.
//! The placed points are counted in the cells of the site to be made (the cell size chosen,
//! construct-site's default when none is): a cell that would hold more than construct-site's
//! [`MOST_IN_CELL`] is said in words ([`Reading::dense`]) before anything is sent, so a site is
//! never left half made by a part refused for a full cell.
//! Every refusal is construct-survey's words, or names the choice to change. [`survey_point`]
//! reads the document's survey point as the spot commands do; until one is set, the points are
//! placed through the model's origin, north and east zero, and the answer says none is set.
//!
//! Depends on construct-survey (every file read), construct-dimensions (the survey point),
//! construct-site (the kept edge), construct-levels (the typed length) and construct-regen's
//! record read. The server's route is `server/src/survey.rs`. Not interim.

use construct_dimensions::{SURVEY_KIND, SurveyPoint, survey_id};
use construct_levels::parse_length;
use construct_params::Units;
use construct_regen::parameters as records;
use construct_site::{
    Cell, DEFAULT_CELL, LEAST_CELL, MOST_CELL, MOST_IN_CELL, Point, SiteError, place,
};
use construct_survey::columns::{self, Columns, Delimiter, Peek};
use construct_survey::{
    Ground, Group, LandPoint, LineSkipped, Skipped, Survey, SurveyError, Unit, drawing, landxml,
    place_ground, text,
};
use kit_core::Id;
use kit_store::{Reader, StoreError};
use serde::{Deserialize, Serialize};

/// The most points one read places: twenty `site.points` entries of 50,000; and the most
/// breakline corners.
pub const MOST_PLACED: usize = 1_000_000;

/// How many skipped lines, or breaklines, an answer lists; it counts them all.
pub const FIRST_SKIPPED: usize = 100;

/// The most sides of the kept edge an answer holds; past it, it says only how many.
pub const MOST_EDGE_SHOWN: usize = 100_000;

/// Grid steps in a metre.
const STEPS_PER_METRE: i64 = 6_400_000;

/// The unit levels written as text in a drawing are read in when the person names none.
const LEVELS_UNIT: Unit = Unit::Metre;

/// The choices a person makes for a file, each as the page sends it, each left out until chosen.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Choices {
    /// What separates a text file's columns: `comma`, `tab`, `semicolon` or `spaces`; left out,
    /// the one found.
    pub delimiter: Option<String>,
    /// The east column, from 1.
    pub east: Option<String>,
    /// The north column, from 1.
    pub north: Option<String>,
    /// The elevation column, from 1.
    pub elevation: Option<String>,
    /// The column of codes, from 1, if one is picked.
    pub code: Option<String>,
    /// The unit of the lengths ([`Unit::name`]): needed for columns; for a drawing, in place of
    /// the unit it says. A `LandXML` file says its own.
    pub unit: Option<String>,
    /// The unit a drawing's levels written as text are in; left out, metres.
    pub levels: Option<String>,
    /// The groups kept, by their place in [`Reading::groups`] from 0, separated by commas.
    pub keep: Option<String>,
    /// The longest side a triangle of the ground may have, as typed; left out, every side kept.
    pub longest: Option<String>,
    /// The size of the cells the site will be kept in, as typed; left out, construct-site's
    /// default.
    pub cell: Option<String>,
}

/// What a file holds, and the kept groups' points on the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reading {
    /// `drawing`, `landxml` or `columns`.
    pub kind: &'static str,
    /// For columns, how they are separated and the first rows.
    pub peek: Option<PeekView>,
    /// For a drawing, the unit it says it is drawn in, if one of [`Unit`]'s.
    pub drawn_in: Option<&'static str>,
    /// What a skipped line's number counts: `line` or `entity`; `None` until the file is read.
    pub numbering: Option<&'static str>,
    /// Its groups, by name; none until columns are picked.
    pub groups: Vec<GroupView>,
    /// How many lines or entities were skipped.
    pub skipped: usize,
    /// The first [`FIRST_SKIPPED`] of them.
    pub first_skipped: Vec<SkippedView>,
    /// The middle of the kept groups' points, in whole metres of the survey's own coordinates, for
    /// the page to offer as the survey point.
    pub middle: Option<Middle>,
    /// The kept groups' points on the plan.
    pub placed: Option<PlacedView>,
    /// Why no kept point could be placed, in words, when none could.
    pub unplaced: Option<String>,
    /// Whether the document's survey point is set; else the points are placed through the model's
    /// origin, north and east zero.
    pub survey_set: bool,
    /// With a longest side kept chosen, the edge of the ground the placed points would make.
    pub edge: Option<EdgeView>,
    /// When a cell of the site to be made would hold more points than a cell keeps, which, in
    /// words: the site cannot be made with that cell size.
    pub dense: Option<String>,
}

/// The edge of the ground the placed points would make with the longest side kept chosen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EdgeView {
    /// How many sides it has.
    pub count: usize,
    /// Each side `[[x, y], [x, y]]` in grid steps on the plan, the ground on its left, in order;
    /// none when there are more than [`MOST_EDGE_SHOWN`].
    pub sides: Vec<[[i64; 2]; 2]>,
}

/// A text file's separator and first rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PeekView {
    /// `comma`, `tab`, `semicolon` or `spaces`.
    pub delimiter: &'static str,
    /// The first rows, each its values.
    pub rows: Vec<Vec<String>>,
}

/// A group as the page lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GroupView {
    /// Its name.
    pub name: String,
    /// How many points it has.
    pub points: usize,
    /// How many breaklines.
    pub lines: usize,
}

/// A line or entity not read, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SkippedView {
    /// Its number, from 1.
    pub line: usize,
    /// Why, in words.
    pub why: String,
}

/// A point of the survey's own coordinates, in whole metres.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Middle {
    /// North.
    pub north: i64,
    /// East.
    pub east: i64,
}

/// The kept points on the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PlacedView {
    /// Each point as `[x, y, elevation]` in grid steps, in the plan's order a site holds them.
    pub points: Vec<[i64; 3]>,
    /// How many kept lines or entities were left out.
    pub skipped: usize,
    /// The first [`FIRST_SKIPPED`] of them.
    pub first_skipped: Vec<SkippedView>,
    /// The kept breaklines' segments, each `[[x, y], [x, y]]` in grid steps on the plan, from one
    /// of the points to another, the lesser end (by `x`, then `y`) first, in that order.
    pub breaks: Vec<[[i64; 2]; 2]>,
    /// How many times a kept breakline was left out, in part or whole.
    pub lines_skipped: usize,
    /// The first [`FIRST_SKIPPED`] of them.
    pub first_lines_skipped: Vec<LineSkippedView>,
}

/// A breakline left out, in part or whole, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LineSkippedView {
    /// The name of its group.
    pub group: String,
    /// Which of its group's breaklines, from 1.
    pub breakline: usize,
    /// Why, in words.
    pub why: String,
}

/// The document's survey point; `None` until a person sets one.
///
/// # Errors
/// A [`StoreError`] when the store fails; the inner error is a survey point record that does not
/// read, in words.
pub async fn survey_point<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Result<Option<SurveyPoint>, String>, StoreError> {
    let id = match survey_id() {
        Ok(id) => id,
        Err(e) => return Ok(Err(e.to_string())),
    };
    Ok(
        match records::read_element(reader, project, document, &id).await? {
            Some((_, record)) if record.kind == SURVEY_KIND => SurveyPoint::from_record(&record)
                .map(Some)
                .map_err(|e| e.to_string()),
            _ => Ok(None),
        },
    )
}

/// What the file `bytes` holds as `choices` read it, the kept groups put on the plan through
/// `survey_point` (the model's origin, north and east zero, when none is set).
///
/// # Errors
/// The words of a file that cannot be read, or of a choice that cannot be followed.
pub fn read(
    bytes: &[u8],
    choices: &Choices,
    survey_point: Option<&SurveyPoint>,
) -> Result<Reading, String> {
    let levels = unit_named(choices.levels.as_deref(), "levels")?.unwrap_or(LEVELS_UNIT);
    let unit = unit_named(choices.unit.as_deref(), "lengths")?;
    let (kind, peek, drawn_in, survey) = match drawing::open(bytes) {
        Ok(document) => {
            let drawn_in = drawing::unit_of(&document).map(Unit::name);
            let survey = drawing::read(&document, unit, levels).map_err(|e| said(&e))?;
            ("drawing", None, drawn_in, Some(survey))
        }
        Err(SurveyError::NotDrawing) if is_xml(bytes)? => (
            "landxml",
            None,
            None,
            Some(landxml::read(bytes).map_err(|e| said(&e))?),
        ),
        Err(SurveyError::NotDrawing) => {
            let peek = columns::peek(bytes).map_err(|e| said(&e))?;
            let survey = columns_read(bytes, choices, unit, &peek)?;
            ("columns", Some(peek), None, survey)
        }
        Err(other) => return Err(said(&other)),
    };
    let peek = peek.map(|Peek { delimiter, rows }| PeekView {
        delimiter: delimiter.name(),
        rows,
    });
    let mut reading = Reading {
        kind,
        peek,
        drawn_in,
        numbering: None,
        groups: Vec::new(),
        skipped: 0,
        first_skipped: Vec::new(),
        middle: None,
        placed: None,
        unplaced: None,
        survey_set: survey_point.is_some(),
        edge: None,
        dense: None,
    };
    let Some(survey) = survey else {
        return Ok(reading);
    };
    reading.numbering = Some(survey.numbering().word());
    reading.groups = survey.groups().iter().map(group_view).collect();
    reading.skipped = survey.skipped().len();
    reading.first_skipped = first(survey.skipped());
    let Some(keep) = choices.keep.as_deref() else {
        return Ok(reading);
    };
    let kept = kept_groups(&survey, keep)?;
    let count = kept.iter().map(|group| group.points.len()).sum::<usize>();
    if count > MOST_PLACED {
        return Err(format!(
            "{count} points are kept, and one read places at most {MOST_PLACED}: keep fewer groups."
        ));
    }
    let corners = kept
        .iter()
        .flat_map(|group| group.lines.iter().map(Vec::len))
        .sum::<usize>();
    if corners > MOST_PLACED {
        return Err(format!(
            "{corners} breakline corners are kept, and one read places at most {MOST_PLACED}: \
             keep fewer groups."
        ));
    }
    reading.middle = middle_of(
        kept.iter()
            .flat_map(|group| group.points.iter().map(|p| p.at)),
    );
    let names: Vec<&str> = kept.iter().map(|group| group.name.as_str()).collect();
    let origin = SurveyPoint::origin();
    match place_ground(&survey, &names, survey_point.unwrap_or(&origin)) {
        Ok(ground) => {
            reading.edge = edge_view(&ground, choices.longest.as_deref())?;
            reading.dense = dense(&ground, choices.cell.as_deref())?;
            reading.placed = Some(placed_view(&ground));
        }
        Err(SurveyError::NoPoints) => {
            reading.unplaced = Some(
                "No kept point lands within the model's reach from the survey point: put the \
                 survey point near the survey's middle."
                    .to_owned(),
            );
        }
        Err(other) => return Err(said(&other)),
    }
    Ok(reading)
}

/// The edge `ground` would have with the longest side typed (`longest`), none when none is typed;
/// its sides only while there are few enough to show.
fn edge_view(ground: &Ground, longest: Option<&str>) -> Result<Option<EdgeView>, String> {
    let Some(text) = longest else {
        return Ok(None);
    };
    let longest =
        parse_length(text, &Units::metric()).map_err(|e| format!("Its longest side kept: {e}."))?;
    let sides = construct_site::kept_edge(&ground.points, &ground.breaks, longest)
        .map_err(|e| e.to_string())?;
    let count = sides.len();
    Ok(Some(EdgeView {
        count,
        sides: if count > MOST_EDGE_SHOWN {
            Vec::new()
        } else {
            sides
        },
    }))
}

/// The fullest cell of the site `ground`'s points would make with cells `cell` across (typed;
/// construct-site's default when none is), in words, when it would hold more than a cell keeps;
/// `None` when every cell keeps its points.
///
/// # Errors
/// The words of a cell size that does not read, or is outside construct-site's sizes.
fn dense(ground: &Ground, cell: Option<&str>) -> Result<Option<String>, String> {
    let size = match cell {
        None => DEFAULT_CELL,
        Some(text) => {
            parse_length(text, &Units::metric()).map_err(|e| format!("The cell size: {e}."))?
        }
    };
    if size < LEAST_CELL || size > MOST_CELL {
        return Err(format!(
            "A site's cells are from {LEAST_CELL} to {MOST_CELL} across: choose a cell size between."
        ));
    }
    let mut counts: std::collections::BTreeMap<Cell, usize> = std::collections::BTreeMap::new();
    for p in ground.points.points() {
        let n = counts.entry(Cell::of(p.at, size.steps())).or_insert(0);
        *n = n.saturating_add(1);
    }
    let Some((fullest, count)) = counts
        .into_iter()
        .max_by_key(|&(cell, n)| (n, std::cmp::Reverse(cell)))
    else {
        return Ok(None);
    };
    if count <= MOST_IN_CELL {
        return Ok(None);
    }
    let corner = fullest
        .square(size.steps())
        .map_or_else(String::new, |[x, y, _, _]| place(Point { x, y }));
    let words = SiteError::CellFull { at: corner }.to_string();
    let mut chars = words.chars();
    let first = chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_default();
    Ok(Some(format!(
        "{first}{} ({count} would be in it).",
        chars.as_str()
    )))
}

/// The kept groups' points and breaklines as `ground` places them, and the first of those left
/// out.
fn placed_view(ground: &Ground) -> PlacedView {
    PlacedView {
        points: ground
            .points
            .points()
            .iter()
            .map(|p| [p.at.x, p.at.y, p.elevation.steps()])
            .collect(),
        skipped: ground.skipped.len(),
        first_skipped: first(&ground.skipped),
        breaks: ground
            .breaks
            .segments()
            .iter()
            .map(|[p, q]| [[p[0], p[1]], [q[0], q[1]]])
            .collect(),
        lines_skipped: ground.lines_skipped.len(),
        first_lines_skipped: ground
            .lines_skipped
            .iter()
            .take(FIRST_SKIPPED)
            .map(line_skipped_view)
            .collect(),
    }
}

/// construct-survey's words for `error`, as a sentence.
fn said(error: &SurveyError) -> String {
    let words = error.to_string();
    let mut letters = words.chars();
    letters.next().map_or(words.clone(), |first| {
        format!("{}{}.", first.to_uppercase(), letters.as_str())
    })
}

/// The unit `name` names, for `what`; `None` when no name is sent.
fn unit_named(name: Option<&str>, what: &str) -> Result<Option<Unit>, String> {
    name.map(|name| {
        Unit::of_name(name).ok_or_else(|| {
            format!(
                "There is no unit {name} for the {what}: name mm, cm, m, km, in, ft, usft or mi."
            )
        })
    })
    .transpose()
}

/// Whether the text `bytes` starts as XML does, with `<` after any blank space.
fn is_xml(bytes: &[u8]) -> Result<bool, String> {
    let text = text::utf8(bytes).map_err(|e| said(&e))?;
    Ok(text
        .iter()
        .find(|byte| !byte.is_ascii_whitespace())
        .is_some_and(|byte| *byte == b'<'))
}

/// The columns' survey once east, north and elevation are picked; `None` before.
fn columns_read(
    bytes: &[u8],
    choices: &Choices,
    unit: Option<Unit>,
    peek: &Peek,
) -> Result<Option<Survey>, String> {
    let picked = [&choices.east, &choices.north, &choices.elevation];
    if picked.iter().all(|column| column.is_none()) {
        return Ok(None);
    }
    let east = column(choices.east.as_deref(), "east")?;
    let north = column(choices.north.as_deref(), "north")?;
    let elevation = column(choices.elevation.as_deref(), "elevation")?;
    let code = choices
        .code
        .as_deref()
        .map(|text| column(Some(text), "code"))
        .transpose()?;
    let unit = unit.ok_or_else(|| {
        "Name the unit the file's lengths are in: mm, cm, m, km, in, ft, usft or mi.".to_owned()
    })?;
    let delimiter = match choices.delimiter.as_deref() {
        Some(name) => Delimiter::of_name(name).ok_or_else(|| {
            format!("There is no separator {name}: name comma, tab, semicolon or spaces.")
        })?,
        None => peek.delimiter,
    };
    let picked = Columns {
        east,
        north,
        elevation,
        code,
        unit,
    };
    columns::read(bytes, delimiter, &picked)
        .map(Some)
        .map_err(|e| said(&e))
}

/// The column `text` names, from 1, counted from 0.
fn column(text: Option<&str>, what: &str) -> Result<usize, String> {
    let text = text.ok_or_else(|| format!("Pick the {what} column."))?;
    text.trim()
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_sub(1))
        .ok_or_else(|| format!("The {what} column is a number from 1, not {text}."))
}

/// The groups of `survey` that `keep` names by their place, in its order.
fn kept_groups<'a>(survey: &'a Survey, keep: &str) -> Result<Vec<&'a Group>, String> {
    if keep.trim().is_empty() {
        return Err("Keep at least one group.".to_owned());
    }
    let groups = survey.groups();
    let mut kept = Vec::new();
    for text in keep.split(',') {
        let group = text
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|n| groups.get(n))
            .ok_or_else(|| {
                format!(
                    "There is no group {}: the file has groups 0 to {}.",
                    text.trim(),
                    groups.len().saturating_sub(1)
                )
            })?;
        if !kept
            .iter()
            .any(|known: &&Group| std::ptr::eq(*known, group))
        {
            kept.push(group);
        }
    }
    Ok(kept)
}

fn group_view(group: &Group) -> GroupView {
    GroupView {
        name: group.name.clone(),
        points: group.points.len(),
        lines: group.lines.len(),
    }
}

fn line_skipped_view(skip: &LineSkipped) -> LineSkippedView {
    LineSkippedView {
        group: skip.group.clone(),
        breakline: skip.breakline,
        why: skip.why.clone(),
    }
}

fn first(skipped: &[Skipped]) -> Vec<SkippedView> {
    skipped
        .iter()
        .take(FIRST_SKIPPED)
        .map(|skip| SkippedView {
            line: skip.line,
            why: skip.why.clone(),
        })
        .collect()
}

/// The middle of `points`' east and north, each the halfway point of the least and the most,
/// rounded to the nearest whole metre (a half up).
fn middle_of(points: impl Iterator<Item = LandPoint>) -> Option<Middle> {
    let mut range: Option<[i64; 4]> = None;
    for p in points {
        let (north, east) = (p.north.steps(), p.east.steps());
        range = Some(match range {
            None => [north, north, east, east],
            Some([n0, n1, e0, e1]) => [n0.min(north), n1.max(north), e0.min(east), e1.max(east)],
        });
    }
    let [n0, n1, e0, e1] = range?;
    Some(Middle {
        north: metres(halfway(n0, n1)?)?,
        east: metres(halfway(e0, e1)?)?,
    })
}

/// Halfway from `low` to `high`, toward `low`.
fn halfway(low: i64, high: i64) -> Option<i64> {
    low.checked_add(high.checked_sub(low)?.checked_div(2)?)
}

/// `steps` to the nearest whole metre, a half up.
fn metres(steps: i64) -> Option<i64> {
    steps
        .checked_add(STEPS_PER_METRE.checked_div(2)?)?
        .checked_div_euclid(STEPS_PER_METRE)
}
