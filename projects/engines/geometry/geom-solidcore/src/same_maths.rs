//! solidcore's maths on every processor: the bits its transcendental functions give for arguments
//! on which the C library's fused multiply-add and plain variants differ, held to the pinned
//! libm's.
//!
//! What it does: `solidcore_s_maths_is_the_pinned_libm_s_on_every_processor` calls `sin`, `cos`,
//! `sin_cos`, `asin`, `acos` and `atan2` of solidcore's `math::det`, through which every
//! transcendental call of solidcore goes, on eleven arguments met in solidcore-ops' controlled
//! sweep and its cut of a cylinder. On each of them the C library of Linux x86-64 gives one last
//! bit when the processor has fused multiply-add and another when it has not (decision 32.112,
//! issue #1481); the test holds each result to the bits the pinned libm crate gives, which are the
//! same on every processor.
//!
//! Guarantees:
//!
//! - **solidcore's maths is the pinned libm's on every leg.** `kernel.yml` runs this test natively
//!   on Linux x86-64 (`solidcore`), with the C library's fused multiply-add variants masked and on
//!   Linux arm64 (`solidcore-processors`), and under WebAssembly (`solidcore-wasm`). A pin whose
//!   maths calls the C library fails it with fused multiply-add and without it, as the pin before
//!   32.112's does: libm sides with the fused variant on some of these arguments and with the plain
//!   one on others.
//!
//! Method: the arguments and bits measured for decision 32.112
//! (`projects/engines/geometry/architecture/32-decisions.md`; its evidence is under
//! `architecture/decisions/32-112-same-maths/`).
//!
//! Cost: eleven calls.
//! SPDX-License-Identifier: Apache-2.0

use solidcore::math::det;

/// One argument (or two, for `atan2`) as IEEE bits, the function's bits with the C library's
/// fused multiply-add variant and with its plain one, and the pinned libm's.
struct Case {
    /// The function, by `math::det`'s name.
    name: &'static str,
    /// The argument's bits (`atan2`: `y`'s).
    x: u64,
    /// `atan2`'s `x`'s bits; 0 for the others.
    y: u64,
    /// The C library's bits with fused multiply-add.
    fused: u64,
    /// The C library's bits without it.
    plain: u64,
    /// The pinned libm's bits: what every processor must give.
    libm: u64,
}

/// The eleven cases: two of `sin`, one of `cos`, `sin_cos`'s two halves of one argument, two each
/// of `asin`, `acos` and `atan2`.
const CASES: [Case; 11] = [
    Case {
        name: "sin",
        x: 0x3fe2_eb5b_c5d6_356d,
        y: 0,
        fused: 0x3fe1_d614_a705_ceee,
        plain: 0x3fe1_d614_a705_ceef,
        libm: 0x3fe1_d614_a705_ceee,
    },
    Case {
        name: "sin",
        x: 0x3fd8_5f34_10db_fa07,
        y: 0,
        fused: 0x3fd7_c97e_a9de_fef6,
        plain: 0x3fd7_c97e_a9de_fef7,
        libm: 0x3fd7_c97e_a9de_fef6,
    },
    Case {
        name: "cos",
        x: 0x3fd3_c334_f204_1b19,
        y: 0,
        fused: 0x3fee_7c89_393a_8d1e,
        plain: 0x3fee_7c89_393a_8d1d,
        libm: 0x3fee_7c89_393a_8d1e,
    },
    Case {
        name: "sin_cos.0",
        x: 0x4012_2410_2052_4067,
        y: 0,
        fused: 0xbfef_7fc3_95e8_f9a4,
        plain: 0xbfef_7fc3_95e8_f9a4,
        libm: 0xbfef_7fc3_95e8_f9a4,
    },
    Case {
        name: "sin_cos.1",
        x: 0x4012_2410_2052_4067,
        y: 0,
        fused: 0xbfc6_8f38_bc87_d0a2,
        plain: 0xbfc6_8f38_bc87_d0a1,
        libm: 0xbfc6_8f38_bc87_d0a2,
    },
    Case {
        name: "asin",
        x: 0x3fb6_03c3_7d2f_57ee,
        y: 0,
        fused: 0x3fb6_0abb_a8dd_8ebd,
        plain: 0x3fb6_0abb_a8dd_8ebe,
        libm: 0x3fb6_0abb_a8dd_8ebe,
    },
    Case {
        name: "asin",
        x: 0x3fc6_0ee0_d210_392e,
        y: 0,
        fused: 0x3fc6_2b35_3cfc_ea33,
        plain: 0x3fc6_2b35_3cfc_ea32,
        libm: 0x3fc6_2b35_3cfc_ea33,
    },
    Case {
        name: "acos",
        x: 0x3fed_e72e_565e_e60e,
        y: 0,
        fused: 0x3fd7_4c3b_5aa4_b90e,
        plain: 0x3fd7_4c3b_5aa4_b90d,
        libm: 0x3fd7_4c3b_5aa4_b90e,
    },
    Case {
        name: "acos",
        x: 0x3fe9_6326_8673_227c,
        y: 0,
        fused: 0x3fe4_f1a6_ce41_7633,
        plain: 0x3fe4_f1a6_ce41_7634,
        libm: 0x3fe4_f1a6_ce41_7634,
    },
    Case {
        name: "atan2",
        x: 0x3fe3_a105_58dc_b083,
        y: 0x4017_dfce_bc8a_9baf,
        fused: 0x3fba_37c1_1e9f_610c,
        plain: 0x3fba_37c1_1e9f_610d,
        libm: 0x3fba_37c1_1e9f_610d,
    },
    Case {
        name: "atan2",
        x: 0x3fe0_bc47_8ac0_85fa,
        y: 0x4017_e89d_a817_9ce5,
        fused: 0x3fb6_57a1_7b78_49b8,
        plain: 0x3fb6_57a1_7b78_49b7,
        libm: 0x3fb6_57a1_7b78_49b7,
    },
];

/// What `math::det` gives for a case, as bits; `None` for a name it does not know.
fn det_bits(c: &Case) -> Option<u64> {
    let x = f64::from_bits(c.x);
    let r = match c.name {
        "sin" => det::sin(x),
        "cos" => det::cos(x),
        "sin_cos.0" => det::sin_cos(x).0,
        "sin_cos.1" => det::sin_cos(x).1,
        "asin" => det::asin(x),
        "acos" => det::acos(x),
        "atan2" => det::atan2(x, f64::from_bits(c.y)),
        _ => return None,
    };
    Some(r.to_bits())
}

#[test]
fn solidcore_s_maths_is_the_pinned_libm_s_on_every_processor() {
    let wrong: Vec<String> = CASES
        .iter()
        .filter(|c| det_bits(c) != Some(c.libm))
        .map(|c| {
            format!(
                "{}({:#018x}{}): {:#018x?}, libm's {:#018x} (the C library's: fused {:#018x}, plain {:#018x})",
                c.name,
                c.x,
                if c.y == 0 { String::new() } else { format!(", {:#018x}", c.y) },
                det_bits(c),
                c.libm,
                c.fused,
                c.plain
            )
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // The arguments are ones on which the two variants differ (but sin_cos's sine, kept with its
    // cosine), and libm sides with each variant somewhere, so a pin calling the C library fails
    // here on either kind of processor.
    assert_eq!(CASES.iter().filter(|c| c.fused != c.plain).count(), 10);
    assert!(
        CASES
            .iter()
            .any(|c| c.fused != c.plain && c.libm == c.fused)
    );
    assert!(
        CASES
            .iter()
            .any(|c| c.fused != c.plain && c.libm == c.plain)
    );
}
