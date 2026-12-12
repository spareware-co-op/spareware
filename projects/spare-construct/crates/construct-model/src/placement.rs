//! Where an element's shape sits ([`Placement`]): exactly, in the geometry kernel's grid steps
//! (1/6,400 mm), the unit every other Construct length is held in (note CON-A2-F3-P1). A snap
//! gives an exact point, and a placement rounded to whole millimetres would move a door, a join or
//! a host on an angled wall by up to half a millimetre.
//!
//! Stored two ways (FORMAT.md, "An element"), each read for ever:
//!
//! - `{"x": 1200, "y": 0, "z": 0}`, whole millimetres: every placement stored before grid steps,
//!   and every placement on whole millimetres since, so those records keep their bytes, and so
//!   their hashes, whenever they are written again;
//! - `{"q0": [7680032, 0, 0]}`, grid steps: a placement off the millimetre grid.
//!
//! A millimetre is exactly 6,400 steps, so the first is read exactly. A placement is held in 128
//! bits, so every millimetre count a record could hold (64 bits) is read exactly too; within the
//! kernel's limit each part fits 64 bits ([`Placement::steps`]).

use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Grid steps in a millimetre.
const STEPS_PER_MM: i128 = 6_400;

/// Where an element's shape sits within its level, in grid steps: along the model's x axis, along
/// its y axis, and up from the level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    x: i128,
    y: i128,
    z: i128,
}

/// A part in whole millimetres, exactly: a 64-bit count times 6,400 is under 2^77.
fn from_mm(mm: i64) -> i128 {
    i128::from(mm).saturating_mul(STEPS_PER_MM)
}

/// A part in whole millimetres, if it is on them and the count fits 64 bits.
fn whole_mm(steps: i128) -> Option<i64> {
    if steps.checked_rem(STEPS_PER_MM)? != 0 {
        return None;
    }
    i64::try_from(steps.checked_div(STEPS_PER_MM)?).ok()
}

impl Placement {
    /// The level's origin.
    pub const ORIGIN: Self = Self { x: 0, y: 0, z: 0 };

    /// At whole millimetres: exact, as a record stored in them is read.
    #[must_use]
    pub fn from_mm(x: i64, y: i64, z: i64) -> Self {
        Self {
            x: from_mm(x),
            y: from_mm(y),
            z: from_mm(z),
        }
    }

    /// At grid steps.
    #[must_use]
    pub fn from_steps(x: i64, y: i64, z: i64) -> Self {
        Self {
            x: i128::from(x),
            y: i128::from(y),
            z: i128::from(z),
        }
    }

    /// Its grid steps: x, y and up. None for one past 64 bits, which no placement within the
    /// kernel's limit is.
    #[must_use]
    pub fn steps(self) -> Option<[i64; 3]> {
        Some([
            i64::try_from(self.x).ok()?,
            i64::try_from(self.y).ok()?,
            i64::try_from(self.z).ok()?,
        ])
    }

    /// Its x in grid steps, within 64 bits ([`Placement::steps`]).
    #[must_use]
    pub fn x(self) -> Option<i64> {
        i64::try_from(self.x).ok()
    }

    /// Its y in grid steps, within 64 bits.
    #[must_use]
    pub fn y(self) -> Option<i64> {
        i64::try_from(self.y).ok()
    }

    /// How far up from its level, in grid steps, within 64 bits.
    #[must_use]
    pub fn z(self) -> Option<i64> {
        i64::try_from(self.z).ok()
    }

    /// In whole millimetres, when it is on them: what a record written before grid steps held.
    #[must_use]
    pub fn whole_mm(self) -> Option<[i64; 3]> {
        Some([whole_mm(self.x)?, whole_mm(self.y)?, whole_mm(self.z)?])
    }

    /// Moved by these grid steps along x, y and up. None past 128 bits.
    #[must_use]
    pub fn moved(self, [x, y, z]: [i64; 3]) -> Option<Self> {
        Some(Self {
            x: self.x.checked_add(i128::from(x))?,
            y: self.y.checked_add(i128::from(y))?,
            z: self.z.checked_add(i128::from(z))?,
        })
    }

    /// Where it is from `origin`: each part less `origin`'s. None past 128 bits.
    #[must_use]
    pub fn less(self, origin: Self) -> Option<Self> {
        Some(Self {
            x: self.x.checked_sub(origin.x)?,
            y: self.y.checked_sub(origin.y)?,
            z: self.z.checked_sub(origin.z)?,
        })
    }

    /// Where `at`, from this placement, is from this placement's own origin: each part plus
    /// `at`'s. None past 128 bits.
    #[must_use]
    pub fn plus(self, at: Self) -> Option<Self> {
        Some(Self {
            x: self.x.checked_add(at.x)?,
            y: self.y.checked_add(at.y)?,
            z: self.z.checked_add(at.z)?,
        })
    }

    /// The same, at another x in grid steps.
    #[must_use]
    pub fn with_x(self, x: i64) -> Self {
        Self {
            x: i128::from(x),
            ..self
        }
    }

    /// The same, at another y in grid steps.
    #[must_use]
    pub fn with_y(self, y: i64) -> Self {
        Self {
            y: i128::from(y),
            ..self
        }
    }

    /// The same, at another height in grid steps.
    #[must_use]
    pub fn with_z(self, z: i64) -> Self {
        Self {
            z: i128::from(z),
            ..self
        }
    }
}

/// The first spelling: whole millimetres, every field as the struct had them before grid steps,
/// in the same order, so its bytes are the same.
#[derive(Serialize)]
struct Millimetres {
    x: i64,
    y: i64,
    z: i64,
}

/// The second spelling: grid steps.
#[derive(Serialize)]
struct GridSteps {
    q0: [i128; 3],
}

impl Serialize for Placement {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.whole_mm() {
            Some([x, y, z]) => Millimetres { x, y, z }.serialize(serializer),
            None => GridSteps {
                q0: [self.x, self.y, self.z],
            }
            .serialize(serializer),
        }
    }
}

/// Reads either spelling. As before grid steps, a field it does not know is passed over, and the
/// millimetres may come as a list `[x, y, z]`.
struct Reader;

impl<'de> Visitor<'de> for Reader {
    type Value = Placement;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a placement: {x, y, z} in whole millimetres, or {q0: [x, y, z]} in grid steps")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Placement, A::Error> {
        let mut part = |n: usize| -> Result<i64, A::Error> {
            seq.next_element()?
                .ok_or_else(|| de::Error::invalid_length(n, &self))
        };
        let (x, y, z) = (part(0)?, part(1)?, part(2)?);
        Ok(Placement::from_mm(x, y, z))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Placement, A::Error> {
        let (mut x, mut y, mut z, mut q0) = (None, None, None, None);
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "x" => x = Some(map.next_value::<i64>()?),
                "y" => y = Some(map.next_value::<i64>()?),
                "z" => z = Some(map.next_value::<i64>()?),
                "q0" => q0 = Some(map.next_value::<[i128; 3]>()?),
                _ => {
                    map.next_value::<de::IgnoredAny>()?;
                }
            }
        }
        match (x, y, z, q0) {
            (Some(x), Some(y), Some(z), None) => Ok(Placement::from_mm(x, y, z)),
            (None, None, None, Some([x, y, z])) => Ok(Placement { x, y, z }),
            _ => Err(de::Error::custom(
                "a placement is {x, y, z} in whole millimetres or {q0: [x, y, z]} in grid steps, \
                 not both and not part of either",
            )),
        }
    }
}

impl<'de> Deserialize<'de> for Placement {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_struct("Placement", &["x", "y", "z", "q0"], Reader)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "test code; the rules are for the crate's own code"
    )]

    use super::Placement;

    fn read(text: &str) -> Result<Placement, serde_json::Error> {
        serde_json::from_str(text)
    }

    fn written(at: Placement) -> String {
        serde_json::to_string(&at).unwrap()
    }

    #[test]
    fn whole_millimetres_are_read_exactly_and_written_as_they_were() {
        // 1,200 mm is 7,680,000 steps; -50 mm is -320,000.
        let at = read(r#"{"x":1200,"y":-50,"z":0}"#).unwrap();
        assert_eq!(at.steps(), Some([7_680_000, -320_000, 0]));
        assert_eq!(at.whole_mm(), Some([1200, -50, 0]));
        assert_eq!(at, Placement::from_mm(1200, -50, 0));
        assert_eq!(written(at), r#"{"x":1200,"y":-50,"z":0}"#);
        // A whole number of millimetres given in steps is written in millimetres all the same.
        assert_eq!(
            written(Placement::from_steps(6_400, 0, -12_800)),
            r#"{"x":1,"y":0,"z":-2}"#
        );
        // A list, as the struct's reader took it, and a field it does not know, passed over.
        assert_eq!(read("[1,2,3]").unwrap(), Placement::from_mm(1, 2, 3));
        assert_eq!(
            read(r#"{"x":1,"y":2,"z":3,"note":"kept"}"#).unwrap(),
            Placement::from_mm(1, 2, 3)
        );
    }

    #[test]
    fn a_placement_off_the_millimetre_grid_is_written_in_steps_and_read_back() {
        // 1,200.005 mm along x is 7,680,032 steps.
        let at = Placement::from_steps(7_680_032, 0, 0);
        assert_eq!(at.whole_mm(), None);
        assert_eq!(written(at), r#"{"q0":[7680032,0,0]}"#);
        assert_eq!(read(r#"{"q0":[7680032,0,0]}"#).unwrap(), at);
        // Off in one part only is enough.
        assert_eq!(written(Placement::from_steps(0, 0, 1)), r#"{"q0":[0,0,1]}"#);
    }

    #[test]
    fn every_millimetre_count_a_record_could_hold_is_read_exactly() {
        let most = i64::MAX;
        let at = read(&format!(r#"{{"x":{most},"y":{},"z":0}}"#, i64::MIN)).unwrap();
        assert_eq!(at.whole_mm(), Some([most, i64::MIN, 0]));
        // Its steps are past 64 bits: none.
        assert_eq!(at.steps(), None);
        assert_eq!(
            written(at),
            format!(r#"{{"x":{most},"y":{},"z":0}}"#, i64::MIN)
        );
        // Steps past 64 bits are read, and written back the same.
        let far = r#"{"q0":[59029581035870565171201,0,0]}"#;
        assert_eq!(written(read(far).unwrap()), far);
    }

    #[test]
    fn a_placement_of_neither_spelling_or_both_is_refused() {
        for text in [
            r#"{"x":1,"y":2}"#,
            r#"{"x":1,"y":2,"z":3,"q0":[1,2,3]}"#,
            r#"{"q0":[1,2]}"#,
            r#"{"q0":[1,2,3],"z":3}"#,
            r#"{"x":1.5,"y":2,"z":3}"#,
            "[1,2]",
            "{}",
        ] {
            assert!(read(text).is_err(), "{text}");
        }
        // The refusal of something that is no placement at all says what one is.
        let words = read(r#""north""#).unwrap_err().to_string();
        assert!(
            words.contains(
                "a placement: {x, y, z} in whole millimetres, or {q0: [x, y, z]} in grid steps"
            ),
            "{words}"
        );
    }

    #[test]
    fn steps_moves_and_parts_are_exact() {
        let at = Placement::from_steps(1, -2, 3);
        assert_eq!(at.steps(), Some([1, -2, 3]));
        assert_eq!((at.x(), at.y(), at.z()), (Some(1), Some(-2), Some(3)));
        let other = Placement::from_steps(-7, 0, 0);
        assert_eq!((other.x(), other.y(), other.z()), (Some(-7), Some(0), Some(0)));
        assert_eq!(
            at.moved([10, 20, -30]),
            Some(Placement::from_steps(11, 18, -27))
        );
        assert_eq!(at.with_x(7), Placement::from_steps(7, -2, 3));
        assert_eq!(at.with_y(7), Placement::from_steps(1, 7, 3));
        assert_eq!(at.with_z(7), Placement::from_steps(1, -2, 7));
        assert_eq!(Placement::ORIGIN, Placement::from_mm(0, 0, 0));
        let by = Placement::from_steps(10, 20, 30);
        assert_eq!(at.plus(by), Some(Placement::from_steps(11, 18, 33)));
        assert_eq!(at.less(by), Some(Placement::from_steps(-9, -22, -27)));
        // Past 128 bits: none.
        let far = read(&format!(r#"{{"q0":[{},0,0]}}"#, i128::MAX)).unwrap();
        assert_eq!(far.moved([1, 0, 0]), None);
        assert_eq!(far.moved([0, 1, 0]).map(Placement::steps), Some(None));
        assert_eq!(far.plus(Placement::from_steps(1, 0, 0)), None);
        assert_eq!(far.less(Placement::from_steps(-1, 0, 0)), None);
    }
}
