//! Delimited text, its columns picked by the person (src/columns.rs).

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_params::Length;
use construct_survey::columns::{ALL, Columns, Delimiter, NO_CODE, PEEK_ROWS, Peek, peek, read};
use construct_survey::{LandPoint, Shot, Skipped, SurveyError, Unit};

fn mm(mm: i64) -> Length {
    Length::from_steps(mm * 6_400)
}

/// A point read from `line`, east, north and elevation in millimetres.
fn shot(line: usize, east: i64, north: i64, elevation: i64) -> Shot {
    Shot {
        at: LandPoint {
            east: mm(east),
            north: mm(north),
            elevation: mm(elevation),
        },
        line,
    }
}

fn skip(line: usize, why: &str) -> Skipped {
    Skipped {
        line,
        why: why.to_owned(),
    }
}

/// Point number, easting, northing, elevation, code: a surveyor's usual export.
const PENZD: &str = "Point,Easting,Northing,Elevation,Code\n\
    1,1757000.125,5920000.250,12.500,NS\n\
    2,1757010.000,5920000.000,12.750,\"TREE, PINE\"\n\
    \n\
    3,1757000.000,5920010.000,13.000,NS\n\
    4,1757005.000,5920005.000,abc,NS\n\
    5,1757006.000\n\
    6,1757007.000,5920007.000,13.500,\n";

fn picked(code: Option<usize>) -> Columns {
    Columns {
        east: 1,
        north: 2,
        elevation: 3,
        code,
        unit: Unit::Metre,
    }
}

/// The separator is found from the first lines, and the first rows are shown to pick columns from.
#[test]
fn peek_finds_the_separator_and_shows_the_first_rows() {
    let found = peek(PENZD.as_bytes()).unwrap();
    assert_eq!(found.delimiter, Delimiter::Comma);
    assert_eq!(
        found.rows.first().unwrap(),
        &["Point", "Easting", "Northing", "Elevation", "Code"].map(str::to_owned)
    );
    assert_eq!(found.rows.get(2).unwrap().get(4).unwrap(), "TREE, PINE");
    assert_eq!(found.rows.len(), 7, "the blank line is not a row");
    let rows = |text: &str| peek(text.as_bytes()).unwrap();
    assert_eq!(rows("1\t2\t3\n4\t5\t6\n").delimiter, Delimiter::Tab);
    assert_eq!(rows("1;2,5;3\n4;5;6\n").delimiter, Delimiter::Semicolon);
    // Decimal commas: a comma would split each number in two, giving four values a line; the
    // semicolon is tried first, and gives the file's three.
    let commas = "1;2500,123;7300,456;12,50\n2;2510,5;7310;13\n";
    assert_eq!(rows(commas).delimiter, Delimiter::Semicolon);
    let survey = read(
        commas.as_bytes(),
        Delimiter::Semicolon,
        &Columns {
            east: 1,
            north: 2,
            elevation: 3,
            code: None,
            unit: Unit::Metre,
        },
    )
    .unwrap();
    let first = &survey.groups()[0].points[0].at;
    assert_eq!(
        (first.east, first.north, first.elevation),
        (mm(2_500_123), mm(7_300_456), mm(12_500))
    );
    assert_eq!(
        rows("  1   2.5    3\n 4  5  6 \n"),
        Peek {
            delimiter: Delimiter::Spaces,
            rows: vec![
                vec!["1".to_owned(), "2.5".to_owned(), "3".to_owned()],
                vec!["4".to_owned(), "5".to_owned(), "6".to_owned()],
            ],
        }
    );
    // A byte order mark is not part of the first value.
    assert_eq!(
        rows("\u{feff}1,2,3\n").rows,
        vec![vec!["1".to_owned(), "2".to_owned(), "3".to_owned()]]
    );
    // Only the first rows are shown.
    let long = "1,2,3\n".repeat(30);
    assert_eq!(rows(&long).rows.len(), PEEK_ROWS);
    for delimiter in Delimiter::ALL {
        assert_eq!(Delimiter::of_name(delimiter.name()), Some(delimiter));
    }
    assert_eq!(Delimiter::of_name("pipe"), None);
}

/// A file with nothing, or with fewer than three columns on a line looked at, is refused.
#[test]
fn a_file_that_is_not_three_columns_is_refused() {
    assert_eq!(peek(b""), Err(SurveyError::Empty));
    assert_eq!(peek(b"\n  \n"), Err(SurveyError::Empty));
    assert_eq!(peek(b"1,2\n3,4\n"), Err(SurveyError::NotColumns));
    // Three columns on most lines but two on one of the first twenty.
    assert_eq!(peek(b"1,2,3\n1 2\n"), Err(SurveyError::NotColumns));
    assert_eq!(
        SurveyError::NotColumns.to_string(),
        "the file is not columns of values separated by commas, tabs, semicolons or spaces, \
         three or more to a line"
    );
}

/// Every line with values gives a point or is skipped with why; the header line is passed over;
/// codes group the points, a blank code its own group.
#[test]
fn every_line_gives_a_point_or_says_why_not_and_codes_group_them() {
    let survey = read(PENZD.as_bytes(), Delimiter::Comma, &picked(Some(4))).unwrap();
    let names: Vec<&str> = survey.groups().iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["NS", NO_CODE, "TREE, PINE"]);
    assert_eq!(
        survey.group("NS").unwrap().points,
        vec![
            shot(2, 1_757_000_125, 5_920_000_250, 12_500),
            shot(5, 1_757_000_000, 5_920_010_000, 13_000)
        ]
    );
    assert_eq!(
        survey.group("TREE, PINE").unwrap().points,
        vec![shot(3, 1_757_010_000, 5_920_000_000, 12_750)]
    );
    assert_eq!(
        survey.group(NO_CODE).unwrap().points,
        vec![shot(8, 1_757_007_000, 5_920_007_000, 13_500)]
    );
    assert_eq!(
        survey.skipped(),
        [
            skip(6, "column 4 is \"abc\", which does not read as a length"),
            skip(7, "it has 2 columns, and column 3 is wanted"),
        ]
    );
    assert_eq!(survey.len(), 4);
    assert!(!survey.is_empty());
    // No column of codes: every point in one group.
    let one = read(PENZD.as_bytes(), Delimiter::Comma, &picked(None)).unwrap();
    assert_eq!(one.groups().len(), 1);
    assert_eq!(one.group(ALL).unwrap().points.len(), 4);
    // A code column a line does not reach skips that line.
    let short = "1,2,3,4\n5,6,7\n";
    let columns = Columns {
        east: 0,
        north: 1,
        elevation: 2,
        code: Some(3),
        unit: Unit::Millimetre,
    };
    let survey = read(short.as_bytes(), Delimiter::Comma, &columns).unwrap();
    assert_eq!(
        survey.skipped(),
        [skip(2, "it has 3 columns, and column 4 is wanted")]
    );
    assert_eq!(
        survey.group("4").unwrap().points,
        vec![Shot {
            at: LandPoint {
                east: mm(1),
                north: mm(2),
                elevation: mm(3),
            },
            line: 1,
        }]
    );
}

/// Columns separated by runs of spaces read as any others, line numbers counted with the blank
/// lines.
#[test]
fn columns_of_spaces_read_with_their_line_numbers() {
    let text = "E N Z\n\n  100.0   200.0   10.0\n\t101.0  201.0 10.5  extra\n";
    let columns = Columns {
        east: 0,
        north: 1,
        elevation: 2,
        code: None,
        unit: Unit::Metre,
    };
    let survey = read(text.as_bytes(), Delimiter::Spaces, &columns).unwrap();
    assert_eq!(
        survey.group(ALL).unwrap().points,
        vec![
            shot(3, 100_000, 200_000, 10_000),
            shot(4, 101_000, 201_000, 10_500)
        ]
    );
    assert_eq!(survey.skipped(), Vec::<Skipped>::new());
}

/// Only the first line may be a header: a later line that does not read is skipped, not passed
/// over; and a first line that reads is a point.
#[test]
fn only_the_first_line_is_a_header() {
    let columns = Columns {
        east: 0,
        north: 1,
        elevation: 2,
        code: None,
        unit: Unit::Metre,
    };
    let survey = read(b"1,2,3\nE,N,Z\n4,5,6\n", Delimiter::Comma, &columns).unwrap();
    assert_eq!(
        survey.group(ALL).unwrap().points,
        vec![shot(1, 1_000, 2_000, 3_000), shot(3, 4_000, 5_000, 6_000)]
    );
    assert_eq!(
        survey.skipped(),
        [skip(
            2,
            "column 1 is \"E\", which does not read as a length"
        )]
    );
}

/// East, north and elevation must be three columns; a file with no point is refused.
#[test]
fn the_columns_must_differ_and_a_point_must_be_read() {
    for (east, north, elevation) in [(0, 0, 1), (0, 1, 0), (1, 0, 0)] {
        let columns = Columns {
            east,
            north,
            elevation,
            code: None,
            unit: Unit::Metre,
        };
        assert_eq!(
            read(b"1,2,3\n", Delimiter::Comma, &columns),
            Err(SurveyError::SameColumn)
        );
    }
    assert_eq!(
        SurveyError::SameColumn.to_string(),
        "east, north and elevation must be three different columns"
    );
    let columns = picked(None);
    assert_eq!(
        read(b"Point,E,N,Z\n", Delimiter::Comma, &columns),
        Err(SurveyError::NoPoints)
    );
    assert_eq!(
        read(b"", Delimiter::Comma, &columns),
        Err(SurveyError::Empty)
    );
    assert_eq!(
        SurveyError::NoPoints.to_string(),
        "the file holds no point with an east, a north and an elevation"
    );
}
