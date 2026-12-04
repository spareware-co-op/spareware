//! Round profiles' corners on their circles. Interim (the interim register's round profile row):
//! a circle is a polygon of [`CORNERS`] corners, each the nearest grid step to its exact place on
//! the circle (construct-dimensions' whole-number trigonometry, its bound proved there), because
//! the kernel's facade extrudes polygons only. When the facade takes a circle as a profile's edge
//! (geom-solidcore already holds one), this module gives the circle itself and nothing else here
//! changes: the stored text holds the diameter or the radius, never the corners.
//!
//! Every quarter turn's corner is exact (on an axis through the centre), so a round profile's box
//! is exactly its diameter (or, for a quarter round, its radius) across.

use construct_dimensions::trig;

/// The corners of a whole circle: one every 7.5 degrees, so each quarter holds 12 edges.
pub const CORNERS: i64 = 48;

/// The corners in a quarter turn.
const QUARTER: i64 = 12;

/// The corner `k` of [`CORNERS`] on the circle of `radius` steps about `centre`, anticlockwise from
/// `+u`: the nearest step to its exact place. `None` past 64 bits.
fn corner(centre: [i64; 2], radius: i64, k: i64) -> Option<[i64; 2]> {
    let units = trig::FULL_TURN.checked_div(CORNERS)?.checked_mul(k)?;
    trig::point_at(centre, radius, units)
}

/// A circle of `radius` steps about the origin, anticlockwise from `+u`. `None` past 64 bits.
pub(crate) fn circle(radius: i64) -> Option<Vec<[i64; 2]>> {
    (0..CORNERS).map(|k| corner([0, 0], radius, k)).collect()
}

/// A quarter disc of `radius` steps about `centre`: the centre, then its arc from `+u` to `+v`,
/// anticlockwise. `None` past 64 bits.
pub(crate) fn quarter(centre: [i64; 2], radius: i64) -> Option<Vec<[i64; 2]>> {
    let mut ring = vec![centre];
    for k in 0..=QUARTER {
        ring.push(corner(centre, radius, k)?);
    }
    Some(ring)
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, reason = "test code")]
mod tests {
    use super::*;

    /// Each quarter turn's corner lies exactly on its axis, and every corner is within half a step
    /// of its circle on each axis.
    #[test]
    fn a_circles_corners() {
        let r = 160_000;
        let ring = circle(r).unwrap();
        assert_eq!(ring.len(), 48);
        assert_eq!(ring[0], [r, 0]);
        assert_eq!(ring[12], [0, r]);
        assert_eq!(ring[24], [-r, 0]);
        assert_eq!(ring[36], [0, -r]);
        // 45 degrees: r / sqrt 2 = 113137.08..., the nearest step.
        assert_eq!(ring[6], [113_137, 113_137]);
        for &[x, y] in &ring {
            let d = i128::from(x) * i128::from(x) + i128::from(y) * i128::from(y);
            let r2 = i128::from(r) * i128::from(r);
            // Each coordinate is the nearest step to its exact place, within half a step, so with
            // the exact place (X, Y) on the circle d - r^2 = 2(X ex + Y ey) + ex^2 + ey^2, at most
            // |X| + |Y| + 1/2 <= r sqrt 2 + 1/2 in size: under 2r + 1.
            assert!((d - r2).abs() < 2 * i128::from(r) + 1, "{x} {y}");
        }
    }

    /// A quarter disc starts at its centre and runs from `+u` to `+v`.
    #[test]
    fn a_quarter_disc() {
        let ring = quarter([-5, -5], 10).unwrap();
        assert_eq!(ring.len(), 14);
        assert_eq!(ring[0], [-5, -5]);
        assert_eq!(ring[1], [5, -5]);
        assert_eq!(ring[13], [-5, 5]);
    }
}
