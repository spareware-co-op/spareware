//! The square cells a site is cut into (job 14.16): its points are kept a cell to a record, and
//! its ground is built a cell to a tile, so a site of millions of points changes, rebuilds and
//! draws a cell at a time.
//!
//! What it promises: cell `(i, j)` of a site whose cells are `size` grid steps across holds the
//! places `i * size <= x < (i + 1) * size` and `j * size <= y < (j + 1) * size` (the grid starts at
//! the project's origin, so every site's cells line up); a cell's records are named from the
//! site's ID and the cell ([`points_id`], [`tile_id`]), so the same cell always has the same
//! records. Cells are grouped [`BLOCK`] by [`BLOCK`] into blocks ([`Block`], [`block_id`]), one
//! record each saying which of its cells hold points and which the outline reaches, so a tile
//! learns that of the cells round it by reading a few small records. A site's cells are
//! [`LEAST_CELL`] to [`MOST_CELL`] across, [`DEFAULT_CELL`] unless the site was made with another;
//! a site's ID is at most [`MOST_SITE_ID`] characters, so its records' IDs fit in an ID's 64.
//! [`cells_meeting`] and [`edge_cells`] give the cells an outline reaches and those its edges
//! cross, each in step with the cells it gives, never with the outline's box.
//!
//! Depends on construct-params' lengths, construct-solver's points and kit-core's IDs. Nothing
//! here is interim.

use crate::exact::Ratio;
use crate::hull::{self, Axis};
use construct_params::Length;
use construct_solver::Point;
use kit_core::Id;
use std::cmp::Ordering;
use std::collections::BTreeSet;

/// The narrowest cell: 10 m.
pub const LEAST_CELL: Length = Length::from_mm(10_000);
/// The widest cell: 300 m, so a tile's shape spans at most 60 of the plan index's 5 m cells a
/// side, 3,600 of the 4,096 an element may cover.
pub const MOST_CELL: Length = Length::from_mm(300_000);
/// The cells a new site takes: 50 m across.
pub const DEFAULT_CELL: Length = Length::from_mm(50_000);
/// The longest ID a site may have: its cells' records are named `<site>.p.<i>_<j>` and
/// `<site>.t.<i>_<j>`, and with cells at least 10 m across `<i>` and `<j>` are at most six
/// characters each, so 46 + 3 + 6 + 1 + 6 = 62 fits an ID's 64; its blocks' and its other records'
/// names are shorter.
pub const MOST_SITE_ID: usize = 46;
/// How many cells a block is across: a block is 4 by 4 cells.
pub const BLOCK: i64 = 4;

/// One cell of a site: column `i` and row `j` of the grid from the project's origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cell {
    /// Its column: the cell holds `i * size <= x < (i + 1) * size`.
    pub i: i64,
    /// Its row: the cell holds `j * size <= y < (j + 1) * size`.
    pub j: i64,
}

impl Cell {
    /// The cell holding `at`, for cells `size` grid steps across (above zero).
    #[must_use]
    pub fn of(at: Point, size: i64) -> Self {
        Self {
            i: at.x.div_euclid(size.max(1)),
            j: at.y.div_euclid(size.max(1)),
        }
    }

    /// Its square `[x0, y0, x1, y1]` in grid steps, closed (its edges are shared with the cells
    /// beside it); `None` past 64 bits.
    #[must_use]
    pub fn square(self, size: i64) -> Option<[i64; 4]> {
        let x0 = self.i.checked_mul(size)?;
        let y0 = self.j.checked_mul(size)?;
        Some([x0, y0, x0.checked_add(size)?, y0.checked_add(size)?])
    }

    /// The cell `di` columns and `dj` rows from it; `None` past 64 bits.
    #[must_use]
    pub fn beside(self, di: i64, dj: i64) -> Option<Self> {
        Some(Self {
            i: self.i.checked_add(di)?,
            j: self.j.checked_add(dj)?,
        })
    }

    /// The cell's part of its records' IDs: `<i>_<j>`.
    fn label(self) -> String {
        format!("{}_{}", self.i, self.j)
    }
}

/// One block of a site's cells: column `i` and row `j` of the grid of blocks, holding the cells
/// `BLOCK * i <= cell.i < BLOCK * (i + 1)` and `BLOCK * j <= cell.j < BLOCK * (j + 1)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Block {
    /// Its column of blocks.
    pub i: i64,
    /// Its row of blocks.
    pub j: i64,
}

impl Block {
    /// The block holding `cell`.
    #[must_use]
    pub fn of(cell: Cell) -> Self {
        Self {
            i: cell.i.div_euclid(BLOCK),
            j: cell.j.div_euclid(BLOCK),
        }
    }

    /// Its least cell; `None` past 64 bits.
    #[must_use]
    pub fn first(self) -> Option<Cell> {
        Some(Cell {
            i: self.i.checked_mul(BLOCK)?,
            j: self.j.checked_mul(BLOCK)?,
        })
    }

    /// Its cells, by row, then column; none past 64 bits.
    #[must_use]
    pub fn cells(self) -> Vec<Cell> {
        let Some(first) = self.first() else {
            return Vec::new();
        };
        (0..BLOCK)
            .flat_map(|dj| (0..BLOCK).filter_map(move |di| first.beside(di, dj)))
            .collect()
    }

    /// The block's part of its record's ID: `<i>_<j>`.
    fn label(self) -> String {
        format!("{}_{}", self.i, self.j)
    }
}

/// The ID of the record holding the points of cell `cell` of site `site`: `<site>.p.<i>_<j>`;
/// `None` for a site ID longer than [`MOST_SITE_ID`].
#[must_use]
pub fn points_id(site: &Id, cell: Cell) -> Option<Id> {
    part_id(site, "p", cell)
}

/// The ID of the tile of the ground over cell `cell` of site `site`: `<site>.t.<i>_<j>`; `None`
/// for a site ID longer than [`MOST_SITE_ID`].
#[must_use]
pub fn tile_id(site: &Id, cell: Cell) -> Option<Id> {
    part_id(site, "t", cell)
}

/// The ID of the record of block `block` of site `site`: `<site>.b.<i>_<j>`; `None` for a site
/// ID longer than [`MOST_SITE_ID`].
#[must_use]
pub fn block_id(site: &Id, block: Block) -> Option<Id> {
    named(site, &format!("b.{}", block.label()))
}

/// The ID of the record listing the sub-divisions of site `site` that reach block `block`:
/// `<site>.d.<i>_<j>` ([`crate::subdivision`]); `None` for a site ID longer than
/// [`MOST_SITE_ID`].
#[must_use]
pub fn index_id(site: &Id, block: Block) -> Option<Id> {
    named(site, &format!("d.{}", block.label()))
}

/// The ID of the record listing the blocks of site `site` that list sub-divisions: `<site>.d`
/// ([`crate::subdivision`]); `None` for a site ID longer than [`MOST_SITE_ID`].
#[must_use]
pub fn listing_id(site: &Id) -> Option<Id> {
    named(site, "d")
}

/// The ID of the record of site `site`'s outline: `<site>.o`; `None` for a site ID longer than
/// [`MOST_SITE_ID`].
#[must_use]
pub fn outline_id(site: &Id) -> Option<Id> {
    named(site, "o")
}

/// The ID of the record of site `site`'s summary: `<site>.s`; `None` for a site ID longer than
/// [`MOST_SITE_ID`].
#[must_use]
pub fn summary_id(site: &Id) -> Option<Id> {
    named(site, "s")
}

fn part_id(site: &Id, part: &str, cell: Cell) -> Option<Id> {
    named(site, &format!("{part}.{}", cell.label()))
}

/// `<site>.<rest>`, or `None` for a site ID longer than [`MOST_SITE_ID`].
fn named(site: &Id, rest: &str) -> Option<Id> {
    if site.as_str().len() > MOST_SITE_ID {
        return None;
    }
    Id::parse(&format!("{}.{rest}", site.as_str())).ok()
}

/// The cells of `size` grid steps that the anticlockwise convex `ring` meets (in ground of both
/// when `inside`, else at a point at least), by row, then column; or, past `most` of them, how
/// many there are past it (at least `most + 1`). Worked a row at a time: the ring's reach across
/// each row, then the cells of the row from one end of it to the other, so it costs in step with
/// the rows and the cells it gives, not the ring's box. The part of a convex ring inside a row is
/// convex, so a cell of the row meets it exactly where the cell's span across meets the part's
/// (`[from, to]`, both ends in); in ground of both exactly where the open spans meet and the ring
/// has ground inside the row (its lowest corner below the row's top and its highest above its
/// bottom), the ring having ground inside it.
///
/// # Errors
/// The count, once it is past `most`.
pub fn cells_meeting(
    ring: &[[i64; 3]],
    size: i64,
    inside: bool,
    most: u64,
) -> Result<Vec<Cell>, u64> {
    let size = size.max(1);
    let ys = ring.iter().map(|p| p[1]);
    let (Some(low), Some(high)) = (ys.clone().min(), ys.max()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let mut count: u64 = 0;
    let rows = low.div_euclid(size).saturating_sub(1)..=high.div_euclid(size);
    for j in rows {
        let row = Cell { i: 0, j };
        let Some([_, y0, _, y1]) = row.square(size) else {
            continue;
        };
        if inside && (low >= y1 || high <= y0) {
            continue;
        }
        let Some((from, to)) = reach(ring, y0, y1) else {
            continue;
        };
        let (Some(lo), Some(hi)) = (from.floor(), to.floor()) else {
            continue;
        };
        let columns = lo.div_euclid(size).saturating_sub(1)..=hi.div_euclid(size);
        for i in columns {
            let cell = Cell { i, j };
            let Some([x0, _, x1, _]) = cell.square(size) else {
                continue;
            };
            let (x0, x1) = (Ratio::whole(x0), Ratio::whole(x1));
            let meets = if inside {
                x0.order(to) == Some(Ordering::Less) && x1.order(from) == Some(Ordering::Greater)
            } else {
                x0.order(to).is_some_and(Ordering::is_le)
                    && x1.order(from).is_some_and(Ordering::is_ge)
            };
            if meets {
                count = count.saturating_add(1);
                if count > most {
                    return Err(count);
                }
                out.push(cell);
            }
        }
    }
    Ok(out)
}

/// The cells of `size` grid steps whose squares (edges in) an edge of `ring` meets, each once, by
/// row, then column: worked an edge at a time, a column of cells at a time, the edge's span up
/// the column giving its cells there, so it costs in step with the cells it gives.
#[must_use]
pub fn edge_cells(ring: &[[i64; 3]], size: i64) -> BTreeSet<Cell> {
    let size = size.max(1);
    let mut out = BTreeSet::new();
    for (_, u, v) in hull::edges(ring) {
        let ([ux, uy], [vx, vy]) = (hull::plan(u), hull::plan(v));
        let (left, right) = (ux.min(vx), ux.max(vx));
        // A place on a grid line is in the squares either side of it.
        let first = |lo: i64| {
            lo.div_euclid(size)
                .saturating_sub(i64::from(lo.rem_euclid(size) == 0))
        };
        for i in first(left)..=right.div_euclid(size) {
            let Some([x0, _, x1, _]) = (Cell { i, j: 0 }).square(size) else {
                continue;
            };
            let (from, to) = (left.max(x0), right.min(x1));
            if from > to {
                continue;
            }
            // The edge's elevation in plan (its `y`) at `x`, as a fraction.
            let y_at = |x: i64| -> Option<Ratio> {
                if ux == vx {
                    return None;
                }
                let d = i128::from(vx).checked_sub(i128::from(ux))?;
                let n = i128::from(uy).checked_mul(d)?.checked_add(
                    i128::from(x)
                        .checked_sub(i128::from(ux))?
                        .checked_mul(i128::from(vy).checked_sub(i128::from(uy))?)?,
                )?;
                Ratio::new(n, d)
            };
            let (a, b) = match (y_at(from), y_at(to)) {
                (Some(a), Some(b)) => (a, b),
                _ => (Ratio::whole(uy), Ratio::whole(vy)),
            };
            let (low, high) = if a.order(b) == Some(Ordering::Greater) {
                (b, a)
            } else {
                (a, b)
            };
            let (Some(lo), Some(hi)) = (low.floor(), high.floor()) else {
                continue;
            };
            let on_line = low.ceil() == Some(lo);
            let j0 = lo
                .div_euclid(size)
                .saturating_sub(i64::from(on_line && lo.rem_euclid(size) == 0));
            for j in j0..=hi.div_euclid(size) {
                out.insert(Cell { i, j });
            }
        }
    }
    out
}

/// The least and greatest `x` of the ring between the lines `y = y0` and `y = y1` (both
/// included); `None` where it does not reach between them.
fn reach(ring: &[[i64; 3]], y0: i64, y1: i64) -> Option<(Ratio, Ratio)> {
    let mut least: Option<Ratio> = None;
    let mut most: Option<Ratio> = None;
    let mut take = |x: Ratio| {
        if least.is_none_or(|l| x.order(l) == Some(Ordering::Less)) {
            least = Some(x);
        }
        if most.is_none_or(|m| x.order(m) == Some(Ordering::Greater)) {
            most = Some(x);
        }
    };
    for p in ring.iter().filter(|p| y0 <= p[1] && p[1] <= y1) {
        take(Ratio::whole(p[0]));
    }
    for y in [y0, y1] {
        if let Some((lo, hi)) = hull::meet_line(ring, Axis::Level, y) {
            take(lo.at);
            take(hi.at);
        }
    }
    Some((least?, most?))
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

    /// A site ID of exactly the most characters still names its parts.
    #[test]
    fn a_site_id_of_the_most_characters_names_its_parts() {
        let most = Id::parse(&"s".repeat(MOST_SITE_ID)).unwrap();
        assert_eq!(
            named(&most, "p.0_0").map(|id| id.as_str().len()),
            Some(MOST_SITE_ID + 6)
        );
        let over = Id::parse(&"s".repeat(MOST_SITE_ID + 1)).unwrap();
        assert_eq!(named(&over, "p.0_0"), None);
    }
}
