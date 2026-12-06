//! Where two curtain walls meet at a corner (job 14.1c, piece A126, round 1): one corner member at
//! the point they share, filling the corner's outside, built by the wall the fixed rule names; the
//! other's border mullion there left out; every part of either wall clear of every other, the two
//! walls' glass meeting on the mitre; and the corners that are refused, by name.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{every, material, mm, mullion, spec};
use construct_curtain::{
    CORNERS_ARG, Corner, Corners, Crossing, CurtainError, CurtainSpec, Direction, Edits, End,
    Filled, Layout, Meeting, Mullions, Overlap, Part, Piece, Profile, Segment, Solid, Toward,
    curtain_recipe, filled, with_corners,
};
use construct_model::geometry::Recipe;
use construct_params::Value;
use construct_profiles::{PROFILES_ARG, Profile as Section, ProfileError, Shape, with_profiles};
use kit_core::Id;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// Whole millimetres in grid steps.
fn steps(mm: i64) -> i128 {
    i128::from(mm) * 6_400
}

/// A mullion made from the document's profile `name`, centred on the wall's line.
fn made_from(name: &str) -> Profile {
    Profile::made_from(id(name), mm(0), material("timber-douglas-fir")).unwrap()
}

/// The document's profiles these tests name: a corner angle 100 mm each way with 10 mm legs, a
/// rectangle 100 by 100 mm, and a tee 60 mm wide and 100 mm deep with a 10 mm flange and an 8 mm
/// web.
fn find(named: &Id) -> Result<Section, ProfileError> {
    let sizes = [
        ("width", mm(100)),
        ("depth", mm(100)),
        ("thickness", mm(10)),
    ];
    match named.as_str() {
        "corner-100" => {
            Ok(Section::new(Shape::of_lengths("corner-angle", &sizes).unwrap()).unwrap())
        }
        "rect-100" => {
            Ok(Section::new(Shape::of_lengths("rectangle", &sizes[..2]).unwrap()).unwrap())
        }
        "tee-60x100" => {
            let tee = [
                ("width", mm(60)),
                ("depth", mm(100)),
                ("flange", mm(10)),
                ("web", mm(8)),
            ];
            Ok(Section::new(Shape::of_lengths("tee", &tee).unwrap()).unwrap())
        }
        _ => Err(ProfileError::Missing(named.clone())),
    }
}

/// Lines every 1.5 m with 50 by 150 mm mullions, no horizontal lines, 50 by 150 mm sills and
/// heads, 24 mm glazing, and `border` on the vertical borders.
fn corner_spec(border: Option<Profile>) -> CurtainSpec {
    spec(
        every(1500),
        Layout::None,
        Mullions::paired(Some(mullion(50, 150)), None, border, Some(mullion(50, 150))),
        Crossing::Vertical,
    )
}

/// A free curtain wall's filled recipe from `start` to `end`, `height` high (whole millimetres),
/// of `spec`, handed the profiles it names.
fn recipe(start: [i64; 2], end: [i64; 2], height: i64, spec: &CurtainSpec) -> Recipe {
    recipe_with(start, end, height, spec, &Edits::new())
}

/// [`recipe`], with the wall's own `edits`.
fn recipe_with(
    start: [i64; 2],
    end: [i64; 2],
    height: i64,
    spec: &CurtainSpec,
    edits: &Edits,
) -> Recipe {
    let point = |[x, y]: [i64; 2]| [mm(x), mm(y)];
    let h = json!(Value::Length(mm(height)).stored());
    let own = curtain_recipe(point(start), point(end), h, edits).unwrap();
    let built = filled(&own, spec).unwrap();
    let found: BTreeMap<Id, Option<String>> = spec
        .profiles_named()
        .into_iter()
        .map(|named| {
            let text = find(&named).ok().map(|s| s.to_text().unwrap());
            (named, text)
        })
        .collect();
    with_profiles(&built, &found)
}

/// Each wall's recipe with its corners among all of them, each at base 0.
fn cornered(walls: &[(&str, &Recipe)]) -> Vec<Recipe> {
    let meetings: Vec<Meeting<'_>> = walls
        .iter()
        .map(|&(id, recipe)| Meeting {
            id,
            recipe,
            base: mm(0),
        })
        .collect();
    meetings
        .iter()
        .map(|me| with_corners(me, &meetings).unwrap().0)
        .collect()
}

/// A solid of a wall in plan: which wall, its key, what it is, its heights and its convex pieces,
/// each point in grid steps.
#[derive(Debug)]
struct Placed {
    wall: usize,
    key: String,
    part: Part,
    up: [i128; 2],
    footprint: Vec<[i128; 2]>,
    pieces: Vec<Vec<[i128; 2]>>,
}

/// Every solid of `wall` (a wall along x or y) in plan, exactly.
fn placed(wall: usize, f: &Filled) -> Vec<Placed> {
    let s = f.start.map(|l| i128::from(l.steps()));
    let e = f.end.map(|l| i128::from(l.steps()));
    let (ex, ey) = ((e[0] - s[0]).signum(), (e[1] - s[1]).signum());
    assert_eq!(ex * ey, 0, "a wall along x or y");
    // Along it, then across toward its exterior (its right).
    let point = |u: i128, v: i128| [s[0] + u * ex + v * ey, s[1] + u * ey - v * ex];
    let grid = f.curtain.grid().unwrap();
    grid.solids()
        .unwrap()
        .into_iter()
        .map(|solid: Solid| {
            let along = solid.frame.along.map(|l| i128::from(l.steps()));
            let across = solid.frame.across.map(|l| i128::from(l.steps()));
            let up = solid.frame.up.map(|l| i128::from(l.steps()));
            let footprint = vec![
                point(along[0], across[0]),
                point(along[1], across[0]),
                point(along[1], across[1]),
                point(along[0], across[1]),
            ];
            let pieces = match &solid.section {
                Some(section) => {
                    assert_eq!(section.direction, Direction::Vertical);
                    let mu = i128::midpoint(along[0], along[1]);
                    let mv = i128::midpoint(across[0], across[1]);
                    section
                        .outline
                        .pieces()
                        .iter()
                        .map(|piece| {
                            piece
                                .iter()
                                .map(|[u, v]| {
                                    point(mu + i128::from(u.steps()), mv + i128::from(v.steps()))
                                })
                                .collect()
                        })
                        .collect()
                }
                None => vec![footprint.clone()],
            };
            Placed {
                wall,
                key: solid.key,
                part: solid.part,
                up,
                footprint,
                pieces,
            }
        })
        .collect()
}

/// Each convex polygon's extent along `axis`.
fn project(poly: &[[i128; 2]], axis: [i128; 2]) -> [i128; 2] {
    let dots = poly.iter().map(|p| p[0] * axis[0] + p[1] * axis[1]);
    [dots.clone().min().unwrap(), dots.max().unwrap()]
}

/// Whether two convex polygons share some area (`strict`) or any point at all.
fn meet(p: &[[i128; 2]], q: &[[i128; 2]], strict: bool) -> bool {
    for poly in [p, q] {
        for (i, a) in poly.iter().enumerate() {
            let b = poly[(i + 1) % poly.len()];
            let axis = [b[1] - a[1], a[0] - b[0]];
            let ([p0, p1], [q0, q1]) = (project(p, axis), project(q, axis));
            let apart = if strict {
                p1 <= q0 || q1 <= p0
            } else {
                p1 < q0 || q1 < p0
            };
            if apart {
                return false;
            }
        }
    }
    true
}

/// The first two solids of these walls that share some volume, by key; none when none does.
fn overlap(walls: &[Filled]) -> Option<(String, String)> {
    let all: Vec<Placed> = walls
        .iter()
        .enumerate()
        .flat_map(|(n, f)| placed(n, f))
        .collect();
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            let up = a.up[0].max(b.up[0]) < a.up[1].min(b.up[1]);
            let plan = a
                .pieces
                .iter()
                .any(|p| b.pieces.iter().any(|q| meet(p, q, true)));
            if up && plan {
                return Some((
                    format!("{} of wall {}", a.key, a.wall),
                    format!("{} of wall {}", b.key, b.wall),
                ));
            }
        }
    }
    None
}

/// Whether a convex polygon holds a point, its edge included.
fn holds(poly: &[[i128; 2]], at: [i128; 2]) -> bool {
    let turns: Vec<i128> = (0..poly.len())
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            (b[0] - a[0]) * (at[1] - a[1]) - (b[1] - a[1]) * (at[0] - a[0])
        })
        .collect();
    turns.iter().all(|&t| t >= 0) || turns.iter().all(|&t| t <= 0)
}

/// The vertical mullions of these walls whose box stands on `point`.
fn standing_on(walls: &[Filled], point: [i128; 2]) -> Vec<(usize, String)> {
    walls
        .iter()
        .enumerate()
        .flat_map(|(n, f)| placed(n, f))
        .filter(|p| p.part == Part::Mullion && p.key.starts_with("mullion.v."))
        .filter(|p| holds(&p.footprint, point))
        .map(|p| (p.wall, p.key))
        .collect()
}

/// The glass panel of a wall nearest its `end`, in plan.
fn glass_at(wall: usize, f: &Filled, end: End) -> Vec<[i128; 2]> {
    let glass: Vec<Placed> = placed(wall, f)
        .into_iter()
        .filter(|p| matches!(p.part, Part::Panel(_)))
        .collect();
    let pick = match end {
        End::Start => glass.first(),
        End::End => glass.last(),
    };
    pick.unwrap().pieces[0].clone()
}

/// The two walls of the review: (0, 0) to (6000, 0) and on to (6000, 4000), 3 m high, each
/// bordered by the 100 by 100 mm corner angle with 10 mm legs: the first owns the corner (its end
/// meets the other's start); its one member stands on the corner, the L of the two walls' outside
/// faces, its outside corner at (6050, -50); the second leaves its border there out; no two of
/// their solids overlap; the glass of each ends on the mitre, 12 mm short of the line, the two
/// touching at (5988, 12). Laid out alone, as before, the two corner angles overlap and leave the
/// corner's outside empty.
#[test]
fn the_reviews_corner_is_one_member_with_no_overlap_and_no_gap() {
    let spec = corner_spec(Some(made_from("corner-100")));
    let a = recipe([0, 0], [6000, 0], 3000, &spec);
    let b = recipe([6000, 0], [6000, 4000], 3000, &spec);
    let alone = [Filled::of(&a).unwrap(), Filled::of(&b).unwrap()];
    assert!(overlap(&alone).is_some());
    assert_eq!(standing_on(&alone, [steps(6000), 0]).len(), 2);
    let walls: Vec<Filled> = cornered(&[("CW-A", &a), ("CW-B", &b)])
        .iter()
        .map(|r| Filled::of(r).unwrap())
        .collect();
    let (ca, cb) = (walls[0].curtain.corners(), walls[1].curtain.corners());
    let end = ca.end.as_ref().unwrap();
    assert_eq!(
        (&end.with, end.at, end.toward, end.owner),
        (&id("CW-B"), End::Start, Toward::Interior, true)
    );
    let start = cb.start.as_ref().unwrap();
    assert_eq!(
        (&start.with, start.at, start.toward, start.owner),
        (&id("CW-A"), End::End, Toward::Interior, false)
    );
    assert_eq!((&ca.start, &cb.end), (&None, &None));
    assert_eq!(overlap(&walls), None);
    // One member on the corner, the first wall's.
    let on = standing_on(&walls, [steps(6000), 0]);
    assert_eq!(on.len(), 1);
    assert_eq!(on[0].0, 0);
    let member = placed(0, &walls[0])
        .into_iter()
        .find(|p| p.key == on[0].1)
        .unwrap();
    let grid = walls[0].curtain.grid().unwrap();
    let solids = grid.solids().unwrap();
    let solid = solids.iter().find(|s| s.key == on[0].1).unwrap();
    assert_eq!(solid.frame.along, [mm(5950), mm(6050)]);
    assert_eq!(solid.frame.across, [mm(-50), mm(50)]);
    assert_eq!(solid.frame.up, [mm(0), mm(3000)]);
    let outline: BTreeSet<[i128; 2]> = solid
        .section
        .as_ref()
        .unwrap()
        .outline
        .outer()
        .iter()
        .map(|[u, v]| [steps(6000) + i128::from(u.steps()), -i128::from(v.steps())])
        .collect();
    let l: BTreeSet<[i128; 2]> = [
        [6050, -50],
        [6050, 50],
        [6040, 50],
        [6040, -40],
        [5950, -40],
        [5950, -50],
    ]
    .iter()
    .map(|&[x, y]| [steps(x), steps(y)])
    .collect();
    assert_eq!(outline, l);
    assert!(
        member
            .pieces
            .iter()
            .any(|p| holds(p, [steps(6045), steps(-45)]))
    );
    // The second wall's border line there carries the member and builds none.
    let other = walls[1].curtain.grid().unwrap();
    let line = &other.vertical[0];
    assert!(!line.corner.as_ref().unwrap().owner);
    assert!(line.segments.iter().all(|s| !s.mullion));
    assert!(
        !other
            .mullions
            .iter()
            .any(|m| m.direction == Direction::Vertical && m.at == mm(0))
    );
    let borders = |g: &construct_curtain::Grid| {
        g.mullions
            .iter()
            .filter(|m| m.border && m.direction == Direction::Vertical)
            .count()
    };
    assert_eq!((borders(&grid), borders(&other)), (2, 1));
    // The glass of each ends on the mitre; the two touch.
    let last = grid.panels.last().unwrap();
    assert_eq!(last.extent[0][1], mm(5988));
    assert_eq!(other.panels[0].extent[0][0], mm(12));
    let (ga, gb) = (
        glass_at(0, &walls[0], End::End),
        glass_at(1, &walls[1], End::Start),
    );
    assert!(meet(&ga, &gb, false));
    assert!(!meet(&ga, &gb, true));
    assert!(holds(&ga, [steps(5988), steps(12)]));
    assert!(holds(&gb, [steps(5988), steps(12)]));
    // The sills end on the mitre too, at their own faces: 75 mm short of the line.
    let sill = grid
        .mullions
        .iter()
        .find(|m| m.direction == Direction::Horizontal && m.at == mm(0) && m.from == mm(4500))
        .unwrap();
    assert_eq!(sill.run[1], mm(5925));
}

/// Every way two walls can meet square at one point (each starting or ending there, turning
/// either way): one member stands on the corner, the owner's by the fixed rule (the wall whose
/// end meets the other's start; of two that both start or both end there, the lower ID), turned
/// so its outside corner is the corner's outside (mirrored at the owner's start, flipped where the
/// other runs to its exterior); no two solids overlap; the two walls' glass touches.
#[test]
fn a_mirrored_or_flipped_corner_is_one_member_turned_to_the_corner() {
    let spec = corner_spec(Some(made_from("corner-100")));
    let corner = [steps(6000), 0];
    let mut toward = BTreeSet::new();
    let mut mirrored = BTreeSet::new();
    for a_ends in [true, false] {
        for b_starts in [true, false] {
            for north in [true, false] {
                let a_line = if a_ends {
                    ([0, 0], [6000, 0])
                } else {
                    ([6000, 0], [0, 0])
                };
                let far = if north { 4000 } else { -4000 };
                let b_line = if b_starts {
                    ([6000, 0], [6000, far])
                } else {
                    ([6000, far], [6000, 0])
                };
                let a = recipe(a_line.0, a_line.1, 3000, &spec);
                let b = recipe(b_line.0, b_line.1, 3000, &spec);
                let walls: Vec<Filled> = cornered(&[("CW-A", &a), ("CW-B", &b)])
                    .iter()
                    .map(|r| Filled::of(r).unwrap())
                    .collect();
                let case = format!("A ends {a_ends}, B starts {b_starts}, north {north}");
                assert_eq!(overlap(&walls), None, "{case}");
                let a_end = if a_ends { End::End } else { End::Start };
                let b_end = if b_starts { End::Start } else { End::End };
                let ca = walls[0].curtain.corners().at(a_end).unwrap().clone();
                let cb = walls[1].curtain.corners().at(b_end).unwrap().clone();
                // A owns unless it starts where B ends; both ending or both starting there, A is
                // the lower ID.
                let a_owns = !matches!((a_end, b_end), (End::Start, End::End));
                assert_eq!((ca.owner, cb.owner), (a_owns, !a_owns), "{case}");
                toward.insert((ca.toward, cb.toward));
                mirrored.insert(if a_owns { a_end } else { b_end });
                let on = standing_on(&walls, corner);
                assert_eq!(on.len(), 1, "{case}");
                assert_eq!(on[0].0, usize::from(!a_owns), "{case}");
                // The outside corner: from the point away from both walls' bodies (A's to the
                // west, B's north or south), 50 mm each way.
                let outside = [steps(6050), if north { steps(-50) } else { steps(50) }];
                let member = placed(on[0].0, &walls[on[0].0])
                    .into_iter()
                    .find(|p| p.key == on[0].1)
                    .unwrap();
                assert!(
                    member.pieces.iter().any(|p| p.contains(&outside)),
                    "{case}: {:?}",
                    member.pieces
                );
                let ga = glass_at(0, &walls[0], a_end);
                let gb = glass_at(1, &walls[1], b_end);
                assert!(meet(&ga, &gb, false), "{case}");
            }
        }
    }
    // Each wall saw the other run to its exterior and to its interior; the owner's corner was at
    // its start and at its end.
    assert_eq!(toward.len(), 4);
    assert_eq!(mirrored.len(), 2);
}

/// A corner refused: walls meeting at 45 degrees, three walls meeting at one point, and two of
/// different heights. Each wall keeps its own border mullion there and lists the corner in words
/// among what has no place.
#[test]
fn a_corner_not_square_or_of_three_walls_is_refused_by_name() {
    let spec = corner_spec(Some(made_from("corner-100")));
    let a = recipe([0, 0], [6000, 0], 3000, &spec);
    let slant = recipe([6000, 0], [9000, 3000], 3000, &spec);
    let walls = cornered(&[("CW-A", &a), ("CW-S", &slant)]);
    let filled: Vec<Filled> = walls.iter().map(|r| Filled::of(r).unwrap()).collect();
    for (n, f) in filled.iter().enumerate() {
        assert_eq!(f.curtain.corners().start, None);
        assert_eq!(f.curtain.corners().end, None);
        let grid = f.curtain.grid().unwrap();
        let borders = grid
            .mullions
            .iter()
            .filter(|m| m.border && m.direction == Direction::Vertical)
            .count();
        assert_eq!(borders, 2, "{n}");
        assert!(
            grid.unused
                .iter()
                .any(|w| w.contains("at an angle other than a right angle")),
            "{:?}",
            grid.unused
        );
    }
    let refused = &filled[0].curtain.corners().refused;
    assert_eq!(refused.len(), 1);
    assert!(refused[0].starts_with(
        "it meets CW-S at its end at an angle other than a right angle: a corner member stands"
    ));
    assert!(filled[1].curtain.corners().refused[0].starts_with("it meets CW-A at its start "));
    let b = recipe([6000, 0], [6000, 4000], 3000, &spec);
    let c = recipe([6000, 0], [6000, -4000], 3000, &spec);
    let three = cornered(&[("CW-A", &a), ("CW-B", &b), ("CW-C", &c)]);
    for r in &three {
        let f = Filled::of(r).unwrap();
        let corners = f.curtain.corners();
        assert_eq!((&corners.start, &corners.end), (&None, &None));
        assert!(
            f.curtain
                .grid()
                .unwrap()
                .unused
                .iter()
                .any(|w| w.starts_with("3 curtain walls meet its")),
            "{:?}",
            corners.refused
        );
    }
    // A curtain wall of no length at the point meets nothing: the two others still meet.
    let mut zero = b.clone();
    let start = zero.args["start"].clone();
    zero.args.insert("end".to_owned(), start);
    let with_zero = cornered(&[("CW-A", &a), ("CW-B", &b), ("CW-Z", &zero)]);
    for r in &with_zero[..2] {
        let corners = Filled::of(r).unwrap().curtain.corners().clone();
        assert!(corners.refused.is_empty(), "{:?}", corners.refused);
        assert!(corners.start.is_some() || corners.end.is_some());
    }
    let low = recipe([6000, 0], [6000, 4000], 2700, &spec);
    let pair = cornered(&[("CW-A", &a), ("CW-L", &low)]);
    let f = Filled::of(&pair[0]).unwrap();
    assert_eq!(f.curtain.corners().end, None);
    assert!(f.curtain.corners().refused[0].contains("another base or height"));
    // The same wall at another base is refused the same way.
    let meetings = [
        Meeting {
            id: "CW-A",
            recipe: &a,
            base: mm(0),
        },
        Meeting {
            id: "CW-B",
            recipe: &b,
            base: mm(300),
        },
    ];
    let (raised, read) = with_corners(&meetings[0], &meetings).unwrap();
    assert!(
        Filled::of(&raised).unwrap().curtain.corners().refused[0]
            .contains("another base or height")
    );
    assert_eq!(read, BTreeSet::from(["CW-B".to_owned()]));
}

/// The owner: a wall whose type has a border mullion at that end owns the corner even at its start
/// when the other's type has none, the other then handed the member's profile; where neither has
/// one there is no member, and the overlap of the two walls' glass there is listed in words; where
/// both start there the lower ID owns.
#[test]
fn the_owner_is_the_wall_the_fixed_rule_names() {
    let with = corner_spec(Some(made_from("corner-100")));
    let without = corner_spec(None);
    let plain = recipe([0, 0], [6000, 0], 3000, &without);
    let owning = recipe([6000, 0], [6000, 4000], 3000, &with);
    let walls = cornered(&[("CW-A", &plain), ("CW-B", &owning)]);
    // The first wall, which has no border mullion, is handed the member's profile.
    assert_eq!(
        walls[0].args[PROFILES_ARG]["corner-100"],
        owning.args[PROFILES_ARG]["corner-100"]
    );
    // Not handed it, the wall refuses the member by name.
    let mut missing = walls[0].clone();
    missing.args.remove(PROFILES_ARG);
    assert_eq!(
        Filled::of(&missing),
        Err(CurtainError::Profile {
            id: id("corner-100"),
            why: ProfileError::Missing(id("corner-100")),
        })
    );
    let filled: Vec<Filled> = walls.iter().map(|r| Filled::of(r).unwrap()).collect();
    assert!(!filled[0].curtain.corners().end.as_ref().unwrap().owner);
    assert!(filled[1].curtain.corners().start.as_ref().unwrap().owner);
    assert_eq!(overlap(&filled), None);
    let on = standing_on(&filled, [steps(6000), 0]);
    assert_eq!(on.len(), 1);
    assert_eq!(on[0].0, 1);
    // Neither has one: no member; each runs its glass to its own end, so the two overlap on the
    // inside of the turn, and each lists that in words.
    let bare_wall = recipe([6000, 0], [6000, 4000], 3000, &without);
    let bare = cornered(&[("CW-A", &plain), ("CW-C", &bare_wall)]);
    let laid: Vec<Filled> = bare.iter().map(|r| Filled::of(r).unwrap()).collect();
    assert!(overlap(&laid).is_some());
    for (f, other) in laid.iter().zip(["CW-C", "CW-A"]) {
        let corners = f.curtain.corners();
        assert_eq!((&corners.start, &corners.end), (&None, &None));
        assert_eq!(corners.refused.len(), 1);
        assert!(corners.refused[0].contains(&format!(
            "it meets {other} at its {}, and neither has a border mullion at that end",
            if other == "CW-C" { "end" } else { "start" }
        )));
    }
    // Both start at the point: the lower ID owns, whichever is listed first.
    let west = recipe([6000, 0], [0, 0], 3000, &with);
    let north = recipe([6000, 0], [6000, 4000], 3000, &with);
    for order in [
        [("CW-E", &north), ("CW-D", &west)],
        [("CW-D", &west), ("CW-E", &north)],
    ] {
        let walls = cornered(&order);
        for (n, (name, _)) in order.iter().enumerate() {
            let laid = Filled::of(&walls[n]).unwrap();
            let corner = laid.curtain.corners().start.clone().unwrap();
            assert_eq!(corner.owner, *name == "CW-D");
        }
    }
}

/// The corners argument is derived: a recipe handed one has it dropped and made again; one that
/// meets nothing has none; an embedded wall takes no part; an argument not as written is refused.
#[test]
fn the_corners_argument_is_derived_and_read_strictly() {
    let spec = corner_spec(Some(made_from("corner-100")));
    let a = recipe([0, 0], [6000, 0], 3000, &spec);
    let b = recipe([6000, 0], [6000, 4000], 3000, &spec);
    let walls = cornered(&[("CW-A", &a), ("CW-B", &b)]);
    let again = cornered(&[("CW-A", &walls[0]), ("CW-B", &walls[1])]);
    assert_eq!(again, walls);
    let alone = cornered(&[("CW-A", &walls[0])]);
    assert!(!alone[0].args.contains_key(CORNERS_ARG));
    assert_eq!(alone[0], a);
    let embedded = construct_curtain::embedded_recipe(mm(4000), mm(3000), &Edits::new()).unwrap();
    let with_embedded = cornered(&[("CW-A", &a), ("CW-E", &embedded)]);
    assert_eq!(with_embedded[0], a);
    assert_eq!(with_embedded[1], embedded);
    let read = Corners::of(&walls[0]).unwrap();
    assert!(read.end.as_ref().unwrap().owner);
    assert_eq!(read.end.as_ref().unwrap().member.depth(), mm(100));
    for bad in [
        json!("end"),
        json!({ "middle": {} }),
        json!({ "end": { "with": "CW-B", "at": "side", "toward": "interior", "owner": true } }),
        json!({ "refused": "no" }),
    ] {
        let mut wrong = walls[0].clone();
        wrong.args.insert(CORNERS_ARG.to_owned(), bad);
        assert!(matches!(
            Filled::of(&wrong),
            Err(CurtainError::Malformed(_))
        ));
    }
}

/// A left-out segment of a corner's line has no place: the member stands the whole height, and
/// the segment is listed in words.
#[test]
fn a_corner_member_stands_the_whole_height() {
    let spec = corner_spec(Some(made_from("corner-100")));
    let a = recipe([0, 0], [6000, 0], 3000, &spec);
    let b = recipe([6000, 0], [6000, 4000], 3000, &spec);
    let walls = cornered(&[("CW-A", &a), ("CW-B", &b)]);
    let f = Filled::of(&walls[0]).unwrap();
    let cut = f
        .curtain
        .with_segment_omitted(Segment {
            direction: Direction::Vertical,
            at: mm(6000),
            from: mm(0),
        })
        .unwrap();
    let grid = cut.grid().unwrap();
    assert!(grid.unused.iter().any(|w| w.contains("is at a corner")));
    assert!(
        grid.mullions
            .iter()
            .any(|m| m.direction == Direction::Vertical && m.at == mm(6000))
    );
}

/// A corner member made from one of the document's rectangles is its box, as a border made from
/// one is anywhere else: its solid carries no outline, and the walls stay clear of each other.
#[test]
fn a_corner_member_made_from_a_rectangle_is_its_box() {
    let spec = corner_spec(Some(made_from("rect-100")));
    let a = recipe([0, 0], [6000, 0], 3000, &spec);
    let b = recipe([6000, 0], [6000, 4000], 3000, &spec);
    let walls = cornered(&[("CW-A", &a), ("CW-B", &b)]);
    let filled: Vec<Filled> = walls.iter().map(|r| Filled::of(r).unwrap()).collect();
    assert_eq!(overlap(&filled), None);
    let solids = filled[0].curtain.grid().unwrap().solids().unwrap();
    let member: Vec<&Solid> = solids
        .iter()
        .filter(|s| s.frame.along == [mm(5950), mm(6050)])
        .collect();
    assert_eq!(member.len(), 1);
    assert_eq!(member[0].frame.across, [mm(-50), mm(50)]);
    assert!(member[0].section.is_none());
}

/// A corner whose member's profile was not read in is refused by name before the wall is laid
/// out, as a type's own profile not read in is.
#[test]
fn a_corner_member_not_read_in_is_refused_by_name() {
    let spec = corner_spec(Some(mullion(50, 150)));
    let a = recipe([0, 0], [6000, 0], 3000, &spec);
    let laid = Filled::of(&a).unwrap().curtain;
    assert!(laid.grid().is_ok());
    let corners = Corners {
        start: None,
        end: Some(Corner {
            with: id("CW-B"),
            at: End::Start,
            toward: Toward::Interior,
            owner: true,
            member: made_from("corner-200"),
            overlap: None,
        }),
        refused: Vec::new(),
    };
    assert_eq!(
        laid.with_corners(corners).grid().err(),
        Some(CurtainError::ProfileNotRead(id("corner-200")))
    );
}

/// One grid line added to a wall's own edits.
fn line_at(at: i64) -> Edits {
    let mut edits = Edits::new();
    edits.add(Direction::Vertical, mm(at));
    edits
}

/// A corner member and the tee beside it (job 14.1c, review 2): on a type with no horizontals, a
/// tee 60 mm wide on a line 60 mm from the corner leaves room for glass between its web and the
/// member, but its flange overlaps the member, so each wall is refused in words naming the corner
/// and the line. Laid out alone, each was refused for having no room for a panel there; at the
/// corner, before, both built overlapping. 80 mm from the corner, the flange touches the member
/// and both build, no two solids overlapping.
#[test]
fn a_corner_member_overlapping_the_mullion_beside_it_is_refused() {
    let spec = spec(
        every(1500),
        Layout::None,
        Mullions::paired(
            Some(made_from("tee-60x100")),
            None,
            Some(made_from("rect-100")),
            None,
        ),
        Crossing::Vertical,
    );
    let a = recipe_with([0, 0], [6000, 0], 3000, &spec, &line_at(5940));
    let b = recipe_with([6000, 0], [6000, 4000], 3000, &spec, &line_at(60));
    for alone in [&a, &b] {
        assert!(matches!(
            Filled::of(alone).unwrap().curtain.grid(),
            Err(CurtainError::NoRoomForPanel { .. })
        ));
    }
    let walls = cornered(&[("CW-A", &a), ("CW-B", &b)]);
    let refused = |n: usize| Filled::of(&walls[n]).unwrap().curtain.grid().err();
    assert_eq!(
        refused(0),
        Some(CurtainError::CornerOverlaps {
            with: id("CW-B"),
            end: End::End,
            at: mm(5940),
        })
    );
    assert_eq!(
        refused(1),
        Some(CurtainError::CornerOverlaps {
            with: id("CW-A"),
            end: End::Start,
            at: mm(60),
        })
    );
    assert_eq!(
        refused(1).unwrap().to_string(),
        "at its start, where it meets CW-A at a corner, the corner member overlaps the mullion on \
         the vertical grid line at 60 mm: their profiles leave no room between them"
    );
    let a = recipe_with([0, 0], [6000, 0], 3000, &spec, &line_at(5920));
    let b = recipe_with([6000, 0], [6000, 4000], 3000, &spec, &line_at(80));
    let walls: Vec<Filled> = cornered(&[("CW-A", &a), ("CW-B", &b)])
        .iter()
        .map(|r| Filled::of(r).unwrap())
        .collect();
    assert!(walls.iter().all(|f| f.curtain.grid().is_ok()));
    assert_eq!(overlap(&walls), None);
}

/// A corner member that cannot close the corner (job 14.1c, review 2): the 50 by 150 mm border of
/// the default type, 50 mm wide, would stand at the other wall's outer face and leave 100 mm of
/// the corner open at the sill and head, so both walls are refused in words saying the type needs
/// a corner mullion at least as deep as both bands. Both built before, open at the corner.
#[test]
fn a_corner_member_that_does_not_close_the_corner_is_refused() {
    let spec = corner_spec(Some(mullion(50, 150)));
    let a = recipe([0, 0], [6000, 0], 3000, &spec);
    let b = recipe([6000, 0], [6000, 4000], 3000, &spec);
    let walls = cornered(&[("CW-A", &a), ("CW-B", &b)]);
    let refused = |n: usize| Filled::of(&walls[n]).unwrap().curtain.grid().err();
    assert_eq!(
        refused(0),
        Some(CurtainError::CornerOpen {
            with: id("CW-B"),
            end: End::End,
            owner: true,
            width: mm(50),
            depth: mm(150),
        })
    );
    assert_eq!(
        refused(1),
        Some(CurtainError::CornerOpen {
            with: id("CW-A"),
            end: End::Start,
            owner: false,
            width: mm(50),
            depth: mm(150),
        })
    );
    let words = refused(1).unwrap().to_string();
    assert!(
        words.ends_with(
            "so the type of CW-A, which owns the corner, needs a corner mullion at least as deep \
             as both bands (150 mm each way)"
        ),
        "{words}"
    );
    assert!(
        refused(0)
            .unwrap()
            .to_string()
            .contains("so its type needs a corner mullion")
    );
}

/// Two curtain walls in a straight line (job 14.1c, review 2), end to start, end to end or start
/// to start: no corner, each keeps both its borders, and nothing is listed. Before, each listed
/// the meeting as a corner refused at an angle. Folded back on itself, it is still refused.
#[test]
fn walls_in_a_straight_line_meet_at_no_corner_and_list_nothing() {
    let spec = corner_spec(Some(made_from("corner-100")));
    let east = recipe([0, 0], [6000, 0], 3000, &spec);
    let west = recipe([6000, 0], [0, 0], 3000, &spec);
    let on = recipe([6000, 0], [9000, 0], 3000, &spec);
    let back = recipe([9000, 0], [6000, 0], 3000, &spec);
    for (first, second) in [(&east, &on), (&east, &back), (&west, &on)] {
        for r in cornered(&[("CW-A", first), ("CW-B", second)]) {
            assert!(!r.args.contains_key(CORNERS_ARG));
            let grid = Filled::of(&r).unwrap().curtain.grid().unwrap();
            assert!(grid.unused.is_empty(), "{:?}", grid.unused);
            let borders = grid
                .mullions
                .iter()
                .filter(|m| m.border && m.direction == Direction::Vertical)
                .count();
            assert_eq!(borders, 2);
        }
    }
    let folded = recipe([6000, 0], [3000, 0], 3000, &spec);
    let walls = cornered(&[("CW-A", &east), ("CW-F", &folded)]);
    let refused = Filled::of(&walls[0])
        .unwrap()
        .curtain
        .corners()
        .refused
        .clone();
    assert!(refused[0].contains("at an angle other than a right angle"));
}

/// Whether the glass of a wall nearest its `end` holds `[u, v]` (whole millimetres in the wall's
/// own frame: along from its start, across toward its exterior) in plan.
fn glass_holds(recipe: &Recipe, end: End, [u, v]: [i64; 2]) -> bool {
    let grid = Filled::of(recipe).unwrap().curtain.grid().unwrap();
    let solids = grid.solids().unwrap();
    let glass: Vec<&Solid> = solids
        .iter()
        .filter(|s| matches!(s.part, Part::Panel(_)))
        .collect();
    let pick = match end {
        End::Start => glass.first(),
        End::End => glass.last(),
    };
    let frame = &pick.unwrap().frame;
    let within =
        |[low, high]: [construct_params::Length; 2], at: i64| low <= mm(at) && mm(at) <= high;
    within(frame.along, u) && within(frame.across, v)
}

/// Two walls with no border mullion meeting at an angle that is not square (job 14.1c, review 2):
/// each runs its glass to its own end, and the two overlap on the inside of the turn (the point
/// 5 mm back from the corner and 10 mm in from the first wall's line holds glass of both), so the
/// meeting stays listed in words, saying why. Before, it was listed as a corner at an angle.
#[test]
fn walls_with_no_border_meeting_at_an_angle_list_their_overlap() {
    let spec = corner_spec(None);
    let a = recipe([0, 0], [6000, 0], 3000, &spec);
    let slant = recipe([6000, 0], [9000, 4000], 3000, &spec);
    let walls = cornered(&[("CW-A", &a), ("CW-S", &slant)]);
    // The point (5995, 10) in plan: 5995 along the first and 10 to its interior; 5 along the
    // second (3 to 4 to 5 from the corner) and 10 to its interior.
    assert!(glass_holds(&walls[0], End::End, [5995, -10]));
    assert!(glass_holds(&walls[1], End::Start, [5, -10]));
    for (n, (other, end)) in [("CW-S", "end"), ("CW-A", "start")].iter().enumerate() {
        let corners = Filled::of(&walls[n]).unwrap().curtain.corners().clone();
        assert_eq!((&corners.start, &corners.end), (&None, &None));
        assert_eq!(
            corners.refused,
            vec![format!(
                "it meets {other} at its {end}, and neither has a border mullion at that end \
                 to stand there as a corner member: each runs to its own end, so the two overlap \
                 there"
            )]
        );
    }
}

/// A part with no room at a corner is refused naming the corner and the grid line (job 14.1c,
/// review 2): beside the corner angle, a sill between it and a line 75 mm from the corner, and the
/// glass between it and a line 30 mm from it, each in words that say where.
#[test]
fn no_room_beside_a_corner_is_refused_naming_the_corner_and_the_line() {
    let spec = corner_spec(Some(made_from("corner-100")));
    let b = recipe([6000, 0], [6000, 4000], 3000, &spec);
    let at_corner = |at: i64| {
        let a = recipe_with([0, 0], [6000, 0], 3000, &spec, &line_at(at));
        let walls = cornered(&[("CW-A", &a), ("CW-B", &b)]);
        Filled::of(&walls[0]).unwrap().curtain.grid().err()
    };
    assert_eq!(
        at_corner(5925),
        Some(CurtainError::AtCorner {
            with: id("CW-B"),
            end: End::End,
            line: mm(5925),
            why: Box::new(CurtainError::NoRoomForMullion {
                direction: Direction::Horizontal,
                at: mm(0),
                from: mm(5925),
            }),
        })
    );
    assert_eq!(
        at_corner(5970),
        Some(CurtainError::AtCorner {
            with: id("CW-B"),
            end: End::End,
            line: mm(5970),
            why: Box::new(CurtainError::NoRoomForPanel {
                at: [mm(5970), mm(0)],
            }),
        })
    );
    assert!(at_corner(5970).unwrap().to_string().starts_with(
        "at its end, where it meets CW-B at a corner, between the corner member and the \
                 vertical grid line at 5970 mm: the panel at"
    ));
    // On the second wall, which does not own the corner: its sill starts 75 mm from the corner.
    let a = recipe([0, 0], [6000, 0], 3000, &spec);
    let b = recipe_with([6000, 0], [6000, 4000], 3000, &spec, &line_at(75));
    let walls = cornered(&[("CW-A", &a), ("CW-B", &b)]);
    assert_eq!(
        Filled::of(&walls[1]).unwrap().curtain.grid().err(),
        Some(CurtainError::AtCorner {
            with: id("CW-A"),
            end: End::Start,
            line: mm(75),
            why: Box::new(CurtainError::NoRoomForMullion {
                direction: Direction::Horizontal,
                at: mm(0),
                from: mm(0),
            }),
        })
    );
}

/// The deep sill's two walls (job 14.1c, review 3): the first, (0, 0) to (6000, 0), owns the
/// corner, its member 150 mm square, its sill and head 300 mm deep, twice the member's depth; the
/// second, on to (6000, 4000), has a 50 mm sill and head and a fin 400 mm deep on a line `line`
/// mm from the corner.
fn deep_sill_walls(line: i64) -> Vec<Recipe> {
    let parts = |sill: i64, interior: i64| {
        Mullions::paired(
            Some(mullion(50, interior)),
            None,
            Some(mullion(150, 150)),
            Some(mullion(50, sill)),
        )
    };
    let first = spec(
        every(1500),
        Layout::None,
        parts(300, 150),
        Crossing::Vertical,
    );
    let second = spec(
        every(1500),
        Layout::None,
        parts(50, 400),
        Crossing::Vertical,
    );
    let a = recipe([0, 0], [6000, 0], 3000, &first);
    let b = recipe_with([6000, 0], [6000, 4000], 3000, &second, &line_at(line));
    cornered(&[("CW-A", &a), ("CW-B", &b)])
}

/// A sill deeper than the corner member reaching into the other wall's parts (job 14.1c, review
/// 3): the first wall's sill ends at the mitre at its inside face, 5850 mm along, but reaches
/// 150 mm inside, past the member's 75 mm, where the second wall's fin 150 mm from the corner
/// stands from 5800 to 6200 mm across it. Each wall is refused in words naming the corner and the
/// two parts; before, both built, the sill and the fin overlapping. With the fin 200 mm from the
/// corner both build.
#[test]
fn a_sill_deeper_than_the_corner_member_meeting_the_other_wall_is_refused() {
    let walls = deep_sill_walls(150);
    let refused = |n: usize| Filled::of(&walls[n]).unwrap().curtain.grid().err();
    let sill = Piece::Mullion {
        direction: Direction::Horizontal,
        at: mm(0),
        from: mm(4500),
    };
    let fin = Piece::Mullion {
        direction: Direction::Vertical,
        at: mm(150),
        from: mm(0),
    };
    assert_eq!(
        refused(0),
        Some(CurtainError::MeetsAtCorner {
            with: id("CW-B"),
            end: End::End,
            part: sill,
            other: fin,
        })
    );
    assert_eq!(
        refused(1),
        Some(CurtainError::MeetsAtCorner {
            with: id("CW-A"),
            end: End::Start,
            part: fin,
            other: sill,
        })
    );
    assert_eq!(
        refused(0).unwrap().to_string(),
        "at its end, where it meets CW-B at a corner, its mullion on the horizontal grid line at \
         0 mm from 4500 mm overlaps CW-B's mullion on the vertical grid line at 150 mm from 0 mm: \
         the two walls' parts reach into each other across the corner"
    );
    let read = Corners::of(&walls[0]).unwrap();
    assert_eq!(
        read.end.unwrap().overlap,
        Some(Overlap {
            part: sill,
            other: fin,
        })
    );
    let clear: Vec<Filled> = deep_sill_walls(200)
        .iter()
        .map(|r| Filled::of(r).unwrap())
        .collect();
    assert!(clear.iter().all(|f| f.curtain.grid().is_ok()));
}

/// An overlap is derived with its corner and read strictly: made again from a recipe that holds
/// it, it is the same; one whose part does not read, or whose length is not stored, is refused.
#[test]
fn a_corners_overlap_is_derived_and_read_strictly() {
    let walls = deep_sill_walls(150);
    let again = cornered(&[("CW-A", &walls[0]), ("CW-B", &walls[1])]);
    assert_eq!(again, walls);
    let panel = Piece::Panel([mm(0), mm(50)]);
    let mut corners = Corners::of(&walls[0]).unwrap();
    let mut corner = corners.end.clone().unwrap();
    corner.overlap = Some(Overlap {
        part: panel,
        other: Piece::Member,
    });
    corners.end = Some(corner);
    let arg = walls[0].args[CORNERS_ARG].clone();
    let stored = |l: i64| Value::Length(mm(l)).stored();
    let (zero, fifty) = (stored(0), stored(50));
    let mut written = arg.clone();
    written["end"]["overlap"] =
        json!({ "part": { "panel": { "at": [zero, fifty] } }, "other": "member" });
    let mut moved = walls[0].clone();
    moved.args.insert(CORNERS_ARG.to_owned(), written);
    assert_eq!(Corners::of(&moved).unwrap(), corners);
    for bad in [
        json!("no"),
        json!({ "part": "member" }),
        json!({ "part": "member", "other": "member", "more": 1 }),
        json!({ "part": { "panel": { "at": ["x", zero] } }, "other": "member" }),
        json!({ "part": { "panel": { "at": [zero, "1 m"] } }, "other": "member" }),
        json!({ "part": "member", "other": { "panel": { "at": [zero, "x"] } } }),
        json!({ "part": { "mullion": { "line": "vertical", "at": "x", "from": zero } },
                "other": "member" }),
        json!({ "part": { "mullion": { "line": "vertical", "at": zero, "from": "x" } },
                "other": "member" }),
    ] {
        let mut wrong = arg.clone();
        wrong["end"]["overlap"] = bad;
        let mut recipe = walls[0].clone();
        recipe.args.insert(CORNERS_ARG.to_owned(), wrong);
        assert!(matches!(
            Filled::of(&recipe),
            Err(CurtainError::Malformed(_))
        ));
    }
}

/// Each end of a wall is its own: a wall whose type has a corner profile at its end alone owns the
/// corner there, and where another meets it at its start, with no border mullion at that end on
/// either, there is no member, in words; its start has no border mullion of its own.
#[test]
fn each_end_of_a_wall_has_its_own_border() {
    let end_only = spec(
        every(1500),
        Layout::None,
        Mullions {
            border_end: Some(made_from("corner-100")),
            ..Mullions::paired(Some(mullion(50, 150)), None, None, Some(mullion(50, 150)))
        },
        Crossing::Vertical,
    );
    let without = corner_spec(None);
    // A runs east; B runs north from A's end; C runs south into A's start.
    let a = recipe([0, 0], [6000, 0], 3000, &end_only);
    let b = recipe([6000, 0], [6000, 4000], 3000, &without);
    let c = recipe([0, 4000], [0, 0], 3000, &without);
    let walls = cornered(&[("CW-A", &a), ("CW-B", &b), ("CW-C", &c)]);
    let filled: Vec<Filled> = walls.iter().map(|r| Filled::of(r).unwrap()).collect();
    let mine = filled[0].curtain.corners();
    let owned = mine.end.as_ref().unwrap();
    assert!(owned.owner);
    assert_eq!(owned.member.profile_id(), Some(&id("corner-100")));
    assert_eq!(mine.start, None);
    assert_eq!(
        mine.refused,
        vec![
            "it meets CW-C at its start, and neither has a border mullion at that end to stand \
             there as a corner member: each runs to its own end, so the two overlap there"
                .to_owned()
        ]
    );
    assert!(!filled[1].curtain.corners().start.as_ref().unwrap().owner);
    let grid = filled[0].curtain.grid().unwrap();
    assert_eq!(grid.vertical[0].profile, None);
    // The same wall with the corner profile at its start alone: the corner at its end has none.
    let start_only = spec(
        every(1500),
        Layout::None,
        Mullions {
            border_start: Some(made_from("corner-100")),
            ..Mullions::paired(Some(mullion(50, 150)), None, None, Some(mullion(50, 150)))
        },
        Crossing::Vertical,
    );
    let a = recipe([0, 0], [6000, 0], 3000, &start_only);
    let walls = cornered(&[("CW-A", &a), ("CW-B", &b)]);
    let laid = Filled::of(&walls[0]).unwrap();
    assert_eq!(laid.curtain.corners().end, None);
    assert_eq!(laid.curtain.corners().refused.len(), 1);
}
