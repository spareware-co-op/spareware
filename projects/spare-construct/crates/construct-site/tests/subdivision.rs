//! A site's sub-divisions (src/subdivision.rs): outlines kept in one order, refused in words where
//! they cannot be, overlaps found exactly, records read back strictly, and the blocks each reaches.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{id, material, stored};
use construct_params::Length;
use construct_site::{
    Block, ELEVATION_ARG, ELEVATION_LIMIT, MOST_BLOCKS, MOST_CORNERS, MOST_IN_BLOCK, Rings,
    SiteError, Subdivision, index_of, index_record, is_subdivision_part, listing_of,
    listing_record, subdivision_of, subdivision_record,
};
use std::collections::BTreeSet;

fn sub(rings: Rings) -> Result<Subdivision, SiteError> {
    Subdivision::new(id("S-1"), material("concrete-regular"), rings)
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<[i64; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Whether the place `p` is inside `rings` by the even-odd rule, in floating point: for places
/// that are on no side.
fn inside(rings: &Rings, p: [f64; 2]) -> bool {
    let mut odd = false;
    for ring in rings {
        for k in 0..ring.len() {
            let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
            let (ay, by) = (a[1] as f64, b[1] as f64);
            if (ay > p[1]) != (by > p[1]) {
                let x = a[0] as f64 + (p[1] - ay) * (b[0] - a[0]) as f64 / (by - ay);
                if x > p[0] {
                    odd = !odd;
                }
            }
        }
    }
    odd
}

/// Each ring is kept anticlockwise from its least corner, the rings by their least corners.
#[test]
fn an_outline_is_kept_in_one_order() {
    let clockwise = vec![[30, 30], [30, 10], [10, 10], [10, 30]];
    let hole = vec![[25, 15], [15, 15], [15, 25]];
    let s = sub(vec![hole, clockwise]).unwrap();
    assert_eq!(
        s.rings(),
        &vec![
            vec![[10, 10], [30, 10], [30, 30], [10, 30]],
            vec![[15, 15], [25, 15], [15, 25]],
        ]
    );
    assert_eq!(s.site(), &id("S-1"));
    assert_eq!(s.material(), &material("concrete-regular"));
}

/// What cannot be an outline is refused, in words.
#[test]
fn outlines_that_cannot_be_are_refused() {
    for rings in [
        vec![],
        vec![vec![[0, 0], [10, 0]]],
        vec![vec![[0, 0], [10, 0], [10, 0], [0, 10]]],
        vec![vec![[0, 0], [10, 0], [20, 0]]],
    ] {
        assert_eq!(sub(rings), Err(SiteError::RingShort));
    }
    // A bow tie, a ring folding back along itself, two rings touching at a corner, and two
    // crossing.
    for rings in [
        vec![vec![[0, 0], [10, 10], [10, 0], [0, 12]]],
        vec![vec![[0, 0], [10, 0], [5, 0], [5, 5]]],
        vec![rect(0, 0, 10, 10), rect(10, 10, 20, 20)],
        vec![rect(0, 0, 10, 10), rect(5, 5, 20, 20)],
        vec![rect(0, 0, 10, 10), rect(0, 0, 5, 5)],
    ] {
        let refused = sub(rings.clone());
        assert!(
            matches!(refused, Err(SiteError::RingsMeet { .. })),
            "{rings:?}: {refused:?}"
        );
    }
    let far = construct_solver::COORD_LIMIT + 1;
    assert!(matches!(
        sub(vec![rect(0, 0, far, 10)]),
        Err(SiteError::CornerFar { .. })
    ));
    let many: Vec<[i64; 2]> = (0..=i64::try_from(MOST_CORNERS).unwrap())
        .map(|k| [k, k * k])
        .collect();
    assert_eq!(sub(vec![many]), Err(SiteError::CornersFull));
    // A hole, and an island in it, are outlines.
    assert!(
        sub(vec![
            rect(0, 0, 30, 30),
            rect(10, 10, 20, 20),
            rect(13, 13, 17, 17)
        ])
        .is_ok()
    );
    let words = SiteError::RingsMeet {
        at: "x 0 mm, y 0 mm".to_owned(),
    }
    .to_string();
    assert!(words.contains("meets another side"), "{words}");
}

/// Overlaps are found exactly: sharing a side or a corner is not one, any ground in both is.
#[test]
fn overlaps_are_found_exactly() {
    let a = sub(vec![rect(0, 0, 10, 10)]).unwrap();
    let cases = [
        (rect(20, 0, 30, 10), false),
        (rect(10, 0, 20, 10), false),
        (rect(10, 2, 20, 8), false),
        (rect(10, 10, 20, 20), false),
        (rect(5, 5, 15, 15), true),
        (rect(2, 2, 8, 8), true),
        (rect(0, 0, 10, 10), true),
        (rect(0, 0, 5, 10), true),
        (rect(-5, -5, 15, 15), true),
        (vec![[10, 0], [20, 5], [10, 10]], false),
        (vec![[9, 0], [20, 5], [10, 10]], true),
    ];
    for (ring, want) in cases {
        let b = sub(vec![ring.clone()]).unwrap();
        assert_eq!(a.overlaps(&b), want, "{ring:?}");
        assert_eq!(b.overlaps(&a), want, "{ring:?} the other way");
    }
    // In a hole: no overlap; across the hole's side: one.
    let holed = sub(vec![rect(0, 0, 30, 30), rect(10, 10, 20, 20)]).unwrap();
    assert!(!holed.overlaps(&sub(vec![rect(10, 10, 20, 20)]).unwrap()));
    assert!(!holed.overlaps(&sub(vec![rect(12, 12, 18, 18)]).unwrap()));
    assert!(holed.overlaps(&sub(vec![rect(5, 12, 18, 18)]).unwrap()));
    let words = SiteError::Overlaps {
        other: "Lawn".to_owned(),
    }
    .to_string();
    assert!(words.contains("overlaps Lawn"), "{words}");
}

/// A record reads back as it was written, and one in another spelling is refused.
#[test]
fn the_record_reads_back_exactly() {
    let s = sub(vec![rect(0, 0, 10, 10), rect(2, 2, 4, 4)]).unwrap();
    let record = subdivision_record(&id("D-1"), &id("doc"), "Path", &s);
    assert_eq!(subdivision_of(&record).unwrap(), s);
    let mut turned = record.clone();
    turned.recipe.args.insert(
        "rings".to_owned(),
        serde_json::json!([
            [[10, 10], [0, 10], [0, 0], [10, 0]],
            [[2, 2], [4, 2], [4, 4], [2, 4]]
        ]),
    );
    assert!(matches!(
        subdivision_of(&turned),
        Err(SiteError::Malformed(_))
    ));
    let mut other = record;
    other.kind = "wall".to_owned();
    assert!(matches!(
        subdivision_of(&other),
        Err(SiteError::NotASite(_))
    ));
}

/// A pad's elevation is kept in its record in a length's stored spelling and read back: as far
/// as the limit above or below the project's zero, but no further; taken away, the record is the
/// plain sub-division's again, which holds no elevation. An elevation in another spelling, or one
/// past the limit, is refused.
#[test]
fn a_pads_elevation_reads_back_within_the_limit() {
    let plain = sub(vec![rect(0, 0, 10, 10)]).unwrap();
    assert_eq!(plain.elevation(), None);
    let bare = subdivision_record(&id("D-1"), &id("doc"), "Pad", &plain);
    assert!(!bare.recipe.args.contains_key(ELEVATION_ARG));
    let limit = ELEVATION_LIMIT.steps();
    for steps in [limit, -limit, 0, 6_400_000] {
        let level = Length::from_steps(steps);
        let pad = plain.clone().with_elevation(Some(level)).unwrap();
        assert_eq!(pad.elevation(), Some(level));
        let record = subdivision_record(&id("D-1"), &id("doc"), "Pad", &pad);
        assert_eq!(
            record.recipe.args[ELEVATION_ARG],
            serde_json::json!(stored(level))
        );
        assert_eq!(subdivision_of(&record).unwrap(), pad);
        assert_eq!(pad.with_elevation(None).unwrap(), plain);
    }
    for steps in [limit + 1, -limit - 1] {
        assert!(matches!(
            plain
                .clone()
                .with_elevation(Some(Length::from_steps(steps))),
            Err(SiteError::PadFar)
        ));
    }
    let mut wrong = bare;
    wrong
        .recipe
        .args
        .insert(ELEVATION_ARG.to_owned(), serde_json::json!(6_400));
    assert!(matches!(
        subdivision_of(&wrong),
        Err(SiteError::Malformed(_))
    ));
    wrong.recipe.args.insert(
        ELEVATION_ARG.to_owned(),
        serde_json::json!(stored(Length::from_steps(limit + 1))),
    );
    assert!(matches!(subdivision_of(&wrong), Err(SiteError::PadFar)));
}

/// The site's listing of the blocks that list sub-divisions reads back as it was written: under
/// the site's own ID, never empty, and one of another site, kind or spelling is refused.
#[test]
fn the_listing_reads_back_exactly() {
    let blocks: BTreeSet<Block> = [
        Block { i: -3, j: 2 },
        Block { i: 0, j: 0 },
        Block { i: 7, j: -1 },
    ]
    .into_iter()
    .collect();
    let record = listing_record(&id("S-1"), &id("doc"), "Lot", &blocks).unwrap();
    assert_eq!(record.id, id("S-1.d"));
    assert_eq!(listing_of(&record, &id("S-1")).unwrap(), blocks);
    assert!(matches!(
        listing_of(&record, &id("S-2")),
        Err(SiteError::Malformed(_))
    ));
    assert_eq!(
        listing_record(&id("S-1"), &id("doc"), "Lot", &BTreeSet::new()),
        Err(SiteError::TooFew { count: 0 })
    );
    let mut turned = record.clone();
    turned.recipe.args.insert(
        "listed".to_owned(),
        serde_json::json!([[7, -1], [0, 0], [-3, 2]]),
    );
    assert!(matches!(
        listing_of(&turned, &id("S-1")),
        Err(SiteError::Malformed(_))
    ));
    let mut other = record;
    other.kind = "wall".to_owned();
    assert!(matches!(
        listing_of(&other, &id("S-1")),
        Err(SiteError::NotASite(_))
    ));
}

/// The blocks a sub-division reaches: every block inside it or that its outline comes near, and
/// none far from it; a long thin one reaches the blocks along it, not its box.
#[test]
fn the_blocks_it_reaches() {
    // Cells of 10 steps, blocks of 40.
    let small = sub(vec![rect(5, 5, 35, 35)]).unwrap();
    let want: BTreeSet<Block> = (-1..=1)
        .flat_map(|j| (-1..=1).map(move |i| Block { i, j }))
        .collect();
    assert_eq!(
        small
            .blocks(10)
            .unwrap()
            .into_iter()
            .collect::<BTreeSet<_>>(),
        want
    );
    let big = sub(vec![rect(0, 0, 400, 400)]).unwrap();
    let blocks: BTreeSet<Block> = big.blocks(10).unwrap().into_iter().collect();
    for i in 0..10 {
        for j in 0..10 {
            assert!(blocks.contains(&Block { i, j }), "{i}, {j} is inside");
        }
    }
    assert!(
        blocks
            .iter()
            .all(|b| (-2..=11).contains(&b.i) && (-2..=11).contains(&b.j))
    );
    let road = sub(vec![vec![
        [0, 0],
        [40_000, 39_990],
        [40_000, 40_000],
        [0, 10],
    ]])
    .unwrap();
    // About a thousand blocks long: the blocks along it, never the million of its box. One long
    // side runs a hair under the diagonal and the other a hair over, so they pass the blocks of
    // three diagonals, and with the eight round each, seven: at most 7 in each of the 1,003
    // columns from -1 to 1,001.
    let along = road.blocks(10).unwrap();
    assert!(along.len() <= 7 * 1003, "{}", along.len());
    let huge = sub(vec![rect(0, 0, 40 * 200, 40 * 200)]).unwrap();
    assert_eq!(huge.blocks(10), Err(SiteError::TooManyBlocks));
    const { assert!(MOST_BLOCKS < 200 * 200) };
}

/// Any two outlines: an overlap is the same either way round, an outline overlaps itself, and a
/// place found inside both (in floating point, away from their sides) is an overlap; for two
/// rectangles, an overlap is exactly their ranges overlapping on both axes.
#[test]
fn any_two_outlines_overlap_as_their_ground_does() {
    bolero::check!()
        .with_type::<([(u8, u8); 3], [(u8, u8); 3], [u8; 4], [u8; 4])>()
        .for_each(|(t, u, r, q)| {
            let tri = |v: &[(u8, u8); 3]| {
                vec![
                    v.map(|(x, y)| [i64::from(x % 20), i64::from(y % 20)])
                        .to_vec(),
                ]
            };
            let box_of = |v: &[u8; 4]| {
                let (x0, x1) = (
                    i64::from(v[0].min(v[2]) % 20),
                    i64::from(v[0].max(v[2]) % 20),
                );
                let (y0, y1) = (
                    i64::from(v[1].min(v[3]) % 20),
                    i64::from(v[1].max(v[3]) % 20),
                );
                (x0, y0, x1.max(x0 + 1), y1.max(y0 + 1))
            };
            let (a, b) = (box_of(r), box_of(q));
            let (ra, rb) = (
                sub(vec![rect(a.0, a.1, a.2, a.3)]).unwrap(),
                sub(vec![rect(b.0, b.1, b.2, b.3)]).unwrap(),
            );
            let want = a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3;
            assert_eq!(ra.overlaps(&rb), want, "{a:?} {b:?}");
            for (x, y) in [(tri(t), tri(u)), (tri(t), vec![rect(a.0, a.1, a.2, a.3)])] {
                let (Ok(sx), Ok(sy)) = (sub(x.clone()), sub(y.clone())) else {
                    continue;
                };
                assert_eq!(sx.overlaps(&sy), sy.overlaps(&sx));
                assert!(sx.overlaps(&sx));
                let found = (0..160).any(|i| {
                    (0..160).any(|j| {
                        // Offsets no side through grid points passes exactly.
                        let p = [f64::from(i) / 8.0 + 0.0371, f64::from(j) / 8.0 + 0.0583];
                        inside(&x, p) && inside(&y, p)
                    })
                });
                if found {
                    assert!(sx.overlaps(&sy), "{x:?} {y:?}");
                }
            }
        });
}

/// An outline of exactly the most corners is kept, as are corners at construct-solver's reach on
/// either axis; a corner past it on the y axis is refused, as on the x axis.
#[test]
fn outlines_at_their_limits_are_kept() {
    let most: Vec<[i64; 2]> = (0..i64::try_from(MOST_CORNERS).unwrap())
        .map(|k| [k, k * k])
        .collect();
    assert_eq!(sub(vec![most]).unwrap().rings()[0].len(), MOST_CORNERS);
    let reach = construct_solver::COORD_LIMIT;
    assert!(sub(vec![rect(0, 0, reach, reach)]).is_ok());
    assert!(sub(vec![rect(-reach, -reach, 0, 0)]).is_ok());
    assert!(matches!(
        sub(vec![rect(0, 0, 10, reach + 1)]),
        Err(SiteError::CornerFar { .. })
    ));
}

/// Exactly the most blocks are kept, whether all near the outline (a strip 2,045 blocks long
/// inside two rows of blocks reaches the 2,048 columns from -1 to 2,046 in the four rows from -1
/// to 2) or most of them inside it (64 columns by 128 rows); a strip one row high whose outline
/// alone comes near 2,731 columns of three blocks is refused, and one a column shorter, 8,190
/// blocks, is not.
#[test]
fn exactly_the_most_blocks_are_kept() {
    // Cells of 10 steps, blocks of 40.
    let strip = sub(vec![rect(5, 5, 2045 * 40 + 5, 75)]).unwrap();
    assert_eq!(strip.blocks(10).unwrap().len(), MOST_BLOCKS);
    let field = sub(vec![rect(5, 5, 61 * 40 + 5, 125 * 40 + 5)]).unwrap();
    assert_eq!(field.blocks(10).unwrap().len(), MOST_BLOCKS);
    let long = sub(vec![rect(5, 5, 2728 * 40 + 5, 35)]).unwrap();
    assert_eq!(long.blocks(10), Err(SiteError::TooManyBlocks));
    let shorter = sub(vec![rect(5, 5, 2727 * 40 + 5, 35)]).unwrap();
    assert_eq!(shorter.blocks(10).unwrap().len(), 3 * 2730);
}

/// The blocks inside a hole, away from its sides, are not reached; every other block of the
/// outline's square is.
#[test]
fn the_blocks_inside_a_hole_are_not_reached() {
    let holed = sub(vec![rect(0, 0, 400, 400), rect(100, 100, 300, 300)]).unwrap();
    let blocks: BTreeSet<Block> = holed.blocks(10).unwrap().into_iter().collect();
    for i in 0..10 {
        for j in 0..10 {
            let in_hole = (4..=5).contains(&i) && (4..=5).contains(&j);
            assert_eq!(blocks.contains(&Block { i, j }), !in_hole, "{i}, {j}");
        }
    }
}

/// A sub-division, a block's list of them and the site's listing are the records only the
/// sub-division commands write; a record of another kind is not one of them.
#[test]
fn a_sub_division_s_records_are_told_apart() {
    let s = sub(vec![rect(0, 0, 10, 10)]).unwrap();
    let block = Block { i: 0, j: 0 };
    let ids: BTreeSet<_> = [id("D-1")].into_iter().collect();
    let blocks: BTreeSet<Block> = [block].into_iter().collect();
    let mut record = subdivision_record(&id("D-1"), &id("doc"), "Path", &s);
    assert!(is_subdivision_part(&record));
    let index = index_record(&id("S-1"), &id("doc"), "Lot", block, &ids).unwrap();
    assert!(is_subdivision_part(&index));
    let listing = listing_record(&id("S-1"), &id("doc"), "Lot", &blocks).unwrap();
    assert!(is_subdivision_part(&listing));
    record.kind = "wall".to_owned();
    assert!(!is_subdivision_part(&record));
}

/// Outlines sharing a side or a corner overlap exactly when ground beside a shared piece is in
/// both: two sharing the side from 0, 1 to 5, 5 with both on its left do; a triangle and a four
/// that share a corner, a rectangle and a triangle meeting at the rectangle's corner, and a
/// rectangle beside a thin triangle whose upright side is in line with the rectangle's but above
/// it, do not.
#[test]
fn overlaps_along_shared_sides_and_corners_are_exact() {
    let cases = [
        (
            vec![[0, 1], [5, 5], [3, 4]],
            vec![[0, 1], [5, 5], [4, 5], [0, 4]],
            true,
        ),
        (
            vec![[0, 4], [2, 2], [5, 1]],
            vec![[0, 0], [2, 1], [1, 3], [0, 4]],
            false,
        ),
        (rect(3, 0, 5, 3), vec![[-1, 9], [5, 3], [8, 1]], false),
        (rect(1, 1, 4, 2), vec![[0, 1], [1, 4], [1, 5]], false),
    ];
    for (a, b, want) in cases {
        let (sa, sb) = (sub(vec![a.clone()]).unwrap(), sub(vec![b.clone()]).unwrap());
        assert_eq!(sa.overlaps(&sb), want, "{a:?} {b:?}");
        assert_eq!(sb.overlaps(&sa), want, "{a:?} {b:?} the other way");
    }
}

/// A block's list of sub-divisions reads back as it was written, and is refused, in words, as a
/// record of another kind, of another site or of another block.
#[test]
fn a_block_s_list_reads_back_as_written() {
    let block = Block { i: 2, j: 3 };
    let ids: BTreeSet<_> = [id("D-1"), id("D-2")].into_iter().collect();
    let mut record = index_record(&id("S-1"), &id("doc"), "Lot", block, &ids).unwrap();
    assert_eq!(index_of(&record, &id("S-1"), block).unwrap(), ids);
    assert_eq!(
        index_of(&record, &id("S-2"), block),
        Err(SiteError::Malformed(
            "a block's sub-divisions of another site".to_owned()
        ))
    );
    assert_eq!(
        index_of(&record, &id("S-1"), Block { i: 3, j: 3 }),
        Err(SiteError::Malformed(
            "a block's sub-divisions of another block".to_owned()
        ))
    );
    record.kind = "wall".to_owned();
    assert_eq!(
        index_of(&record, &id("S-1"), block),
        Err(SiteError::NotASite("Lot is a wall".to_owned()))
    );
}

/// A block lists at most `MOST_IN_BLOCK` sub-divisions, read back whole; one more is refused, and so
/// is a list of none.
#[test]
fn a_block_s_list_holds_at_most_its_limit() {
    let block = Block { i: 0, j: 0 };
    let mut ids: BTreeSet<_> = (0..MOST_IN_BLOCK).map(|k| id(&format!("D-{k}"))).collect();
    let record = index_record(&id("S-1"), &id("doc"), "Lot", block, &ids).unwrap();
    assert_eq!(index_of(&record, &id("S-1"), block).unwrap(), ids);
    ids.insert(id("E-1"));
    assert_eq!(
        index_record(&id("S-1"), &id("doc"), "Lot", block, &ids),
        Err(SiteError::BlockFull)
    );
    assert_eq!(
        index_record(&id("S-1"), &id("doc"), "Lot", block, &BTreeSet::new()),
        Err(SiteError::TooFew { count: 0 })
    );
}
