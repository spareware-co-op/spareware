//! `LandXML`: a survey's surfaces, their points and breaklines, and its coordinate points.
//!
//! Read from the format's published definitions (`LandXML` 1.2), as the kernel's chapter 29 allows
//! for it: nothing here is copied or generated from its schema. What is read:
//! - `Units`: the `linearUnit` of its `Metric` or `Imperial` element, which every point after it
//!   is in; a point before any unit is refused.
//! - `Surface`: one group a surface, named by its `name` (else "Surface 1", "Surface 2" in the
//!   file's order; a name met twice is followed by its count, "Ground (2)"). Each `P` of its
//!   `Definition`'s `Pnts` is a point, its text northing, easting and elevation; each `Breakline`'s
//!   `PntList3D` is a breakline, its text northing, easting and elevation triples. A surface's
//!   faces are not read: the site makes its own triangles from the points, so the same points give
//!   the same ground whatever program wrote them.
//! - `CgPoint`: a coordinate point, its text northing, easting and elevation, grouped by its
//!   `code` ([`POINTS`], or "Coordinate points coded X").
//!
//! A file written in UTF-16 is read as any other ([`crate::text`]). A point without an elevation, one naming another point and holding no coordinates, or a value
//! that is not a length is skipped, with its line and why. Everything else (alignments, parcels,
//! pipes) is passed over.
//!
//! Depends on the quick-xml crate and construct-params. Nothing here is interim.

use crate::error::SurveyError;
use crate::number::{Unit, read as length};
use crate::survey::{Group, LandPoint, Shot, Skipped, Survey, group_named};
use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use std::collections::BTreeMap;

/// The group of coordinate points with no code.
pub const POINTS: &str = "Coordinate points";

/// The group of breaklines outside any surface.
pub const BREAKLINES: &str = "Breaklines";

/// The points of the `LandXML` file `bytes`.
///
/// # Errors
/// [`SurveyError::Xml`] where it is not well-formed, [`SurveyError::NotLandXml`] when it does not
/// start with a `LandXML` element, [`SurveyError::Unit`] for a unit this does not read,
/// [`SurveyError::NoUnits`] for a point before any unit, and [`SurveyError::NoPoints`] when it has
/// no point; [`SurveyError::Utf16`] for a file marked UTF-16 that is not ([`crate::text`]).
pub fn read(bytes: &[u8]) -> Result<Survey, SurveyError> {
    let text = crate::text::utf8(bytes)?;
    let bytes: &[u8] = &text;
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(true);
    let mut lines = Lines {
        bytes,
        at: 0,
        line: 1,
    };
    let mut state = State::default();
    loop {
        let event = reader.read_event().map_err(|why| SurveyError::Xml {
            line: lines.of(reader.error_position()),
            why: why.to_string(),
        })?;
        let line = lines.of(reader.buffer_position());
        match event {
            Event::Start(start) => state.start(&start, line)?,
            Event::Empty(start) => {
                state.start(&start, line)?;
                state.end(line)?;
            }
            Event::Text(text) => state.text.push_str(&text.xml10_content()),
            Event::End(_) => state.end(line)?,
            Event::Eof => break,
            _ => {}
        }
    }
    if state.path.is_empty() && state.groups.is_empty() && !state.started {
        return Err(SurveyError::Empty);
    }
    Survey::new(state.groups, state.skipped)
}

/// The line of a place in the file, counted onwards from the last place asked for.
struct Lines<'a> {
    bytes: &'a [u8],
    at: usize,
    line: usize,
}

impl Lines<'_> {
    /// The line, from 1, of the byte at `place`.
    fn of(&mut self, place: u64) -> usize {
        let place = usize::try_from(place)
            .unwrap_or(usize::MAX)
            .min(self.bytes.len());
        if place < self.at {
            self.at = 0;
            self.line = 1;
        }
        let newlines = self
            .bytes
            .get(self.at..place)
            .map_or(0, |part| memchr::memchr_iter(b'\n', part).count());
        self.line = self.line.saturating_add(newlines);
        self.at = place;
        self.line
    }
}

/// Where the reading stands.
#[derive(Default)]
struct State {
    /// Whether the first element has been met.
    started: bool,
    /// The elements open, outermost first, by local name.
    path: Vec<String>,
    /// The text of the element open innermost.
    text: String,
    /// The unit points are in, once named.
    unit: Option<Unit>,
    /// The group of the surface open, if one is.
    surface: Option<String>,
    /// How many surfaces have been met.
    surfaces: usize,
    /// The code of the coordinate point open.
    code: Option<String>,
    /// The groups so far.
    groups: BTreeMap<String, Group>,
    /// The lines skipped so far.
    skipped: Vec<Skipped>,
}

impl State {
    /// An element opens at `line`.
    fn start(&mut self, start: &BytesStart<'_>, line: usize) -> Result<(), SurveyError> {
        let name = start.local_name().as_ref().to_owned();
        if !self.started {
            self.started = true;
            if name != "LandXML" {
                return Err(SurveyError::NotLandXml { first: name });
            }
        }
        let parent = self.path.last().map(String::as_str);
        match name.as_str() {
            "Metric" | "Imperial" if parent == Some("Units") => {
                if let Some(text) = attribute(start, "linearUnit") {
                    let unit = unit_of(&text).ok_or(SurveyError::Unit { line, name: text })?;
                    self.unit = Some(unit);
                }
            }
            "Surface" => {
                self.surfaces = self.surfaces.saturating_add(1);
                let wanted = attribute(start, "name")
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| format!("Surface {}", self.surfaces));
                let mut named = wanted.clone();
                let mut count = 1_usize;
                while self.groups.contains_key(&named) {
                    count = count.saturating_add(1);
                    named = format!("{wanted} ({count})");
                }
                group_named(&mut self.groups, &named);
                self.surface = Some(named);
            }
            "CgPoint" => self.code = attribute(start, "code").filter(|code| !code.is_empty()),
            _ => {}
        }
        self.path.push(name);
        self.text.clear();
        Ok(())
    }

    /// The element open innermost closes at `line`.
    fn end(&mut self, line: usize) -> Result<(), SurveyError> {
        let name = self.path.pop().unwrap_or_default();
        let parent = self.path.last().map(String::as_str);
        match (name.as_str(), parent) {
            ("P", Some("Pnts")) => {
                if let Some(surface) = self.surface.clone() {
                    self.point(line, &surface)?;
                }
            }
            ("CgPoint", _) => {
                let group = match self.code.take() {
                    Some(code) => format!("{POINTS} coded {code}"),
                    None => POINTS.to_owned(),
                };
                self.point(line, &group)?;
            }
            ("PntList3D", Some("Breakline")) => self.breakline(line)?,
            ("Surface", _) => self.surface = None,
            _ => {}
        }
        self.text.clear();
        Ok(())
    }

    /// The unit points are in, refusing a point at `line` before one is named.
    fn unit(&self, line: usize) -> Result<Unit, SurveyError> {
        self.unit.ok_or(SurveyError::NoUnits { line })
    }

    /// The text read as northing, easting and elevation triples; why not, when it is not.
    fn triples(&self, unit: Unit) -> Result<Vec<LandPoint>, String> {
        let values = self
            .text
            .split_whitespace()
            .map(|value| {
                length(value, unit).ok_or_else(|| format!("\"{value}\" does not read as a length"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if values.len() % 3 != 0 {
            return Err(format!(
                "it holds {} values, not northing, easting and elevation for each point",
                values.len()
            ));
        }
        let (triples, _) = values.as_chunks::<3>();
        Ok(triples
            .iter()
            .map(|[north, east, elevation]| LandPoint {
                east: *east,
                north: *north,
                elevation: *elevation,
            })
            .collect())
    }

    /// The point of the element closing at `line`, into `group`, or skipped with why.
    fn point(&mut self, line: usize, group: &str) -> Result<(), SurveyError> {
        let words = self.text.split_whitespace().count();
        let found = match words {
            0 => Err("it holds no coordinates (it names another point)".to_owned()),
            2 => Err("it has a northing and an easting but no elevation".to_owned()),
            3 => {
                let unit = self.unit(line)?;
                self.triples(unit)
                    .and_then(|points| points.first().copied().ok_or_else(|| many(words)))
            }
            _ => Err(many(words)),
        };
        match found {
            Ok(at) => group_named(&mut self.groups, group)
                .points
                .push(Shot { at, line }),
            Err(why) => self.skipped.push(Skipped { line, why }),
        }
        Ok(())
    }

    /// The breakline of the point list closing at `line`, or skipped with why.
    fn breakline(&mut self, line: usize) -> Result<(), SurveyError> {
        let unit = self.unit(line)?;
        match self.triples(unit) {
            Ok(points) if points.len() >= 2 => {
                let group = self
                    .surface
                    .clone()
                    .unwrap_or_else(|| BREAKLINES.to_owned());
                group_named(&mut self.groups, &group).lines.push(points);
            }
            Ok(_) => self.skipped.push(Skipped {
                line,
                why: "a breakline needs two points or more".to_owned(),
            }),
            Err(why) => self.skipped.push(Skipped { line, why }),
        }
        Ok(())
    }
}

/// Why a point holding `words` values that are not three is skipped.
fn many(words: usize) -> String {
    format!("it holds {words} values, not one northing, easting and elevation")
}

/// The value of the attribute `key` of `start`, trimmed.
fn attribute(start: &BytesStart<'_>, key: &str) -> Option<String> {
    let found = start.try_get_attribute(key).ok().flatten()?;
    let value = found.normalized_value(XmlVersion::Implicit1_0).ok()?;
    Some(value.trim().to_owned())
}

/// The unit of a `LandXML` `linearUnit`.
fn unit_of(name: &str) -> Option<Unit> {
    match name {
        "millimeter" => Some(Unit::Millimetre),
        "centimeter" => Some(Unit::Centimetre),
        "meter" => Some(Unit::Metre),
        "kilometer" => Some(Unit::Kilometre),
        "inch" => Some(Unit::Inch),
        "foot" => Some(Unit::Foot),
        "USSurveyFoot" => Some(Unit::SurveyFoot),
        "mile" => Some(Unit::Mile),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::Lines;

    /// A place before the last one asked for is counted again from the start of the file.
    #[test]
    fn an_earlier_place_is_counted_again_from_the_start() {
        let mut lines = Lines {
            bytes: b"a\nb\nc\nd",
            at: 0,
            line: 1,
        };
        assert_eq!(lines.of(6), 4);
        assert_eq!(lines.of(2), 2);
        assert_eq!(lines.of(4), 3);
    }
}
