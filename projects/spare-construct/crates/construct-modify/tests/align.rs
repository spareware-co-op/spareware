//! Align and offset (construct-modify's `align`): the move each asks for, worked by hand, and
//! every refusal by name.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code"
)]

use construct_modify::ModifyError;
use construct_modify::align::{TOLERANCE, aligned, end_onto, offset};

/// Grid steps to the millimetre.
const MM: i64 = 6400;

/// A point in millimetres, as steps.
fn at(x: i64, y: i64) -> [i64; 2] {
    [x * MM, y * MM]
}

/// A line up the plan at `x` and one along it at `x` move across by the difference, whichever
/// way either runs and wherever along it they lie.
#[test]
fn a_line_is_aligned_square_onto_its_reference() {
    let reference = [at(1000, 0), at(1000, 5000)];
    assert_eq!(
        aligned(reference, [at(200, 300), at(200, 900)]),
        Ok(at(800, 0))
    );
    assert_eq!(
        aligned(reference, [at(200, 900), at(200, 300)]),
        Ok(at(800, 0))
    );
    assert_eq!(
        aligned(
            [at(1000, 5000), at(1000, 0)],
            [at(1700, -4000), at(1700, -3000)]
        ),
        Ok(at(-700, 0))
    );
    // Along x: a move up or down.
    assert_eq!(
        aligned([at(0, 250), at(10, 250)], [at(-5000, -50), at(5000, -50)]),
        Ok(at(0, 300))
    );
}

/// A line at an angle: a 3:4:5 reference and a line parallel to it 5 mm off moves exactly by
/// (-4, 3) mm or its opposite; at 45 degrees a step off moves half a step each way, a half
/// rounded away from zero.
#[test]
fn a_line_at_an_angle_is_aligned_to_the_nearest_step() {
    let reference = [at(0, 0), at(3000, 4000)];
    let moved = [at(4, -3), at(3004, 3997)];
    assert_eq!(aligned(reference, moved), Ok(at(-4, 3)));
    let other = [at(-4, 3), at(2996, 4003)];
    assert_eq!(aligned(reference, other), Ok(at(4, -3)));
    // A line one step off a 45 degree line: its middle is (1/2, -1/2) of a step off, so the move
    // is (-1/2, 1/2) of a step, each rounded away from zero.
    let diagonal = [[0, 0], [MM, MM]];
    assert_eq!(aligned(diagonal, [[1, 0], [MM + 1, MM]]), Ok([-1, 1]));
}

/// Parallel within the tolerance over the line's length: one end off by the tolerance is taken,
/// by one step more is refused.
#[test]
fn a_line_not_parallel_to_its_reference_is_refused() {
    let reference = [at(0, 0), at(0, 1000)];
    let skewed = |by: i64| [at(500, 0), [500 * MM + by, 1000 * MM]];
    assert!(aligned(reference, skewed(TOLERANCE)).is_ok());
    assert!(aligned(reference, skewed(-TOLERANCE)).is_ok());
    assert_eq!(
        aligned(reference, skewed(TOLERANCE + 1)),
        Err(ModifyError::NotParallel)
    );
    assert_eq!(
        aligned(reference, [at(500, 0), at(1500, 1000)]),
        Err(ModifyError::NotParallel)
    );
}

/// What cannot be aligned is refused by name.
#[test]
fn an_align_that_moves_nothing_or_has_no_line_is_refused() {
    let reference = [at(0, 0), at(0, 1000)];
    assert_eq!(
        aligned(reference, [at(0, 2000), at(0, 3000)]),
        Err(ModifyError::AlreadyThere)
    );
    assert_eq!(
        aligned([at(5, 5), at(5, 5)], [at(0, 0), at(0, 1)]),
        Err(ModifyError::NoDirection)
    );
    assert_eq!(
        aligned(reference, [at(5, 5), at(5, 5)]),
        Err(ModifyError::NoDirection)
    );
    // A move no coordinate holds.
    let far = [[i64::MIN, 0], [i64::MIN, 1]];
    assert_eq!(
        aligned(far, [[i64::MAX, 0], [i64::MAX, 1]]),
        Err(ModifyError::TooLarge)
    );
}

/// An offset along the axes is the distance square to the line, to the side of the point.
#[test]
fn an_offset_is_square_to_its_line_toward_the_point() {
    let along_x = [at(0, 0), at(5000, 0)];
    assert_eq!(offset(along_x, 1000 * MM, at(2000, 10)), Ok(at(0, 1000)));
    assert_eq!(offset(along_x, 1000 * MM, at(-2000, -10)), Ok(at(0, -1000)));
    let up = [at(0, 5000), at(0, 0)];
    assert_eq!(offset(up, 250 * MM, at(-1, 0)), Ok(at(-250, 0)));
    assert_eq!(offset(up, 250 * MM, at(1, 7000)), Ok(at(250, 0)));
}

/// At an angle: a 3:4:5 line offset by 5 mm moves exactly by (-4, 3) or (4, -3) mm; at 45
/// degrees 1000 steps is 707.1 steps each way, the nearest whole step 707.
#[test]
fn an_offset_at_an_angle_is_the_nearest_step_on_each_axis() {
    let line = [at(0, 0), at(3000, 4000)];
    assert_eq!(offset(line, 5 * MM, at(0, 100)), Ok(at(-4, 3)));
    assert_eq!(offset(line, 5 * MM, at(100, 0)), Ok(at(4, -3)));
    let diagonal = [[0, 0], [MM, MM]];
    assert_eq!(offset(diagonal, 1000, [0, 5]), Ok([-707, 707]));
    assert_eq!(offset(diagonal, 1000, [5, 0]), Ok([707, -707]));
    // 3 steps at 45 degrees is 2.12 each way: 2.
    assert_eq!(offset(diagonal, 3, [0, 5]), Ok([-2, 2]));
}

/// A wall's end aligned on its own goes along the wall's line onto the reference (piece A212).
#[test]
fn a_walls_end_goes_along_its_line_onto_the_reference() {
    // An 8 m wall along x: its end onto a line across it at 9.5 m grows it to 9.5 m; its start onto
    // one at -1 m moves only the start.
    let wall = [at(0, 0), at(8000, 0)];
    let across = |x: i64| [at(x, -500), at(x, 500)];
    assert_eq!(end_onto(across(9500), wall, 1), Ok(at(9500, 0)));
    assert_eq!(end_onto(across(-1000), wall, 0), Ok(at(-1000, 0)));
    // Back short of where it was: the wall shrinks.
    assert_eq!(end_onto(across(5000), wall, 1), Ok(at(5000, 0)));
    // A 3:4:5 wall's end onto the line square to it through twice its end: exactly there.
    let slanted = [at(0, 0), at(3000, 4000)];
    let square_to = [at(6000, 8000), at(6000 - 4000, 8000 + 3000)];
    assert_eq!(end_onto(square_to, slanted, 1), Ok(at(6000, 8000)));
}

/// A wall's end face must be parallel to the reference, and off it; the end is 0 or 1.
#[test]
fn a_walls_end_not_square_to_the_reference_is_refused() {
    let wall = [at(0, 0), at(8000, 0)];
    assert_eq!(
        end_onto([at(9000, 0), at(10000, 1000)], wall, 1),
        Err(ModifyError::NotParallel)
    );
    assert_eq!(
        end_onto([at(8000, -500), at(8000, 500)], wall, 1),
        Err(ModifyError::AlreadyThere)
    );
    assert_eq!(
        end_onto([at(9000, -500), at(9000, 500)], wall, 2),
        Err(ModifyError::NoDirection)
    );
    assert_eq!(
        end_onto([at(9000, -500), at(9000, 500)], [at(1, 1), at(1, 1)], 1),
        Err(ModifyError::NoDirection)
    );
}

/// What cannot be offset is refused by name.
#[test]
fn an_offset_by_nothing_or_toward_its_own_line_is_refused() {
    let line = [at(0, 0), at(5000, 0)];
    assert_eq!(offset(line, 0, at(0, 1)), Err(ModifyError::NoDistance));
    assert_eq!(offset(line, -MM, at(0, 1)), Err(ModifyError::NoDistance));
    assert_eq!(offset(line, MM, at(9000, 0)), Err(ModifyError::OnTheLine));
    assert_eq!(
        offset([at(1, 1), at(1, 1)], MM, at(0, 1)),
        Err(ModifyError::NoDirection)
    );
}

/// Each refusal reads as a sentence.
#[test]
fn the_refusals_are_in_words() {
    assert_eq!(
        ModifyError::NotParallel.to_string(),
        "The line to align is not parallel to the reference: align lines that run the same way."
    );
    assert_eq!(
        ModifyError::AlreadyThere.to_string(),
        "That line is on the reference already: nothing moves."
    );
    assert_eq!(
        ModifyError::NoDistance.to_string(),
        "An offset is a distance above zero."
    );
    assert_eq!(
        ModifyError::OnTheLine.to_string(),
        "The side to offset to is a point off the line, on that side."
    );
}
