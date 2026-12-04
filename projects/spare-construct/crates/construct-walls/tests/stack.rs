//! Stacked wall types (job 14.5, piece A127): the checks a stack makes, where each part stands
//! in a wall of a given height, where its faces lie from the wall's line, its one stored spelling,
//! and a stacked type as an element type.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "test code; the rules are for the crate's own code"
)]

mod common;

use bolero::check;
use common::{finish, id, mm, mms, structure, three, wall_parameters};
use construct_categories::{CategoryTable, FLOORS, WALLS};
use construct_params::Length;
use construct_types::ElementType;
use construct_walls::{
    Assembly, Band, FLIPPED, LOCATION_LINE, LocationLine, MOST_FIXED, MOST_PARTS, MOST_TOTAL,
    PartHeight, STACK_OWNER, STACK_VERSION, Stack, StackPart, WallError, assembly_of,
    is_stacked_type, new_stacked_type, new_wall_type, stack_of, with_stack,
};

/// A part of `ty` this tall (`None`: the rest), `offset` mm across.
fn part(ty: &str, height: Option<i64>, offset: i64) -> StackPart {
    StackPart {
        wall_type: id(ty),
        height: height.map_or(PartHeight::Rest, |h| PartHeight::Fixed(mm(h))),
        offset: mm(offset),
    }
}

/// A brick base 900 high, a framed wall taking the rest, a band 300 high on top.
fn three_parts() -> Stack {
    Stack::new(
        vec![
            part("brick", Some(900), 0),
            part("framed", None, 0),
            part("band", Some(300), 0),
        ],
        LocationLine::ExteriorFinishFace,
    )
    .unwrap()
}

fn band(base: i64, height: i64) -> Band {
    Band {
        base: mm(base),
        height: mm(height),
    }
}

#[test]
fn a_stack_reads_back_what_it_was_made_of() {
    let stack = three_parts();
    assert_eq!(stack.parts().len(), 3);
    assert_eq!(stack.parts()[1].wall_type, id("framed"));
    assert_eq!(stack.parts()[1].height, PartHeight::Rest);
    assert_eq!(stack.parts()[2].height, PartHeight::Fixed(mm(300)));
    assert_eq!(stack.align(), LocationLine::ExteriorFinishFace);
    assert_eq!(stack.rest(), 1);
    assert_eq!(stack.fixed(), mm(1200));
}

#[test]
fn a_stack_has_two_to_sixteen_parts() {
    let line = LocationLine::WallCentre;
    assert_eq!(
        Stack::new(Vec::new(), line),
        Err(WallError::TooFewParts { parts: 0 })
    );
    assert_eq!(
        Stack::new(vec![part("a", None, 0)], line),
        Err(WallError::TooFewParts { parts: 1 })
    );
    let mut parts = vec![part("a", None, 0)];
    parts.extend((1..MOST_PARTS).map(|_| part("b", Some(100), 0)));
    assert_eq!(parts.len(), 16);
    let most = Stack::new(parts.clone(), line).unwrap();
    assert_eq!(most.fixed(), mm(1500));
    parts.push(part("b", Some(100), 0));
    assert_eq!(
        Stack::new(parts, line),
        Err(WallError::TooManyParts { parts: 17 })
    );
}

#[test]
fn exactly_one_part_takes_the_rest() {
    let line = LocationLine::WallCentre;
    assert_eq!(
        Stack::new(vec![part("a", Some(100), 0), part("b", Some(200), 0)], line),
        Err(WallError::NoRestPart)
    );
    assert_eq!(
        Stack::new(
            vec![
                part("a", Some(100), 0),
                part("b", None, 0),
                part("c", Some(100), 0),
                part("d", None, 0)
            ],
            line
        ),
        Err(WallError::TwoRestParts {
            first: 1,
            second: 3
        })
    );
    // The rest part may stand anywhere, first or last.
    assert_eq!(
        Stack::new(vec![part("a", None, 0), part("b", Some(1), 0)], line)
            .unwrap()
            .rest(),
        0
    );
}

#[test]
fn a_fixed_part_is_above_zero_and_all_of_them_at_most_a_kilometre() {
    let line = LocationLine::WallCentre;
    for height in [0, -1] {
        assert_eq!(
            Stack::new(vec![part("a", None, 0), part("b", Some(height), 0)], line),
            Err(WallError::PartNotAboveZero { part: 1 })
        );
    }
    let one_step = StackPart {
        wall_type: id("b"),
        height: PartHeight::Fixed(Length::from_steps(1)),
        offset: mm(0),
    };
    assert_eq!(
        Stack::new(vec![part("a", None, 0), one_step], line)
            .unwrap()
            .fixed(),
        Length::from_steps(1)
    );
    let at_most = Stack::new(
        vec![
            part("a", Some(400_000), 0),
            part("b", None, 0),
            part("c", Some(600_000), 0),
        ],
        line,
    )
    .unwrap();
    assert_eq!(at_most.fixed(), MOST_FIXED);
    let over = StackPart {
        wall_type: id("c"),
        height: PartHeight::Fixed(Length::from_steps(mm(600_000).steps() + 1)),
        offset: mm(0),
    };
    assert_eq!(
        Stack::new(
            vec![part("a", Some(400_000), 0), part("b", None, 0), over],
            line
        ),
        Err(WallError::StackTooTall { part: 2 })
    );
    // Lengths that no sum holds are refused the same way, never wrapped round.
    let huge = |ty: &str| StackPart {
        wall_type: id(ty),
        height: PartHeight::Fixed(Length::from_steps(i64::MAX)),
        offset: mm(0),
    };
    assert_eq!(
        Stack::new(vec![part("a", None, 0), huge("b")], line),
        Err(WallError::StackTooTall { part: 1 })
    );
}

#[test]
fn a_part_stands_at_most_ten_metres_from_the_line() {
    let line = LocationLine::WallCentre;
    for offset in [10_000, -10_000] {
        let stack = Stack::new(vec![part("a", None, 0), part("b", Some(1), offset)], line);
        assert_eq!(stack.unwrap().parts()[1].offset, mm(offset));
    }
    for steps in [MOST_TOTAL.steps() + 1, -MOST_TOTAL.steps() - 1] {
        let far = StackPart {
            wall_type: id("b"),
            height: PartHeight::Rest,
            offset: Length::from_steps(steps),
        };
        assert_eq!(
            Stack::new(vec![part("a", Some(1), 0), far], line),
            Err(WallError::PartOffsetTooFar { part: 1 })
        );
    }
}

#[test]
fn the_rest_part_takes_what_the_fixed_parts_leave() {
    let stack = three_parts();
    assert_eq!(
        stack.bands(mm(3000)).unwrap(),
        vec![band(0, 900), band(900, 1800), band(2700, 300)]
    );
    // One step more than the fixed parts leaves the rest part one step.
    let just = Length::from_steps(mm(1200).steps() + 1);
    assert_eq!(
        stack.bands(just).unwrap()[1],
        Band {
            base: mm(900),
            height: Length::from_steps(1)
        }
    );
    // A wall no taller than its fixed parts is refused, never squeezed.
    for height in [1200, 1000, 0, -5] {
        assert_eq!(
            stack.bands(mm(height)),
            Err(WallError::StackTooLow {
                height: mm(height),
                fixed: mm(1200)
            })
        );
    }
    // The bands add up to the wall's height exactly, each on the one below.
    let bands = stack.bands(Length::from_steps(19_200_017)).unwrap();
    let mut base = Length::from_steps(0);
    for b in &bands {
        assert_eq!(b.base, base);
        base = base.checked_add(b.height).unwrap();
    }
    assert_eq!(base, Length::from_steps(19_200_017));
}

#[test]
fn a_part_lays_its_alignment_line_on_the_wall_line_then_moves_by_its_offset() {
    // Layers 10, 20 and 30 thick: faces at depths 0, 10, 30 and 60 from the exterior.
    let assembly = three();
    let stack = Stack::new(
        vec![part("a", Some(900), 0), part("b", None, 25)],
        LocationLine::ExteriorFinishFace,
    )
    .unwrap();
    let first = stack.part_offsets(0, &assembly, false).unwrap();
    assert_eq!(first.faces(), mms(&[0, -10, -30, -60]).as_slice());
    let second = stack.part_offsets(1, &assembly, false).unwrap();
    assert_eq!(second.faces(), mms(&[25, 15, -5, -35]).as_slice());
    assert_eq!(second.line(LocationLine::ExteriorFinishFace), Some(mm(25)));
    assert_eq!(second.line(LocationLine::WallCentre), Some(mm(-5)));
    assert_eq!(second.line(LocationLine::InteriorCoreFace), Some(mm(-5)));
    // Flipped, the exterior is on the other side: every offset, the part's own too, negated.
    let flipped = stack.part_offsets(1, &assembly, true).unwrap();
    assert_eq!(flipped.faces(), mms(&[-25, -15, 5, 35]).as_slice());
    assert_eq!(flipped.line(LocationLine::WallCentre), Some(mm(5)));
    assert_eq!(
        stack.part_offsets(2, &assembly, false),
        Err(WallError::NoSuchPart { part: 2, parts: 2 })
    );
    // Aligned on the centreline: each part centred on the line, then moved.
    let centred = Stack::new(
        vec![part("a", Some(900), 0), part("b", None, -15)],
        LocationLine::WallCentre,
    )
    .unwrap();
    assert_eq!(
        centred.part_offsets(1, &assembly, false).unwrap().faces(),
        mms(&[15, 5, -15, -45]).as_slice()
    );
    // A centreline the unit cannot halve for this assembly is refused, naming the line.
    let odd = Assembly::new(
        vec![
            finish(10),
            construct_walls::Layer::new(
                construct_walls::Function::Structure,
                Length::from_steps(1),
                construct_materials::MaterialId::parse("structure").unwrap(),
                false,
            ),
        ],
        1,
        2,
    )
    .unwrap();
    assert_eq!(
        centred.part_offsets(0, &odd, false),
        Err(WallError::HalfNotExact {
            line: LocationLine::WallCentre
        })
    );
    // The thickest part at the farthest offset still reads.
    let far = Stack::new(
        vec![part("a", Some(1), 10_000), part("b", None, -10_000)],
        LocationLine::InteriorFinishFace,
    )
    .unwrap();
    let thick = Assembly::new(vec![structure(10_000)], 0, 1).unwrap();
    assert_eq!(
        far.part_offsets(0, &thick, false).unwrap().faces(),
        mms(&[20_000, 10_000]).as_slice()
    );
    assert_eq!(
        far.part_offsets(1, &thick, true).unwrap().faces(),
        mms(&[0, 10_000]).as_slice()
    );
}

#[test]
fn a_stack_is_written_in_one_spelling() {
    let stack = three_parts();
    let text = stack.to_text().unwrap();
    assert_eq!(
        text,
        "{\"version\":1,\"align\":\"exterior-finish-face\",\"parts\":[\
         {\"type\":\"brick\",\"height\":\"length:q0:5760000\",\"offset\":\"length:q0:0\"},\
         {\"type\":\"framed\",\"height\":\"rest\",\"offset\":\"length:q0:0\"},\
         {\"type\":\"band\",\"height\":\"length:q0:1920000\",\"offset\":\"length:q0:0\"}]}"
    );
    assert_eq!(STACK_VERSION, 1);
    assert_eq!(Stack::from_text(&text).unwrap(), stack);
    let offset = Stack::new(
        vec![part("a", None, -25), part("b", Some(1), 0)],
        LocationLine::CoreCentre,
    )
    .unwrap();
    assert_eq!(
        Stack::from_text(&offset.to_text().unwrap()).unwrap(),
        offset
    );
}

#[test]
fn a_text_writing_would_not_give_is_refused() {
    let good = three_parts().to_text().unwrap();
    let malformed = |text: &str| matches!(Stack::from_text(text), Err(WallError::Malformed(_)));
    assert!(malformed(&good.replace("\"version\":1", "\"version\":2")));
    assert!(malformed(&good.replace("exterior-finish-face", "middle")));
    assert!(malformed(&good.replace("\"brick\"", "\"\"")));
    assert!(malformed(&good.replace("\"rest\"", "\"most\"")));
    assert!(malformed(&good.replace("length:q0:5760000", "900")));
    assert!(malformed(&good.replacen("length:q0:0", "0", 1)));
    assert!(malformed(&good.replace(",\"parts\"", ", \"parts\"")));
    assert!(malformed(
        &good.replace("{\"version\":1,", "{\"version\":1,\"x\":1,")
    ));
    assert!(malformed(&good.replace("\"version\":1,", "")));
    // The same fields in another order.
    assert!(malformed(&good.replace(
        "{\"version\":1,\"align\":\"exterior-finish-face\",",
        "{\"align\":\"exterior-finish-face\",\"version\":1,"
    )));
    // A spelling a reader takes but this crate does not write: a length with a plus sign.
    assert!(malformed(
        &good.replace("length:q0:5760000", "length:q0:+5760000")
    ));
    assert!(malformed("not json"));
    // Well spelt, but not a stack: refused by its own check.
    assert_eq!(
        Stack::from_text(
            "{\"version\":1,\"align\":\"wall-centre\",\"parts\":[\
             {\"type\":\"a\",\"height\":\"rest\",\"offset\":\"length:q0:0\"}]}"
        ),
        Err(WallError::TooFewParts { parts: 1 })
    );
}

#[test]
fn a_stacked_type_is_a_wall_type_with_a_stack_block() {
    let params = wall_parameters();
    let categories = CategoryTable::new();
    let stack = three_parts();
    let ty = new_stacked_type(
        id("stack-1"),
        "Base and frame",
        &stack,
        &params,
        &categories,
    )
    .unwrap();
    assert_eq!(ty.category(), WALLS);
    assert_eq!(ty.name(), "Base and frame");
    assert!(is_stacked_type(&ty));
    let block = ty.system().unwrap();
    assert_eq!(block.owner(), STACK_OWNER);
    assert_eq!(block.data(), stack.to_text().unwrap());
    assert_eq!(stack_of(&ty).unwrap(), stack);
    // Its walls hold the wall parameters, as every wall does.
    let held: Vec<String> = ty.params().map(ToString::to_string).collect();
    assert_eq!(held, vec![FLIPPED.to_owned(), LOCATION_LINE.to_owned()]);
    // It has no layers of its own: read as a wall type of layers it is refused.
    assert!(matches!(assembly_of(&ty), Err(WallError::Malformed(_))));
    // A wall type of layers is no stack.
    let layered = new_wall_type(id("w"), "Framed", &three(), &params, &categories).unwrap();
    assert!(!is_stacked_type(&layered));
    // Refused for its block's owner, never read as a stack's text.
    assert_eq!(
        stack_of(&layered),
        Err(WallError::Malformed(
            "a stacked wall type carries a \"stack\" system block".to_owned()
        ))
    );
    // A stack kept on a changed type.
    let other = Stack::new(
        vec![part("x", None, 0), part("y", Some(50), 0)],
        LocationLine::WallCentre,
    )
    .unwrap();
    let changed = with_stack(ty, &other).unwrap();
    assert_eq!(stack_of(&changed).unwrap(), other);
}

#[test]
fn only_a_type_of_the_walls_category_holds_a_stack() {
    let categories = CategoryTable::new();
    let floor = ElementType::new(id("f"), "Floor", FLOORS, &categories).unwrap();
    assert!(!is_stacked_type(&floor));
    assert_eq!(
        with_stack(floor.clone(), &three_parts()),
        Err(WallError::NotAWallType { category: FLOORS })
    );
    assert_eq!(
        stack_of(&floor),
        Err(WallError::NotAWallType { category: FLOORS })
    );
    // A floor type that carries a stack block is still no stacked wall type.
    let block =
        construct_types::SystemData::new(STACK_OWNER, &three_parts().to_text().unwrap()).unwrap();
    assert!(!is_stacked_type(&floor.with_system(block)));
}

#[test]
fn every_stack_refusal_says_what_is_wrong() {
    let said = |e: WallError| e.to_string();
    assert_eq!(
        said(WallError::TooFewParts { parts: 1 }),
        "a stacked wall type needs at least two parts, and it has 1"
    );
    assert_eq!(
        said(WallError::TooManyParts { parts: 17 }),
        "a stacked wall type holds at most 16 parts, and it has 17"
    );
    assert_eq!(
        said(WallError::NoRestPart),
        "no part takes the rest of the wall's height: one part must"
    );
    assert_eq!(
        said(WallError::TwoRestParts {
            first: 0,
            second: 2
        }),
        "parts 0 and 2 both take the rest of the wall's height: one part may"
    );
    assert_eq!(
        said(WallError::PartNotAboveZero { part: 1 }),
        "part 1's height is not above 0"
    );
    assert_eq!(
        said(WallError::StackTooTall { part: 3 }),
        "the fixed parts up to part 3 add up to more than 1000000 mm"
    );
    assert_eq!(
        said(WallError::PartOffsetTooFar { part: 0 }),
        "part 0 stands more than 10000 mm from the wall's line"
    );
    assert_eq!(
        said(WallError::NoSuchPart { part: 4, parts: 2 }),
        "there is no part 4: the stack has 2 parts"
    );
    assert_eq!(
        said(WallError::StackTooLow {
            height: mm(1000),
            fixed: mm(1200)
        }),
        "the wall is 1000 mm tall and its fixed parts add up to 1200 mm: it must be taller, so \
         that the part that takes the rest has a height"
    );
    assert_eq!(
        said(WallError::StackedPart { part: 1 }),
        "part 1 is not a wall type of layers: a stack is made of wall types, never of another \
         stack"
    );
}

/// Any text at all is refused or read as a stack that writes back to exactly that text.
#[test]
fn stack_text_never_panics() {
    check!().for_each(|bytes: &[u8]| {
        let Ok(text) = std::str::from_utf8(bytes) else {
            return;
        };
        if let Ok(stack) = Stack::from_text(text) {
            assert_eq!(stack.to_text().unwrap(), text);
        }
    });
}
