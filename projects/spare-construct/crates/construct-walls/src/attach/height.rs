//! A height over a wall's plan (job 28.4): what a wall's top or base is at each point of its plan
//! where it is attached. One height everywhere, as a flat floor's underside gives, or a plane, as
//! a pitched roof's underside gives (construct-standard 02-walls, read from the other program,
//! 2027, 12 Dec 2026: a wall's top attached to a sloped roof is one sloped face lying exactly in
//! the roof's underside plane, sloping across the wall's thickness and along its length, never
//! steps).
//!
//! A plane is held as three grid points on it, so it is exact and is stored as lengths. Every
//! height it gives at a plan point is an exact fraction and is compared exactly; a corner's height
//! is rounded once to the grid, a half away from zero, by the joins' own rule
//! ([`crate::joins::exact`]), so two parts that share a corner share its height. Where two
//! heights are the same is an exact line of the plan ([`Height::meeting`]).

#![allow(
    clippy::arithmetic_side_effects,
    reason = "arbitrary-precision whole numbers and fractions, which never overflow; each division's \
              divisor is checked beside it, and every answer is checked back into the grid"
)]

use crate::joins::exact::nearest;
use crate::joins::plan::P;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

/// A height over a wall's plan, in grid steps up from the wall's base.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Height {
    /// One height everywhere.
    Flat(i64),
    /// The plane through three points `[x, y, z]` whose plan points are not on one line (made by
    /// [`Height::plane`], which refuses an upright plane).
    Plane([[i64; 3]; 3]),
}

/// A height as `(p + q x + r y) / s` at a plan point `(x, y)`, `s` above zero.
struct Linear {
    p: BigInt,
    q: BigInt,
    r: BigInt,
    s: BigInt,
}

impl Height {
    /// The plane through `points`, or `None` when their plan points lie on one line: an upright
    /// plane gives no height.
    #[must_use]
    pub fn plane(points: [[i64; 3]; 3]) -> Option<Self> {
        let height = Self::Plane(points);
        height.linear().map(|_| height)
    }

    /// Its one height, when it is flat.
    #[must_use]
    pub const fn flat(self) -> Option<i64> {
        match self {
            Self::Flat(h) => Some(h),
            Self::Plane(_) => None,
        }
    }

    fn linear(&self) -> Option<Linear> {
        match *self {
            Self::Flat(h) => Some(Linear {
                p: BigInt::from(h),
                q: BigInt::zero(),
                r: BigInt::zero(),
                s: BigInt::one(),
            }),
            Self::Plane([a, b, c]) => {
                let big = |v: i64| BigInt::from(v);
                let less = |m: [i64; 3], n: [i64; 3]| {
                    m.map(big).into_iter().zip(n.map(big)).map(|(x, y)| x - y)
                };
                let u: Vec<BigInt> = less(b, a).collect();
                let v: Vec<BigInt> = less(c, a).collect();
                let (Some(ux), Some(uy), Some(uz), Some(vx), Some(vy), Some(vz)) =
                    (u.first(), u.get(1), u.get(2), v.first(), v.get(1), v.get(2))
                else {
                    return None;
                };
                // The normal u x v; the plane is n . (X - a) = 0.
                let nx = uy * vz - uz * vy;
                let ny = uz * vx - ux * vz;
                let nz = ux * vy - uy * vx;
                if nz.is_zero() {
                    return None;
                }
                let [ax, ay, az] = a.map(big);
                // z = (az nz + nx ax + ny ay - nx x - ny y) / nz
                let p = &az * &nz + &nx * &ax + &ny * &ay;
                let sign = if nz.is_negative() {
                    -BigInt::one()
                } else {
                    BigInt::one()
                };
                Some(Linear {
                    p: p * &sign,
                    q: -nx * &sign,
                    r: -ny * &sign,
                    s: nz * &sign,
                })
            }
        }
    }

    /// Its exact height at the plan point `[x, y]` given `times` over (an inner point of a cell is
    /// given three times over, so it is whole).
    pub(crate) fn at_times(&self, [x, y]: [i128; 2], times: i64) -> Option<BigRational> {
        let line = self.linear()?;
        let t = BigInt::from(times);
        let den = &line.s * &t;
        if den.is_zero() {
            return None;
        }
        let num = &line.p * &t + &line.q * BigInt::from(x) + &line.r * BigInt::from(y);
        Some(BigRational::new(num, den))
    }

    /// Its exact height at the grid point `p`.
    #[must_use]
    pub fn at(&self, [x, y]: P) -> Option<BigRational> {
        self.at_times([i128::from(x), i128::from(y)], 1)
    }

    /// Its exact height at the exact plan point `(x, y)`, such as where a wall's location line
    /// crosses a part's side.
    #[must_use]
    pub fn at_exact(&self, x: &BigRational, y: &BigRational) -> Option<BigRational> {
        let line = self.linear()?;
        let whole = |v: BigInt| BigRational::from_integer(v);
        Some((whole(line.p) + whole(line.q) * x + whole(line.r) * y) / whole(line.s))
    }

    /// Its height at the grid point `p` rounded once to the grid, a half away from zero: a part's
    /// corner there. `None` beyond the grid.
    #[must_use]
    pub fn corner(&self, [x, y]: P) -> Option<i64> {
        let line = self.linear()?;
        let num = &line.p + &line.q * BigInt::from(x) + &line.r * BigInt::from(y);
        nearest(&num, &line.s)
    }

    /// The plan line where it and `other` are the same height, as `[a, b, c]` of
    /// `a x + b y + c = 0`; `None` where they never are or always are (parallel or the same).
    pub(crate) fn meeting(&self, other: &Self) -> Option<[BigInt; 3]> {
        let (one, two) = (self.linear()?, other.linear()?);
        let a = &one.q * &two.s - &two.q * &one.s;
        let b = &one.r * &two.s - &two.r * &one.s;
        if a.is_zero() && b.is_zero() {
            return None;
        }
        let c = &one.p * &two.s - &two.p * &one.s;
        Some([a, b, c])
    }

    /// The same height with every coordinate of its points mapped by `f` (a change of units, which
    /// scales all three alike, or a move); `None` where `f` fails or leaves an upright plane.
    pub fn map(self, f: impl Fn(i64) -> Option<i64>) -> Option<Self> {
        match self {
            Self::Flat(h) => Some(Self::Flat(f(h)?)),
            Self::Plane(points) => {
                let mut out = [[0_i64; 3]; 3];
                for (o, p) in out.iter_mut().zip(points) {
                    for (oc, pc) in o.iter_mut().zip(p) {
                        *oc = f(pc)?;
                    }
                }
                Self::plane(out)
            }
        }
    }

    /// The same height `by` higher everywhere (a layer extended past its wall's top or base by
    /// an extension distance); `None` beyond the integers.
    #[must_use]
    pub fn raised(self, by: i64) -> Option<Self> {
        match self {
            Self::Flat(h) => h.checked_add(by).map(Self::Flat),
            Self::Plane(points) => {
                let mut out = points;
                for point in &mut out {
                    point[2] = point[2].checked_add(by)?;
                }
                Some(Self::Plane(out))
            }
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests, on small known numbers"
)]
mod tests {
    use super::*;

    const MM: i64 = 6400;

    fn mm3(x: i64, y: i64, z: i64) -> [i64; 3] {
        [x * MM, y * MM, z * MM]
    }

    #[test]
    fn a_height_at_an_exact_point_is_the_plane_there() {
        let roof = Height::plane([
            mm3(0, -7000, 3000),
            mm3(6000, -7000, 3000),
            mm3(0, -5000, 4000),
        ])
        .unwrap();
        let half = |n: i64| BigRational::new(BigInt::from(n), BigInt::from(2));
        // Halfway up the slope's first 1000 mm: 250 mm higher, whatever x.
        assert_eq!(
            roof.at_exact(&half(7 * MM), &half(-13_000 * MM)),
            Some(BigRational::from_integer(BigInt::from(3250 * MM)))
        );
        assert_eq!(
            Height::Flat(5).at_exact(&half(1), &half(3)),
            Some(BigRational::from_integer(BigInt::from(5)))
        );
    }

    #[test]
    fn a_plane_gives_exact_heights_and_rounds_a_corner_once() {
        // Rising 1 in 2 toward +y from z 3000 at y -7000.
        let roof = Height::plane([
            mm3(0, -7000, 3000),
            mm3(6000, -7000, 3000),
            mm3(0, -5000, 4000),
        ])
        .unwrap();
        assert_eq!(roof.corner([0, -5825 * MM]), Some(3587 * MM + MM / 2));
        assert_eq!(
            roof.corner([123 * MM, -5725 * MM]),
            Some(3637 * MM + MM / 2)
        );
        assert_eq!(
            roof.at([0, -7001 * MM]).unwrap(),
            BigRational::from_integer(BigInt::from(2999 * MM + MM / 2))
        );
        // A height a third of a step past a whole step rounds down; two thirds, up; a half, away from zero.
        let third = Height::plane([[0, 0, 0], [3, 0, 0], [0, 3, 1]]).unwrap();
        assert_eq!(third.corner([0, 1]), Some(0));
        assert_eq!(third.corner([0, 2]), Some(1));
        let half = Height::plane([[0, 0, 0], [2, 0, 0], [0, 2, 1]]).unwrap();
        assert_eq!(half.corner([0, 1]), Some(1));
        assert_eq!(half.corner([0, -1]), Some(-1));
        assert_eq!(Height::Flat(7).corner([5, 9]), Some(7));
    }

    #[test]
    fn an_upright_plane_is_refused() {
        assert_eq!(
            Height::plane([mm3(0, 0, 0), mm3(1000, 0, 0), mm3(2000, 0, 500)]),
            None
        );
        assert_eq!(
            Height::plane([mm3(0, 0, 0), mm3(0, 0, 500), mm3(0, 1000, 0)]),
            None
        );
    }

    #[test]
    fn where_two_heights_meet_is_an_exact_line() {
        let up = Height::plane([mm3(0, 0, 1000), mm3(100, 0, 1000), mm3(0, 6000, 4000)]).unwrap();
        let down = Height::plane([mm3(0, 0, 4000), mm3(100, 0, 4000), mm3(0, 6000, 1000)]).unwrap();
        let [a, b, c] = up.meeting(&down).unwrap();
        // The line y = 3000 mm.
        assert!(a.is_zero());
        assert_eq!(-c / b, BigInt::from(3000 * MM));
        let [a, b, c] = up.meeting(&Height::Flat(2500 * MM)).unwrap();
        assert!(a.is_zero());
        assert_eq!(-c / b, BigInt::from(3000 * MM));
        assert_eq!(up.meeting(&up), None);
        assert_eq!(Height::Flat(5).meeting(&Height::Flat(6)), None);
    }

    #[test]
    fn a_change_of_units_keeps_the_plane() {
        let roof = Height::plane([
            mm3(0, -7000, 3000),
            mm3(6000, -7000, 3000),
            mm3(0, -5000, 4000),
        ])
        .unwrap();
        let halved = roof.map(|v| v.checked_div(2)).unwrap();
        assert_eq!(
            halved.corner([0, -5825 * MM / 2]),
            Some(3587 * MM / 2 + MM / 4)
        );
        assert_eq!(
            Height::Flat(10).map(|v| v.checked_mul(3)),
            Some(Height::Flat(30))
        );
        assert_eq!(roof.map(|_| None), None);
    }

    #[test]
    fn a_raised_height_is_higher_everywhere() {
        assert_eq!(Height::Flat(10).raised(-25), Some(Height::Flat(-15)));
        assert_eq!(Height::Flat(i64::MAX).raised(1), None);
        let roof =
            Height::plane([mm3(0, 0, 3000), mm3(6000, 0, 3000), mm3(0, 2000, 4000)]).unwrap();
        let up = roof.raised(400 * MM).unwrap();
        for at in [[0, 0], [6000 * MM, 1000 * MM], [-3000 * MM, 2000 * MM]] {
            assert_eq!(up.corner(at), roof.corner(at).map(|h| h + 400 * MM));
        }
        let top = Height::Plane([[0, 0, i64::MAX], [1, 0, 0], [0, 1, 0]]);
        assert_eq!(top.raised(1), None);
    }
}
