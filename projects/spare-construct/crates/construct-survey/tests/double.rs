//! A drawing's coordinate, a double, read exactly from its bits to grid steps (src/number.rs).

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_params::Length;
use construct_survey::Unit;
use construct_survey::number::{of_double, read};

fn steps(value: f64, unit: Unit) -> Option<i64> {
    of_double(value, unit).map(Length::steps)
}

/// A double is the nearest step to the number its bits hold, in each unit: what the digits a
/// person would write for it read to, so a drawing and a survey of the same place agree.
#[test]
fn a_double_reads_to_the_nearest_step_of_what_its_bits_hold() {
    assert_eq!(steps(1.5, Unit::Metre), Some(9_600_000));
    assert_eq!(steps(-1.5, Unit::Metre), Some(-9_600_000));
    // 0.1 is a little over a tenth in binary; the nearest step is the tenth's.
    assert_eq!(steps(0.1, Unit::Metre), Some(640_000));
    assert_eq!(steps(12.345, Unit::Millimetre), Some(79_008));
    assert_eq!(steps(3_937.0, Unit::SurveyFoot), Some(7_680_000_000));
    for unit in Unit::ALL {
        assert_eq!(of_double(1.0, unit), read("1", unit), "{unit:?}");
        assert_eq!(of_double(2.5, unit), read("2.5", unit), "{unit:?}");
    }
    // A country's coordinates to the millimetre, as a drawing holds them.
    for (value, text) in [
        (1_757_000.123, "1757000.123"),
        (5_920_010.007, "5920010.007"),
        (-36.848_461, "-36.848461"),
    ] {
        assert_eq!(
            of_double(value, Unit::Metre),
            read(text, Unit::Metre),
            "{text}"
        );
    }
}

/// A double exactly half way between two steps goes away from zero; one a hair under goes down.
#[test]
fn a_double_half_way_between_steps_goes_away_from_zero() {
    // 2^-11 ft is 952.5 steps exactly.
    let half = 1.0 / 2_048.0;
    assert_eq!(steps(half, Unit::Foot), Some(953));
    assert_eq!(steps(-half, Unit::Foot), Some(-953));
    let under = f64::from_bits(half.to_bits() - 1);
    assert_eq!(steps(under, Unit::Foot), Some(952));
    let over = f64::from_bits(half.to_bits() + 1);
    assert_eq!(steps(over, Unit::Foot), Some(953));
}

/// A value too small for a step is zero, however small: a subnormal one, a negative zero.
#[test]
fn a_double_far_under_a_step_is_zero() {
    assert_eq!(steps(1e-300, Unit::Kilometre), Some(0));
    assert_eq!(steps(-1e-300, Unit::Kilometre), Some(0));
    assert_eq!(steps(f64::from_bits(1), Unit::Kilometre), Some(0));
    assert_eq!(steps(-0.0, Unit::Metre), Some(0));
    assert_eq!(steps(0.0, Unit::Metre), Some(0));
    // A third of a step, and two thirds of one.
    assert_eq!(steps(1.0 / 19_200.0, Unit::Millimetre), Some(0));
    assert_eq!(steps(2.0 / 19_200.0, Unit::Millimetre), Some(1));
}

/// What is not finite, or past what a length holds, is not read.
#[test]
fn a_double_past_a_length_or_not_finite_is_not_read() {
    assert_eq!(steps(f64::NAN, Unit::Metre), None);
    assert_eq!(steps(f64::INFINITY, Unit::Metre), None);
    assert_eq!(steps(f64::NEG_INFINITY, Unit::Metre), None);
    assert_eq!(steps(1e300, Unit::Millimetre), None);
    assert_eq!(steps(f64::MAX, Unit::Millimetre), None);
    assert_eq!(steps(1e13, Unit::Metre), None);
    assert_eq!(steps(1e12, Unit::Metre), Some(6_400_000_000_000_000_000));
    // 2^52 and 2^53 m, whole numbers with no fraction bits left: past a length either way.
    assert_eq!(steps(4_503_599_627_370_496.0, Unit::Millimetre), None);
    assert_eq!(steps(1_048_576.0, Unit::Metre), Some(6_710_886_400_000));
}
