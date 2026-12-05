//! A site's blocks (job 14.16): for each block of [`BLOCK`] by [`BLOCK`] cells, which cells hold
//! points and how the site's outline reaches each, so a tile learns that of the cells round it from
//! a few small records, and a change to one cell's points or to one stretch of the outline changes
//! only the blocks there, never a record every tile reads.
//!
//! What it promises: a cell is [`Class::Inside`] when its square lies inside the outline, its edges
//! clear of the outline's ([`class_of`]); [`Class::Edge`] when the outline's edge meets its square
//! (edges in); [`Class::Outside`] otherwise. A cell holding points is never outside. [`marks`] and
//! [`site_marks`] give the same marks for the same outline and points, the first a block at a time
//! for a command's change, the second for a whole site at once, in step with its cells.
//!
//! **Stored** ([`block_record`]): kind [`BLOCK_KIND`], no shape, ID `<site>.b.<i>_<j>`
//! ([`crate::cells::block_id`]), op [`BLOCK_OP`], args [`crate::site::SITE_ARG`], [`BLOCK_ARG`] `[i, j]` and
//! [`MARKS_ARG`]: the block's rows of cells from its least, each a text of one letter a cell from
//! its least column: `.` outside, `e` on the edge, `i` inside, and `E` and `I` on the edge and
//! inside holding points. A block whose every cell is outside has no record. Read strictly
//! ([`marks_of`]): a value not in its one spelling is refused, never repaired.
//!
//! Depends on this crate's cells and outline and construct-model's records. Nothing here is
//! interim.

use crate::cells::{BLOCK, Block, Cell, block_id, cells_meeting, edge_cells};
use crate::error::SiteError;
use crate::hull::{self, orient, plan};
use construct_model::element::{Element, Placement};
use construct_model::geometry::Recipe;
use kit_core::Id;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// A site's block's element kind.
pub const BLOCK_KIND: &str = "site.block";
/// A block's recipe op.
pub const BLOCK_OP: &str = "site.block";
/// The block a block record is, `[i, j]`.
pub const BLOCK_ARG: &str = "block";
/// A block record's rows of marks.
pub const MARKS_ARG: &str = "cells";

/// How a site's outline reaches a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    /// The outline does not reach the cell's square.
    Outside,
    /// The outline's edge meets the cell's square, edges in.
    Edge,
    /// The cell's square is inside the outline, clear of its edge.
    Inside,
}

/// A cell's mark: how the outline reaches it, and whether it holds points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    /// How the outline reaches it.
    pub class: Class,
    /// Whether it holds at least one point.
    pub held: bool,
}

/// No cell reached, none held.
const NOTHING: Mark = Mark {
    class: Class::Outside,
    held: false,
};

/// The cells of a block (`BLOCK * BLOCK` of them).
const CELLS: usize = 16;

/// The marks of one block's cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marks {
    block: Block,
    marks: [Mark; CELLS],
}

impl Marks {
    /// A block whose every cell is outside and holds no point: a block with no record.
    #[must_use]
    pub fn outside(block: Block) -> Self {
        Self {
            block,
            marks: [NOTHING; CELLS],
        }
    }

    /// Its block.
    #[must_use]
    pub fn block(&self) -> Block {
        self.block
    }

    /// `cell`'s mark: outside and holding none for a cell of another block.
    #[must_use]
    pub fn mark(&self, cell: Cell) -> Mark {
        slot(self.block, cell)
            .and_then(|k| self.marks.get(k).copied())
            .unwrap_or(NOTHING)
    }

    /// Gives `cell` the mark `mark`; nothing for a cell of another block.
    pub fn set(&mut self, cell: Cell, mark: Mark) {
        if let Some(place) = slot(self.block, cell).and_then(|k| self.marks.get_mut(k)) {
            *place = mark;
        }
    }

    /// Whether every cell is outside and holds no point: a block with no record.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.marks.iter().all(|m| *m == NOTHING)
    }

    /// The cells holding points, by row, then column.
    #[must_use]
    pub fn held(&self) -> Vec<Cell> {
        self.block
            .cells()
            .into_iter()
            .filter(|c| self.mark(*c).held)
            .collect()
    }

    /// Its rows of letters, as stored.
    fn rows(&self) -> Value {
        let cells = self.block.cells();
        Value::Array(
            cells
                .chunks(usize::try_from(BLOCK).unwrap_or(4))
                .map(|row| {
                    Value::String(
                        row.iter()
                            .map(|c| letter(self.mark(*c)))
                            .collect::<String>(),
                    )
                })
                .collect(),
        )
    }

    /// The marks of `block` from its stored rows, or why not.
    fn of_rows(block: Block, value: &Value) -> Result<Self, SiteError> {
        let bad = || {
            SiteError::Malformed(format!(
                "block {} {}'s cells are not its rows of marks",
                block.i, block.j
            ))
        };
        let rows = value.as_array().ok_or_else(bad)?;
        let cells = block.cells();
        let width = usize::try_from(BLOCK).unwrap_or(4);
        if rows.len() != width || cells.len() != CELLS {
            return Err(bad());
        }
        let mut out = Self::outside(block);
        for (row, line) in rows.iter().zip(cells.chunks(width)) {
            let text = row.as_str().ok_or_else(bad)?;
            if text.chars().count() != width {
                return Err(bad());
            }
            for (ch, cell) in text.chars().zip(line) {
                out.set(*cell, mark_of(ch).ok_or_else(bad)?);
            }
        }
        Ok(out)
    }
}

/// Where `cell` is among `block`'s marks, `None` for a cell of another block.
fn slot(block: Block, cell: Cell) -> Option<usize> {
    if Block::of(cell) != block {
        return None;
    }
    let first = block.first()?;
    let di = usize::try_from(cell.i.checked_sub(first.i)?).ok()?;
    let dj = usize::try_from(cell.j.checked_sub(first.j)?).ok()?;
    dj.checked_mul(usize::try_from(BLOCK).ok()?)?
        .checked_add(di)
}

/// A mark's stored letter.
fn letter(mark: Mark) -> char {
    match (mark.class, mark.held) {
        (Class::Outside, _) => '.',
        (Class::Edge, false) => 'e',
        (Class::Edge, true) => 'E',
        (Class::Inside, false) => 'i',
        (Class::Inside, true) => 'I',
    }
}

/// A stored letter's mark, `None` for any other letter.
fn mark_of(ch: char) -> Option<Mark> {
    let (class, held) = match ch {
        '.' => (Class::Outside, false),
        'e' => (Class::Edge, false),
        'E' => (Class::Edge, true),
        'i' => (Class::Inside, false),
        'I' => (Class::Inside, true),
        _ => return None,
    };
    Some(Mark { class, held })
}

/// How the anticlockwise convex `outline` (with ground inside it) reaches `cell`, cells `size`
/// grid steps across: inside when every corner of its square is strictly inside, else on the edge
/// when its square meets the outline, else outside.
#[must_use]
pub fn class_of(outline: &[[i64; 3]], size: i64, cell: Cell) -> Class {
    let Some(square) = cell.square(size.max(1)) else {
        return Class::Outside;
    };
    let [x0, y0, x1, y1] = square;
    let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    if corners
        .iter()
        .all(|c| hull::edges(outline).all(|(_, u, v)| orient(plan(u), plan(v), *c) > 0))
    {
        Class::Inside
    } else if hull::meets(outline, square, false) {
        Class::Edge
    } else {
        Class::Outside
    }
}

/// The marks of `block` for the outline `outline` (cells `size` steps across), `held` saying
/// which cells hold points.
pub fn marks(outline: &[[i64; 3]], size: i64, block: Block, held: impl Fn(Cell) -> bool) -> Marks {
    let mut out = Marks::outside(block);
    for cell in block.cells() {
        out.set(
            cell,
            Mark {
                class: class_of(outline, size, cell),
                held: held(cell),
            },
        );
    }
    out
}

/// The marks of every block of a site whose outline is `outline` (cells `size` steps across) and
/// whose cells holding points are `held`, the blocks with no cell reached left out: the cells the
/// outline meets ([`cells_meeting`]) on its edge where an edge crosses them ([`edge_cells`]), the
/// rest inside, so it costs in step with the site's cells.
#[must_use]
pub fn site_marks(
    outline: &[[i64; 3]],
    size: i64,
    held: &BTreeSet<Cell>,
) -> BTreeMap<Block, Marks> {
    let edge = edge_cells(outline, size);
    let mut out: BTreeMap<Block, Marks> = BTreeMap::new();
    for cell in cells_meeting(outline, size, false, u64::MAX).unwrap_or_default() {
        let class = if edge.contains(&cell) {
            Class::Edge
        } else {
            Class::Inside
        };
        let block = Block::of(cell);
        out.entry(block)
            .or_insert_with(|| Marks::outside(block))
            .set(
                cell,
                Mark {
                    class,
                    held: held.contains(&cell),
                },
            );
    }
    out
}

/// The record of a block of site `site`, its marks `marks`, named `name` (the site's); `None` for
/// a block whose every cell is outside and holds no point (it has no record).
///
/// # Errors
/// [`SiteError::IdLong`] for a site ID longer than [`crate::MOST_SITE_ID`];
/// [`SiteError::Malformed`] for a cell holding points outside the outline.
pub fn block_record(
    site: &Id,
    document: &Id,
    name: &str,
    marks: &Marks,
) -> Result<Option<Element>, SiteError> {
    let id = block_id(site, marks.block).ok_or(SiteError::IdLong)?;
    if marks
        .marks
        .iter()
        .any(|m| m.held && m.class == Class::Outside)
    {
        return Err(SiteError::Malformed(format!(
            "a cell of block {} {} holds points outside the outline",
            marks.block.i, marks.block.j
        )));
    }
    if marks.is_empty() {
        return Ok(None);
    }
    let mut args = BTreeMap::new();
    args.insert(
        crate::site::SITE_ARG.to_owned(),
        Value::String(site.as_str().to_owned()),
    );
    args.insert(BLOCK_ARG.to_owned(), json!([marks.block.i, marks.block.j]));
    args.insert(MARKS_ARG.to_owned(), marks.rows());
    let mut recipe = Recipe::construct(BLOCK_OP, args);
    recipe.op_version = crate::site::OP_VERSION;
    Ok(Some(Element {
        id,
        document: document.clone(),
        kind: BLOCK_KIND.to_owned(),
        name: name.to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe,
        props: BTreeMap::new(),
        references: Vec::new(),
    }))
}

/// The marks a block's record holds, read strictly: of site `site` and block `block`, exactly as
/// [`block_record`] writes them.
///
/// # Errors
/// [`SiteError::NotASite`] for a record of another kind; [`SiteError::Malformed`] for one of
/// another site or block, or not in its one spelling.
pub fn marks_of(record: &Element, site: &Id, block: Block) -> Result<Marks, SiteError> {
    if record.kind != BLOCK_KIND {
        return Err(SiteError::NotASite(format!(
            "{} is a {}",
            record.name, record.kind
        )));
    }
    let rows = record
        .recipe
        .args
        .get(MARKS_ARG)
        .ok_or_else(|| SiteError::Malformed(format!("{} has no cells", record.id)))?;
    let marks = Marks::of_rows(block, rows)?;
    let again = block_record(site, &record.document, &record.name, &marks)?;
    if again.as_ref() != Some(record) {
        return Err(SiteError::Malformed(format!(
            "{} is not in its one spelling",
            record.id
        )));
    }
    Ok(marks)
}
