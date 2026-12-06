//! A file written in UTF-16 reads as any other (src/text.rs).

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_survey::columns::{self, ALL, Columns, Delimiter};
use construct_survey::landxml::{self, POINTS};
use construct_survey::text::utf8;
use construct_survey::{SurveyError, Unit};

/// `text` in UTF-16 with its byte order mark, little-endian or big-endian.
fn utf16(text: &str, big: bool) -> Vec<u8> {
    let mut out = if big {
        vec![0xFE, 0xFF]
    } else {
        vec![0xFF, 0xFE]
    };
    for unit in text.encode_utf16() {
        out.extend(if big {
            unit.to_be_bytes()
        } else {
            unit.to_le_bytes()
        });
    }
    out
}

/// A `LandXML` file and a spreadsheet's tab-separated "Unicode text", in UTF-16 either way round,
/// read as they do in UTF-8, lines and all; a code beyond the first plane comes through whole.
#[test]
fn utf16_files_read_as_utf8_ones_do() {
    let file = "<?xml version=\"1.0\" encoding=\"utf-16\"?>\r\n<LandXML>\r\n\
        <Units><Metric linearUnit=\"meter\"/></Units>\r\n\
        <CgPoints><CgPoint code=\"\u{1F333}\">1 2 3</CgPoint>\r\n<CgPoint>4 5 6</CgPoint></CgPoints>\r\n</LandXML>";
    let plain = landxml::read(file.as_bytes()).unwrap();
    for big in [false, true] {
        assert_eq!(landxml::read(&utf16(file, big)).unwrap(), plain, "{big}");
    }
    assert_eq!(plain.group(POINTS).unwrap().points[0].line, 5);
    assert_eq!(
        plain
            .group(&format!("{POINTS} coded \u{1F333}"))
            .unwrap()
            .points
            .len(),
        1
    );
    let table = "E\tN\tZ\r\n1\t2\t3\r\n\r\n4\t5\t6\r\n";
    let picked = Columns {
        east: 0,
        north: 1,
        elevation: 2,
        code: None,
        unit: Unit::Metre,
    };
    let plain = columns::read(table.as_bytes(), Delimiter::Tab, &picked).unwrap();
    let wide = columns::read(&utf16(table, false), Delimiter::Tab, &picked).unwrap();
    assert_eq!(wide, plain);
    let lines: Vec<usize> = wide
        .group(ALL)
        .unwrap()
        .points
        .iter()
        .map(|s| s.line)
        .collect();
    assert_eq!(lines, [2, 4]);
    assert_eq!(
        columns::peek(&utf16(table, true)).unwrap(),
        columns::peek(table.as_bytes()).unwrap()
    );
    // A file with no mark is taken as it is.
    assert_eq!(&*utf8(b"1,2,3").unwrap(), b"1,2,3");
}

/// A file marked UTF-16 that is not whole UTF-16 is refused, never patched.
#[test]
fn a_file_marked_utf16_that_is_not_is_refused() {
    let odd = [0xFF, 0xFE, 0x31, 0x00, 0x32];
    assert_eq!(utf8(&odd), Err(SurveyError::Utf16));
    // A high surrogate with no low one after it.
    let lone = [0xFF, 0xFE, 0x3D, 0xD8, 0x31, 0x00];
    assert_eq!(utf8(&lone), Err(SurveyError::Utf16));
    assert_eq!(landxml::read(&lone), Err(SurveyError::Utf16));
    assert_eq!(columns::peek(&lone), Err(SurveyError::Utf16));
    let picked = Columns {
        east: 0,
        north: 1,
        elevation: 2,
        code: None,
        unit: Unit::Metre,
    };
    assert_eq!(
        columns::read(&odd, Delimiter::Comma, &picked),
        Err(SurveyError::Utf16)
    );
    assert_eq!(
        SurveyError::Utf16.to_string(),
        "the file starts as UTF-16 text but is not whole UTF-16 text"
    );
}
