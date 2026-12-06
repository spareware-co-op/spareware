//! A site's blocks of 4 by 4 cells: each block's record of its cells' marks in its one stored
//! spelling, and the marks themselves checked against our own sums: a cell is reached by the
//! outline, on its edge or inside it exactly as a separating-line test says, and the cells the
//! outline meets are exactly those. Run as property tests in `cargo test`, and under libFuzzer
//! with `cargo bolero test <name> --package construct-site`.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use bolero::check;
use common::{MM, id, orient};
use construct_site::{
    BLOCK, Block, Cell, Class, MOST_SITE_ID, Mark, Marks, SiteError, block_id, block_record,
    cells_meeting, class_of, edge_cells, hull, is_site_part, marks, marks_of, site_marks,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// A block's record: kind `site.block`, named `<site>.b.<i>_<j>`, its cells' marks as four rows of
/// letters from its first row (`.` outside, `e` on the edge, `i` inside, capitals holding points);
/// read back strictly. A block whose every cell is outside and holds none has no record, and a cell
/// holding points outside the outline is refused.
#[test]
fn a_blocks_record() {
    let block = Block { i: -1, j: 0 };
    assert_eq!(BLOCK, 4);
    assert_eq!(block.first(), Some(Cell { i: -4, j: 0 }));
    assert_eq!(Block::of(Cell { i: -1, j: 3 }), block);
    assert_eq!(Block::of(Cell { i: -5, j: 4 }), Block { i: -2, j: 1 });
    assert_eq!(block.cells().len(), 16);
    let edge = Mark {
        class: Class::Edge,
        held: false,
    };
    let mut set = Marks::outside(block);
    set.set(
        Cell { i: -4, j: 0 },
        Mark {
            class: Class::Edge,
            held: true,
        },
    );
    set.set(
        Cell { i: -1, j: 0 },
        Mark {
            class: Class::Inside,
            held: false,
        },
    );
    set.set(
        Cell { i: -2, j: 3 },
        Mark {
            class: Class::Inside,
            held: true,
        },
    );
    set.set(Cell { i: -3, j: 1 }, edge);
    // Another block's cell: nothing.
    set.set(Cell { i: 0, j: 0 }, edge);
    assert_eq!(
        set.mark(Cell { i: 0, j: 0 }),
        Mark {
            class: Class::Outside,
            held: false
        }
    );
    assert_eq!(set.held(), [Cell { i: -4, j: 0 }, Cell { i: -2, j: 3 }]);
    assert_eq!(set.block(), block);
    let record = block_record(&id("s1"), &id("doc"), "Site 1", &set)
        .unwrap()
        .unwrap();
    assert_eq!(record.id, id("s1.b.-1_0"));
    assert_eq!(Some(record.id.clone()), block_id(&id("s1"), block));
    assert_eq!(record.kind, "site.block");
    assert_eq!(record.name, "Site 1");
    assert_eq!(record.level, 0);
    assert!(is_site_part(&record));
    assert_eq!(record.recipe.op, "site.block");
    assert_eq!(record.recipe.op_version, 1);
    assert_eq!(
        record.recipe.args,
        [
            ("block".to_owned(), json!([-1, 0])),
            ("cells".to_owned(), json!(["E..i", ".e..", "....", "..I."])),
            ("site".to_owned(), json!("s1")),
        ]
        .into_iter()
        .collect()
    );
    assert_eq!(marks_of(&record, &id("s1"), block), Ok(set.clone()));
    // Another site's or block's, or not in its spelling: refused.
    let malformed = |why: &str| Err(SiteError::Malformed(why.to_owned()));
    let spelling = "s1.b.-1_0 is not in its one spelling";
    assert_eq!(marks_of(&record, &id("s2"), block), malformed(spelling));
    assert_eq!(
        marks_of(&record, &id("s1"), Block { i: 0, j: 0 }),
        malformed(spelling)
    );
    let with = |key: &str, value: Value| {
        let mut changed = record.clone();
        changed.recipe.args.insert(key.to_owned(), value);
        changed
    };
    let rows = "block -1 0's cells are not its rows of marks";
    for (bad, why) in [
        (with("cells", json!("E..i")), rows),
        (with("cells", json!(["E..i", ".e..", "...."])), rows),
        (with("cells", json!(["E..i", ".e..", "....", "..I"])), rows),
        (with("cells", json!(["E..x", ".e..", "....", "..I."])), rows),
        (with("cells", json!(["E..i", ".e..", "....", 5])), rows),
        // Every cell outside: such a block has no record.
        (
            with("cells", json!(["....", "....", "....", "...."])),
            spelling,
        ),
        (with("note", json!(1)), spelling),
    ] {
        assert_eq!(marks_of(&bad, &id("s1"), block), malformed(why), "{bad:?}");
    }
    let mut bare = record.clone();
    bare.recipe.args.remove("cells");
    assert_eq!(
        marks_of(&bare, &id("s1"), block),
        malformed("s1.b.-1_0 has no cells")
    );
    let mut wall = record;
    wall.kind = "wall".to_owned();
    assert_eq!(
        marks_of(&wall, &id("s1"), block),
        Err(SiteError::NotASite("Site 1 is a wall".to_owned()))
    );
    assert_eq!(
        block_record(&id("s1"), &id("doc"), "S", &Marks::outside(block)),
        Ok(None)
    );
    let mut wrong = Marks::outside(block);
    wrong.set(
        Cell { i: -4, j: 0 },
        Mark {
            class: Class::Outside,
            held: true,
        },
    );
    assert_eq!(
        block_record(&id("s1"), &id("doc"), "S", &wrong),
        Err(SiteError::Malformed(
            "a cell of block -1 0 holds points outside the outline".to_owned()
        ))
    );
    let long = id(&"s".repeat(MOST_SITE_ID + 1));
    assert_eq!(
        block_record(&long, &id("doc"), "S", &set),
        Err(SiteError::IdLong)
    );
}

/// How a closed square meets the anticlockwise convex `ring` (with ground inside), by our own
/// sums, a line between them where there is one: `None` when they are apart, else whether the
/// square is wholly inside, clear of the ring's edges, and whether they share ground.
fn by_lines(ring: &[[i64; 3]], square: [i64; 4]) -> Option<(bool, bool)> {
    let [x0, y0, x1, y1] = square;
    let corners = [[x0, y0, 0], [x1, y0, 0], [x1, y1, 0], [x0, y1, 0]];
    let xs = ring.iter().map(|p| p[0]);
    let ys = ring.iter().map(|p| p[1]);
    let (lx, hx) = (xs.clone().min().unwrap(), xs.max().unwrap());
    let (ly, hy) = (ys.clone().min().unwrap(), ys.max().unwrap());
    let edges: Vec<([i64; 3], [i64; 3])> = (0..ring.len())
        .map(|k| (ring[k], ring[(k + 1) % ring.len()]))
        .collect();
    // Apart: a line along the square's sides or along an edge of the ring with the other wholly
    // beyond it.
    if hx < x0 || lx > x1 || hy < y0 || ly > y1 {
        return None;
    }
    if edges
        .iter()
        .any(|(u, v)| corners.iter().all(|c| orient(*u, *v, *c) < 0))
    {
        return None;
    }
    let inside = corners
        .iter()
        .all(|c| edges.iter().all(|(u, v)| orient(*u, *v, *c) > 0));
    let shared = hx > x0
        && lx < x1
        && hy > y0
        && ly < y1
        && !edges
            .iter()
            .any(|(u, v)| corners.iter().all(|c| orient(*u, *v, *c) <= 0));
    Some((inside, shared))
}

/// For the outline of `at` (millimetres) in cells `cell_mm` across: every cell within two of its
/// box is met, met in ground, on the edge or inside exactly as [`by_lines`] says, in
/// [`cells_meeting`], [`edge_cells`], [`class_of`], [`marks`] and [`site_marks`] alike.
fn agree(at: &[[i64; 3]], cell_mm: i64) {
    // Each place once, as a site's points stand.
    let places: BTreeMap<[i64; 2], i64> =
        at.iter().map(|p| ([p[0] * MM, p[1] * MM], p[2])).collect();
    let corners: Vec<[i64; 3]> = places.iter().map(|(p, z)| [p[0], p[1], *z]).collect();
    let ring = hull(&corners);
    if ring.len() < 3 || hull_area(&ring) == 0 {
        return;
    }
    let size = cell_mm * MM;
    let meeting: BTreeSet<Cell> = cells_meeting(&ring, size, false, u64::MAX)
        .unwrap()
        .into_iter()
        .collect();
    let ground: BTreeSet<Cell> = cells_meeting(&ring, size, true, u64::MAX)
        .unwrap()
        .into_iter()
        .collect();
    let edge = edge_cells(&ring, size);
    let held: BTreeSet<Cell> = corners
        .iter()
        .map(|p| Cell::of(construct_solver::Point { x: p[0], y: p[1] }, size))
        .collect();
    let all = site_marks(&ring, size, &held);
    let lo = |k: usize| ring.iter().map(|p| p[k]).min().unwrap().div_euclid(size) - 2;
    let hi = |k: usize| ring.iter().map(|p| p[k]).max().unwrap().div_euclid(size) + 2;
    let mut by_block: BTreeMap<Block, Marks> = BTreeMap::new();
    for j in lo(1)..=hi(1) {
        for i in lo(0)..=hi(0) {
            let cell = Cell { i, j };
            let expected = by_lines(&ring, cell.square(size).unwrap());
            let class = match expected {
                None => Class::Outside,
                Some((true, _)) => Class::Inside,
                Some((false, _)) => Class::Edge,
            };
            assert_eq!(meeting.contains(&cell), expected.is_some(), "{cell:?} met");
            assert_eq!(
                ground.contains(&cell),
                expected.is_some_and(|(_, shared)| shared),
                "{cell:?} met in ground"
            );
            assert_eq!(
                edge.contains(&cell),
                class == Class::Edge,
                "{cell:?} on the edge"
            );
            assert_eq!(class_of(&ring, size, cell), class, "{cell:?}'s class");
            let block = Block::of(cell);
            let found = all
                .get(&block)
                .map_or(Class::Outside, |m| m.mark(cell).class);
            assert_eq!(found, class, "{cell:?}'s mark");
            if held.contains(&cell) {
                assert!(all.get(&block).unwrap().mark(cell).held, "{cell:?} held");
            }
            by_block
                .entry(block)
                .or_insert_with(|| marks(&ring, size, block, |c| held.contains(&c)));
        }
    }
    // A block's marks worked alone are the site's, and a block with none reached has none.
    for (block, alone) in by_block {
        match all.get(&block) {
            Some(found) => assert_eq!(*found, alone, "{block:?}"),
            None => assert!(alone.is_empty(), "{block:?}"),
        }
    }
}

/// Twice the area of a ring.
fn hull_area(ring: &[[i64; 3]]) -> i128 {
    (0..ring.len())
        .map(|k| orient(ring[0], ring[k], ring[(k + 1) % ring.len()]))
        .sum()
}

/// Outlines on cell corners, along cell edges, a corner a step past a cell edge, a sliver.
#[test]
fn chosen_outlines_agree() {
    for at in [
        vec![[0, 0, 0], [20_000, 0, 0], [0, 20_000, 0]],
        vec![
            [0, 0, 0],
            [30_000, 0, 0],
            [30_000, 20_000, 0],
            [0, 20_000, 0],
        ],
        vec![[1, 1, 0], [29_999, 1, 0], [15_000, 25_000, 0]],
        vec![[-5_000, -5_000, 0], [45_000, 0, 0], [40_000, 1, 0]],
        vec![[0, 0, 0], [100_000, 1, 0], [0, 2, 0]],
        vec![
            [-25_000, 3_000, 0],
            [12_000, -31_000, 0],
            [27_000, 18_000, 0],
            [-4_000, 29_000, 0],
        ],
    ] {
        agree(&at, 10_000);
    }
}

/// Any small set of points anywhere over a few cells, edges between grid steps everywhere: every
/// cell's mark and meeting agree with the separating-line test.
#[test]
fn any_outline_agrees() {
    check!()
        .with_type::<Vec<(u16, u16)>>()
        .for_each(|picks: &Vec<(u16, u16)>| {
            let at: Vec<[i64; 3]> = picks
                .iter()
                .take(12)
                .map(|(x, y)| {
                    [
                        i64::from(*x % 50_000) - 25_000,
                        i64::from(*y % 50_000) - 25_000,
                        0,
                    ]
                })
                .collect();
            agree(&at, 10_000);
        });
}

/// Any small set of points on a 5 m grid over cells 10 m across: corners and edges on the cells'
/// own corners and edges everywhere.
#[test]
fn any_grid_outline_agrees() {
    check!()
        .with_type::<Vec<(u8, u8)>>()
        .for_each(|picks: &Vec<(u8, u8)>| {
            let at: Vec<[i64; 3]> = picks
                .iter()
                .take(12)
                .map(|(x, y)| {
                    [
                        (i64::from(*x % 11) - 5) * 5_000,
                        (i64::from(*y % 11) - 5) * 5_000,
                        0,
                    ]
                })
                .collect();
            agree(&at, 10_000);
        });
}
