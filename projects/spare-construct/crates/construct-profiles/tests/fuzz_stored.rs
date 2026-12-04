//! Fuzz targets for the stored form. They run as property tests in `cargo test`, and under
//! libFuzzer with `cargo bolero test <name> --package construct-profiles`.

#![allow(
    clippy::unwrap_used,
    reason = "test code; the rules are for the crate's own code"
)]

use bolero::check;
use construct_profiles::Profile;

/// Any text at all is refused or read as a profile that writes back to exactly that text: reading
/// never panics and the stored form has one spelling.
#[test]
fn stored_profile_never_panics() {
    check!().for_each(|bytes: &[u8]| {
        let Ok(text) = std::str::from_utf8(bytes) else {
            return;
        };
        if let Ok(profile) = Profile::from_text(text) {
            assert_eq!(profile.to_text().unwrap(), text);
        }
    });
}
