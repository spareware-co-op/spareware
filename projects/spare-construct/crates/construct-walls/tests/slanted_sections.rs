//! A slanted wall's joints at its base and at its top (job 28.32, piece A254): the join rule's
//! joints of the walls' sections there (`sections`), against the other program's 2027, read on 12
//! Dec 2026: two walls of one 200 mm layer centred on their lines, 3000 high, an L at (4000, 0)
//! that the first runs through and the second butts, then a third butting the first in a T. Its
//! numbers are mirrored across the first wall's line here (its walls' exteriors are on the left of
//! their lines, these on the right), each corner within 0.05 mm of the one it gave.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_params::Length;
use construct_walls::joins::join;
use construct_walls::{Choice, Function, JoinKind, PlanLayer, PlanWall, sections, solids};

/// Angle units in a degree.
const DEGREE: i64 = 9_000_000;

fn steps(mm: i64) -> i64 {
    mm * 6400
}

/// A wall of one 200 mm structure layer centred on its line from `start` to `end` (millimetres),
/// 3000 high on a level at zero, slanted `degrees`.
fn wall(id: &str, start: [i64; 2], end: [i64; 2], degrees: i64) -> PlanWall {
    let at = |[x, y]: [i64; 2]| [Length::from_steps(steps(x)), Length::from_steps(steps(y))];
    let mut wall = PlanWall::new(
        id.to_owned(),
        (at(start), at(end)),
        (Length::from_mm(0), Length::from_mm(3000)),
        vec![PlanLayer {
            function: Function::Structure,
            priority: Function::Structure.priority(),
            material: "m".to_owned(),
            exterior: Length::from_steps(steps(100)),
            interior: Length::from_steps(steps(-100)),
            wraps: false,
        }],
        [0, 1],
    );
    wall.slant = degrees * DEGREE;
    wall
}

/// Wall `me`'s one piece at `height` mm among `walls`, as its box in tenths of a millimetre:
/// `[least x, least y, most x, most y]`; and the walls it is joined with there.
fn piece_at(walls: &[PlanWall], me: usize, height: i64) -> ([i64; 4], Vec<String>) {
    let cut = sections(walls, Length::from_steps(steps(height))).unwrap();
    // The other program's solids (read with their volumes): every layer of the first wall through.
    let joined = join(&solids(&cut), me);
    assert_eq!(joined.layers.len(), 1, "{joined:?}");
    let pieces = &joined.layers[0];
    assert_eq!(pieces.len(), 1, "{pieces:?}");
    let tenth = |l: Length| (l.steps() as f64 / 640.0).round() as i64;
    let xs: Vec<i64> = pieces[0].iter().map(|p| tenth(p[0])).collect();
    let ys: Vec<i64> = pieces[0].iter().map(|p| tenth(p[1])).collect();
    (
        [
            *xs.iter().min().unwrap(),
            *ys.iter().min().unwrap(),
            *xs.iter().max().unwrap(),
            *ys.iter().max().unwrap(),
        ],
        joined.with,
    )
}

/// The first wall's choice for its joint with `other`: a butt it runs through, the other
/// program's join of two walls drawn at an L (its `Abut`, the first drawn running through).
fn runs_through(mut wall: PlanWall, other: &str) -> PlanWall {
    let first = Some(wall.id.clone());
    wall.joining.with.insert(
        other.to_owned(),
        Choice {
            kind: JoinKind::Butt,
            first,
        },
    );
    wall
}

/// An upright wall's sections are the wall itself, at any height.
#[test]
fn an_upright_walls_section_is_itself() {
    let walls = vec![
        wall("a", [0, 0], [4000, 0], 0),
        wall("b", [4000, 0], [4000, -3000], 0),
    ];
    for height in [0, 1200, 3000] {
        assert_eq!(
            sections(&walls, Length::from_steps(steps(height))).unwrap(),
            walls
        );
    }
}

/// The first wall slanted 10 degrees: at its base each face is 101.5 mm from its line (100 over
/// cos 10), at its top 529.0 mm farther toward its interior (3000 x tan 10); the upright second
/// wall butts its exterior face at both heights, so it reaches 528.9 mm farther at its top.
#[test]
fn an_upright_wall_butts_a_slanted_walls_face_at_every_height() {
    let walls = vec![
        runs_through(wall("a", [0, 0], [4000, 0], 10), "b"),
        wall("b", [4000, 0], [4000, -3000], 0),
    ];
    assert_eq!(
        piece_at(&walls, 0, 0),
        ([0, -1015, 41000, 1015], vec!["b".to_owned()])
    );
    assert_eq!(piece_at(&walls, 0, 3000).0, [0, 4274, 41000, 6305]);
    assert_eq!(
        piece_at(&walls, 1, 0),
        ([39000, -30000, 41000, -1015], vec!["a".to_owned()])
    );
    assert_eq!(piece_at(&walls, 1, 3000).0, [39000, -30000, 41000, 4274]);
}

/// Both slanted, the second 20 degrees: the first runs through to the second's far face at each
/// height (4106.4 at the base, 5198.3 at the top), the second butts the first's exterior face.
/// A third, upright, butting the first's interior face in a T, is cut back 529.0 mm at its top.
#[test]
fn slanted_walls_meet_at_an_l_and_a_t_as_the_other_programs() {
    let mut walls = vec![
        runs_through(wall("a", [0, 0], [4000, 0], 10), "b"),
        wall("b", [4000, 0], [4000, -3000], 20),
    ];
    assert_eq!(piece_at(&walls, 0, 0).0, [0, -1015, 41064, 1015]);
    assert_eq!(piece_at(&walls, 0, 3000).0, [0, 4274, 51983, 6305]);
    assert_eq!(piece_at(&walls, 1, 0).0, [38936, -30000, 41064, -1015]);
    assert_eq!(piece_at(&walls, 1, 3000).0, [49855, -30000, 51983, 4274]);
    walls.push(wall("c", [2000, 0], [2000, 3000], 0));
    assert_eq!(
        piece_at(&walls, 2, 0),
        ([19000, 1015, 21000, 30000], vec!["a".to_owned()])
    );
    assert_eq!(piece_at(&walls, 2, 3000).0, [19000, 6305, 21000, 30000]);
}
