//! The seam cut of solidcore-ops' `tests/boolean.rs`
//! (`a_cut_whose_seam_edge_ends_within_tolerance_across_the_seam_is_valid`), swept over the
//! distance `d` of the circle's centre from the bar's edge, for decision 32.111 of
//! spareware-co-op/spareware: d from 1.9e-5 to 3.1e-5 in steps of 1e-7, for the circle swept
//! against its normal (the sweep turns its frame a half-turn) and for the same circle with its
//! normal reversed and swept along it (no turn). One line per distance and sweep: the result's
//! check, solid count and volume, or the call's error with the kernel's own words for it
//! (`session::take_failure_detail`: a boolean defect's stage and reason) and its failure code. Run by
//! `seam_sweep.sh`, which adds this file to a checkout of the fork or of the original, and by
//! `seam_sweep_geom.sh`, which adds it to geom-solidcore's tests and runs it natively and under
//! wasmtime.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::f64::consts::{FRAC_1_SQRT_2, TAU};
use solidcore_ops::boolean::boolean;
use solidcore_ops::session;
use solidcore_ops::sweep::{extrude, Curve, DraftCorner};
use solidcore_ops::{Body, BooleanOp, CheckLevel};

fn cut(d: f64, reversed: bool) -> (Result<Option<Body>, solidcore_ops::Error>, Option<String>) {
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
        .map(|i| Curve::Line { start: p[i], end: p[(i + 1) % 6] })
        .collect();
    let s = FRAC_1_SQRT_2;
    let bar = extrude(&profile, [1.0, 0.0, 0.0], 100.0, 0.0, DraftCorner::Curvature, true).unwrap();
    let circle = [Curve::Arc {
        center: [20.4216146277246, yc + d * s, z2 - d * s],
        axis: if reversed { [0.0, -s, -s] } else { [0.0, s, s] },
        reference: [1.0, 0.0, 0.0],
        radius: 4.716_990_566_008_734,
        start: 0.0,
        end: TAU,
    }];
    let tool = extrude(&circle, [0.0, -s, -s], 60.0, 0.0, DraftCorner::Curvature, true).unwrap();
    let _ = session::take_failure_detail();
    let _ = session::take_failure_code();
    let r = boolean(bar, tool, BooleanOp::Subtract);
    let why = r.is_err().then(|| {
        let code = session::take_failure_code();
        format!(
            "{} [code {:?}]",
            session::take_failure_detail().unwrap_or_else(|| "no kernel error".into()),
            code.map(|c| (c.kind, c.operation, c.class))
        )
    });
    (r, why)
}

#[test]
fn seam_sweep() {
    session::set_thread_fixes(solidcore::kernel::UpstreamFixes::NAMES.iter().copied()).unwrap();
    for n in 190..=310 {
        let d: f64 = format!("{n}e-7").parse().unwrap();
        for reversed in [false, true] {
            let sweep = if reversed { "reversed" } else { "against" };
            let line = match cut(d, reversed) {
                (Ok(Some(b)), _) => {
                    let report = b.check(CheckLevel::All).unwrap();
                    format!(
                        "valid {} solids {} volume {:e}",
                        report.is_valid(),
                        b.solid_count().unwrap(),
                        b.volume(1e-8).unwrap()
                    )
                }
                (Ok(None), _) => "empty".to_string(),
                (Err(e), why) => format!("refused {e:?}: {}", why.unwrap_or_default()),
            };
            println!("SWEEP d {d:e} {sweep} {line}");
        }
    }
}
