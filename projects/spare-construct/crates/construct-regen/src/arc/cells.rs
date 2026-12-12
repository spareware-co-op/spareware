//! A curved wall's pieces cut round its openings: each piece of a layer (a convex polygon of grid
//! points) is cut by every opening's two jamb lines into the parts before, inside and after the
//! opening, and each part inside one is cut in height into the cells under and over it. No
//! subtraction is made: every corner is a grid point, where a jamb line crosses a piece's edge
//! the true crossing rounded once to the nearest step, so the engine meshes every vertex. Both the
//! kernel's builder and the wall's quantities read the cells from here, so what is counted is
//! what is built.
//!
//! A jamb line is the line through two grid points, the opening's jamb on the wall's two finish
//! faces as its frame puts them ([`super::ArcWall::tangent_wall`]): square to the arc at the
//! opening's middle, so the opening's jambs are parallel, as a straight door's frame is.
//!
//! Pure and exact: whole numbers, every product within 128 bits (coordinates are within the
//! kernel's grid, `2^40` steps). Nothing here is interim but the pieces it is handed.

use construct_model::geometry::GeometryError;

fn fault(code: &str, message: impl Into<String>) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message: message.into(),
    }
}

/// Twice the signed area of a plan ring, positive when it runs anticlockwise from above.
#[must_use]
pub fn area_twice(ring: &[[i64; 2]]) -> i128 {
    ring.iter()
        .enumerate()
        .map(|(i, a)| {
            let next = i.checked_add(1).and_then(|n| n.checked_rem(ring.len()));
            let b = next.and_then(|n| ring.get(n)).copied().unwrap_or(*a);
            i128::from(a[0])
                .saturating_mul(i128::from(b[1]))
                .saturating_sub(i128::from(a[1]).saturating_mul(i128::from(b[0])))
        })
        .fold(0_i128, i128::saturating_add)
}

/// A piece cut in two: the part behind a line and the part ahead of it, each if any.
pub type Halves = (Option<Vec<[i64; 2]>>, Option<Vec<[i64; 2]>>);

/// A line through two grid points, with the side that is ahead of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Jamb {
    /// A point on it.
    pub a: [i64; 2],
    /// Another.
    pub b: [i64; 2],
    /// A direction that points ahead of it: a point `p` is ahead when `p - a` points this side.
    pub ahead: [i64; 2],
}

fn less(a: [i64; 2], b: [i64; 2]) -> [i128; 2] {
    [
        i128::from(a[0]).saturating_sub(i128::from(b[0])),
        i128::from(a[1]).saturating_sub(i128::from(b[1])),
    ]
}

fn cross(a: [i128; 2], b: [i128; 2]) -> i128 {
    a[0].saturating_mul(b[1])
        .saturating_sub(a[1].saturating_mul(b[0]))
}

impl Jamb {
    /// Which side of the line `p` is on: above zero ahead, below zero behind, zero on it.
    fn side(&self, p: [i64; 2]) -> i128 {
        let along = less(self.b, self.a);
        let sign = cross(
            along,
            [i128::from(self.ahead[0]), i128::from(self.ahead[1])],
        )
        .signum();
        cross(along, less(p, self.a)).saturating_mul(sign).signum()
    }

    /// Whether `p` is strictly ahead of it.
    #[must_use]
    pub fn is_ahead(&self, p: [i64; 2]) -> bool {
        self.side(p) > 0
    }

    /// Whether `p` is on it.
    #[must_use]
    pub fn on(&self, p: [i64; 2]) -> bool {
        self.side(p) == 0
    }

    /// Whether `p` is within `slack` steps of it.
    #[must_use]
    pub fn on_or_near(&self, p: [i64; 2], slack: i64) -> bool {
        let along = less(self.b, self.a);
        let c = cross(along, less(p, self.a));
        let dd = along[0]
            .saturating_mul(along[0])
            .saturating_add(along[1].saturating_mul(along[1]));
        let s = i128::from(slack);
        c.saturating_mul(c) <= s.saturating_mul(s).saturating_mul(dd)
    }

    /// Where it crosses the edge from `p` to `q`, the nearest grid point; `None` when the edge
    /// runs along it.
    #[must_use]
    pub fn cross(&self, p: [i64; 2], q: [i64; 2]) -> Option<[i64; 2]> {
        self.crossing(p, q)
    }

    /// Where it crosses the edge from `p` to `q` (on opposite sides), the nearest grid point.
    fn crossing(&self, p: [i64; 2], q: [i64; 2]) -> Option<[i64; 2]> {
        let along = less(self.b, self.a);
        let (sp, sq) = (cross(along, less(p, self.a)), cross(along, less(q, self.a)));
        let den = sp.checked_sub(sq)?;
        if den == 0 {
            return None;
        }
        // p + (q - p) sp / (sp - sq): each product is under 2^41 x 2^83.
        let d = less(q, p);
        let at = |c: i64, dc: i128| -> Option<i64> {
            let n = dc.checked_mul(sp)?;
            let (size, negative) = (n.checked_abs()?, (n < 0) != (den < 0));
            let den = den.checked_abs()?;
            let rounded = size
                .checked_mul(2)?
                .checked_add(den)?
                .checked_div(den.checked_mul(2)?)?;
            let step = if negative {
                rounded.checked_neg()?
            } else {
                rounded
            };
            i64::try_from(i128::from(c).checked_add(step)?).ok()
        };
        Some([at(p[0], d[0])?, at(p[1], d[1])?])
    }

    /// `piece`, a convex polygon, cut by the line: the part behind it and the part ahead, each
    /// `None` when there is nothing of the piece on that side (a part of less than a step's width,
    /// rounded to nothing, is none).
    #[must_use]
    pub fn split(&self, piece: &[[i64; 2]]) -> Halves {
        let sides: Vec<i128> = piece.iter().map(|&p| self.side(p)).collect();
        if sides.iter().all(|&s| s <= 0) {
            return (Some(piece.to_vec()), None);
        }
        if sides.iter().all(|&s| s >= 0) {
            return (None, Some(piece.to_vec()));
        }
        let (mut behind, mut ahead) = (Vec::new(), Vec::new());
        let n = piece.len();
        for i in 0..n {
            let next = i.checked_add(1).and_then(|j| j.checked_rem(n)).unwrap_or(0);
            let (Some(&p), Some(&q), Some(&sp), Some(&sq)) =
                (piece.get(i), piece.get(next), sides.get(i), sides.get(next))
            else {
                continue;
            };
            if sp <= 0 {
                behind.push(p);
            }
            if sp >= 0 {
                ahead.push(p);
            }
            if sp.saturating_mul(sq) < 0
                && let Some(c) = self.crossing(p, q)
            {
                behind.push(c);
                ahead.push(c);
            }
        }
        (tidy(behind), tidy(ahead))
    }
}

/// A ring without repeated corners or corners in line with their neighbours, counter-clockwise;
/// `None` when nothing with an area is left.
fn tidy(ring: Vec<[i64; 2]>) -> Option<Vec<[i64; 2]>> {
    let mut out: Vec<[i64; 2]> = Vec::with_capacity(ring.len());
    for p in ring {
        if out.last() != Some(&p) {
            out.push(p);
        }
    }
    while out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    let mut changed = true;
    while changed && out.len() >= 3 {
        changed = false;
        let n = out.len();
        for i in 0..n {
            let prev = i
                .checked_add(n)
                .and_then(|j| j.checked_sub(1))
                .and_then(|j| j.checked_rem(n))
                .unwrap_or(0);
            let next = i.checked_add(1).and_then(|j| j.checked_rem(n)).unwrap_or(0);
            let (Some(&a), Some(&b), Some(&c)) = (out.get(prev), out.get(i), out.get(next)) else {
                continue;
            };
            if cross(less(b, a), less(c, b)) == 0 {
                out.remove(i);
                changed = true;
                break;
            }
        }
    }
    if out.len() < 3 {
        return None;
    }
    let area = area_twice(&out);
    if area == 0 {
        return None;
    }
    if area < 0 {
        out.reverse();
    }
    Some(out)
}

/// An opening's place in a curved wall: its two jambs, in the order the wall is walked, and its
/// foot and head up from the wall's base, all in one grid's steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    /// Its first jamb, walking the wall from its start; the opening is ahead of it.
    pub before: Jamb,
    /// Its second jamb; the opening is behind it.
    pub after: Jamb,
    /// Its foot, up from the wall's base.
    pub foot: i64,
    /// Its head.
    pub head: i64,
}

/// One cell of a layer: its corners in plan, counter-clockwise, and the heights it runs between.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    /// Its corners.
    pub corners: Vec<[i64; 2]>,
    /// Its foot, up from the wall's base.
    pub foot: i64,
    /// Its head.
    pub head: i64,
}

/// The cells of the pieces `pieces` of one layer of a wall `height` tall, with `openings` (in the
/// order the wall is walked, none overlapping another) taken out: each piece as one cell its full
/// height where no opening reaches it, and where one does, cut at the opening's jambs, the part
/// inside it the cells under its foot and over its head.
#[must_use]
pub fn cells(pieces: &[Vec<[i64; 2]>], openings: &[Opening], height: i64) -> Vec<Cell> {
    cells_between(pieces, openings, 0, height)
}

/// [`cells`] for a layer that stands from `base` to `top` up the wall (an extending layer, job
/// 28.35), `top` above `base`: each cell within them.
#[must_use]
pub fn cells_between(
    pieces: &[Vec<[i64; 2]>],
    openings: &[Opening],
    base: i64,
    height: i64,
) -> Vec<Cell> {
    let mut out = Vec::new();
    let whole = |corners: Vec<[i64; 2]>, out: &mut Vec<Cell>| {
        out.push(Cell {
            corners,
            foot: base,
            head: height,
        });
    };
    for piece in pieces {
        let mut rest = Some(piece.clone());
        for opening in openings {
            let Some(left) = rest.take() else {
                break;
            };
            let (behind, ahead) = opening.before.split(&left);
            if let Some(behind) = behind {
                whole(behind, &mut out);
            }
            let Some(ahead) = ahead else {
                continue;
            };
            let (inside, beyond) = opening.after.split(&ahead);
            if let Some(inside) = inside {
                if opening.foot > base {
                    out.push(Cell {
                        corners: inside.clone(),
                        foot: base,
                        head: opening.foot.min(height),
                    });
                }
                if opening.head < height {
                    out.push(Cell {
                        corners: inside,
                        foot: opening.head.max(base),
                        head: height,
                    });
                }
            }
            rest = beyond;
        }
        if let Some(rest) = rest {
            whole(rest, &mut out);
        }
    }
    out
}

/// Checks that each opening's second jamb lies wholly behind the next one's first jamb on the
/// wall's two faces, given as each jamb's two points: openings that overlap, or whose jambs cross
/// inside the wall, are refused, naming them.
///
/// # Errors
///
/// `OpeningsOverlap`.
pub fn apart(openings: &[(String, Opening)]) -> Result<(), GeometryError> {
    for pair in openings.windows(2) {
        let [(a, first), (b, second)] = pair else {
            continue;
        };
        let clear = [first.after.a, first.after.b]
            .into_iter()
            .chain([first.before.a, first.before.b])
            .all(|p| !second.before.is_ahead(p));
        if !clear {
            return Err(fault(
                "OpeningsOverlap",
                format!(
                    "{a} and {b} overlap along the curved wall, or their jambs cross inside it"
                ),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, reason = "tests")]
mod tests {
    use super::*;

    fn square() -> Vec<[i64; 2]> {
        vec![[0, 0], [100, 0], [100, 100], [0, 100]]
    }

    #[test]
    fn a_line_cuts_a_square_in_two_and_the_areas_add_up() {
        let jamb = Jamb {
            a: [40, -10],
            b: [40, 200],
            ahead: [1, 0],
        };
        let (behind, ahead) = jamb.split(&square());
        let (behind, ahead) = (behind.unwrap(), ahead.unwrap());
        assert_eq!(area_twice(&behind), 2 * 40 * 100);
        assert_eq!(area_twice(&ahead), 2 * 60 * 100);
        // A line that misses it leaves it whole, on its side.
        let far = Jamb {
            a: [200, 0],
            b: [200, 1],
            ahead: [1, 0],
        };
        assert_eq!(far.split(&square()), (Some(square()), None));
    }

    /// A door 30 to 70 along a 100-step piece, its foot at 0 and head at 80 of 100: the cells are
    /// the stretch before it, the one after, and the one over it.
    #[test]
    fn an_opening_leaves_the_cells_round_it() {
        let opening = Opening {
            before: Jamb {
                a: [30, 0],
                b: [30, 100],
                ahead: [1, 0],
            },
            after: Jamb {
                a: [70, 0],
                b: [70, 100],
                ahead: [1, 0],
            },
            foot: 0,
            head: 80,
        };
        let made = cells(&[square()], &[opening], 100);
        assert_eq!(made.len(), 3);
        let volume: i128 = made
            .iter()
            .map(|c| area_twice(&c.corners) * i128::from(c.head - c.foot))
            .sum();
        // The piece's volume less the opening's: 100 x 100 x 100 - 40 x 100 x 80, twice.
        assert_eq!(volume, 2 * (1_000_000 - 320_000));
    }
}
