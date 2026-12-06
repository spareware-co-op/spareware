//! The one list of profile kinds, in order. Each kind is its own file here implementing
//! [`Kind`]: a new kind is a new file, its `mod` line and its line in [`KINDS`], and nothing else
//! in this crate or any other names one (`kind.rs`'s header).

mod angle;
mod circle;
mod corner_angle;
mod corner_round;
mod corner_trapezoid;
mod corner_v;
mod hollow;
mod i;
mod own;
mod rectangle;
mod tee;

use crate::kind::{Field, Kind};

/// Every kind, in the order FORMAT.md's table gives them.
static KINDS: &[&dyn Kind] = &[
    &rectangle::Rectangle,
    &circle::Circle,
    &angle::Angle,
    &tee::Tee,
    &i::I,
    &hollow::Hollow,
    &own::Own,
    &corner_angle::CornerAngle,
    &corner_v::CornerV,
    &corner_trapezoid::CornerTrapezoid,
    &corner_round::CornerRound,
];

/// The kind whose word is `word`; none for a word no kind has.
pub(crate) fn named(word: &str) -> Option<&'static dyn Kind> {
    KINDS.iter().copied().find(|kind| kind.word() == word)
}

/// Every kind's word, in the list's order.
pub fn words() -> impl Iterator<Item = &'static str> {
    KINDS.iter().map(|kind| kind.word())
}

/// The name of the kind whose word is `word`, as a person reads it; none for a word no kind has.
#[must_use]
pub fn name_of(word: &str) -> Option<&'static str> {
    named(word).map(Kind::name)
}

/// The sizes the kind named `word` is given, in the order they are written; none for a word no
/// kind has.
#[must_use]
pub fn fields(word: &str) -> Option<&'static [Field]> {
    named(word).map(Kind::fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Every kind has a word of its own in lowercase words joined by hyphens, a name of its own
    /// as a person reads it, and sizes of their own names; a word no kind has finds nothing.
    #[test]
    fn every_kind_is_one_of_its_own() {
        let mut seen = BTreeSet::new();
        for word in words() {
            assert!(seen.insert(word), "{word} twice");
            assert!(!word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase() || c == '-'));
            let fields = fields(word).unwrap();
            let names: BTreeSet<&str> = fields.iter().map(|f| f.name).collect();
            assert!(!fields.is_empty() && names.len() == fields.len(), "{word}");
            assert!(!names.contains("shape"), "{word}");
        }
        assert_eq!(seen.len(), KINDS.len());
        let names: BTreeSet<&str> = words().map(|word| name_of(word).unwrap()).collect();
        assert_eq!(names.len(), KINDS.len(), "each kind's name is its own");
        for name in &names {
            assert!(name.starts_with(|c: char| c.is_ascii_uppercase()), "{name}");
            assert!(!name.contains('-'), "{name} is words, not a word");
        }
        assert_eq!(name_of("i"), Some("I section"));
        assert_eq!(name_of("own"), Some("Own outline"));
        assert_eq!(name_of("corner-angle"), Some("Corner angle"));
        assert!(name_of("oval").is_none());
        assert!(named("oval").is_none());
        assert!(fields("").is_none());
    }
}
