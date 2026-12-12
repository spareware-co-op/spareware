//! Delimited text: a line a point, its east, north and elevation in columns a person picks.
//!
//! What it promises: [`peek`] finds how the columns are separated (the first of a tab, a
//! semicolon, a comma and runs of spaces that gives three or more values on more than half of the first
//! [`SAMPLE`] lines with values, so a short line or two among them does not hide it; a semicolon
//! before a comma, so a file whose numbers have decimal commas is read by its semicolons) and gives the
//! first [`PEEK_ROWS`] rows to pick the columns from. [`read`] reads every
//! line with values: a first line whose picked columns are not lengths is the file's header and is
//! passed over; any other line that cannot be read is skipped, with why. A value is read exactly
//! ([`crate::number`]); quoting is the csv crate's. A column of codes, when picked, groups the
//! points by code, so a tree or a roof's points can be left out; without one every point is in
//! one group, [`ALL`]. A file written in UTF-16 is read as any other ([`crate::text`]).
//!
//! Depends on the csv crate and construct-params. Nothing here is interim.

use crate::error::SurveyError;
use crate::number::{Unit, read as length};
use crate::survey::{Group, LandPoint, Shot, Skipped, Survey, group_named};
use std::collections::BTreeMap;

/// How many lines with values [`peek`] looks at to find the separator.
pub const SAMPLE: usize = 20;

/// How many rows [`peek`] gives.
pub const PEEK_ROWS: usize = 10;

/// The group every point is in when no column of codes is picked.
pub const ALL: &str = "Points";

/// The group of a point whose code is blank.
pub const NO_CODE: &str = "No code";

/// What separates the columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delimiter {
    /// A comma.
    Comma,
    /// A tab.
    Tab,
    /// A semicolon.
    Semicolon,
    /// One or more spaces or tabs, with no quoting.
    Spaces,
}

impl Delimiter {
    /// Every separator, in the order [`peek`] tries them.
    /// A semicolon comes before a comma: where the comma is a number's point, a file's columns
    /// are separated by semicolons, and its commas sit inside its numbers.
    pub const ALL: [Self; 4] = [Self::Tab, Self::Semicolon, Self::Comma, Self::Spaces];

    /// Its name: `comma`, `tab`, `semicolon` or `spaces`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Comma => "comma",
            Self::Tab => "tab",
            Self::Semicolon => "semicolon",
            Self::Spaces => "spaces",
        }
    }

    /// The separator of a name ([`Delimiter::name`]).
    #[must_use]
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|delimiter| delimiter.name() == name)
    }
}

/// The columns a person picked, counted from 0, and the unit the lengths are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Columns {
    /// The east column.
    pub east: usize,
    /// The north column.
    pub north: usize,
    /// The elevation column.
    pub elevation: usize,
    /// The column of codes, if one is picked.
    pub code: Option<usize>,
    /// The unit of east, north and elevation.
    pub unit: Unit,
}

/// How a file's columns are separated, and its first rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peek {
    /// The separator found.
    pub delimiter: Delimiter,
    /// The first [`PEEK_ROWS`] rows with values, each its values.
    pub rows: Vec<Vec<String>>,
}

/// The separator of `bytes` and its first rows.
///
/// # Errors
/// [`SurveyError::Empty`] for a file with no values, [`SurveyError::NotColumns`] when no separator
/// gives three values on more than half of the lines looked at; [`SurveyError::Utf16`] for a file
/// marked UTF-16 that is not ([`crate::text`]).
pub fn peek(bytes: &[u8]) -> Result<Peek, SurveyError> {
    let text = crate::text::utf8(bytes)?;
    let bytes = text_of(&text);
    if rows(bytes, Delimiter::Spaces).is_empty() {
        return Err(SurveyError::Empty);
    }
    for delimiter in Delimiter::ALL {
        let all = rows(bytes, delimiter);
        let sample = all.get(..SAMPLE.min(all.len())).unwrap_or_default();
        let wide = sample
            .iter()
            .filter(|(_, values)| values.len() >= 3)
            .count();
        if wide.saturating_mul(2) > sample.len() {
            let rows = all
                .into_iter()
                .take(PEEK_ROWS)
                .map(|(_, values)| values)
                .collect();
            return Ok(Peek { delimiter, rows });
        }
    }
    Err(SurveyError::NotColumns)
}

/// The points of `bytes`, its columns separated by `delimiter`, as `columns` picks them.
///
/// # Errors
/// [`SurveyError::SameColumn`] when two of east, north and elevation are one column,
/// [`SurveyError::Empty`] for a file with no values and [`SurveyError::NoPoints`] when no line
/// gives a point; [`SurveyError::Utf16`] for a file marked UTF-16 that is not ([`crate::text`]).
pub fn read(bytes: &[u8], delimiter: Delimiter, columns: &Columns) -> Result<Survey, SurveyError> {
    if columns.east == columns.north
        || columns.east == columns.elevation
        || columns.north == columns.elevation
    {
        return Err(SurveyError::SameColumn);
    }
    let text = crate::text::utf8(bytes)?;
    let all = rows(text_of(&text), delimiter);
    if all.is_empty() {
        return Err(SurveyError::Empty);
    }
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    let mut skipped = Vec::new();
    for (k, (line, values)) in all.iter().enumerate() {
        let value = |column: usize| -> Result<&str, String> {
            values.get(column).map(String::as_str).ok_or_else(|| {
                format!(
                    "it has {} columns, and column {} is wanted",
                    values.len(),
                    column.saturating_add(1)
                )
            })
        };
        let at = |column: usize| -> Result<_, String> {
            let text = value(column)?;
            length(text, columns.unit).ok_or_else(|| {
                format!(
                    "column {} is \"{text}\", which does not read as a length",
                    column.saturating_add(1)
                )
            })
        };
        let point = at(columns.east).and_then(|east| {
            Ok(LandPoint {
                east,
                north: at(columns.north)?,
                elevation: at(columns.elevation)?,
            })
        });
        match point {
            Ok(point) => {
                let name = match columns.code {
                    None => ALL,
                    Some(column) => match value(column) {
                        Ok("") => NO_CODE,
                        Ok(code) => code,
                        Err(why) => {
                            skipped.push(Skipped { line: *line, why });
                            continue;
                        }
                    },
                };
                group_named(&mut groups, name).points.push(Shot {
                    at: point,
                    line: *line,
                });
            }
            // The first line's picked columns are not lengths: it is the file's header.
            Err(_) if k == 0 => {}
            Err(why) => skipped.push(Skipped { line: *line, why }),
        }
    }
    Survey::new(groups, skipped)
}

/// `bytes` without a UTF-8 byte order mark.
fn text_of(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)
}

/// Every line of `bytes` with a value, its number from 1 and its values trimmed.
fn rows(bytes: &[u8], delimiter: Delimiter) -> Vec<(usize, Vec<String>)> {
    let separator = match delimiter {
        Delimiter::Comma => b',',
        Delimiter::Tab => b'\t',
        Delimiter::Semicolon => b';',
        Delimiter::Spaces => {
            return String::from_utf8_lossy(bytes)
                .lines()
                .enumerate()
                .filter_map(|(k, line)| {
                    let values: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
                    (!values.is_empty()).then(|| (k.saturating_add(1), values))
                })
                .collect();
        }
    };
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(separator)
        .has_headers(false)
        .flexible(true)
        .from_reader(bytes);
    let mut out = Vec::new();
    let mut record = csv::ByteRecord::new();
    // The csv crate's own line count passes over blank lines, and the place it gives a record is
    // before the blank lines it passed over, so the line is counted here from the record's first
    // byte past them.
    let (mut counted, mut line) = (0_usize, 1_usize);
    // Reading from bytes in memory with flexible rows, the csv crate's reader fails only on a
    // malformed byte stream it cannot split into fields; what it read up to there is kept.
    while let Ok(true) = reader.read_byte_record(&mut record) {
        let byte = record
            .position()
            .and_then(|at| usize::try_from(at.byte()).ok())
            .unwrap_or_default()
            .min(bytes.len());
        let byte = bytes
            .get(byte..)
            .and_then(|rest| rest.iter().position(|b| *b != b'\n' && *b != b'\r'))
            .and_then(|blank| byte.checked_add(blank))
            .unwrap_or(byte);
        let newlines = bytes
            .get(counted..byte)
            .map_or(0, |part| memchr::memchr_iter(b'\n', part).count());
        (counted, line) = (byte.max(counted), line.saturating_add(newlines));
        let values: Vec<String> = record
            .iter()
            .map(|field| String::from_utf8_lossy(field).trim().to_owned())
            .collect();
        if values.iter().any(|value| !value.is_empty()) {
            out.push((line, values));
        }
    }
    out
}
