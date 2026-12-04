//! Where the parts of a curtain wall meet a mullion made from one of the document's profiles (job
//! 14.1c, piece A126): a glazed or solid panel, and a mullion that stops at a crossing, end at the
//! mullion's material across their own thickness, touching it, not at its box; a mullion running
//! through a crossing with nothing after it ends where the panel beyond it does. Each case here
//! ended at the box before.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{every, glazed, material, mm, mullion};
use construct_curtain::{
    Crossing, Curtain, CurtainError, CurtainSpec, Direction, Edits, Grid, Infill, MullionPlace,
    Mullions, Panel, PanelPlace, Profile, Segment,
};
use construct_params::Length;
use construct_profiles::{Profile as Section, ProfileError, Shape};
use kit_core::Id;

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// The document's profiles these tests name.
fn find(named: &Id) -> Result<Section, ProfileError> {
    let (word, sizes): (&str, &[(&str, i64)]) = match named.as_str() {
        "tee-60" => (
            "tee",
            &[("width", 60), ("depth", 120), ("flange", 10), ("web", 8)],
        ),
        "circle-60" => ("circle", &[("diameter", 60)]),
        "trapezoid-80" => ("corner-trapezoid", &[("size", 80), ("cut", 20)]),
        "round-60" => ("corner-round", &[("radius", 60)]),
        _ => return Err(ProfileError::Missing(named.clone())),
    };
    let sizes: Vec<(&str, Length)> = sizes.iter().map(|&(n, v)| (n, mm(v))).collect();
    Section::new(Shape::of_lengths(word, &sizes)?)
}

/// A mullion made from the document's profile `name`, centred on the wall's line.
fn made_from(name: &str) -> Profile {
    Profile::made_from(id(name), mm(0), material("timber-douglas-fir")).unwrap()
}

/// A wall 3 m long and 2 m high, lines every 1.5 m along and every 1 m up, holding `panel`, its
/// type's profiles read in, with `edits`.
fn wall(mullions: Mullions, crossing: Crossing, panel: Panel, edits: Edits) -> Curtain {
    let spec = CurtainSpec::new(every(1500), every(1000), panel, mullions, crossing)
        .unwrap()
        .read_in(find)
        .unwrap();
    Curtain::new(mm(3000), mm(2000), spec, edits).unwrap()
}

/// `interior` on the interior vertical lines and `across` on the interior horizontal ones, 50 mm
/// square rectangles on the borders.
fn mullions(interior: Profile, across: Profile) -> Mullions {
    Mullions {
        interior_vertical: Some(interior),
        interior_horizontal: Some(across),
        border_vertical: Some(mullion(50, 50)),
        border_horizontal: Some(mullion(50, 50)),
    }
}

fn panel(grid: &Grid, along: i64, up: i64) -> PanelPlace {
    grid.panels
        .iter()
        .find(|p| p.at == [mm(along), mm(up)])
        .cloned()
        .unwrap()
}

fn mullion_at(grid: &Grid, direction: Direction, at: i64, from: i64) -> MullionPlace {
    grid.mullions
        .iter()
        .find(|m| m.direction == direction && m.at == mm(at) && m.from == mm(from))
        .cloned()
        .unwrap()
}

/// The places of the corners of `name`'s outline lying on `v`, the ones at the higher `u` first.
fn corners_on(name: &str, v: i64) -> Vec<Length> {
    let section = find(&id(name)).unwrap();
    let mut on: Vec<Length> = section
        .outline()
        .outer()
        .iter()
        .filter(|&&[_, cv]| cv == mm(v))
        .map(|&[u, _]| u)
        .collect();
    on.sort_by(|a, b| b.cmp(a));
    on
}

/// Glass beside a tee mullion ends at its web, 4 mm either side of its line, not at its box,
/// 30 mm either side: the 24 mm of glass lies between the tee's flanges' reach.
#[test]
fn a_panel_ends_at_a_tee_mullions_web() {
    let grid = wall(
        mullions(made_from("tee-60"), mullion(50, 50)),
        Crossing::Vertical,
        glazed(24),
        Edits::new(),
    )
    .grid()
    .unwrap();
    assert_eq!(
        panel(&grid, 0, 0).extent,
        [[mm(50), mm(1496)], [mm(50), mm(975)]]
    );
    assert_eq!(
        panel(&grid, 1500, 1000).extent,
        [[mm(1504), mm(2950)], [mm(1025), mm(1950)]]
    );
    // The solid is the extent.
    let solids = grid.solids().unwrap();
    let glass = solids.iter().find(|s| s.key == "panel.0.0").unwrap();
    assert_eq!(glass.frame.along, [mm(50), mm(1496)]);
    assert_eq!(glass.frame.across, [mm(-12), mm(12)]);
}

/// A mullion that stops at a tee running through ends at its web across its own depth, either
/// way the tee runs; one as deep as the tee's flange ends at the flange's tip, not refused.
#[test]
fn a_stopped_mullion_ends_at_the_through_mullions_material() {
    let grid = wall(
        mullions(made_from("tee-60"), mullion(50, 50)),
        Crossing::Vertical,
        glazed(24),
        Edits::new(),
    )
    .grid()
    .unwrap();
    let left = mullion_at(&grid, Direction::Horizontal, 1000, 0);
    let right = mullion_at(&grid, Direction::Horizontal, 1000, 1500);
    assert_eq!(left.run, [mm(50), mm(1496)]);
    assert_eq!(right.run, [mm(1504), mm(2950)]);
    // A tee across the wall, 120 mm deep, reaches the vertical tee's flange: it ends at the
    // flange's tip.
    let deep = wall(
        mullions(made_from("tee-60"), made_from("tee-60")),
        Crossing::Vertical,
        glazed(24),
        Edits::new(),
    )
    .grid()
    .unwrap();
    assert_eq!(
        mullion_at(&deep, Direction::Horizontal, 1000, 0).run,
        [mm(50), mm(1470)]
    );
    assert_eq!(
        mullion_at(&deep, Direction::Horizontal, 1000, 1500).run,
        [mm(1530), mm(2950)]
    );
    // The other way: a tee across the wall runs through and a 50 mm square stops at its web.
    let through = wall(
        mullions(mullion(50, 50), made_from("tee-60")),
        Crossing::Horizontal,
        glazed(24),
        Edits::new(),
    )
    .grid()
    .unwrap();
    assert_eq!(
        mullion_at(&through, Direction::Vertical, 1500, 0).run,
        [mm(50), mm(996)]
    );
    assert_eq!(
        mullion_at(&through, Direction::Vertical, 1500, 1000).run,
        [mm(1004), mm(1950)]
    );
    assert_eq!(panel(&through, 0, 0).extent[1], [mm(50), mm(996)]);
}

/// Glass beside a round mullion: centred on its line, it ends on the round's tangent plane there,
/// 30 mm from the line; set off to one side, where the round's drawn edge crosses the glass's
/// nearer face, 15 mm out, at the corner the round is drawn with at 30 degrees.
#[test]
fn a_round_mullion_is_met_at_its_point_nearest_the_panel() {
    let centred = wall(
        mullions(made_from("circle-60"), mullion(50, 50)),
        Crossing::Vertical,
        glazed(24),
        Edits::new(),
    )
    .grid()
    .unwrap();
    assert_eq!(panel(&centred, 0, 0).extent[0], [mm(50), mm(1470)]);
    assert_eq!(panel(&centred, 1500, 0).extent[0], [mm(1530), mm(2950)]);
    let off = Panel::Glazed(Infill::new(mm(10), mm(20), material("glass-plate")).unwrap());
    let grid = wall(
        mullions(made_from("circle-60"), mullion(50, 50)),
        Crossing::Vertical,
        off,
        Edits::new(),
    )
    .grid()
    .unwrap();
    let on = corners_on("circle-60", 15);
    assert_eq!(on.len(), 2);
    // 30 mm cos 30 degrees, 25.98 mm, to the nearest step either side of the line.
    assert!(on[0] > mm(25) && on[0] < mm(26), "{on:?}");
    assert_eq!(on[1], Length::from_steps(-on[0].steps()));
    let line = |u: Length| Length::from_steps(mm(1500).steps() + u.steps());
    assert_eq!(panel(&grid, 0, 0).extent[0], [mm(50), line(on[1])]);
    assert_eq!(panel(&grid, 1500, 0).extent[0], [line(on[0]), mm(2950)]);
}

/// A corner trapezoid on the vertical borders is met on its inside face, slanted, where it
/// crosses the glass's face (12 mm out of its middle) or a stopped mullion's (25 mm out): at the
/// wall's start mirrored, at its end as drawn.
#[test]
fn a_corner_trapezoid_is_met_where_its_inside_face_crosses_the_part() {
    let grid = wall(
        Mullions {
            border_vertical: Some(made_from("trapezoid-80")),
            ..mullions(mullion(50, 50), mullion(50, 50))
        },
        Crossing::Vertical,
        glazed(24),
        Edits::new(),
    )
    .grid()
    .unwrap();
    assert_eq!(panel(&grid, 0, 0).extent[0], [mm(52), mm(1475)]);
    assert_eq!(panel(&grid, 1500, 0).extent[0], [mm(1525), mm(2948)]);
    assert_eq!(
        mullion_at(&grid, Direction::Horizontal, 1000, 0).run,
        [mm(65), mm(1475)]
    );
    assert_eq!(
        mullion_at(&grid, Direction::Horizontal, 1000, 1500).run,
        [mm(1525), mm(2935)]
    );
}

/// A corner quarter round on the vertical borders is met at its straight side toward the wall,
/// the edge of its box: not refused.
#[test]
fn a_corner_round_is_met_at_its_straight_side() {
    let grid = wall(
        Mullions {
            border_vertical: Some(made_from("round-60")),
            ..mullions(mullion(50, 50), mullion(50, 50))
        },
        Crossing::Vertical,
        glazed(24),
        Edits::new(),
    )
    .grid()
    .unwrap();
    assert_eq!(panel(&grid, 0, 0).extent[0], [mm(60), mm(1475)]);
    assert_eq!(panel(&grid, 1500, 0).extent[0], [mm(1525), mm(2940)]);
    assert_eq!(
        mullion_at(&grid, Direction::Horizontal, 1000, 1500).run,
        [mm(1525), mm(2940)]
    );
}

/// A mullion running through a crossing with nothing after it on its line ends where the panel
/// beyond it ends, so the two meet and do not overlap: at a tee across the wall, its web; at an
/// empty panel, the far side of the tee's box.
#[test]
fn a_mullion_with_none_after_it_ends_where_the_panel_beyond_does() {
    let above = Segment {
        direction: Direction::Vertical,
        at: mm(1500),
        from: mm(1000),
    };
    let curtain = wall(
        mullions(mullion(50, 50), made_from("tee-60")),
        Crossing::Vertical,
        glazed(24),
        Edits::new(),
    )
    .with_segment_omitted(above)
    .unwrap();
    let grid = curtain.grid().unwrap();
    // It runs through the base, as before, and up to the tee's web above.
    let stub = mullion_at(&grid, Direction::Vertical, 1500, 0);
    assert_eq!(stub.run, [mm(0), mm(1004)]);
    assert_eq!(
        panel(&grid, 0, 1000).extent,
        [[mm(50), mm(2950)], [mm(1004), mm(1950)]]
    );
    let empty = curtain
        .with_panel([mm(0), mm(1000)], Some(Panel::Empty))
        .unwrap()
        .grid()
        .unwrap();
    assert_eq!(
        mullion_at(&empty, Direction::Vertical, 1500, 0).run,
        [mm(0), mm(1030)]
    );
    assert_eq!(panel(&empty, 0, 1000).extent[1], [mm(1030), mm(1950)]);
    // Across: a square across the wall runs through a tee with none to its left, and through
    // the end, as before.
    let left = Segment {
        direction: Direction::Horizontal,
        at: mm(1000),
        from: mm(0),
    };
    let across = wall(
        mullions(made_from("tee-60"), mullion(50, 50)),
        Crossing::Horizontal,
        glazed(24),
        Edits::new(),
    )
    .with_segment_omitted(left)
    .unwrap()
    .grid()
    .unwrap();
    assert_eq!(
        mullion_at(&across, Direction::Horizontal, 1000, 1500).run,
        [mm(1496), mm(3000)]
    );
    assert_eq!(panel(&across, 0, 0).extent[0], [mm(50), mm(1496)]);
}

/// Two tee mullions on lines 40 mm apart (job 14.1c, review 2): the glass between them ends at
/// their webs and has room, but their 60 mm flanges overlap by 20 mm, so the wall is refused in
/// words naming both lines, and the line is not added. It was before, the flanges overlapping.
/// 60 mm apart, the flanges touch and it builds.
#[test]
fn tee_mullions_whose_flanges_overlap_are_refused() {
    let tees = wall(
        mullions(made_from("tee-60"), mullion(50, 50)),
        Crossing::Vertical,
        glazed(24),
        Edits::new(),
    );
    let refused = tees.with_line(Direction::Vertical, mm(1540)).err().unwrap();
    assert_eq!(
        refused,
        CurtainError::MullionsOverlap {
            direction: Direction::Vertical,
            at: [mm(1500), mm(1540)],
        }
    );
    assert_eq!(
        refused.to_string(),
        "the mullions on the vertical grid lines at 1500 mm and 1540 mm overlap: their profiles \
         leave no room between them"
    );
    let touching = tees
        .with_line(Direction::Vertical, mm(1560))
        .unwrap()
        .grid()
        .unwrap();
    assert_eq!(panel(&touching, 1500, 0).extent[0], [mm(1504), mm(1556)]);
}

/// A tee 120 mm deep on a line 60 mm from the wall's start, beside the 50 mm square border: their
/// boxes overlap by 20 mm, but where both reach across the wall the tee is its web, 6 mm clear of
/// the border, and its flange passes beyond the border's face, so the wall builds, the glass
/// between them 6 mm wide.
#[test]
fn a_tee_whose_box_overlaps_a_shallower_border_but_not_its_material_builds() {
    let grid = wall(
        mullions(made_from("tee-60"), mullion(50, 50)),
        Crossing::Vertical,
        glazed(24),
        Edits::new(),
    )
    .with_line(Direction::Vertical, mm(60))
    .unwrap()
    .grid()
    .unwrap();
    assert_eq!(panel(&grid, 0, 0).extent[0], [mm(50), mm(56)]);
}

/// Two tees on lines 40 mm apart, one standing below a crossing with no mullion across it and the
/// other above it, meet end to end and do not overlap: the wall builds.
#[test]
fn tee_mullions_over_different_heights_are_clear() {
    let mut edits = Edits::new();
    edits.add(Direction::Vertical, mm(1540));
    for (at, from) in [(1540, 0), (1500, 1000)] {
        edits.omit(Segment {
            direction: Direction::Vertical,
            at: mm(at),
            from: mm(from),
        });
    }
    let interior = Mullions {
        interior_horizontal: None,
        ..mullions(made_from("tee-60"), mullion(50, 50))
    };
    let grid = wall(interior, Crossing::Vertical, glazed(24), edits)
        .grid()
        .unwrap();
    assert_eq!(
        mullion_at(&grid, Direction::Vertical, 1500, 0).run,
        [mm(0), mm(1000)]
    );
    assert_eq!(
        mullion_at(&grid, Direction::Vertical, 1540, 1000).run,
        [mm(1000), mm(2000)]
    );
}
