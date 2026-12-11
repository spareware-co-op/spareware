//! The cells of a layer of a wall at an angle with openings (piece A83), each layer piece its
//! own when the wall is joined to others (piece A110): what the layered builder extrudes and
//! unites in place of subtracting a cutter, which at an angle would leave vertices off the grid.
//!
//! What it promises, for one piece of one layer (its strip when the wall is not joined, else one
//! of its joined pieces, construct-walls' join rule: strictly convex, counter-clockwise, on the
//! grid):
//!
//! - The piece is cut across at the jambs of the openings that reach into it: each cutter's two
//!   places along the wall ([`super::opening::Cut::frame_box`], which runs past a wall's end where
//!   the opening does), wherever one lies inside the piece by more than the band. One within the
//!   band of the piece's farthest corner either way is that end of the piece, so no cell is a
//!   sliver; a cutter wholly beside the piece does not reach it. Each stretch between two cuts
//!   is the piece's part there, and each stretch's heights outside the openings that span it are
//!   runs, each run a cell: its stretch's outline at its foot, swept straight up to its head.
//! - A stretch's corners: the piece's own corners in it (a corner within the band of a cut is on
//!   it, and kept on both sides), and where a cut crosses a side of the piece. A side on one of
//!   the wall's faces (both its corners within two steps of the face, as every corner the join
//!   rule lays on a face is) is crossed at the wall's frame point on that face, put through the
//!   wall's seat and so rounded once ([`construct_families::Seat::plan`]), as each element hosted
//!   in the wall has its own corners: a door flush with a face has its jambs' corners there,
//!   exactly the layer's. Any other side (a joint's: a mitre, a butt against another wall's
//!   layer, a square-off, a wrapped end) is crossed at the true point rounded once
//!   (construct-walls' [`construct_walls::joins::exact::at_along`]). A place along the wall is
//!   compared exactly ([`construct_walls::joins::exact::along_order`]), never rounded.
//! - Every vertex is a grid point, the cells of a stretch share their sides' corners exactly with
//!   the stretches beside it, and cells are united in groups that each stay one solid
//!   ([`joined_groups`]): each shares part of a side with one before it and none touches the rest
//!   only along an edge. An opening through the whole height or length parts the piece into more
//!   than one group.
//!
//! An unjoined wall's strip is cut as before this piece: its stretches are the same
//! quadrilaterals, corner for corner (a flipped wall's list theirs from another corner).
//!
//! Depends on the kernel's units and errors, [`super::opening`]'s cuts, construct-families'
//! seats and construct-walls' exact arithmetic. Nothing here is interim: the engine answers each
//! cell's extrusion (strictly convex, level, straight up) and each union of flat-faced cells with
//! the kernel's own exact prism and boolean, behind the seam.

use super::super::opening::Cut;
use super::super::{fault, from_engine, too_big};
use construct_families::Seat;
use construct_model::geometry::GeometryError;
use construct_walls::joins::exact::{along_order, at_along};
use engine_geometry::value::engine::{Engine, Profile};
use engine_geometry::value::grid::P3;
use std::cmp::Ordering;
use std::collections::BTreeSet;

/// A cell of a layer as the engine is asked for it: its corners at its foot and the vector up to
/// its head.
pub(super) type Cell = (Vec<P3>, [i64; 3]);

/// A corner of a piece as it is cut, and the side of the uncut piece that the side ending at it
/// lies on, from its start to its end (none for a side along a cut).
type Corner = ([i64; 2], Option<([i64; 2], [i64; 2])>);

/// A wall at an angle as its layers' pieces are cut in cells, in the engine's steps.
pub(super) struct Cutting<'a> {
    /// Its line as a seat: `line.plan([along, left])` is the plan point `along` its line from its
    /// start and `left` to its left, each coordinate rounded once.
    pub(super) line: &'a Seat,
    /// Each of its faces: its offset to the right of the line, and its point at the line's start
    /// (the start plus the face's offset, rounded once, [`crate::wall_plan::Plan::across`]), the
    /// face running from it along the line.
    pub(super) faces: Vec<(i64, [i64; 2])>,
    /// The engine's band: a place within it of a cut is on the cut.
    pub(super) band: i64,
    /// The wall's height.
    pub(super) height: i64,
}

/// Where a piece of a layer is cut along the wall: its own start (its corner nearest the wall's
/// start), a cut `along` steps from the wall's start, or its own end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Break {
    Start,
    At(i64),
    End,
}

/// One opening as a piece is cut by it: where it starts and ends along the wall in this piece,
/// and its foot and head inside the wall.
#[derive(Clone, Copy)]
struct Reach {
    from: Break,
    to: Break,
    foot: i64,
    head: i64,
}

impl Cutting<'_> {
    /// How the place along the wall of the grid point `point` compares with `at` steps along it.
    fn order(&self, point: [i64; 2], at: i64) -> Result<Ordering, GeometryError> {
        along_order(point, self.line.base(), self.line.way(), at).ok_or_else(too_big)
    }

    /// Where the grid point `point` lies against a cut `at` steps along: `Less` short of it by
    /// more than the band, `Greater` past it by more, `Equal` on it.
    fn against(&self, point: [i64; 2], at: i64) -> Result<Ordering, GeometryError> {
        let (low, high) = (
            at.checked_sub(self.band).ok_or_else(too_big)?,
            at.checked_add(self.band).ok_or_else(too_big)?,
        );
        Ok(if self.order(point, low)? == Ordering::Less {
            Ordering::Less
        } else if self.order(point, high)? == Ordering::Greater {
            Ordering::Greater
        } else {
            Ordering::Equal
        })
    }

    /// The face a side from `p` to `q` lies on, by its offset: one whose line both corners are
    /// within two steps of.
    fn face_of(&self, p: [i64; 2], q: [i64; 2]) -> Option<i64> {
        let [dx, dy] = self.line.way().map(i128::from);
        let dd = dx
            .checked_mul(dx)
            .and_then(|x| dy.checked_mul(dy).and_then(|y| x.checked_add(y)))?;
        // Within two steps of the line through `on` along the way: |d x (point - on)| <= 2 |d|.
        let near = |point: [i64; 2], on: [i64; 2]| -> Option<bool> {
            let (px, py) = (
                i128::from(point[0]).checked_sub(i128::from(on[0]))?,
                i128::from(point[1]).checked_sub(i128::from(on[1]))?,
            );
            let cross = dx.checked_mul(py)?.checked_sub(dy.checked_mul(px)?)?;
            let size = u64::try_from(cross.unsigned_abs()).ok()?;
            let square = u128::from(size).checked_mul(u128::from(size))?;
            Some(square <= dd.unsigned_abs().checked_mul(4)?)
        };
        self.faces
            .iter()
            .find(|&&(_, on)| near(p, on) == Some(true) && near(q, on) == Some(true))
            .map(|&(offset, _)| offset)
    }

    /// Where the side from `p` to `q` crosses the cut `at` steps along: the frame point on the
    /// face it lies on, or the true crossing, each rounded once (this module's header).
    fn crossing(&self, p: [i64; 2], q: [i64; 2], at: i64) -> Result<[i64; 2], GeometryError> {
        match self.face_of(p, q) {
            Some(offset) => {
                let left = offset.checked_neg().ok_or_else(too_big)?;
                self.line.plan([at, left]).ok_or_else(too_big)
            }
            None => at_along(p, q, self.line.base(), self.line.way(), at).ok_or_else(too_big),
        }
    }

    /// The part of the convex `ring` (counter-clockwise) on one side of the cut `at` steps along:
    /// past it when `past`, else short of it, its corners on the cut kept (the module header).
    /// Each corner carries the side of the uncut piece that the side ending at it lies on (none
    /// for a side along an earlier cut), and a side is crossed where that uncut side crosses the
    /// cut: a side two cuts cross is crossed by each from the piece's own side, never from the
    /// other cut's rounded crossing, so a stretch shares its corners exactly with the next.
    fn keep(&self, ring: &[Corner], at: i64, past: bool) -> Result<Vec<Corner>, GeometryError> {
        let side = if past {
            Ordering::Greater
        } else {
            Ordering::Less
        };
        let places = ring
            .iter()
            .map(|&(p, _)| self.against(p, at))
            .collect::<Result<Vec<_>, _>>()?;
        let kept = |o: Ordering| o == Ordering::Equal || o == side;
        let mut out: Vec<Corner> = Vec::with_capacity(ring.len().saturating_add(2));
        for (i, (&(end, on), &to)) in ring.iter().zip(&places).enumerate() {
            let back = i.checked_sub(1).unwrap_or(ring.len().saturating_sub(1));
            let (Some(&(start, _)), Some(&from)) = (ring.get(back), places.get(back)) else {
                continue;
            };
            let crosses =
                from != Ordering::Equal && to != Ordering::Equal && kept(from) != kept(to);
            if crosses {
                let (p, q) = on.unwrap_or((start, end));
                let point = self.crossing(p, q, at)?;
                // Coming into the kept part, the side ending at the crossing runs along the cut.
                out.push((point, if kept(to) { None } else { on }));
            }
            if kept(to) {
                out.push((end, on));
            }
        }
        // A corner twice in a row is one; the side ending at it is the first's.
        out.dedup_by(|later, first| later.0 == first.0);
        if out.len() > 1
            && out.first().map(|c| c.0) == out.last().map(|c| c.0)
            && let (Some((_, on)), Some(first)) = (out.pop(), out.first_mut())
        {
            first.1 = on;
        }
        Ok(out)
    }

    /// The part of `ring` between the breaks `from` and `to`.
    fn stretch(
        &self,
        ring: &[[i64; 2]],
        from: Break,
        to: Break,
    ) -> Result<Vec<[i64; 2]>, GeometryError> {
        let mut part: Vec<Corner> = Vec::with_capacity(ring.len());
        for (i, &end) in ring.iter().enumerate() {
            let back = i.checked_sub(1).unwrap_or(ring.len().saturating_sub(1));
            let start = *ring.get(back).ok_or_else(too_big)?;
            part.push((end, Some((start, end))));
        }
        if let Break::At(at) = from {
            part = self.keep(&part, at, true)?;
        }
        if let Break::At(at) = to {
            part = self.keep(&part, at, false)?;
        }
        Ok(part.into_iter().map(|(p, _)| p).collect())
    }

    /// Where the cut `at` steps along lies on the piece `ring`: `Start` at or short of its
    /// start's band (every corner at or past `at` less the band), `End` at or past its end's, else
    /// inside it.
    fn break_at(&self, ring: &[[i64; 2]], at: i64) -> Result<Break, GeometryError> {
        let (low, high) = (
            at.checked_sub(self.band).ok_or_else(too_big)?,
            at.checked_add(self.band).ok_or_else(too_big)?,
        );
        let mut start = true;
        let mut end = true;
        for &corner in ring {
            start &= self.order(corner, low)? != Ordering::Less;
            end &= self.order(corner, high)? != Ordering::Greater;
        }
        Ok(if start {
            Break::Start
        } else if end {
            Break::End
        } else {
            Break::At(at)
        })
    }

    /// Each opening of `cuts` that reaches the piece `ring`, as the piece is cut by it.
    fn reaches(
        &self,
        ring: &[[i64; 2]],
        cuts: &[Cut],
        (base, top): (i64, i64),
    ) -> Result<Vec<Reach>, GeometryError> {
        let mut out = Vec::with_capacity(cuts.len());
        for cut in cuts {
            let (lo, hi) = cut.frame_box();
            let (Some(&low), Some(&high)) = (lo.first(), hi.first()) else {
                continue;
            };
            let (from, to) = (self.break_at(ring, low)?, self.break_at(ring, high)?);
            if from == Break::End || to == Break::Start {
                continue;
            }
            let span = cut.span();
            let (foot, head) = (span.foot.max(base), span.head.min(top));
            if foot >= head {
                continue;
            }
            out.push(Reach {
                from,
                to,
                foot,
                head,
            });
        }
        Ok(out)
    }

    /// The cells of the piece `ring` of a layer (grid points in the engine's steps,
    /// counter-clockwise from above), with the openings `cuts` taken out (this module's header):
    /// each cell's corners at its foot, counter-clockwise, and the vector up to its head, in
    /// groups that each unite into one solid (more than one when an opening through the whole
    /// height or length parts the piece, none when the openings take all of it), each group in
    /// the order it is united.
    pub(super) fn cells(
        &self,
        ring: &[[i64; 2]],
        cuts: &[Cut],
    ) -> Result<Vec<Vec<Cell>>, GeometryError> {
        self.cells_between(ring, cuts, 0, self.height)
    }

    /// The lowest foot and the highest head of the openings of `cuts` that reach the piece `ring`
    /// between `base` and `top` (steps from the wall's base), each within those; `None` when none
    /// does.
    pub(super) fn openings_over(
        &self,
        ring: &[[i64; 2]],
        cuts: &[Cut],
        (base, top): (i64, i64),
    ) -> Result<Option<(i64, i64)>, GeometryError> {
        let spans = self.reaches(ring, cuts, (base, top))?;
        Ok(spans
            .iter()
            .map(|r| r.foot)
            .min()
            .zip(spans.iter().map(|r| r.head).max()))
    }

    /// [`Cutting::cells`] of a piece that runs from `base` up to `top` (steps from the wall's base)
    /// rather than the wall's whole height: an attached wall's part (job 28.4).
    pub(super) fn cells_between(
        &self,
        ring: &[[i64; 2]],
        cuts: &[Cut],
        base: i64,
        top: i64,
    ) -> Result<Vec<Vec<Cell>>, GeometryError> {
        let spans = self.reaches(ring, cuts, (base, top))?;
        let mut along: Vec<Break> = spans
            .iter()
            .flat_map(|r| [r.from, r.to])
            .chain([Break::Start, Break::End])
            .collect();
        along.sort_unstable();
        along.dedup();
        let mut up: Vec<i64> = spans
            .iter()
            .flat_map(|r| [r.foot, r.head])
            .chain([base, top])
            .collect();
        up.sort_unstable();
        up.dedup();
        let open = |k: usize, b: usize| -> bool {
            let (Some(&a0), Some(&a1)) = (along.get(k), along.get(k.saturating_add(1))) else {
                return false;
            };
            let (Some(&z0), Some(&z1)) = (up.get(b), up.get(b.saturating_add(1))) else {
                return false;
            };
            spans
                .iter()
                .any(|r| r.from <= a0 && a1 <= r.to && r.foot <= z0 && z1 <= r.head)
        };
        // Each stretch along the piece, its outline and its runs of heights outside the openings:
        // a column the whole height beside every opening, the pieces under and over one in its
        // stretch. A stretch with no area holds none.
        let mut outlines = Vec::with_capacity(along.len());
        let mut pieces: Vec<(usize, i64, i64)> = Vec::new();
        for (k, pair) in along.windows(2).enumerate() {
            let outline = match pair {
                &[a0, a1] => self.stretch(ring, a0, a1)?,
                _ => Vec::new(),
            };
            let has_area = outline.len() >= 3;
            outlines.push(outline);
            if !has_area {
                continue;
            }
            let mut run: Option<(i64, i64)> = None;
            for b in 0..up.len().saturating_sub(1) {
                let (Some(&z0), Some(&z1)) = (up.get(b), up.get(b.saturating_add(1))) else {
                    continue;
                };
                if open(k, b) {
                    if let Some((low, high)) = run.take() {
                        pieces.push((k, low, high));
                    }
                } else {
                    run = Some(run.map_or((z0, z1), |(low, _)| (low, z1)));
                }
            }
            if let Some((low, high)) = run {
                pieces.push((k, low, high));
            }
        }
        let mut groups = Vec::new();
        for group in joined_groups(&pieces) {
            let mut cells = Vec::with_capacity(group.len());
            for at in group {
                let Some(&(k, z0, z1)) = pieces.get(at) else {
                    continue;
                };
                let outline = outlines.get(k).ok_or_else(too_big)?;
                let outer = outline
                    .iter()
                    .map(|&[x, y]| P3::new(x, y, z0).map_err(|_| too_big()))
                    .collect::<Result<Vec<_>, _>>()?;
                let rise = z1.checked_sub(z0).ok_or_else(too_big)?;
                cells.push((outer, [0, 0, rise]));
            }
            groups.push(cells);
        }
        Ok(groups)
    }
}

/// The groups pieces of a cut layer are united in, each `(stretch, low, high)`, each group in the
/// order its pieces are united: from the least piece no group has yet, each next the least piece
/// that shares part of a side with one already taken (a neighbouring stretch, overlapping
/// heights), so each union stays one solid and no piece touches it only along an edge. A piece
/// none of a group reaches starts the next group: an opening through the whole height or length
/// has parted the layer there.
fn joined_groups(pieces: &[(usize, i64, i64)]) -> Vec<Vec<usize>> {
    let shares = |a: (usize, i64, i64), b: (usize, i64, i64)| {
        a.0.abs_diff(b.0) == 1 && a.1.max(b.1) < a.2.min(b.2)
    };
    let mut groups = Vec::new();
    let mut taken = BTreeSet::new();
    while let Some(first) = (0..pieces.len()).find(|i| !taken.contains(i)) {
        let mut order = Vec::new();
        let mut reach = BTreeSet::from([first]);
        while let Some(next) = reach.pop_first() {
            if !taken.insert(next) {
                continue;
            }
            order.push(next);
            let Some(&piece) = pieces.get(next) else {
                continue;
            };
            for (i, &other) in pieces.iter().enumerate() {
                if !taken.contains(&i) && shares(piece, other) {
                    reach.insert(i);
                }
            }
        }
        groups.push(order);
    }
    groups
}

/// The cells `cells` extruded and united in their order, as one solid.
pub(super) fn united<E: Engine>(
    engine: &mut E,
    cells: Vec<Cell>,
) -> Result<E::Solid, GeometryError> {
    let mut made: Option<E::Solid> = None;
    for (outer, up) in cells {
        let piece = engine
            .extrude(
                &Profile {
                    outer,
                    holes: Vec::new(),
                },
                up,
            )
            .map_err(from_engine)?;
        made = Some(match made {
            None => piece,
            Some(so_far) => engine.unite(&so_far, &piece).map_err(from_engine)?,
        });
    }
    made.ok_or_else(|| fault("EmptyShape", "a layer with no cell outside its openings"))
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::*;

    /// A layer 128,000 steps thick (64,000 each side of the line) of a wall at an angle, its end
    /// side slanted as a joint leaves it (its right and left ends `d_right` and `d_left` steps
    /// past `length`), cut by two jambs that both cross that joint side. Each crossing of the
    /// joint side is the true crossing of the piece's own side rounded once, the same in both
    /// stretches it bounds, and the stretches beside each other share exactly the two corners on
    /// their cut: the one on the right face and the one on the joint side. Over all the cases,
    /// working the second crossing from the first's rounded point instead lands elsewhere at
    /// least once, so the cases reach what they guard.
    #[test]
    fn two_cuts_across_one_joint_side_share_their_corners_exactly() {
        let half = 64_000_i64;
        let length = 3_000_000_i64;
        let spread = 400_000_i64;
        // A mitre's slant, a butt's (the far face only), and the other way (the near face only).
        let ends = [(spread, -spread), (2 * spread, 0), (0, -2 * spread)];
        let ways = [
            [1000, 577],
            [577, 1000],
            [1000, -331],
            [-700, 913],
            [3, 4],
            [-17, -5],
        ];
        let mut from_rounded_differs = 0;
        for way in ways {
            let line = Seat::new(way, [123, -45], [0, 0]).unwrap();
            let right = |t: i64| line.plan([t, -half]).unwrap();
            let left = |t: i64| line.plan([t, half]).unwrap();
            let cutting = Cutting {
                line: &line,
                faces: vec![(half, right(0)), (-half, left(0))],
                band: 2,
                height: 100,
            };
            for (d_right, d_left) in ends {
                let ring = [
                    right(0),
                    right(length + d_right),
                    left(length + d_left),
                    left(0),
                ];
                let (m0, m1) = (ring[1], ring[2]);
                let lo = length + d_right.min(d_left);
                let hi = length + d_right.max(d_left);
                for shift in 0..7 {
                    let a = lo + (hi - lo) / 3 + shift * 977;
                    let b = lo + 2 * (hi - lo) / 3 + shift * 1013;
                    let case = format!("way {way:?}, end ({d_right}, {d_left}), cuts {a} and {b}");
                    let s1 = cutting.stretch(&ring, Break::Start, Break::At(a)).unwrap();
                    let s2 = cutting.stretch(&ring, Break::At(a), Break::At(b)).unwrap();
                    let s3 = cutting.stretch(&ring, Break::At(b), Break::End).unwrap();
                    let joint = |at: i64| at_along(m0, m1, line.base(), line.way(), at).unwrap();
                    let (ma, mb) = (joint(a), joint(b));
                    let (fa, fb) = (right(a), right(b));
                    let shared = |p: &[[i64; 2]], q: &[[i64; 2]]| -> BTreeSet<[i64; 2]> {
                        p.iter().filter(|c| q.contains(c)).copied().collect()
                    };
                    assert_eq!(
                        shared(&s1, &s2),
                        BTreeSet::from([fa, ma]),
                        "{case}: first cut"
                    );
                    assert_eq!(
                        shared(&s2, &s3),
                        BTreeSet::from([fb, mb]),
                        "{case}: second cut"
                    );
                    assert_eq!(s2.len(), 4, "{case}: the middle stretch {s2:?}");
                    if at_along(ma, m1, line.base(), line.way(), b) != Some(mb) {
                        from_rounded_differs += 1;
                    }
                }
            }
        }
        assert!(
            from_rounded_differs > 0,
            "some case's second crossing, worked from the first's rounded point, lands elsewhere"
        );
    }
}
