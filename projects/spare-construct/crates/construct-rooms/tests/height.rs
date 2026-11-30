//! Rooms across levels (job 6.3c): the height a level's rooms are found at, and which spans stand
//! there: a wall rising from below through it, not an upstand below it nor a bulkhead above it.

#![allow(
    clippy::unwrap_used,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_levels::Level;
use construct_params::Length;
use construct_rooms::{COMPUTATION_HEIGHT, Span, computation_height_of, plane_of};
use kit_core::Id;

fn mm(mm: i32) -> Length {
    Length::from_mm(mm)
}

fn level(elevation: i32, height: Option<i32>) -> Level {
    Level::new(Id::parse("L-1").unwrap(), "First", mm(elevation), true)
        .unwrap()
        .with_computation_height(height.map(mm))
        .unwrap()
}

/// A level a person has not set is found 1200 mm up; one set is found at its own height, the
/// level itself included.
#[test]
fn a_level_is_found_at_its_own_height_or_1200_mm_up() {
    assert_eq!(COMPUTATION_HEIGHT, mm(1200));
    assert_eq!(computation_height_of(&level(3000, None)), mm(1200));
    assert_eq!(plane_of(&level(3000, None)), Some(mm(4200)));
    assert_eq!(plane_of(&level(3000, Some(0))), Some(mm(3000)));
    assert_eq!(plane_of(&level(-1800, Some(300))), Some(mm(-1500)));
}

/// What stands at a level's height: a wall rising from the level below through it does; a 600 mm
/// upstand on the level and a bulkhead hanging 2400 mm up do not; base included, top not.
#[test]
fn a_span_stands_at_a_height_from_its_base_up_to_but_not_at_its_top() {
    let plane = plane_of(&level(3000, None)).unwrap();
    let from_below = Span::up(mm(0), mm(6000)).unwrap();
    let upstand = Span::up(mm(3000), mm(600)).unwrap();
    let bulkhead = Span::up(mm(5400), mm(600)).unwrap();
    let on_the_level = Span::up(mm(3000), mm(2700)).unwrap();
    let ends_at_the_level = Span::up(mm(0), mm(3000)).unwrap();
    assert!(from_below.stands_at(plane));
    assert!(!upstand.stands_at(plane));
    assert!(!bulkhead.stands_at(plane));
    assert!(on_the_level.stands_at(plane));
    assert!(!ends_at_the_level.stands_at(plane));
    // At the level itself (height 0): what is based there stands, what ends there does not.
    let at = plane_of(&level(3000, Some(0))).unwrap();
    assert!(upstand.stands_at(at));
    assert!(!ends_at_the_level.stands_at(at));
    assert_eq!((upstand.base(), upstand.top()), (mm(3000), mm(3600)));
    assert_eq!(Span::up(mm(0), mm(0)), None);
    assert_eq!(Span::up(mm(0), mm(-1)), None);
}
