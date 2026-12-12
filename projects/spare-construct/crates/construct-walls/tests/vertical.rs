//! A wall type's vertical structure (job 28.35, piece A260): regions, their rules and their
//! heights, each case one the other program's 2027 checked on 12 Dec 2026 (its programming
//! interface's `IsValid` on a 4-layer 265 mm type: 20 finish, 15 substrate, 200 structure, 30
//! finish 2; construct-standard 02-walls, "Vertical structure").

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use common::{layer, membrane, mm};
use construct_walls::{Assembly, Edge, Extends, Function, Piece, Region, Rise, SAMPLE, WallError};

/// The other program's 4-layer 265 mm type.
fn four() -> Assembly {
    Assembly::new(
        vec![
            layer(Function::Finish, 20, "finish", false),
            layer(Function::Substrate, 15, "substrate", false),
            layer(Function::Structure, 200, "structure", false),
            layer(Function::Finish2, 30, "paint", false),
        ],
        2,
        3,
    )
    .unwrap()
}

fn base(by: i64) -> Rise {
    Rise {
        from: Edge::Base,
        by: mm(by),
    }
}

fn top(by: i64) -> Rise {
    Rise {
        from: Edge::Top,
        by: mm(by),
    }
}

fn region(layer: usize, across: [i64; 2], up: [Rise; 2]) -> Region {
    Region {
        layer,
        across: across.map(mm),
        up,
        extends: Extends::None,
    }
}

/// The plain regions of [`four`], but the ones `except` names (by layer), which are left out.
fn plain_but(except: &[usize]) -> Vec<Region> {
    [(0, [0, 20]), (1, [20, 35]), (2, [35, 235]), (3, [235, 265])]
        .into_iter()
        .filter(|(at, _)| !except.contains(at))
        .map(|(at, across)| region(at, across, [Rise::BASE, Rise::TOP]))
        .collect()
}

/// The rule a refusal names, and its layer.
fn rule(refused: &WallError) -> (usize, &'static str) {
    match refused {
        WallError::BadRegions { layer, rule } => (*layer, rule),
        _ => (usize::MAX, "not a refusal of the regions"),
    }
}

const BELOW: &str = "a region is owned by its own layer or one on its exterior side, never one on its interior side";
const ORDER: &str =
    "at every height the layers run in order from the exterior face to the interior face";
const UNUSED: &str = "every layer keeps a region";
const OWN: &str = "every layer is somewhere exactly its own thickness";

/// The structures the other program accepted, each with what was done.
fn accepted() -> Vec<(&'static str, Vec<Region>)> {
    vec![
        ("the structure's lower 1000 given to the substrate", {
            let mut r = plain_but(&[2]);
            r.push(region(1, [35, 235], [Rise::BASE, base(1000)]));
            r.push(region(2, [35, 235], [base(1000), Rise::TOP]));
            r
        }),
        ("the substrate's lower 1000 given to the finish", {
            let mut r = plain_but(&[1]);
            r.push(region(0, [20, 35], [Rise::BASE, base(1000)]));
            r.push(region(1, [20, 35], [base(1000), Rise::TOP]));
            r
        }),
        ("the interior finish's lower 1000 given to the structure", {
            let mut r = plain_but(&[3]);
            r.push(region(2, [235, 265], [Rise::BASE, base(1000)]));
            r.push(region(3, [235, 265], [base(1000), Rise::TOP]));
            r
        }),
        (
            "the structure's lower 1000 split at 100 in, the outer part to the substrate",
            {
                let mut r = plain_but(&[2]);
                r.push(region(1, [35, 135], [Rise::BASE, base(1000)]));
                r.push(region(2, [135, 235], [Rise::BASE, base(1000)]));
                r.push(region(2, [35, 235], [base(1000), Rise::TOP]));
                r
            },
        ),
        (
            "the substrate's and the structure's lower 1000 both to the finish",
            {
                let mut r = plain_but(&[1, 2]);
                r.push(region(0, [20, 35], [Rise::BASE, base(1000)]));
                r.push(region(1, [20, 35], [base(1000), Rise::TOP]));
                r.push(region(0, [35, 235], [Rise::BASE, base(1000)]));
                r.push(region(2, [35, 235], [base(1000), Rise::TOP]));
                r
            },
        ),
        (
            "the substrate's lower to the finish, the structure's to the substrate",
            {
                let mut r = plain_but(&[1, 2]);
                r.push(region(0, [20, 35], [Rise::BASE, base(1000)]));
                r.push(region(1, [20, 35], [base(1000), Rise::TOP]));
                r.push(region(1, [35, 235], [Rise::BASE, base(1000)]));
                r.push(region(2, [35, 235], [base(1000), Rise::TOP]));
                r
            },
        ),
        (
            "the structure's 0..1000 to the substrate, the substrate's 0..500 to the finish",
            {
                let mut r = plain_but(&[1, 2]);
                r.push(region(0, [20, 35], [Rise::BASE, base(500)]));
                r.push(region(1, [20, 35], [base(500), Rise::TOP]));
                r.push(region(1, [35, 235], [Rise::BASE, base(1000)]));
                r.push(region(2, [35, 235], [base(1000), Rise::TOP]));
                r
            },
        ),
        (
            "a middle band of the structure, 1000 to 2000, to the substrate",
            {
                let mut r = plain_but(&[2]);
                r.push(region(2, [35, 235], [Rise::BASE, base(1000)]));
                r.push(region(1, [35, 235], [base(1000), base(2000)]));
                r.push(region(2, [35, 235], [base(2000), Rise::TOP]));
                r
            },
        ),
        (
            "the substrate's lower to the finish and the interior finish's top 1096 to the structure",
            {
                let mut r = plain_but(&[1, 3]);
                r.push(region(0, [20, 35], [Rise::BASE, base(1000)]));
                r.push(region(1, [20, 35], [base(1000), Rise::TOP]));
                r.push(region(3, [235, 265], [Rise::BASE, top(1096)]));
                r.push(region(2, [235, 265], [top(1096), Rise::TOP]));
                r
            },
        ),
    ]
}

/// What the other program accepted is accepted, kept in its one order.
#[test]
fn the_structures_the_other_program_accepts() {
    for (what, regions) in accepted() {
        let made = four().with_regions(regions.clone());
        let made = made.unwrap_or_else(|e| panic!("{what}: {e}"));
        let mut kept = made.regions().to_vec();
        assert_eq!(kept.len(), regions.len(), "{what}");
        for r in &regions {
            let at = kept
                .iter()
                .position(|k| k == r)
                .unwrap_or_else(|| panic!("{what}: {r:?}"));
            kept.remove(at);
        }
        // Kept in one order, whatever order they came in.
        let mut reversed = regions.clone();
        reversed.reverse();
        assert_eq!(
            four().with_regions(reversed).unwrap().regions(),
            made.regions(),
            "{what}"
        );
    }
}

/// What the other program refused is refused, naming the layer and the rule.
#[test]
fn the_structures_the_other_program_refuses() {
    // The exterior finish's lower 1000 given to the substrate.
    let mut r = plain_but(&[0]);
    r.push(region(1, [0, 20], [Rise::BASE, base(1000)]));
    r.push(region(0, [0, 20], [base(1000), Rise::TOP]));
    assert_eq!(rule(&four().with_regions(r).unwrap_err()), (1, BELOW));
    // The structure's top above 5000 of 6096 (1096 from the top) given to the interior finish.
    let mut r = plain_but(&[2]);
    r.push(region(2, [35, 235], [Rise::BASE, top(1096)]));
    r.push(region(3, [35, 235], [top(1096), Rise::TOP]));
    assert_eq!(rule(&four().with_regions(r).unwrap_err()), (3, BELOW));
    // The substrate's only region given to the finish: the substrate is left with none.
    let mut r = plain_but(&[1]);
    r.push(region(0, [20, 35], [Rise::BASE, Rise::TOP]));
    assert_eq!(rule(&four().with_regions(r).unwrap_err()), (1, UNUSED));
    // The structure split up its whole height, its outer 100 given to the substrate.
    let mut r = plain_but(&[2]);
    r.push(region(1, [35, 135], [Rise::BASE, Rise::TOP]));
    r.push(region(2, [135, 235], [Rise::BASE, Rise::TOP]));
    assert_eq!(rule(&four().with_regions(r).unwrap_err()), (1, OWN));
    // A layer split up its height into two of its own, side by side (the other program refuses
    // the bare split too).
    let mut r = plain_but(&[2]);
    r.push(region(2, [35, 135], [Rise::BASE, Rise::TOP]));
    r.push(region(2, [135, 235], [Rise::BASE, Rise::TOP]));
    assert!(
        four().with_regions(r).is_ok(),
        "two of its own, side by side, are its own width"
    );
    // The structure's 0..1000 and the substrate's 0..500 both given to the finish: from 500 to
    // 1000 the finish, the substrate, then the finish again.
    let mut r = plain_but(&[1, 2]);
    r.push(region(0, [20, 35], [Rise::BASE, base(500)]));
    r.push(region(1, [20, 35], [base(500), Rise::TOP]));
    r.push(region(0, [35, 235], [Rise::BASE, base(1000)]));
    r.push(region(2, [35, 235], [base(1000), Rise::TOP]));
    assert_eq!(rule(&four().with_regions(r).unwrap_err()), (0, ORDER));
}

/// Regions that leave part of the section bare, or cover part twice, are refused; so is a region
/// of a membrane, of a layer the type lacks, upside down, or extending at an edge it does not
/// touch.
#[test]
fn regions_tile_the_section_and_keep_to_the_type() {
    let refused = |regions: Vec<Region>| rule(&four().with_regions(regions).unwrap_err()).1;
    let mut gap = plain_but(&[2]);
    gap.push(region(2, [35, 235], [base(1000), Rise::TOP]));
    assert_eq!(
        refused(gap),
        "the regions cover the whole section, each part once"
    );
    let mut twice = plain_but(&[]);
    twice.push(region(2, [35, 235], [Rise::BASE, base(1000)]));
    assert_eq!(
        refused(twice),
        "the regions cover the whole section, each part once"
    );
    let mut short = plain_but(&[3]);
    short.push(region(3, [235, 260], [Rise::BASE, Rise::TOP]));
    assert_eq!(refused(short), "the regions cover the whole section");
    let mut upside = plain_but(&[2]);
    upside.push(region(2, [35, 235], [top(100), base(100)]));
    assert_eq!(
        refused(upside),
        "a region's bottom is below its top in every wall"
    );
    let mut thin = plain_but(&[2]);
    thin.push(region(2, [35, 35], [Rise::BASE, Rise::TOP]));
    assert_eq!(
        refused(thin),
        "a region lies inside the wall, wider than nothing"
    );
    let mut lifted = plain_but(&[2]);
    lifted.push(Region {
        extends: Extends::Top,
        ..region(2, [35, 235], [Rise::BASE, base(1000)])
    });
    lifted.push(region(2, [35, 235], [base(1000), Rise::TOP]));
    assert_eq!(
        refused(lifted),
        "only a region at the wall's top extends past it"
    );
    let mut sunk = plain_but(&[2]);
    sunk.push(region(2, [35, 235], [Rise::BASE, base(1000)]));
    sunk.push(Region {
        extends: Extends::Bottom,
        ..region(2, [35, 235], [base(1000), Rise::TOP])
    });
    assert_eq!(
        refused(sunk),
        "only a region at the wall's base extends below it"
    );
    let mut none = plain_but(&[]);
    none.push(region(4, [0, 20], [Rise::BASE, Rise::TOP]));
    assert_eq!(
        four().with_regions(none).unwrap_err(),
        WallError::NoSuchLayer {
            layer: 4,
            layers: 4
        }
    );
    // A membrane is 0 thick and has no region.
    let with_membrane = Assembly::new(
        vec![
            layer(Function::Finish, 20, "finish", false),
            membrane(0),
            layer(Function::Structure, 200, "structure", false),
        ],
        2,
        3,
    )
    .unwrap();
    let regions = vec![
        region(0, [0, 20], [Rise::BASE, Rise::TOP]),
        region(1, [20, 220], [Rise::BASE, base(1000)]),
        region(2, [20, 220], [base(1000), Rise::TOP]),
    ];
    assert_eq!(
        rule(&with_membrane.with_regions(regions).unwrap_err()),
        (1, "a membrane is 0 thick and has no region")
    );
}

/// The plain type's regions are the plain type: stored with none, each region's extension given
/// to its layer.
#[test]
fn plain_regions_are_the_plain_type() {
    let mut regions = plain_but(&[0]);
    regions.push(Region {
        extends: Extends::Top,
        ..region(0, [0, 20], [Rise::BASE, Rise::TOP])
    });
    let made = four().with_regions(regions).unwrap();
    assert_eq!(made.regions(), &[] as &[Region]);
    assert_eq!(made.layers()[0].extends, Extends::Top);
    assert!(made.extends_at(true) && !made.extends_at(false));
    assert_eq!(made.least_height(), mm(0));
    // A type with regions extends by its regions, never its layers.
    let lifted = four()
        .with_changed(
            0,
            layer(Function::Finish, 20, "finish", false).with_extends(Extends::Top),
        )
        .unwrap();
    let mut split = plain_but(&[2]);
    split.push(region(1, [35, 235], [Rise::BASE, base(1000)]));
    split.push(region(2, [35, 235], [base(1000), Rise::TOP]));
    assert_eq!(
        rule(&lifted.with_regions(split.clone()).unwrap_err()),
        (
            0,
            "a type whose layers change up its height extends its regions, not its layers"
        )
    );
    let mut sunk = split;
    sunk.retain(|r| r.layer != 3);
    sunk.push(Region {
        extends: Extends::Bottom,
        ..region(3, [235, 265], [Rise::BASE, Rise::TOP])
    });
    let made = four().with_regions(sunk).unwrap();
    assert!(made.extends_at(false) && !made.extends_at(true));
}

/// A wall's regions at its height: a rise from the base stays at its distance from the base, one
/// from the top at its distance from the top (walls 3000, 3048, 3100, 6096 and 8000 high, each
/// read in the other program); a wall no taller than the two farthest added is refused in its
/// words.
#[test]
fn a_walls_regions_at_its_height() {
    let mut r = plain_but(&[1, 3]);
    r.push(region(0, [20, 35], [Rise::BASE, base(1000)]));
    r.push(region(1, [20, 35], [base(1000), Rise::TOP]));
    r.push(region(3, [235, 265], [Rise::BASE, top(1096)]));
    r.push(region(2, [235, 265], [top(1096), Rise::TOP]));
    let split = four().with_regions(r).unwrap();
    assert_eq!(split.least_height(), mm(2096));
    for tall in [3000, 3048, 3100, 6096, 8000] {
        let pieces = split.pieces(mm(tall)).unwrap();
        let of = |layer: usize, across: [i64; 2]| -> [i64; 2] {
            let p = pieces
                .iter()
                .find(|p| p.layer == layer && p.across == across.map(mm))
                .unwrap();
            p.up.map(|v| v.steps() / 6400)
        };
        assert_eq!(of(0, [20, 35]), [0, 1000], "{tall}");
        assert_eq!(of(1, [20, 35]), [1000, tall], "{tall}");
        assert_eq!(of(3, [235, 265]), [0, tall - 1096], "{tall}");
        assert_eq!(of(2, [235, 265]), [tall - 1096, tall], "{tall}");
        assert_eq!(pieces.len(), 6);
    }
    for tall in [2000, 2096] {
        let refused = split.pieces(mm(tall)).unwrap_err();
        assert_eq!(
            refused.to_string(),
            format!(
                "Wall is shorter than minimum height allowed by its type. It is {tall} and must be at least 2096."
            )
        );
    }
    assert!(split.pieces(mm(2097)).is_ok());
    // The plain type: one piece per layer with a thickness, base to top, its extension its layer's.
    let plain = four().pieces(mm(3000)).unwrap();
    assert_eq!(
        plain[2],
        Piece {
            layer: 2,
            across: [mm(35), mm(235)],
            up: [mm(0), mm(3000)],
            extends: Extends::None,
        }
    );
    assert_eq!(plain.len(), 4);
}

/// An edit of a type with regions keeps them where no layer face moves, and is refused where one
/// would: its layers and regions are then sent together. The Sample Height is kept by every edit.
#[test]
fn edits_keep_the_regions_and_the_sample() {
    let mut r = plain_but(&[2]);
    r.push(region(1, [35, 235], [Rise::BASE, base(1000)]));
    r.push(region(2, [35, 235], [base(1000), Rise::TOP]));
    let split = four()
        .with_regions(r)
        .unwrap()
        .with_sample(mm(5000))
        .unwrap();
    let painted = split
        .with_changed(3, layer(Function::Finish2, 30, "tile", false))
        .unwrap();
    assert_eq!(painted.regions(), split.regions());
    assert_eq!(painted.sample(), mm(5000));
    let thicker = split.with_changed(3, layer(Function::Finish2, 40, "paint", false));
    assert_eq!(
        rule(&thicker.unwrap_err()).1,
        "a type whose layers change up its height takes a change of its layers' thicknesses with its regions"
    );
    assert_eq!(four().sample(), SAMPLE);
    assert_eq!(SAMPLE, mm(6000));
    for bad in [mm(0), mm(-1), mm(1_000_001)] {
        assert_eq!(
            four().with_sample(bad).unwrap_err(),
            WallError::BadSample { sample: bad }
        );
    }
    // Back to none: the plain type.
    assert_eq!(
        split.with_regions(Vec::new()).unwrap().regions(),
        &[] as &[Region]
    );
}

/// A stored length as the text spells it.
fn l(mm: i64) -> String {
    format!("\"length:q0:{}\"", mm * 6400)
}

/// The type split at 1000 with the structure's upper region extending, drawn at 5000.
fn split_type() -> Assembly {
    let mut r = plain_but(&[2]);
    r.push(region(1, [35, 235], [Rise::BASE, base(1000)]));
    r.push(Region {
        extends: Extends::Top,
        ..region(2, [35, 235], [base(1000), Rise::TOP])
    });
    four()
        .with_regions(r)
        .unwrap()
        .with_sample(mm(5000))
        .unwrap()
}

/// The stored text holds the regions and the Sample Height after the layers, in one spelling.
#[test]
fn regions_are_stored_in_one_spelling() {
    let split = split_type();
    let text = split.to_text().unwrap();
    let expected_tail = format!(
        concat!(
            "\"vertical\":{{\"sample\":{},\"regions\":[",
            "{{\"layer\":0,\"across\":[{},{}],\"up\":[{{\"base\":{}}},{{\"top\":{}}}]}},",
            "{{\"layer\":1,\"across\":[{},{}],\"up\":[{{\"base\":{}}},{{\"top\":{}}}]}},",
            "{{\"layer\":1,\"across\":[{},{}],\"up\":[{{\"base\":{}}},{{\"base\":{}}}]}},",
            "{{\"layer\":2,\"across\":[{},{}],\"up\":[{{\"base\":{}}},{{\"top\":{}}}],\"extends\":\"top\"}},",
            "{{\"layer\":3,\"across\":[{},{}],\"up\":[{{\"base\":{}}},{{\"top\":{}}}]}}",
            "]}}}}"
        ),
        l(5000),
        l(0),
        l(20),
        l(0),
        l(0),
        l(20),
        l(35),
        l(0),
        l(0),
        l(35),
        l(235),
        l(0),
        l(1000),
        l(35),
        l(235),
        l(1000),
        l(0),
        l(235),
        l(265),
        l(0),
        l(0),
    );
    assert!(text.ends_with(&expected_tail), "{text}");
    assert_eq!(Assembly::from_text(&text).unwrap(), split);
    // Only a Sample Height that is not 6000 mm is written; the plain type writes no regions.
    let sampled = four().with_sample(mm(4000)).unwrap().to_text().unwrap();
    assert!(
        sampled.ends_with(&format!("\"vertical\":{{\"sample\":{}}}}}", l(4000))),
        "{sampled}"
    );
    assert!(!four().to_text().unwrap().contains("vertical"));
}

/// A stored text that is not in the one spelling, or breaks a rule, is refused, never repaired.
#[test]
fn stored_regions_are_refused_not_repaired() {
    let text = split_type().to_text().unwrap();
    // Refused, never repaired: the default sample written, an empty block, the plain regions
    // written, regions out of their order, a broken rule.
    let plain = four().to_text().unwrap();
    let with = |block: &str| {
        format!(
            "{},\"vertical\":{block}}}",
            plain.strip_suffix('}').unwrap()
        )
    };
    for bad in [
        with(&format!("{{\"sample\":{}}}", l(6000))),
        with("{}"),
        with(&format!(
            "{{\"regions\":[{{\"layer\":0,\"across\":[{},{}],\"up\":[{{\"base\":{}}},{{\"top\":{}}}]}},{{\"layer\":1,\"across\":[{},{}],\"up\":[{{\"base\":{}}},{{\"top\":{}}}]}},{{\"layer\":2,\"across\":[{},{}],\"up\":[{{\"base\":{}}},{{\"top\":{}}}]}},{{\"layer\":3,\"across\":[{},{}],\"up\":[{{\"base\":{}}},{{\"top\":{}}}]}}]}}",
            l(0),
            l(20),
            l(0),
            l(0),
            l(20),
            l(35),
            l(0),
            l(0),
            l(35),
            l(235),
            l(0),
            l(0),
            l(235),
            l(265),
            l(0),
            l(0)
        )),
        text.replace("{\"layer\":0,", "{\"layer\":9,"),
        text.replacen("\"layer\":1,", "\"layer\":0,", 1),
    ] {
        assert!(Assembly::from_text(&bad).is_err(), "{bad}");
    }
    let reordered = {
        let a = format!(
            "{{\"layer\":1,\"across\":[{},{}],\"up\":[{{\"base\":{}}},{{\"top\":{}}}]}},",
            l(20),
            l(35),
            l(0),
            l(0)
        );
        let b = format!(
            "{{\"layer\":1,\"across\":[{},{}],\"up\":[{{\"base\":{}}},{{\"base\":{}}}]}},",
            l(35),
            l(235),
            l(0),
            l(1000)
        );
        text.replace(&format!("{a}{b}"), &format!("{b}{a}"))
    };
    assert_ne!(reordered, text);
    assert!(Assembly::from_text(&reordered).is_err());
}
