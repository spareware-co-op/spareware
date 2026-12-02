//! A fuzz target for the fill pattern table's stored form. It runs as a property test in `cargo
//! test`, and under libFuzzer with `cargo bolero test fill_bytes_never_panic --package
//! construct-styles`.
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

use bolero::check;
use construct_styles::FillPatternTable;

/// Any bytes at all are refused or read as a table that writes back to exactly those bytes:
/// reading never panics and a stored form has one spelling.
#[test]
fn fill_bytes_never_panic() {
    check!().for_each(|bytes: &[u8]| {
        if let Ok(table) = FillPatternTable::from_bytes(bytes) {
            assert_eq!(table.to_bytes().unwrap(), bytes);
        }
    });
}
