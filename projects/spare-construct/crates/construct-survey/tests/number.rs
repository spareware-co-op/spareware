//! A number as a survey file writes it, read exactly to grid steps (src/number.rs).

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_params::Length;
use construct_survey::Unit;
use construct_survey::number::{MOST_DIGITS, read};

fn steps(text: &str, unit: Unit) -> Option<i64> {
    read(text, unit).map(Length::steps)
}

/// Every way a number may be written reads to its exact length: a point with digits on either side
/// or one, a sign, an exponent, leading and trailing zeros.
#[test]
fn a_number_reads_exactly_however_it_is_written() {
    assert_eq!(steps("12.345", Unit::Metre), Some(12_345 * 6_400));
    assert_eq!(steps("  12.345 ", Unit::Metre), Some(12_345 * 6_400));
    assert_eq!(steps("-0.5", Unit::Millimetre), Some(-3_200));
    assert_eq!(steps("+1e3", Unit::Millimetre), Some(1_000 * 6_400));
    assert_eq!(steps("1.5E-3", Unit::Metre), Some(9_600));
    assert_eq!(steps(".5", Unit::Metre), Some(3_200_000));
    assert_eq!(steps("5.", Unit::Metre), Some(32_000_000));
    assert_eq!(steps("000123", Unit::Millimetre), Some(123 * 6_400));
    assert_eq!(steps("0", Unit::Metre), Some(0));
    assert_eq!(steps("-0", Unit::Metre), Some(0));
    // A country's coordinates to the micrometre.
    assert_eq!(
        steps("5912345.678901", Unit::Metre),
        Some(5_912_345_678_901 * 6_400 / 1_000)
    );
    // Trailing zeros after the point are not significant digits.
    assert_eq!(
        steps("1.000000000000000000000000000000", Unit::Metre),
        Some(6_400_000)
    );
}

/// Each unit is its exact number of grid steps; the US survey foot, 1200/3937 m, is the one that
/// is not a whole number, and rounds.
#[test]
fn each_unit_is_its_exact_length() {
    let one = |unit| steps("1", unit).unwrap();
    assert_eq!(one(Unit::Millimetre), 6_400);
    assert_eq!(one(Unit::Centimetre), 64_000);
    assert_eq!(one(Unit::Metre), 6_400_000);
    assert_eq!(one(Unit::Kilometre), 6_400_000_000);
    assert_eq!(one(Unit::Inch), 162_560);
    assert_eq!(one(Unit::Foot), 1_950_720);
    // 7,680,000,000 / 3937 = 1,950,723.901...
    assert_eq!(one(Unit::SurveyFoot), 1_950_724);
    // 3937 US survey feet are 1200 m.
    assert_eq!(steps("3937", Unit::SurveyFoot), Some(7_680_000_000));
    // The international mile, 1,609.344 m.
    assert_eq!(one(Unit::Mile), 10_299_801_600);
    for unit in Unit::ALL {
        assert_eq!(Unit::of_name(unit.name()), Some(unit));
    }
    assert_eq!(
        Unit::ALL.map(Unit::name),
        ["mm", "cm", "m", "km", "in", "ft", "usft", "mi"]
    );
    assert_eq!(Unit::of_name("metre"), None);
}

/// A decimal comma is a number's point when it is the number's one comma and there is no full stop.
#[test]
fn a_decimal_comma_is_read_as_the_point() {
    assert_eq!(
        steps("2500,123", Unit::Metre),
        steps("2500.123", Unit::Metre)
    );
    assert_eq!(steps("2500,123", Unit::Metre), Some(16_000_787_200));
    assert_eq!(steps("-12,5", Unit::Millimetre), Some(-80_000));
    assert_eq!(steps(",5", Unit::Millimetre), Some(3_200));
    assert_eq!(steps("1,5e3", Unit::Millimetre), Some(9_600_000));
    // Two commas, or a comma and a full stop, are not one number.
    assert_eq!(steps("1,234,5", Unit::Metre), None);
    assert_eq!(steps("1,234.5", Unit::Metre), None);
    assert_eq!(steps(",", Unit::Metre), None);
}

/// A value between two steps goes to the nearest, a half away from zero.
#[test]
fn a_value_between_steps_goes_to_the_nearest_a_half_away_from_zero() {
    // A step is 0.00015625 mm.
    assert_eq!(steps("0.00015625", Unit::Millimetre), Some(1));
    assert_eq!(steps("0.000078125", Unit::Millimetre), Some(1));
    assert_eq!(steps("-0.000078125", Unit::Millimetre), Some(-1));
    assert_eq!(steps("0.00007812", Unit::Millimetre), Some(0));
    assert_eq!(steps("-0.00007812", Unit::Millimetre), Some(0));
    assert_eq!(steps("0.000234375", Unit::Millimetre), Some(2));
    assert_eq!(steps("0.00023437", Unit::Millimetre), Some(1));
}

/// What is not a number, has more significant digits than a survey needs, or is past what a
/// length holds, is not read.
#[test]
fn what_is_not_a_number_in_reach_is_not_read() {
    for text in [
        "", " ", "-", "+", ".", "-.", "abc", "1.2.3", "1e", "1e+", "12a", "1,2,3", "1 2", "e5",
        "0x10", "--1", "1e1.5",
    ] {
        assert_eq!(steps(text, Unit::Metre), None, "{text:?}");
    }
    let most = "9".repeat(MOST_DIGITS);
    assert!(steps(&most, Unit::Millimetre).is_none(), "past a length");
    assert_eq!(steps(&format!("0.{most}"), Unit::Millimetre), Some(6_400));
    assert_eq!(steps(&format!("0.{most}9"), Unit::Millimetre), None);
    assert_eq!(steps("1e24", Unit::Millimetre), None, "past a length");
    assert_eq!(steps("1e-24", Unit::Millimetre), Some(0));
    assert_eq!(
        steps("1e-25", Unit::Millimetre),
        None,
        "the point moved too far"
    );
    assert_eq!(
        steps("1e25", Unit::Millimetre),
        None,
        "the point moved too far"
    );
    assert_eq!(steps("9e20", Unit::Metre), None, "past what a length holds");
    // The largest length a metre value can give, and one step past it.
    assert_eq!(
        steps("1441151880758.5584", Unit::Metre),
        Some(i64::MAX - 2_047)
    );
    assert_eq!(steps("1441151880759", Unit::Metre), None);
}
