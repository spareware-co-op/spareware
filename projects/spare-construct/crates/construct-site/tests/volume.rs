//! Cut and fill under a pad (src/volume.rs): a face wholly on one side of the pad is its prism, a
//! face across it splits as worked by hand whichever corner comes first and whichever way round, a
//! face cut in four has the cut and fill of the whole, big places and heights stay exact, totals
//! add up, and cubic metres round a half to even.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_site::{Volumes, face_volumes};
use num_bigint::BigInt;
use num_rational::BigRational;

fn q(n: i64, d: i64) -> BigRational {
    BigRational::new(BigInt::from(n), BigInt::from(d))
}

fn volumes(cut: BigRational, fill: BigRational) -> Volumes {
    Volumes { cut, fill }
}

/// `face` with its corners turned `k` places, and the same the other way round.
fn turns(face: [[i64; 3]; 3]) -> Vec<[[i64; 3]; 3]> {
    let [a, b, c] = face;
    vec![
        [a, b, c],
        [b, c, a],
        [c, a, b],
        [a, c, b],
        [c, b, a],
        [b, a, c],
    ]
}

/// A face wholly above the pad is all cut, `a (h1 + h2 + h3) / 3`, one wholly below all fill, one
/// with a corner on the pad and the rest on one side the same, and a face on the pad neither.
#[test]
fn a_face_wholly_on_one_side_is_its_prism() {
    // Area 18 square steps.
    let face = [[0, 0, 10], [6, 0, 20], [0, 6, 30]];
    for turned in turns(face) {
        assert_eq!(
            face_volumes(turned, 0).unwrap(),
            volumes(q(360, 1), q(0, 1))
        );
        assert_eq!(
            face_volumes(turned, 40).unwrap(),
            volumes(q(0, 1), q(360, 1))
        );
        assert_eq!(
            face_volumes(turned, 10).unwrap(),
            volumes(q(180, 1), q(0, 1))
        );
        assert_eq!(
            face_volumes(turned, 30).unwrap(),
            volumes(q(0, 1), q(180, 1))
        );
    }
    let flat = [[0, 0, 5], [6, 0, 5], [0, 6, 5]];
    assert_eq!(face_volumes(flat, 5).unwrap(), Volumes::none());
    assert_eq!(face_volumes(flat, 2).unwrap(), volumes(q(54, 1), q(0, 1)));
}

/// A face across the pad, worked by hand on a face of area a half: the corner alone on its side
/// cuts off a small triangle reaching `h1 / (h1 - h2)` and `h1 / (h1 - h3)` along its sides, and the
/// other side is the rest. The same whichever corner comes first and whichever way round.
#[test]
fn a_face_across_the_pad_splits_as_worked_by_hand() {
    let at = |h: [i64; 3]| [[0, 0, h[0]], [1, 0, h[1]], [0, 1, h[2]]];
    let cases = [
        // One above, two below: (2/3)^2 of a half at a mean of 2/3 above, 4/27; the whole's
        // volume nothing, so as much below.
        ([2, -1, -1], q(4, 27), q(4, 27)),
        // One below, two above: (1/2)^2 of a half at a mean depth of 1/3 below, 1/24; above, that
        // and the whole's sixth, 5/24.
        ([-1, 1, 1], q(5, 24), q(1, 24)),
        // One above, one on the pad, one below: (1)(1/3) of a half at a mean of 10/3 above, 5/9;
        // below, that less the whole's -5/3, 20/9.
        ([10, 0, -20], q(5, 9), q(20, 9)),
        // Two above, one below, none alike: (2/5)(2/3) of a half at a mean depth of 2/3 below,
        // 4/45; above, that and the whole's third, 19/45.
        ([3, 1, -2], q(19, 45), q(4, 45)),
        // One above, two below, none alike: (4/5)(4/7) of a half at a mean of 4/3 above, 32/105;
        // the whole's volume nothing, so as much below.
        ([4, -1, -3], q(32, 105), q(32, 105)),
    ];
    for (h, cut, fill) in cases {
        for turned in turns(at(h)) {
            assert_eq!(
                face_volumes(turned, 0).unwrap(),
                volumes(cut.clone(), fill.clone()),
                "{h:?} as {turned:?}"
            );
        }
        // The pad raised by 7 and the ground with it: the same.
        let raised = at(h).map(|[x, y, z]| [x, y, z + 7]);
        assert_eq!(
            face_volumes(raised, 7).unwrap(),
            volumes(cut.clone(), fill.clone())
        );
    }
}

/// A face cut in four at the middles of its sides has, all four together, exactly the cut and
/// fill of the whole: over many faces and pads, the pad at a corner's height, between them, above
/// and below them all.
#[test]
fn a_face_cut_in_four_has_the_cut_and_fill_of_the_whole() {
    let mut seed: u64 = 0x5eed_1416;
    let mut next = |span: i64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let v = i64::try_from(seed >> 33).unwrap() % (2 * span + 1) - span;
        v * 2
    };
    let mid = |p: [i64; 3], q: [i64; 3]| [0, 1, 2].map(|k| i64::midpoint(p[k], q[k]));
    for _ in 0..300 {
        let face = [
            [next(500), next(500), next(40)],
            [next(500), next(500), next(40)],
            [next(500), next(500), next(40)],
        ];
        let [a, b, c] = face;
        let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
        let parts = [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]];
        let mut levels: Vec<i64> = face.iter().map(|p| p[2]).collect();
        levels.extend([next(40), next(40), -100, 100]);
        for level in levels {
            let whole = face_volumes(face, level).unwrap();
            let each: Vec<Volumes> = parts
                .iter()
                .map(|part| face_volumes(*part, level).unwrap())
                .collect();
            assert_eq!(Volumes::total(&each), whole, "{face:?} at {level}");
        }
    }
}

/// Places and heights as far as the grid reaches stay exact: the cut less the fill is the face's
/// signed volume above the pad, `a (h1 + h2 + h3) / 3`, to the last step.
#[test]
fn big_places_and_heights_stay_exact() {
    let far = (1_i64 << 40) - 1;
    let face = [[-far, -far, far], [far, -far, -far], [-far, far, 3]];
    for level in [0, far, -far, 12_345] {
        let got = face_volumes(face, level).unwrap();
        let twice = BigInt::from(2 * far) * BigInt::from(2 * far);
        let heights = BigInt::from(far) - BigInt::from(level) + BigInt::from(-far)
            - BigInt::from(level)
            + BigInt::from(3)
            - BigInt::from(level);
        let signed = BigRational::new(twice * heights, BigInt::from(6));
        assert_eq!(&got.cut - &got.fill, signed, "at {level}");
        assert!(got.cut >= q(0, 1) && got.fill >= q(0, 1));
    }
}

/// Volumes add up, cut with cut and fill with fill; nothing adds up to none.
#[test]
fn volumes_add_up() {
    let one = volumes(q(1, 3), q(2, 5));
    let two = volumes(q(1, 6), q(3, 5));
    assert_eq!(Volumes::total([&one, &two]), volumes(q(1, 2), q(1, 1)));
    assert_eq!(Volumes::total(std::iter::empty()), Volumes::none());
}

/// A pad's entry in a filled tile's grounds reads back as the cut and fill written in it; one
/// without both, or with one that is not a fraction, reads as none.
#[test]
fn a_grounds_entry_reads_back() {
    let entry = serde_json::json!({ "id": "D-1", "cut": "7/3", "fill": "-2" });
    assert_eq!(Volumes::of_ground(&entry), Some(volumes(q(7, 3), q(-2, 1))));
    for wrong in [
        serde_json::json!({ "id": "D-1", "cut": "7/3" }),
        serde_json::json!({ "id": "D-1", "fill": "1" }),
        serde_json::json!({ "id": "D-1", "cut": 7, "fill": "1" }),
        serde_json::json!({ "id": "D-1", "cut": "1", "fill": "a/b" }),
    ] {
        assert_eq!(Volumes::of_ground(&wrong), None, "{wrong}");
    }
}

/// Cubic grid steps as cubic metres to the nearest thousandth, a half to even, with three
/// decimals and a minus sign only for a value that rounds below zero.
#[test]
fn cubic_metres_round_a_half_to_even() {
    let per = BigInt::from(6_400_000_i64).pow(3);
    let metres = |n: i64, d: i64| BigRational::new(&per * BigInt::from(n), BigInt::from(d));
    let cases = [
        (metres(1, 1), "1.000"),
        (metres(0, 1), "0.000"),
        (metres(1, 2_000), "0.000"),
        (metres(3, 2_000), "0.002"),
        (metres(5, 2_000), "0.002"),
        (metres(7, 2_000), "0.004"),
        (metres(-1, 2_000), "0.000"),
        (metres(-3, 2_000), "-0.002"),
        (metres(4, 10_000), "0.000"),
        (metres(6, 10_000), "0.001"),
        (metres(-6, 10_000), "-0.001"),
        (metres(1, 3), "0.333"),
        (metres(2, 3), "0.667"),
        (metres(-1, 3), "-0.333"),
        (metres(12_345_678, 10_000), "1234.568"),
        (metres(1_000_000, 7), "142857.143"),
        (q(1, 7), "0.000"),
    ];
    for (volume, want) in cases {
        assert_eq!(Volumes::cubic_metres(&volume), want, "{volume}");
    }
}
