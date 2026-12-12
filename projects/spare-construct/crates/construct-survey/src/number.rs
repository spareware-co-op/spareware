//! A number as a survey file writes it, read exactly to grid steps.
//!
//! What it promises: [`read`] takes the digits as written (a sign, digits with or without a point,
//! the point a full stop or a comma, an exponent) and gives the nearest grid step to that many of the unit, a half away from zero,
//! with whole-number arithmetic only; a number with more than [`MOST_DIGITS`] significant digits, or
//! past what a length holds, is not read. Every unit but the US survey foot is a whole number of
//! steps (a millimetre is 6,400), so a value written to the hundredth of a millimetre in any of
//! them is exact; a finer one is the nearest step, a 6,400th of a millimetre. [`of_double`] does the
//! same for a drawing's coordinate, a double, from its bits.
//!
//! Depends on construct-params' lengths. Nothing here is interim.

use construct_params::Length;

/// The most significant digits a number may have: a survey's coordinates to the micrometre across a
/// country have fifteen.
pub const MOST_DIGITS: usize = 24;

/// The furthest a number's point may move, an exponent and its places after the point together.
const MOST_POWER: u32 = 24;

/// A unit a survey's lengths are written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Unit {
    /// The millimetre.
    Millimetre,
    /// The centimetre.
    Centimetre,
    /// The metre.
    Metre,
    /// The kilometre.
    Kilometre,
    /// The inch, 25.4 mm.
    Inch,
    /// The international foot, 304.8 mm.
    Foot,
    /// The US survey foot, 1200/3937 m.
    SurveyFoot,
    /// The international mile, 1,609.344 m.
    Mile,
}

impl Unit {
    /// Every unit, in this order.
    pub const ALL: [Self; 8] = [
        Self::Millimetre,
        Self::Centimetre,
        Self::Metre,
        Self::Kilometre,
        Self::Inch,
        Self::Foot,
        Self::SurveyFoot,
        Self::Mile,
    ];

    /// Its short name: `mm`, `cm`, `m`, `km`, `in`, `ft`, `usft` or `mi`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Millimetre => "mm",
            Self::Centimetre => "cm",
            Self::Metre => "m",
            Self::Kilometre => "km",
            Self::Inch => "in",
            Self::Foot => "ft",
            Self::SurveyFoot => "usft",
            Self::Mile => "mi",
        }
    }

    /// The unit of a short name ([`Unit::name`]).
    #[must_use]
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|unit| unit.name() == name)
    }

    /// Grid steps in one of the unit, as a fraction: top, then bottom.
    const fn steps(self) -> (i128, i128) {
        match self {
            Self::Millimetre => (6_400, 1),
            Self::Centimetre => (64_000, 1),
            Self::Metre => (6_400_000, 1),
            Self::Kilometre => (6_400_000_000, 1),
            Self::Inch => (162_560, 1),
            Self::Foot => (1_950_720, 1),
            Self::SurveyFoot => (7_680_000_000, 3_937),
            Self::Mile => (10_299_801_600, 1),
        }
    }
}

/// The length `text` writes in `unit`, to the nearest grid step (a half away from zero); `None`
/// for text that is not a number, or one with more than [`MOST_DIGITS`] significant digits or past
/// what a length holds.
#[must_use]
pub fn read(text: &str, unit: Unit) -> Option<Length> {
    let text = text.trim();
    let (negative, body) = match text.as_bytes().first()? {
        b'-' => (true, text.get(1..)?),
        b'+' => (false, text.get(1..)?),
        _ => (false, text),
    };
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(at) => (
            body.get(..at)?,
            body.get(at.checked_add(1)?..)?.parse::<i64>().ok()?,
        ),
        None => (body, 0),
    };
    // A decimal comma, as a survey written where the comma is the point writes it: one comma and
    // no point.
    let comma = !mantissa.contains('.') && mantissa.matches(',').count() == 1;
    let point = if comma { ',' } else { '.' };
    let (whole, fraction) = mantissa.split_once(point).unwrap_or((mantissa, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    if !whole
        .bytes()
        .chain(fraction.bytes())
        .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let fraction = fraction.trim_end_matches('0');
    let digits: String = whole.chars().chain(fraction.chars()).collect();
    if digits.trim_start_matches('0').len() > MOST_DIGITS {
        return None;
    }
    let mut value: i128 = 0;
    for b in whole.bytes().chain(fraction.bytes()) {
        let digit = i128::from(b.checked_sub(b'0')?);
        value = value.checked_mul(10)?.checked_add(digit)?;
    }
    let power = exponent.checked_sub(i64::try_from(fraction.len()).ok()?)?;
    let shift = u32::try_from(power.unsigned_abs())
        .ok()
        .filter(|shift| *shift <= MOST_POWER)?;
    let ten = 10_i128.checked_pow(shift)?;
    let (per, over) = unit.steps();
    let mut top = value.checked_mul(per)?;
    let mut bottom = over;
    if power >= 0 {
        top = top.checked_mul(ten)?;
    } else {
        bottom = bottom.checked_mul(ten)?;
    }
    nearest(top, bottom, negative)
}

/// The length `value` of `unit` is, to the nearest grid step (a half away from zero), read exactly
/// from the double's own bits, never through float arithmetic; `None` for a value that is not
/// finite or is past what a length holds. A drawing's coordinates are doubles.
#[must_use]
pub fn of_double(value: f64, unit: Unit) -> Option<Length> {
    let bits = value.to_bits();
    let biased = bits.checked_shr(52)? & 0x7FF;
    let fraction = bits & 0x000F_FFFF_FFFF_FFFF;
    if biased == 0x7FF {
        return None;
    }
    // A double is a whole number times a power of two: the hidden bit and the exponent's bias.
    let (whole, power) = if biased == 0 {
        (fraction, -1_074_i64)
    } else {
        (
            fraction.checked_add(0x0010_0000_0000_0000)?,
            i64::try_from(biased).ok()?.checked_sub(1_075)?,
        )
    };
    let (per, over) = unit.steps();
    let mut top = i128::from(whole).checked_mul(per)?;
    let mut bottom = over;
    let shift = u32::try_from(power.unsigned_abs()).ok()?;
    if power >= 0 {
        top = top.checked_mul(2_i128.checked_pow(shift)?)?;
    } else {
        match 2_i128
            .checked_pow(shift)
            .and_then(|two| two.checked_mul(over))
        {
            Some(under) => bottom = under,
            // A bottom past 2^127 against a top under 2^86: far below half a step.
            None => return Some(Length::from_steps(0)),
        }
    }
    nearest(top, bottom, value.is_sign_negative())
}

/// The nearest whole number of steps to `top / bottom`, both not below zero, a half away from zero,
/// negated when `negative`.
fn nearest(top: i128, bottom: i128, negative: bool) -> Option<Length> {
    let quotient = top.checked_div(bottom)?;
    let remainder = top.checked_rem(bottom)?;
    let rounded = if remainder.checked_mul(2)? >= bottom {
        quotient.checked_add(1)?
    } else {
        quotient
    };
    let steps = if negative {
        rounded.checked_neg()?
    } else {
        rounded
    };
    i64::try_from(steps).ok().map(Length::from_steps)
}
