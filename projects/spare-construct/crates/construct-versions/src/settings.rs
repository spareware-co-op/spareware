//! A model's two settings for its automatic versions, and what a command may set them to.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The quiet gap a model starts with, in minutes.
pub const DEFAULT_GAP_MINUTES: u32 = 15;
/// The count of edits a model starts with.
pub const DEFAULT_COUNT: u32 = 200;
/// The longest quiet gap that can be set: a day.
pub const MAX_GAP_MINUTES: u32 = 1_440;
/// The largest count of edits that can be set.
pub const MAX_COUNT: u32 = 10_000;

const MS_PER_MINUTE: u64 = 60_000;

/// When a model's edits make an automatic version. Either rule is off at 0; with both off a
/// model has only the versions people name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Minutes of quiet in a model's edits that end a stretch of work: the model as it stood
    /// before the edit that broke the quiet is a version. 0 is off.
    pub gap_minutes: u32,
    /// Edits since the last version of the model, of any kind, that make the model as it stands
    /// after the last of them a version. 0 is off.
    pub count: u32,
}

impl Settings {
    /// What a model has until a person sets it.
    pub const DEFAULT: Self = Self {
        gap_minutes: DEFAULT_GAP_MINUTES,
        count: DEFAULT_COUNT,
    };

    /// The quiet gap in milliseconds, the unit of the log's times.
    #[must_use]
    pub fn gap_ms(&self) -> u64 {
        u64::from(self.gap_minutes).saturating_mul(MS_PER_MINUTE)
    }

    /// Reads the numbers of a settings entry of the log as they were written: `gap_minutes` and
    /// `count`, both whole numbers, and nothing checked beyond that. The command checked them
    /// when it was ordered (`from_args`), under the rules of that day; a rule that changes later
    /// (a larger [`MAX_COUNT`], say) must not change what an old entry set, so the fold reads
    /// them with this. A number past what a `u32` holds is read as the largest. `None` when
    /// either is missing or is not a whole number.
    #[must_use]
    pub fn as_written(args: &Value) -> Option<Self> {
        let whole = |key: &str| -> Option<u32> {
            let number = args.get(key).and_then(Value::as_u64)?;
            Some(u32::try_from(number).unwrap_or(u32::MAX))
        };
        Some(Self {
            gap_minutes: whole("gap_minutes")?,
            count: whole("count")?,
        })
    }

    /// Reads the arguments of a settings command: `gap_minutes` and `count`, both whole numbers
    /// in range.
    ///
    /// # Errors
    ///
    /// What is wrong with them, in words a person can act on.
    pub fn from_args(args: &Value) -> Result<Self, String> {
        let read = |key: &str| -> Option<u64> { args.get(key).and_then(Value::as_u64) };
        let (Some(gap), Some(count)) = (read("gap_minutes"), read("count")) else {
            return Err(format!(
                "Automatic versions are set by two whole numbers: the quiet gap in minutes (0 to {MAX_GAP_MINUTES}) and the number of edits (0 to {MAX_COUNT}). 0 turns a rule off."
            ));
        };
        if args.as_object().is_some_and(|object| object.len() != 2) {
            return Err("Automatic versions are set by the quiet gap and the number of edits, and nothing else.".to_owned());
        }
        let gap_minutes = u32::try_from(gap)
            .ok()
            .filter(|gap| *gap <= MAX_GAP_MINUTES)
            .ok_or_else(|| {
                format!("The quiet gap is a whole number of minutes from 0 to {MAX_GAP_MINUTES}; 0 turns it off.")
            })?;
        let count = u32::try_from(count)
            .ok()
            .filter(|count| *count <= MAX_COUNT)
            .ok_or_else(|| {
                format!(
                    "The number of edits is a whole number from 0 to {MAX_COUNT}; 0 turns it off."
                )
            })?;
        Ok(Self { gap_minutes, count })
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::DEFAULT
    }
}
