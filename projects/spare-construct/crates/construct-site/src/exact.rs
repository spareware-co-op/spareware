//! Exact fractions of whole numbers for the site's cuts (job 14.16): a place along a line where an
//! edge crosses it, and an elevation there, compared and rounded with no float.
//!
//! What it promises: a [`Ratio`] is `n / d` with `d` above zero; comparing two multiplies each
//! numerator by the other's denominator in 128 bits, which the callers keep in reach (a place
//! along a line: `|n|` within 2^83 and `d` within 2^41, so each product is within 2^124). Every
//! step is checked: `None` past 128 bits, never a wrong answer.
//!
//! Depends on nothing. Nothing here is interim.

use std::cmp::Ordering;

/// `n / d`, `d` above zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ratio {
    /// The numerator.
    pub(crate) n: i128,
    /// The denominator, above zero.
    pub(crate) d: i128,
}

impl Ratio {
    /// `n / d`; `None` for a zero denominator or past 128 bits.
    pub(crate) fn new(n: i128, d: i128) -> Option<Self> {
        match d.cmp(&0) {
            Ordering::Greater => Some(Self { n, d }),
            Ordering::Less => Some(Self {
                n: n.checked_neg()?,
                d: d.checked_neg()?,
            }),
            Ordering::Equal => None,
        }
    }

    /// The whole number `v`.
    pub(crate) fn whole(v: i64) -> Self {
        Self {
            n: i128::from(v),
            d: 1,
        }
    }

    /// How `self` stands to `other`; `None` past 128 bits.
    pub(crate) fn order(self, other: Self) -> Option<Ordering> {
        let left = self.n.checked_mul(other.d)?;
        let right = other.n.checked_mul(self.d)?;
        Some(left.cmp(&right))
    }

    /// The greatest whole number at or below it; `None` beyond 64 bits.
    pub(crate) fn floor(self) -> Option<i64> {
        i64::try_from(self.n.div_euclid(self.d)).ok()
    }

    /// The least whole number at or above it; `None` beyond 64 bits.
    pub(crate) fn ceil(self) -> Option<i64> {
        let below = self.n.div_euclid(self.d);
        let up = if self.n.rem_euclid(self.d) == 0 {
            below
        } else {
            below.checked_add(1)?
        };
        i64::try_from(up).ok()
    }

    /// The nearest whole number, a half to the even one; `None` beyond 64 bits.
    pub(crate) fn nearest(self) -> Option<i64> {
        let below = self.n.div_euclid(self.d);
        let twice = self.n.rem_euclid(self.d).checked_mul(2)?;
        let up = match twice.cmp(&self.d) {
            Ordering::Greater => true,
            Ordering::Equal => below.rem_euclid(2) == 1,
            Ordering::Less => false,
        };
        i64::try_from(if up { below.checked_add(1)? } else { below }).ok()
    }
}
