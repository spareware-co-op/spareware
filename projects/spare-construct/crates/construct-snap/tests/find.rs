//! The finder: which kinds are asked, what is looked at, how snaps are merged a place at a time and
//! ranked, and what is refused; and the kinds a caller adds.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_wrap,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{MM, circle, find, found, mm, segment, st, wall, with_from};
use construct_grids::LIMIT;
use construct_params::{Angle, Length};
use construct_snap::shapes::Dot;
use construct_snap::{
    Ask, Class, Exact, Found, Item, KINDS, Kind, Kinds, Link, Look, Of, RESERVED_KEYS, Scene,
    SnapError, Stroke, Track,
};

/// A kind of the tests': one point at the pointer on every item the finder looked at.
fn near_items(look: &Look<'_>, found: &mut Found) {
    let near: Vec<usize> = look.near().map(|(i, _)| i).collect();
    found.add(&Exact::at(look.pointer()), Class::Point, &near, &[]);
}

/// A kind of the tests': for each pair the finder offers for crossings, a point beside the
/// pointer (a step further along x for each) on the two items.
fn pairs_of_items(look: &Look<'_>, found: &mut Found) {
    let [x, y] = look.pointer();
    for (k, (i, j)) in look.pairs().into_iter().enumerate() {
        found.add(&Exact::at([x + k as i64, y]), Class::Point, &[i, j], &[]);
    }
}

const PROBE: Kind = Kind {
    id: "probe",
    name: "Probe",
    keys: None,
    rank: 1000,
    glyph: &[Stroke::Line(&[[0, 0], [1, 1]])],
    find: near_items,
};

const PAIRS: Kind = Kind {
    id: "pairs",
    name: "Pairs",
    keys: None,
    rank: 1001,
    glyph: &[Stroke::Line(&[[0, 0], [1, 1]])],
    find: pairs_of_items,
};

/// What the probe kind says was looked at for a question at `pointer` within `reach`.
fn looked_at(items: &[Item], pointer: construct_grids::Point, reach: i64) -> Vec<usize> {
    let kinds = Kinds::built_in().with(PROBE).unwrap();
    let ask = common::ask(pointer, reach, &["probe"]);
    let snaps = Scene::new(items.to_vec()).find_among(&ask, &kinds).unwrap();
    assert_eq!(snaps.len(), 1);
    snaps.first().unwrap().items.clone()
}

/// The pairs the pairs kind is offered for a question at `pointer` within `reach`.
fn paired(items: &[Item], pointer: construct_grids::Point, reach: i64) -> Vec<Vec<usize>> {
    let kinds = Kinds::built_in().with(PAIRS).unwrap();
    let ask = common::ask(pointer, reach, &["pairs"]);
    let mut snaps = Scene::new(items.to_vec()).find_among(&ask, &kinds).unwrap();
    snaps.sort_by_key(|s| s.point.x.steps());
    snaps.into_iter().map(|s| s.items).collect()
}

#[test]
fn a_particular_point_wins_over_a_nearer_point_along_a_wall() {
    let items = vec![wall(mm(0, 0), mm(4000, 0))];
    // The pointer is on the wall, 30 mm from its end: the end comes first, the nearest point after.
    let snaps = find(items, &Ask::new(mm(3970, 0), Length::from_mm(50)));
    assert_eq!(
        found(&snaps),
        vec![("end", [4000 * MM, 0]), ("nearest", [3970 * MM, 0])]
    );
    assert_eq!(snaps[0].class, Class::Point);
    assert_eq!(snaps[1].class, Class::Along);
}

#[test]
fn the_nearer_of_two_particular_points_wins() {
    let items = vec![wall(mm(0, 0), mm(100, 0))];
    let snaps = find(items, &common::ask(mm(40, 0), 70 * MM, &["end", "middle"]));
    assert_eq!(
        found(&snaps),
        vec![
            ("middle", [50 * MM, 0]),
            ("end", [0, 0]),
            ("end", [100 * MM, 0])
        ]
    );
}

/// A wall whose end is one grid step short of the pointer, and a wall across whose middle is at
/// the pointer: two points the pointer cannot tell apart at a millimetre a pixel.
fn an_end_a_step_from_a_middle() -> Vec<Item> {
    vec![
        wall(mm(0, 0), st(5000 * MM - 1, 0)),
        wall(mm(5000, -500), mm(5000, 500)),
    ]
}

#[test]
fn within_a_pixel_of_each_other_the_better_kind_wins() {
    // At a millimetre a pixel the end, a step farther than the middle, is in the same pixel: the
    // end ranks first, as its kind does.
    let mut ask = common::ask(mm(5000, 0), 10 * MM, &["end", "middle"]);
    ask.pixel = Some(Length::from_mm(1));
    let snaps = find(an_end_a_step_from_a_middle(), &ask);
    assert_eq!(found(&snaps)[0], ("end", [5000 * MM - 1, 0]));
    assert_eq!(found(&snaps)[1], ("middle", [5000 * MM, 0]));
}

#[test]
fn without_a_pixel_or_a_whole_pixel_apart_the_nearer_wins() {
    // Without a pixel the distances are exact: the middle, at the pointer, is first.
    let ask = common::ask(mm(5000, 0), 10 * MM, &["end", "middle"]);
    let snaps = find(an_end_a_step_from_a_middle(), &ask);
    assert_eq!(found(&snaps)[0], ("middle", [5000 * MM, 0]));
    // A pixel of one step is as exact; a whole pixel apart, the nearer is still first.
    for pixel in [1, MM / 2] {
        let mut ask = common::ask(mm(5000, 0), 10 * MM, &["end", "middle"]);
        ask.pixel = Some(Length::from_steps(pixel));
        let items = vec![
            wall(mm(0, 0), st(5000 * MM - pixel, 0)),
            wall(mm(5000, -500), mm(5000, 500)),
        ];
        let snaps = find(items, &ask);
        assert_eq!(
            found(&snaps)[0],
            ("middle", [5000 * MM, 0]),
            "a pixel of {pixel} steps"
        );
    }
}

#[test]
fn one_place_is_one_snap_named_by_its_best_kind_with_the_others_listed() {
    // Two walls meeting at a corner: the end of each, their crossing and the nearest point of
    // each, all at one place.
    let items = vec![
        wall(mm(0, 0), mm(3000, 0)),
        wall(mm(3000, 0), mm(3000, 3000)),
    ];
    let snaps = find(
        items.clone(),
        &common::ask(mm(3000, 0), 50 * MM, &["nearest", "intersection", "end"]),
    );
    assert_eq!(found(&snaps), vec![("end", [3000 * MM, 0])]);
    assert_eq!(snaps[0].also, vec!["intersection", "nearest"]);
    assert_eq!(snaps[0].items, vec![0, 1]);
    assert_eq!(snaps[0].class, Class::Point);
    assert_eq!(snaps[0].name, "Endpoint");
    // Off the corner, the nearest point of the first wall is a place of its own: Tab steps from
    // the corner to it.
    let snaps = find(
        items,
        &common::ask(mm(2990, 0), 50 * MM, &["nearest", "intersection", "end"]),
    );
    assert_eq!(
        found(&snaps),
        vec![("end", [3000 * MM, 0]), ("nearest", [2990 * MM, 0])]
    );
    assert_eq!(snaps[1].also, Vec::<&str>::new());
}

#[test]
fn only_the_kinds_asked_for_are_found() {
    let items = vec![wall(mm(0, 0), mm(4000, 0))];
    assert_eq!(
        find(items.clone(), &common::ask(mm(3990, 0), 50 * MM, &[])),
        common::NO_SNAPS
    );
    let snaps = find(
        items,
        &common::ask(mm(3990, 0), 50 * MM, &["nearest", "nearest"]),
    );
    assert_eq!(found(&snaps), vec![("nearest", [3990 * MM, 0])]);
}

#[test]
fn an_item_out_of_reach_is_not_looked_at() {
    // Two walls 100 mm apart; within 50 mm of the pointer only the first is looked at.
    let items = vec![wall(mm(0, 0), mm(4000, 0)), wall(mm(0, 100), mm(4000, 100))];
    assert_eq!(looked_at(&items, mm(2000, 10), 50 * MM), vec![0]);
    assert_eq!(looked_at(&items, mm(2000, 90), 50 * MM), vec![1]);
    assert_eq!(looked_at(&items, mm(2000, 50), 50 * MM), vec![0, 1]);
    assert_eq!(
        looked_at(&items, mm(5000, 50), 50 * MM),
        Vec::<usize>::new()
    );
}

#[test]
fn a_box_just_within_reach_on_each_side_is_looked_at() {
    // The pointer sits just outside a short wall's box on each side in turn.
    let items = vec![wall(st(0, 0), st(10, 0))];
    for pointer in [st(-3, 0), st(13, 0), st(5, -3), st(5, 3)] {
        assert_eq!(looked_at(&items, pointer, 3), vec![0], "{pointer:?}");
        assert_eq!(
            looked_at(&items, pointer, 2),
            Vec::<usize>::new(),
            "{pointer:?}"
        );
    }
}

#[test]
fn the_reach_is_measured_from_the_pointer_to_the_rounded_point() {
    // A wall's end 5,000 steps away: found within 5,000, not 4,999; along each axis, and on the
    // diagonal of the box around the pointer, which is outside the reach.
    let items = vec![wall(st(0, 0), st(0, 100_000))];
    assert_eq!(
        find(items.clone(), &common::ask(st(-5_000, 0), 5_000, &["end"])).len(),
        1
    );
    assert_eq!(
        find(items.clone(), &common::ask(st(-5_000, 0), 4_999, &["end"])),
        common::NO_SNAPS
    );
    assert_eq!(
        find(items.clone(), &common::ask(st(0, -5_000), 5_000, &["end"])).len(),
        1
    );
    assert_eq!(
        find(items.clone(), &common::ask(st(0, -5_000), 4_999, &["end"])),
        common::NO_SNAPS
    );
    assert_eq!(
        find(items, &common::ask(st(-4_000, -4_000), 5_000, &["end"])),
        common::NO_SNAPS
    );
}

#[test]
fn items_are_paired_only_where_both_boxes_meet_the_reach() {
    // Two long walls crossing at the origin and a third far along the first: near the crossing
    // the first two are paired; near the third, which shares no box with the second there, only
    // the first and the third.
    let items = vec![
        wall(mm(-5000, 0), mm(5000, 0)),
        wall(mm(0, -5000), mm(0, 5000)),
        wall(mm(4000, -100), mm(4000, 100)),
    ];
    assert_eq!(paired(&items, mm(10, 10), 50 * MM), vec![vec![0, 1]]);
    assert_eq!(paired(&items, mm(-10, -10), 50 * MM), vec![vec![0, 1]]);
    assert_eq!(paired(&items, mm(4000, 10), 50 * MM), vec![vec![0, 2]]);
    // Near the first wall alone, away from both others: no pairs.
    assert_eq!(
        paired(&items, mm(2000, 10), 50 * MM),
        Vec::<Vec<usize>>::new()
    );
    // The crossing itself is found where the pairs are.
    let snaps = find(
        items.clone(),
        &common::ask(mm(10, 10), 50 * MM, &["intersection"]),
    );
    assert_eq!(found(&snaps), vec![("intersection", [0, 0])]);
    assert_eq!(
        find(
            items,
            &common::ask(mm(2000, 10), 50 * MM, &["intersection"])
        ),
        common::NO_SNAPS
    );
}

/// The square of a snap's distance from a pointer.
fn d2(snap: &construct_snap::Snap, pointer: construct_grids::Point) -> i128 {
    let dx = i128::from(snap.point.x.steps() - pointer.x.steps());
    let dy = i128::from(snap.point.y.steps() - pointer.y.steps());
    dx * dx + dy * dy
}

#[test]
fn snaps_by_tab_come_in_one_order_every_time() {
    let items = vec![
        wall(mm(0, 0), mm(1000, 0)),
        wall(mm(1000, 0), mm(1000, 1000)),
        circle(Of::ELEMENT, mm(1000, 0), 100 * MM),
        segment(Of::GRID, mm(-2000, 20), mm(2000, 20)),
    ];
    let pointer = mm(990, 15);
    let ask = with_from(Ask::new(pointer, Length::from_mm(150)), mm(500, 500));
    let first = Scene::new(items.clone()).find(&ask).unwrap();
    let again = Scene::new(items).find(&ask).unwrap();
    assert_eq!(first, again);
    assert!(first.len() > 5);
    // Every particular point before every point along a curve, and within a class by distance:
    // the order is that of (class, distance), with more than one distance in each class.
    let keys: Vec<(Class, i128)> = first.iter().map(|s| (s.class, d2(s, pointer))).collect();
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    assert_eq!(keys, sorted);
    for class in [Class::Point, Class::Along] {
        let mut distances: Vec<i128> = keys
            .iter()
            .filter(|(c, _)| *c == class)
            .map(|(_, d)| *d)
            .collect();
        distances.dedup();
        assert!(distances.len() > 1, "{class:?}");
    }
}

#[test]
fn the_hovered_element_s_snaps_come_first_within_a_class() {
    // The pointer is on the first wall near its end; the second wall's end is nearer than the
    // first's, but the first is hovered.
    let items = vec![
        wall(mm(0, 0), mm(1000, 0)).of_element("w1"),
        wall(mm(997, 6), mm(2000, 6)).of_element("w2"),
    ];
    let mut ask = common::ask(mm(995, 2), 50 * MM, &["end", "nearest"]);
    let snaps = find(items.clone(), &ask);
    assert_eq!(
        found(&snaps),
        vec![
            ("end", [997 * MM, 6 * MM]),
            ("end", [1000 * MM, 0]),
            ("nearest", [995 * MM, 0])
        ]
    );
    assert!(snaps.iter().all(|s| !s.hovered));
    ask.hovered = Some("w1".to_owned());
    let snaps = find(items.clone(), &ask);
    assert_eq!(
        found(&snaps),
        vec![
            ("end", [1000 * MM, 0]),
            ("end", [997 * MM, 6 * MM]),
            ("nearest", [995 * MM, 0])
        ]
    );
    assert_eq!(
        snaps.iter().map(|s| s.hovered).collect::<Vec<_>>(),
        vec![true, false, true]
    );
    // An element no item is part of changes nothing.
    ask.hovered = Some("w9".to_owned());
    assert_eq!(find(items, &ask)[0].items, vec![1]);
}

#[test]
fn a_link_s_snaps_say_where_they_came_from_and_can_be_switched_off() {
    let link = Link {
        id: "site".to_owned(),
        turn: Angle::from_units(0),
        by: mm(1000, 0),
    };
    let items = vec![
        wall(mm(0, 0), mm(1000, 0)),
        wall(mm(0, 0), mm(0, 1000)).in_link(&link).unwrap(),
    ];
    let mut ask = common::ask(mm(1000, 0), 50 * MM, &["end"]);
    let snaps = find(items.clone(), &ask);
    assert_eq!(found(&snaps), vec![("end", [1000 * MM, 0])]);
    assert_eq!(snaps[0].items, vec![0, 1]);
    assert_eq!(snaps[0].links, vec!["site".to_owned()]);
    ask.links_off = vec!["site".to_owned()];
    let snaps = find(items.clone(), &ask);
    assert_eq!(snaps[0].items, vec![0]);
    assert_eq!(snaps[0].links, Vec::<String>::new());
    // A link's item paused on is left out too: the line through the last point parallel to the
    // linked wall is found, then not.
    let mut ask = with_from(common::ask(mm(10, 600), 50 * MM, &["parallel"]), mm(0, 300));
    ask.paused = vec![1];
    let snaps = find(items.clone(), &ask);
    assert_eq!(found(&snaps), vec![("parallel", [0, 600 * MM])]);
    assert_eq!(snaps[0].links, vec!["site".to_owned()]);
    ask.links_off = vec!["site".to_owned()];
    assert_eq!(find(items, &ask), common::NO_SNAPS);
}

#[test]
fn the_kinds_built_in_are_each_usable_and_none_shares_an_id_keys_or_rank() {
    // No two share an id, keys or a rank (a kind's own name, keys, rank and glyph are checked in
    // its own test file, so adding a kind's file touches no test here).
    assert_eq!(common::first_shared(KINDS.iter().map(|k| k.id)), None);
    assert_eq!(
        common::first_shared(KINDS.iter().filter_map(|k| k.keys)),
        None
    );
    assert_eq!(common::first_shared(KINDS.iter().map(|k| k.rank)), None);
    // Which sees a shared one.
    assert_eq!(common::first_shared(["se", "sm", "se"]), Some("se"));
    // Each added in turn to no kinds: each usable, and the set the same as the built in, in the
    // order of their ranks.
    let mut added = Kinds::none();
    for kind in KINDS {
        added = added.with(*kind).unwrap();
    }
    let kinds = Kinds::built_in();
    let listed = |set: &Kinds| -> Vec<&'static str> { set.list().iter().map(|k| k.id).collect() };
    assert_eq!(listed(&added), listed(&kinds));
    assert_eq!(kinds.list().len(), KINDS.len());
    let ranks: Vec<u16> = kinds.list().iter().map(|k| k.rank).collect();
    assert!(ranks.windows(2).all(|w| w[0] < w[1]), "{ranks:?}");
    // None takes the keys kept for other uses.
    assert_eq!(RESERVED_KEYS, &["so", "ss", "s2", "sr", "sg"]);
    assert!(
        kinds
            .list()
            .iter()
            .all(|k| k.keys.is_none_or(|keys| !RESERVED_KEYS.contains(&keys)))
    );
    // Asked with every kind on by default, in rank order.
    assert_eq!(Ask::new(mm(0, 0), Length::from_mm(1)).kinds, listed(&kinds));
}

#[test]
fn a_set_of_kinds_refuses_one_that_shares_an_id_keys_or_rank() {
    let end = *KINDS.iter().find(|k| k.id == "end").unwrap();
    let clash = |kind: Kind| Kinds::built_in().with(kind).unwrap_err();
    for kind in [
        Kind {
            keys: None,
            rank: 1,
            ..end
        },
        Kind {
            id: "corner",
            rank: 1,
            ..end
        },
        Kind {
            id: "corner",
            keys: None,
            ..end
        },
    ] {
        assert_eq!(
            clash(kind),
            SnapError::BadKind(format!("{} has the id, keys or rank of end", kind.id))
        );
    }
    // Two kinds with no keys share none: one more is added beside the built in kinds without.
    let keyless = Kind {
        id: "corner",
        keys: None,
        rank: 1,
        ..end
    };
    assert!(KINDS.iter().any(|k| k.keys.is_none()));
    assert_eq!(
        Kinds::built_in().with(keyless).unwrap().list()[0].id,
        "corner"
    );
}

#[test]
fn a_kind_without_a_usable_id_is_refused_in_words() {
    for (kind, words) in [
        (
            Kind {
                id: "Corner",
                ..PROBE
            },
            "\"Corner\" is not lower case letters, digits and single dashes",
        ),
        (
            Kind {
                id: "corner-",
                ..PROBE
            },
            "\"corner-\" is not lower case letters, digits and single dashes",
        ),
        (
            Kind {
                id: "a--b",
                ..PROBE
            },
            "\"a--b\" is not lower case letters, digits and single dashes",
        ),
        (
            Kind { id: "", ..PROBE },
            "\"\" is not lower case letters, digits and single dashes",
        ),
        (
            Kind { id: "2d", ..PROBE },
            "\"2d\" is not lower case letters, digits and single dashes",
        ),
        (
            Kind { id: "a_b", ..PROBE },
            "\"a_b\" is not lower case letters, digits and single dashes",
        ),
    ] {
        assert_eq!(
            Kinds::built_in().with(kind).unwrap_err(),
            SnapError::BadKind(words.to_owned())
        );
    }
}

#[test]
fn a_kind_without_usable_keys_a_name_or_a_glyph_is_refused_in_words() {
    for (kind, words) in [
        (
            Kind {
                keys: Some("so"),
                ..PROBE
            },
            "probe's keys \"so\" are not s and a letter, or are kept for another use",
        ),
        (
            Kind {
                keys: Some("ss"),
                ..PROBE
            },
            "probe's keys \"ss\" are not s and a letter, or are kept for another use",
        ),
        (
            Kind {
                keys: Some("xj"),
                ..PROBE
            },
            "probe's keys \"xj\" are not s and a letter, or are kept for another use",
        ),
        (
            Kind {
                keys: Some("s"),
                ..PROBE
            },
            "probe's keys \"s\" are not s and a letter, or are kept for another use",
        ),
        (
            Kind {
                keys: Some("sjk"),
                ..PROBE
            },
            "probe's keys \"sjk\" are not s and a letter, or are kept for another use",
        ),
        (
            Kind {
                keys: Some("s1"),
                ..PROBE
            },
            "probe's keys \"s1\" are not s and a letter, or are kept for another use",
        ),
        (
            Kind {
                keys: Some("s2"),
                ..PROBE
            },
            "probe's keys \"s2\" are not s and a letter, or are kept for another use",
        ),
        (
            Kind {
                keys: Some("sr"),
                ..PROBE
            },
            "probe's keys \"sr\" are not s and a letter, or are kept for another use",
        ),
        (
            Kind {
                keys: Some("sg"),
                ..PROBE
            },
            "probe's keys \"sg\" are not s and a letter, or are kept for another use",
        ),
        (Kind { name: " ", ..PROBE }, "probe has no name or no glyph"),
        (
            Kind {
                glyph: &[],
                ..PROBE
            },
            "probe has no name or no glyph",
        ),
    ] {
        assert_eq!(
            Kinds::built_in().with(kind).unwrap_err(),
            SnapError::BadKind(words.to_owned())
        );
    }
}

#[test]
fn a_caller_s_kinds_that_share_nothing_are_added() {
    // A kind with digits and dashes is fine, and so is a rank between two of the built in: it
    // goes between them.
    let between = Kinds::built_in()
        .with(Kind {
            id: "a-2",
            rank: 15,
            ..PROBE
        })
        .unwrap();
    let ids: Vec<&str> = between.list().iter().take(3).map(|k| k.id).collect();
    assert_eq!(ids, ["close", "a-2", "end"]);
    // Two of a caller's go after the built in, in the order of their ranks, whichever is added
    // first; no kinds and a caller's own are just those.
    let mut set = Kinds::built_in();
    for kind in [PAIRS, PROBE] {
        set = set.with(kind).unwrap();
    }
    let last: Vec<&str> = set.list().iter().rev().take(2).map(|k| k.id).collect();
    assert_eq!(last, [PAIRS.id, PROBE.id]);
    let own = Kinds::none().with(PAIRS).unwrap().with(PROBE).unwrap();
    let ids: Vec<&str> = own.list().iter().map(|k| k.id).collect();
    assert_eq!(ids, [PROBE.id, PAIRS.id]);
    assert_eq!(Kinds::default().list().len(), KINDS.len());
}

#[test]
fn a_caller_s_kind_is_found_among_the_built_in_and_ranked_with_them() {
    let items = vec![wall(mm(0, 0), mm(1000, 0))];
    let kinds = Kinds::built_in().with(PROBE).unwrap();
    let ask = common::ask(mm(1000, 0), 50 * MM, &["end", "probe"]);
    let snaps = Scene::new(items.clone()).find_among(&ask, &kinds).unwrap();
    // At the wall's end the probe's point is the end: named by the end, ranked first.
    assert_eq!(found(&snaps), vec![("end", [1000 * MM, 0])]);
    assert_eq!(snaps[0].also, vec!["probe"]);
    // The built in alone do not know it.
    assert_eq!(
        Scene::new(items).find(&ask),
        Err(SnapError::UnknownKind("probe".to_owned()))
    );
}

#[test]
fn a_question_that_cannot_be_answered_is_refused_in_words() {
    let scene = Scene::new(vec![wall(mm(0, 0), mm(1000, 0))]);
    let mut ask = Ask::new(mm(0, 0), Length::from_mm(10));
    ask.kinds = vec!["corner".to_owned()];
    assert_eq!(
        scene.find(&ask),
        Err(SnapError::UnknownKind("corner".to_owned()))
    );
    assert_eq!(
        SnapError::UnknownKind("corner".to_owned()).to_string(),
        "there is no snap called \"corner\""
    );
    for reach in [0, -1, LIMIT.steps() + 1] {
        let ask = Ask::new(mm(0, 0), Length::from_steps(reach));
        assert_eq!(scene.find(&ask), Err(SnapError::NoReach), "{reach}");
    }
    assert!(scene.find(&Ask::new(mm(0, 0), LIMIT)).is_ok());
    for increment in [0, -1, LIMIT.steps() + 1] {
        let mut ask = Ask::new(mm(0, 0), Length::from_mm(10));
        ask.increment = Some(Length::from_steps(increment));
        assert_eq!(scene.find(&ask), Err(SnapError::NoReach), "{increment}");
    }
    let mut ask = Ask::new(mm(0, 0), Length::from_mm(10));
    ask.increment = Some(LIMIT);
    assert!(scene.find(&ask).is_ok());
    let ask = Ask::new(st(LIMIT.steps() + 1, 0), Length::from_mm(10));
    assert_eq!(scene.find(&ask), Err(SnapError::OutOfRange));
    let ask = with_from(
        Ask::new(mm(0, 0), Length::from_mm(10)),
        st(0, -LIMIT.steps() - 1),
    );
    assert_eq!(scene.find(&ask), Err(SnapError::OutOfRange));
    let mut ask = Ask::new(mm(0, 0), Length::from_mm(10));
    ask.first = Some(st(0, LIMIT.steps() + 1));
    assert_eq!(scene.find(&ask), Err(SnapError::OutOfRange));
    let mut ask = Ask::new(mm(0, 0), Length::from_mm(10));
    ask.paused = vec![0, 1];
    assert_eq!(scene.find(&ask), Err(SnapError::NoItem(1)));
    ask.paused = vec![0];
    assert!(scene.find(&ask).is_ok());
}

#[test]
fn a_snap_beyond_the_limit_is_left_out() {
    // An end at the limit is found.
    let edge = LIMIT.steps();
    let items = vec![wall(st(edge - 100, 0), st(edge, 0))];
    let snaps = find(items, &common::ask(st(edge, 0), 10, &["end"]));
    assert_eq!(found(&snaps), vec![("end", [edge, 0])]);
    // Two tracking lines crossing 3 steps past the limit, and the foot on the slanted one past it
    // too, within reach of a pointer at the limit: only the foot on the level one is kept.
    let tracks = vec![
        Track::across(st(0, 0)).unwrap(),
        Track::new(st(edge, 3), [1, -1]).unwrap(),
    ];
    let ask = common::with_tracks(common::ask(st(edge, 0), 10, &["tracking"]), tracks);
    let snaps = find(Vec::new(), &ask);
    assert_eq!(found(&snaps), vec![("tracking", [edge, 0])]);
    assert_eq!(snaps[0].tracks, vec![0]);
    // The same on the other side and along y.
    let tracks = vec![
        Track::up(st(0, -edge)).unwrap(),
        Track::new(st(3, -edge), [1, 1]).unwrap(),
    ];
    let ask = common::with_tracks(common::ask(st(0, -edge), 10, &["tracking"]), tracks);
    let snaps = find(Vec::new(), &ask);
    assert_eq!(found(&snaps), vec![("tracking", [0, -edge])]);
}

#[test]
fn the_best_is_the_first() {
    let scene = Scene::new(vec![wall(mm(0, 0), mm(4000, 0))]);
    let ask = Ask::new(mm(3970, 0), Length::from_mm(50));
    assert_eq!(scene.best(&ask).unwrap().unwrap().kind, "end");
    let far = Ask::new(mm(3970, 900), Length::from_mm(50));
    assert_eq!(scene.best(&far).unwrap(), None);
    assert_eq!(scene.items().len(), 1);
    // A point item has no box but its point, and is looked at there.
    let dot = Item::new(Of::ELEMENT, Dot::new(mm(5, 5)).unwrap());
    assert_eq!(looked_at(&[dot], mm(5, 6), MM), vec![0]);
}
