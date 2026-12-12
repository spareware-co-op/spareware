//! A placed family's void on a floor (piece A146) is fitted as a floor opening is: inside its
//! floor it cuts, and outside it, across its edge or meeting an opening it is refused, named as
//! the family it is, in the order of the keys as every cutter is.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_openings::{Cutter, Named, OpeningError, fit_in_floor};

const MM: i64 = 6400;

/// The rectangle from `(x0, y0)` to `(x1, y1)` millimetres, counter-clockwise, in steps.
fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<[i64; 2]> {
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
        .iter()
        .map(|[x, y]| [x * MM, y * MM])
        .collect()
}

/// A square of `side` millimetres from `(x, y)`.
fn square(x: i64, y: i64, side: i64) -> Vec<[i64; 2]> {
    rect(x, y, x + side, y + side)
}

fn void(key: &str, corners: Vec<[i64; 2]>) -> Cutter {
    Cutter {
        element: Named::family(key),
        corners,
    }
}

/// A floor of 10 m by 6 m: a family's 100 mm void inside it cuts it; one wholly outside it is
/// refused as an opening outside its floor is, and so is one across its edge or meeting an
/// opening, each naming `family F-1`.
#[test]
fn a_familys_void_fits_in_its_floor_as_an_opening_does() {
    let outer = rect(0, 0, 10_000, 6000);
    let fit = |cutters: &[Cutter]| fit_in_floor("floor S-1", &outer, &[], cutters);
    assert_eq!(fit(&[void("F-1", square(1000, 1000, 100))]).unwrap(), [0]);
    let outside = fit(&[void("F-1", square(12_000, 1000, 100))]).unwrap_err();
    assert_eq!(
        outside,
        OpeningError::OutsideHost {
            element: Named::family("F-1"),
            host: "floor S-1".to_owned(),
        }
    );
    assert_eq!(
        outside.to_string(),
        "family F-1 lies outside floor S-1: an opening is cut wholly inside the floor it is in"
    );
    let across = fit(&[void("F-1", square(9950, 1000, 100))]).unwrap_err();
    assert_eq!(across.code(), "OpeningAcrossEdge");
    let opening = Cutter {
        element: Named::opening("O-1"),
        corners: square(2000, 2000, 1000),
    };
    let meeting = fit(&[opening, void("F-1", square(2950, 2950, 100))]).unwrap_err();
    assert_eq!(
        meeting.to_string(),
        "family F-1 and opening O-1 overlap or touch; move one clear of the other"
    );
}
