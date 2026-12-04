//! The seam cut of issue #1478: solidcore's own cut of a bar by a circle whose wall's seam ends
//! near the bar's edge, run through solidcore-ops as solidcore's test runs it, one valid solid at
//! every distance of the window where the boolean refused it until the fork's fix (decision
//! 32.113).
//!
//! What it does: [`seam_cut`] builds solidcore-ops' test case
//! `a_cut_whose_seam_edge_ends_within_tolerance_across_the_seam_is_valid`: a bar of L section, 100
//! long, less the circle of radius 4.717 on the plane at 45 degrees through the step's top edge,
//! its centre `d` off that edge, swept 60 against its normal into the bar, with every one of
//! solidcore's fixes on. [`window_holds`] cuts it `i` 1e-7 off for every `i` from 199 to 284: the
//! range the boolean refused at the old pin (2.01e-5 to 2.82e-5, the named fault SC-9 of decision
//! 32.111, now gone) and two distances on either side. The four tests
//! `the_seam_cut_is_one_valid_solid_across_the_window_0` to `_3` take a quarter of the distances
//! each, so they run side by side.
//!
//! Guarantees:
//!
//! - **One valid solid throughout.** At every distance the cut is one solid, valid at solidcore's
//!   full level, its volume within the wall's swept area times `d` of the cut's at 0 (as
//!   solidcore's test holds it), with as many faces, edges and vertices as a cut outside the
//!   window on the same side of [`SUM`]: the cut 3e-5 off past it; the cut 1.9e-5 off at 1.99e-5
//!   and 2e-5, where the seam's end lies within that sum of the bar's edge too and the cut has
//!   one edge and one vertex fewer. A refusal fails the test with the kernel's own words for it
//!   (`session::take_failure_detail`).
//! - **On every target the cases run on.** `kernel.yml`'s jobs `solidcore` (natively) and
//!   `solidcore-wasm` (under wasmtime) run these tests with the rest of the crate's.
//!
//! Method: solidcore's own test of the cut, at the commit linked below (solidcore-ops,
//! `tests/boolean.rs`), and its operations at the pin, where the fork's
//! `the_seam_cut_is_one_valid_solid_across_the_window_0` to `_3` hold the same distances for
//! this sweep and for the circle with its normal reversed (decision 32.113,
//! `projects/engines/geometry/architecture/32-decisions.md`).
//!
//! Cost: one bar, one swept circle and one boolean per distance, about a second each
//! unoptimised: 86 distances, and in each test the cuts at 0, 1.9e-5 and 3e-5 off, 98 cuts in
//! all.
//!
//! Source: PORT from solidcore, Apache-2.0,
//!   <https://github.com/tangency-labs/solidcore/blob/c248d5c69205f16cd0e492337c74c8ec7ad053bb/crates/solidcore-ops/tests/boolean.rs>
//!   Copyright (c) 2026 The solidcore contributors
//!   Changed for Spare Kit: its cut (the bar's profile, the circle, the two sweeps and the
//!   boolean, through solidcore-ops) is taken as written there, in [`seam_cut`]; the distances
//!   and what each must give are ours.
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
use solidcore_ops::{Body, BooleanOp, CheckLevel};

/// The radius of [`seam_cut`]'s circle.
const RADIUS: f64 = 4.716_990_566_008_734;

/// The sum of the two tolerances solidcore gives the bar's faces and edge (1e-5 each): the window
/// is the distances past it at which the seam's end lies within it of both faces beside the edge
/// (`d` / sqrt 2 at most 2e-5).
const SUM: f64 = 2e-5;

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

/// The cut `i` 1e-7 off for every `i` from 199 to 284 that leaves `part` over 4: each one valid
/// solid of the volume the wall's move allows, with the faces, edges and vertices of the cut 3e-5
/// off past [`SUM`] and of the cut 1.9e-5 off at or within it. Every distance that is not is
/// listed in the failure, with what it gave.
fn window_holds(part: u32) {
    let exact = seam_cut(0.0).unwrap().unwrap().volume(1e-8).unwrap();
    let outside = seam_cut(3e-5).unwrap().unwrap().counts().unwrap();
    let within = seam_cut(1.9e-5).unwrap().unwrap().counts().unwrap();
    let mut wrong = Vec::new();
    for i in (199..=284_u32).filter(|i| i % 4 == part) {
        let d = f64::from(i) * 1e-7;
        let (expected, at) = if d > SUM {
            (&outside, "3e-5")
        } else {
            (&within, "1.9e-5")
        };
        let _ = session::take_failure_detail();
        match seam_cut(d) {
            Ok(Some(r)) => {
                let valid = r.check(CheckLevel::All).unwrap().is_valid();
                let solids = r.solid_count().unwrap();
                let v = r.volume(1e-8).unwrap();
                let counts = r.counts().unwrap();
                let bound = TAU * RADIUS * 60.0 * d + 1e-7 * exact;
                if !valid || solids != 1 || (v - exact).abs() > bound || counts != *expected {
                    wrong.push(format!(
                        "d {d}: valid {valid} solids {solids} volume {v} against {exact}, \
                         faces, edges and vertices {counts:?} against {expected:?} {at} off"
                    ));
                }
            }
            other => wrong.push(format!(
                "d {d}: {other:?} ({:?})",
                session::take_failure_detail()
            )),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_seam_cut_is_one_valid_solid_across_the_window_0() {
    window_holds(0);
}

#[test]
fn the_seam_cut_is_one_valid_solid_across_the_window_1() {
    window_holds(1);
}

#[test]
fn the_seam_cut_is_one_valid_solid_across_the_window_2() {
    window_holds(2);
}

#[test]
fn the_seam_cut_is_one_valid_solid_across_the_window_3() {
    window_holds(3);
}
