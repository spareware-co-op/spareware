//! SC-9's seam cut: solidcore's own cut of a bar by a circle whose wall's seam ends near the bar's
//! edge, run through solidcore-ops as solidcore's test runs it, held to the named fault's list.
//!
//! What it does: [`seam_cut`] builds solidcore-ops' test case
//! `a_cut_whose_seam_edge_ends_within_tolerance_across_the_seam_is_valid`: a bar of L section, 100
//! long, less the circle of radius 4.717 on the plane at 45 degrees through the step's top edge,
//! its centre `d` off that edge, swept 60 against its normal into the bar, with every one of
//! solidcore's fixes on. [`gives`] reads what a cut gives: one valid solid, the boolean's refusal
//! of a result whose every region is void (its classification stage's defect, read in the
//! kernel's own words, `session::take_failure_detail`), or an empty result an operand's vertex
//! refutes. The named fault SC-9 (`tests/named-faults.json`) lists the window's distances and
//! what each gives, natively (`window`) and in WebAssembly (`window_wasm32`), as the sweep
//! measured them. `seam_cut_window_is_one_valid_solid` expects one valid solid at
//! every listed distance and so fails, by design, while the fault stands;
//! `seam_cut_window_gives_what_the_named_fault_lists` holds every distance to the list.
//!
//! Guarantees:
//!
//! - **The fault cannot move unseen.** A listed distance that starts to give anything other than
//!   what SC-9 lists fails `seam_cut_window_gives_what_the_named_fault_lists`; a fault fixed at
//!   every distance makes `seam_cut_window_is_one_valid_solid` pass, which `kernel.yml`'s job
//!   `solidcore` refuses until SC-9 leaves the named list.
//! - **A refusal is the one named.** A void result counts only when the kernel's words are
//!   exactly [`VOID`]; an empty result only when the vertex that refutes it is the bar's far
//!   corner on the step's edge. Any other error fails the test.
//! - **A valid cut is checked,** at solidcore's full level, as one solid, its volume within the
//!   wall's swept area times `d` of the cut's at 0 (as solidcore's test holds it).
//!
//! Method: solidcore's own test of the cut, at the commit linked below (solidcore-ops,
//! `tests/boolean.rs`), and its operations at the pin (decision 32.111,
//! `projects/engines/geometry/architecture/32-decisions.md`, with its sweep of every distance
//! from 1.9e-5 to 3.1e-5 in steps of 1e-7, natively and, run inside this crate, under wasmtime).
//!
//! Cost: one bar, one swept circle and one boolean per distance, about a second each
//! unoptimised.
//!
//! Source: PORT from solidcore, Apache-2.0,
//!   <https://github.com/tangency-labs/solidcore/blob/c248d5c69205f16cd0e492337c74c8ec7ad053bb/crates/solidcore-ops/tests/boolean.rs>
//!   Copyright (c) 2026 The solidcore contributors
//!   Changed for Spare Kit: its cut (the bar's profile, the circle, the two sweeps and the
//!   boolean, through solidcore-ops) is taken as written there, in [`seam_cut`]; the distances,
//!   the reading of what each gives, the check against the named fault's list and the window of
//!   distances are ours.
//! SPDX-License-Identifier: Apache-2.0

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::float_cmp
)] // test code; exact comparison is the point

use std::f64::consts::{FRAC_1_SQRT_2, TAU};

use solidcore_ops::boolean::boolean;
use solidcore_ops::session;
use solidcore_ops::sweep::{Curve, DraftCorner, extrude};
use solidcore_ops::{Body, BooleanOp, CheckLevel, Error};

/// The radius of [`seam_cut`]'s circle.
const RADIUS: f64 = 4.716_990_566_008_734;

/// The kernel's words for a void result: a defect of the boolean's classification stage,
/// `solid_result_holds`.
const VOID: &str = "boolean::api_brep::boolean: stage_failed: classifying the operands into the \
                    result failed: the result of two solids keeps faces that bound no material: \
                    every region of it is void, so its volume is 0 though faces are left";

/// The bar's far corner on the step's top edge, which refutes an empty result.
const FAR_CORNER: [f64; 3] = [100.0, 12.527075811882755, 19.566787029154483];

/// The cut, the circle's centre `d` off the bar's edge.
fn seam_cut(d: f64) -> solidcore_ops::Result<Option<Body>> {
    session::set_thread_fixes(solidcore::kernel::UpstreamFixes::NAMES.iter().copied()).unwrap();
    let (y0, z1, yc, z2) = (
        16.423877938511588,
        13.06859205815335,
        12.527075811882755,
        19.566787029154483,
    );
    let p = [
        [0.0, 0.0, 0.0],
        [0.0, y0, 0.0],
        [0.0, y0, z1],
        [0.0, yc, z1],
        [0.0, yc, z2],
        [0.0, 0.0, z2],
    ];
    let profile: Vec<Curve> = (0..6)
        .map(|i| Curve::Line {
            start: p[i],
            end: p[(i + 1) % 6],
        })
        .collect();
    let s = FRAC_1_SQRT_2;
    let bar = extrude(
        &profile,
        [1.0, 0.0, 0.0],
        100.0,
        0.0,
        DraftCorner::Curvature,
        true,
    )
    .unwrap();
    // the circle's centre `d` off the edge, in the sketch plane (normal (0, 1, 1) / sqrt 2)
    let circle = [Curve::Arc {
        center: [20.4216146277246, yc + d * s, z2 - d * s],
        axis: [0.0, s, s],
        reference: [1.0, 0.0, 0.0],
        radius: RADIUS,
        start: 0.0,
        end: TAU,
    }];
    let tool = extrude(
        &circle,
        [0.0, -s, -s],
        60.0,
        0.0,
        DraftCorner::Curvature,
        true,
    )
    .unwrap();
    boolean(bar, tool, BooleanOp::Subtract)
}

/// What [`seam_cut`] `d` off gives, as the named list writes it (`valid`, `void`,
/// `empty_refuted`), given `exact`, the volume at 0; anything else in words.
fn gives(d: f64, exact: f64) -> Result<&'static str, String> {
    let _ = session::take_failure_detail();
    match seam_cut(d) {
        Ok(Some(r)) => {
            let report = r.check(CheckLevel::All).unwrap();
            let solids = r.solid_count().unwrap();
            let v = r.volume(1e-8).unwrap();
            let bound = TAU * RADIUS * 60.0 * d + 1e-7 * exact;
            if report.is_valid() && solids == 1 && (v - exact).abs() <= bound {
                Ok("valid")
            } else {
                Err(format!(
                    "d {d}: valid {} solids {solids} volume {v} against {exact}",
                    report.is_valid()
                ))
            }
        }
        Err(Error::Status(1001)) if session::take_failure_detail().as_deref() == Some(VOID) => {
            Ok("void")
        }
        Err(Error::EmptyRefuted { at }) if at == FAR_CORNER => Ok("empty_refuted"),
        other => Err(format!(
            "d {d}: {other:?} ({:?})",
            session::take_failure_detail()
        )),
    }
}

/// SC-9's list for the target the tests run on: each distance of the window and what it gives.
/// The window is not quite the same natively and in WebAssembly (SC-9's `window` and
/// `window_wasm32`): at 2.34e-5 the cut builds natively and is refused, void, in WebAssembly.
fn window() -> Vec<(f64, String)> {
    let key = if cfg!(target_arch = "wasm32") {
        "window_wasm32"
    } else {
        "window"
    };
    let named: serde_json::Value =
        serde_json::from_str(include_str!("../tests/named-faults.json")).unwrap();
    let sc9 = named["faults"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["test"] == "seam_cut::seam_cut_window_is_one_valid_solid")
        .expect("SC-9 is named");
    sc9[key]
        .as_array()
        .expect("SC-9's window for this target")
        .iter()
        .map(|w| (w[0].as_f64().unwrap(), w[1].as_str().unwrap().to_owned()))
        .collect()
}

#[test]
fn seam_cut_window_is_one_valid_solid() {
    let exact = seam_cut(0.0).unwrap().unwrap().volume(1e-8).unwrap();
    for (d, _) in window() {
        let g = gives(d, exact);
        assert_eq!(g.as_deref(), Ok("valid"), "d {d}");
    }
}

#[test]
fn seam_cut_window_gives_what_the_named_fault_lists() {
    let exact = seam_cut(0.0).unwrap().unwrap().volume(1e-8).unwrap();
    let wrong: Vec<String> = window()
        .into_iter()
        .filter_map(|(d, named)| match gives(d, exact) {
            Ok(g) if g == named => None,
            g => Some(format!("d {d}: {g:?}, named {named}")),
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
