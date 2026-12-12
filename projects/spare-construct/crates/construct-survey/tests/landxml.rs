//! `LandXML`: surfaces, their points and breaklines, and coordinate points (src/landxml.rs).

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_params::Length;
use construct_survey::landxml::{BREAKLINES, POINTS, read};
use construct_survey::{LandPoint, Shot, Skipped, SurveyError};

fn mm(mm: i64) -> Length {
    Length::from_steps(mm * 6_400)
}

/// A point on the land, east, north and elevation in millimetres.
fn land(east: i64, north: i64, elevation: i64) -> LandPoint {
    LandPoint {
        east: mm(east),
        north: mm(north),
        elevation: mm(elevation),
    }
}

fn shot(line: usize, east: i64, north: i64, elevation: i64) -> Shot {
    Shot {
        at: land(east, north, elevation),
        line,
    }
}

fn skip(line: usize, why: &str) -> Skipped {
    Skipped {
        line,
        why: why.to_owned(),
    }
}

/// A surveyor's file: units, a surface with points, faces and two breaklines (one too short), and
/// coordinate points by code, some of which cannot be read.
const FILE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<LandXML xmlns="http://www.landxml.org/schema/LandXML-1.2" version="1.2">
  <Units>
    <Metric linearUnit="meter" areaUnit="squareMeter" volumeUnit="cubicMeter"/>
  </Units>
  <CgPoints>
    <CgPoint name="1" code="NS">5920000.250 1757000.125 12.500</CgPoint>
    <CgPoint name="2" code="TR">5920001 1757001 13</CgPoint>
    <CgPoint name="3">5920002 1757002 14</CgPoint>
    <CgPoint name="4" code="NS">5920003 1757003</CgPoint>
    <CgPoint name="5" pntRef="1"/>
    <CgPoint name="6" code="NS">5920004 1757004 1x</CgPoint>
  </CgPoints>
  <Surfaces>
    <Surface name="Existing ground">
      <SourceData>
        <Breaklines>
          <Breakline brkType="standard">
            <PntList3D>5920000 1757000 10 5920010 1757000 11 5920010 1757010 12</PntList3D>
          </Breakline>
          <Breakline>
            <PntList3D>5920000 1757000 10</PntList3D>
          </Breakline>
        </Breaklines>
      </SourceData>
      <Definition surfType="TIN">
        <Pnts>
          <P id="1">5920000 1757000 10</P>
          <P id="2">5920010 1757000 11.25</P>
          <P id="3">5920010 1757010 12</P>
          <P id="4">5920010 1757010 12 13</P>
        </Pnts>
        <Faces>
          <F>1 2 3</F>
        </Faces>
      </Definition>
    </Surface>
  </Surfaces>
</LandXML>
"#;

/// Every surface and code is a group of its own, each point at its line, each line not read
/// skipped with why, and the faces left for the site to make its own.
#[test]
fn a_surveyor_s_file_reads_into_groups_and_says_what_it_left_out() {
    let survey = read(FILE.as_bytes()).unwrap();
    let names: Vec<&str> = survey.groups().iter().map(|g| g.name.as_str()).collect();
    assert_eq!(
        names,
        [
            POINTS,
            "Coordinate points coded NS",
            "Coordinate points coded TR",
            "Existing ground"
        ]
    );
    assert_eq!(
        survey.group("Coordinate points coded NS").unwrap().points,
        vec![shot(7, 1_757_000_125, 5_920_000_250, 12_500)]
    );
    assert_eq!(
        survey.group("Coordinate points coded TR").unwrap().points,
        vec![shot(8, 1_757_001_000, 5_920_001_000, 13_000)]
    );
    assert_eq!(
        survey.group(POINTS).unwrap().points,
        vec![shot(9, 1_757_002_000, 5_920_002_000, 14_000)]
    );
    let ground = survey.group("Existing ground").unwrap();
    assert_eq!(
        ground.points,
        vec![
            shot(28, 1_757_000_000, 5_920_000_000, 10_000),
            shot(29, 1_757_000_000, 5_920_010_000, 11_250),
            shot(30, 1_757_010_000, 5_920_010_000, 12_000),
        ]
    );
    assert_eq!(
        ground.lines,
        vec![vec![
            land(1_757_000_000, 5_920_000_000, 10_000),
            land(1_757_000_000, 5_920_010_000, 11_000),
            land(1_757_010_000, 5_920_010_000, 12_000),
        ]]
    );
    assert_eq!(
        survey.skipped(),
        [
            skip(10, "it has a northing and an easting but no elevation"),
            skip(11, "it holds no coordinates (it names another point)"),
            skip(12, "\"1x\" does not read as a length"),
            skip(22, "a breakline needs two points or more"),
            skip(
                31,
                "it holds 4 values, not one northing, easting and elevation"
            ),
        ]
    );
    assert_eq!(survey.len(), 6);
}

/// Every linear unit `LandXML` 1.2 allows is read: its four metric ones and its four imperial ones,
/// the mile among them (1,609.344 m).
#[test]
fn every_landxml_unit_is_read() {
    for (system, unit, steps) in [
        ("Metric", "millimeter", 6_400_i64),
        ("Metric", "centimeter", 64_000),
        ("Metric", "meter", 6_400_000),
        ("Metric", "kilometer", 6_400_000_000),
        ("Imperial", "inch", 162_560),
        ("Imperial", "foot", 1_950_720),
        ("Imperial", "USSurveyFoot", 1_950_724),
        ("Imperial", "mile", 10_299_801_600),
    ] {
        let file = format!(
            r#"<LandXML><Units><{system} linearUnit="{unit}"/></Units>
<CgPoints><CgPoint name="1">1 0 0</CgPoint></CgPoints></LandXML>"#
        );
        let survey = read(file.as_bytes()).unwrap();
        // A CgPoint is written north, then east.
        assert_eq!(
            survey.groups()[0].points[0].at.north.steps(),
            steps,
            "{unit}"
        );
    }
}

/// Surfaces with no name are counted in the file's order, a name met twice is followed by its
/// count, and a breakline outside any surface is a group of its own.
#[test]
fn surfaces_are_named_once_each() {
    let file = r#"<LandXML><Units><Imperial linearUnit="USSurveyFoot"/></Units>
<Surfaces>
<Surface><Definition><Pnts><P>0 0 3937</P></Pnts></Definition></Surface>
<Surface name="Ground"><Definition><Pnts><P>0 3937 0</P></Pnts></Definition></Surface>
<Surface name="Ground"><Definition><Pnts><P>3937 0 0</P></Pnts></Definition></Surface>
</Surfaces>
<Breakline><PntList3D>0 0 0 1 1 1</PntList3D></Breakline>
<Breakline><PntList3D>0 0 0 1 1</PntList3D></Breakline>
</LandXML>"#;
    let survey = read(file.as_bytes()).unwrap();
    let names: Vec<&str> = survey.groups().iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, [BREAKLINES, "Ground", "Ground (2)", "Surface 1"]);
    // 3937 US survey feet are 1200 m exactly.
    assert_eq!(
        survey.group("Surface 1").unwrap().points,
        vec![shot(3, 0, 0, 1_200_000)]
    );
    assert_eq!(
        survey.group("Ground").unwrap().points,
        vec![shot(4, 1_200_000, 0, 0)]
    );
    assert_eq!(
        survey.group("Ground (2)").unwrap().points,
        vec![shot(5, 0, 1_200_000, 0)]
    );
    let foot = Length::from_steps(1_950_724);
    assert_eq!(
        survey.group(BREAKLINES).unwrap().lines,
        vec![vec![
            land(0, 0, 0),
            LandPoint {
                east: foot,
                north: foot,
                elevation: foot,
            }
        ]]
    );
    assert_eq!(
        survey.skipped(),
        [skip(
            8,
            "it holds 5 values, not northing, easting and elevation for each point"
        )]
    );
}

/// What cannot be read as a whole is refused, in words: not XML, not `LandXML`, a unit this does
/// not read, a point before any unit, no point at all, nothing at all.
#[test]
fn a_file_that_cannot_be_read_is_refused_in_words() {
    let refused = |text: &str| read(text.as_bytes()).unwrap_err();
    let broken = refused("<LandXML>\n<Units>\n</Surfaces>\n</LandXML>");
    assert!(
        matches!(broken, SurveyError::Xml { line: 3, .. }),
        "{broken:?}"
    );
    assert!(
        broken
            .to_string()
            .starts_with("the file is not well-formed XML at line 3: "),
        "{broken}"
    );
    assert_eq!(
        refused("<?xml version=\"1.0\"?>\n<gpx></gpx>"),
        SurveyError::NotLandXml {
            first: "gpx".to_owned()
        }
    );
    assert_eq!(
        refused("<gpx/>").to_string(),
        "the file is not LandXML: it starts with the element gpx"
    );
    let furlong = refused("<LandXML>\n<Units><Imperial linearUnit=\"furlong\"/></Units></LandXML>");
    assert_eq!(
        furlong,
        SurveyError::Unit {
            line: 2,
            name: "furlong".to_owned()
        }
    );
    assert_eq!(
        furlong.to_string(),
        "the LandXML unit \"furlong\" at line 2 is not one this reads: millimeter, centimeter, \
         meter, kilometer, inch, foot, USSurveyFoot or mile"
    );
    let early = refused("<LandXML>\n<CgPoints>\n<CgPoint>1 2 3</CgPoint></CgPoints></LandXML>");
    assert_eq!(early, SurveyError::NoUnits { line: 3 });
    assert_eq!(
        early.to_string(),
        "the LandXML file has a point at line 3 before it names its units"
    );
    let breakline_early =
        refused("<LandXML><Breakline><PntList3D>1 2 3 4 5 6</PntList3D></Breakline></LandXML>");
    assert_eq!(breakline_early, SurveyError::NoUnits { line: 1 });
    assert_eq!(
        refused("<LandXML><Units><Metric linearUnit=\"meter\"/></Units></LandXML>"),
        SurveyError::NoPoints
    );
    assert_eq!(refused(""), SurveyError::Empty);
    assert_eq!(refused("<?xml version=\"1.0\"?>\n"), SurveyError::Empty);
    assert_eq!(SurveyError::Empty.to_string(), "the file is empty");
}

/// Each unit `LandXML` names reads to its length.
#[test]
fn each_landxml_unit_reads_to_its_length() {
    for (name, steps) in [
        ("millimeter", 6_400),
        ("centimeter", 64_000),
        ("meter", 6_400_000),
        ("kilometer", 6_400_000_000),
        ("inch", 162_560),
        ("foot", 1_950_720),
        ("USSurveyFoot", 1_950_724),
    ] {
        let file = format!(
            "<LandXML><Units><Metric linearUnit=\"{name}\"/></Units>\
             <CgPoints><CgPoint>0 0 1</CgPoint></CgPoints></LandXML>"
        );
        let survey = read(file.as_bytes()).unwrap();
        assert_eq!(
            survey.group(POINTS).unwrap().points[0].at.elevation,
            Length::from_steps(steps),
            "{name}"
        );
    }
}

/// Only the `Units` element's `Metric` or `Imperial` names the unit: one anywhere else is not read.
#[test]
fn only_the_units_element_names_the_unit() {
    let file = r#"<LandXML><Units><Metric linearUnit="meter"/></Units><Feature><Metric linearUnit="millimeter"/></Feature><CgPoints><CgPoint name="1">2 1 3</CgPoint></CgPoints></LandXML>"#;
    let survey = read(file.as_bytes()).unwrap();
    assert_eq!(survey.groups()[0].points, [shot(1, 1_000, 2_000, 3_000)]);
}
