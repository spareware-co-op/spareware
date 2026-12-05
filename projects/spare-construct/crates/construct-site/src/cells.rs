//! The square cells a site is cut into (job 14.16): its points are kept a cell to a record, and
//! its ground is built a cell to a tile, so a site of millions of points changes, rebuilds and
//! draws a cell at a time.
//!
//! What it promises: cell `(i, j)` of a site whose cells are `size` grid steps across holds the
//! places `i * size <= x < (i + 1) * size` and `j * size <= y < (j + 1) * size` (the grid starts at
//! the project's origin, so every site's cells line up); a cell's records are named from the
//! site's ID and the cell ([`points_id`], [`tile_id`]), so the same cell always has the same
//! records. A site's cells are [`LEAST_CELL`] to [`MOST_CELL`] across, [`DEFAULT_CELL`] unless the
//! site was made with another; a site's ID is at most [`MOST_SITE_ID`] characters, so its cells'
//! IDs fit in an ID's 64.
//!
//! Depends on construct-params' lengths, construct-solver's points and kit-core's IDs. Nothing
//! here is interim.

use crate::exact::Ratio;
use crate::hull::{self, Axis};
use construct_params::Length;
use construct_solver::Point;
use kit_core::Id;
use std::cmp::Ordering;

/// The narrowest cell: 10 m.
pub const LEAST_CELL: Length = Length::from_mm(10_000);
/// The widest cell: 300 m, so a tile's shape spans at most 60 of the plan index's 5 m cells a
/// side, 3,600 of the 4,096 an element may cover.
pub const MOST_CELL: Length = Length::from_mm(300_000);
/// The cells a new site takes: 50 m across.
pub const DEFAULT_CELL: Length = Length::from_mm(50_000);
/// The longest ID a site may have: its cells' records are named `<site>.p.<i>_<j>` and
/// `<site>.t.<i>_<j>`, and with cells at least 10 m across `<i>` and `<j>` are at most six
/// characters each, so 46 + 3 + 6 + 1 + 6 = 62 fits an ID's 64.
pub const MOST_SITE_ID: usize = 46;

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

fn part_id(site: &Id, part: &str, cell: Cell) -> Option<Id> {
    if site.as_str().len() > MOST_SITE_ID {
        return None;
    }
    Id::parse(&format!("{}.{part}.{}", site.as_str(), cell.label())).ok()
}

/// The cells of `size` grid steps that the anticlockwise convex `ring` meets (in ground of both
/// when `inside`, else at a point at least), by row, then column; or, past `most` of them, how
/// many there are past it (at least `most + 1`). Worked a row at a time: the ring's reach across
/// each row, then the cells of the row from one end of it to the other, each tested, so it costs
/// in step with the rows and the cells it gives, not the ring's box.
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
        let Some((from, to)) = reach(ring, y0, y1) else {
            continue;
        };
        let (Some(from), Some(to)) = (from.floor(), to.floor()) else {
            continue;
        };
        let columns = from.div_euclid(size).saturating_sub(1)..=to.div_euclid(size);
        for i in columns {
            let cell = Cell { i, j };
            if cell
                .square(size)
                .is_some_and(|square| hull::meets(ring, square, inside))
            {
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
