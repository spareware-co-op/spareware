//! Fill patterns in a printed picture: a material's cut fill from the project's table (a hatch, dots,
//! the solid fill), the solid fill cropped, the refusals of a fill that is not there or of the wrong
//! kind, and the swatch of every standard pattern.

// The crate denies native arithmetic, lossy casts and unchecked indexing outside tests
// (Cargo.toml); a test's helpers may use them, and a broken helper must stop the test loudly.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests; the rules are for the crate's own code"
)]

use construct_categories::{CategoryTable, WALLS};
use construct_drawing::DrawingError;
use construct_drawing::crop::clip;
use construct_drawing::drawing::{
    Drawing, Entity, Line, LineKind, Region, Shape, Source, ViewPoint,
};
use construct_drawing::hatch::FillPatterns;
use construct_drawing::pens::Styles;
use construct_drawing::picture::{Picture, picture};
use construct_drawing::svg::{PER_MM, Svg};
use construct_drawing::swatch::swatch;
use construct_drawing::view::View;
use construct_materials::{MaterialId, Materials, RefName};
use construct_params::Length;
use construct_styles::{
    Colour, FillBody, FillLength, LineFamily, LineStyles, ObjectStyles, PaperLength, Scale,
};
use kit_core::Id;

fn p(x: i128, y: i128) -> ViewPoint {
    ViewPoint::grid(x * PER_MM, y * PER_MM)
}

fn rect(x0: i128, y0: i128, x1: i128, y1: i128) -> Vec<ViewPoint> {
    vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
}

/// One wall of the default concrete, 4000 by 200 mm, printed at 1:100, whose material's cut fill is
/// `fill`. The picture, or the drawing's refusal.
fn wall_with(fill: &str) -> Result<Picture, DrawingError> {
    wall_in(&FillPatterns::default_metric(), fill, 100)
}

/// As [`wall_with`], with the project's fill patterns `fills` and the picture printed at 1:`scale`.
fn wall_in(fills: &FillPatterns, fill: &str, scale: u32) -> Result<Picture, DrawingError> {
    let id = Id::parse("wall-a").unwrap();
    let ring = rect(0, 0, 4000, 200);
    let lines = (0..4)
        .map(|e| Line {
            kind: LineKind::Cut,
            source: Source {
                element: id.clone(),
                entity: Entity::Face,
                name: format!("wall-a-{e}"),
                role: format!("e{e}"),
            },
            category: WALLS,
            shape: Shape::Segment {
                start: ring[e],
                end: ring[(e + 1) % 4],
            },
        })
        .collect();
    let material = MaterialId::parse("concrete-regular").unwrap();
    let region = Region {
        element: id,
        category: WALLS,
        material: Some(material.clone()),
        loops: vec![ring],
    };
    let drawing = Drawing::new(View::plan(Length::from_mm(1200)), lines, vec![region]).unwrap();
    let defaults = Materials::default_metric();
    let mut graphics = defaults.get(&material).unwrap().drawing.clone();
    graphics.cut.fill = Some(RefName::new(fill).unwrap());
    let materials = defaults.with_drawing(&material, graphics).unwrap();
    let (categories, lines, objects) = (
        CategoryTable::new(),
        LineStyles::default_metric(),
        ObjectStyles::default_metric(),
    );
    let styles = Styles {
        looks: None,
        categories: &categories,
        lines: &lines,
        objects: &objects,
        materials: &materials,
        fills,
    };
    picture(&drawing, styles, Scale::new(scale).unwrap())
}

#[test]
fn a_solid_cut_fill_is_the_whole_region_in_its_colour() {
    let pic = wall_with("solid").unwrap();
    assert_eq!(pic.hatches, vec![]);
    assert_eq!(pic.solids.len(), 1);
    let solid = &pic.solids[0];
    assert_eq!(solid.material.as_str(), "concrete-regular");
    assert_eq!(solid.colour, Colour(90, 90, 90));
    assert_eq!(solid.opacity, 100);
    assert_eq!(solid.crops, Vec::<Vec<ViewPoint>>::new());
    assert_eq!(solid.loops.len(), 1);
    assert_eq!(solid.loops[0].len(), 4);
    let svg = Svg.document(&pic).unwrap();
    // Written before the strokes, once, filled in the colour, no stroke, no clip.
    let at = svg
        .find("fill=\"#5a5a5a\" fill-rule=\"evenodd\" stroke=\"none\"")
        .unwrap();
    assert!(at < svg.find("<line").unwrap());
    assert!(svg.contains("data-material=\"concrete-regular\""));
    assert!(!svg.contains("clipPath"));
}

#[test]
fn a_cropped_solid_fill_is_drawn_inside_its_crop() {
    let pic = wall_with("solid").unwrap();
    let outline = rect(1000, -100, 3000, 300);
    let cropped = clip(&pic, &outline).unwrap();
    assert_eq!(cropped.solids.len(), 1);
    assert_eq!(cropped.solids[0].crops, vec![outline.clone()]);
    assert_eq!(cropped.solids[0].loops, pic.solids[0].loops);
    let svg = Svg.document(&cropped).unwrap();
    assert!(svg.contains("<clipPath id=\"solid-crop-0\"><path d=\"M 1000"));
    assert!(svg.contains("clip-path=\"url(#solid-crop-0)\""));
}

#[test]
fn dots_are_written_as_round_marks_after_the_pattern_s_dashes() {
    let pic = wall_with("hardcore").unwrap();
    let lines: Vec<_> = pic.hatches.iter().flat_map(|h| h.lines.clone()).collect();
    assert_ne!(lines, Vec::<[ViewPoint; 2]>::new());
    assert!(lines.iter().all(|[a, b]| a == b), "hardcore is dots alone");
    let svg = Svg.document(&pic).unwrap();
    assert!(svg.contains("h0\" fill=\"none\""));
    assert!(svg.contains("stroke-linecap=\"round\" data-material=\"concrete-regular\""));
    // A pattern of no dots writes its one path with square ends, as it always did.
    let plain = Svg.document(&wall_with("concrete").unwrap()).unwrap();
    assert!(!plain.contains("h0"));
    assert!(plain.contains("stroke-linecap=\"butt\" data-material=\"concrete-regular\""));
}

#[test]
fn a_fill_that_is_not_there_or_of_the_wrong_kind_is_refused_by_name() {
    assert_eq!(
        wall_with("tartan"),
        Err(DrawingError::NoFillPattern("tartan".to_owned()))
    );
    let refused = wall_with("brick running").unwrap_err();
    assert_eq!(
        refused,
        DrawingError::WrongFillKind {
            name: "brick running".to_owned(),
            wanted: "drafting"
        }
    );
    assert!(refused.to_string().contains("brick running"));
}

#[test]
fn every_standard_pattern_has_a_swatch_that_is_the_same_every_time() {
    let lines = LineStyles::default_metric();
    let table = FillPatterns::default_metric();
    let grey = Colour(120, 120, 120);
    for pattern in table.patterns() {
        let one = swatch(pattern, &lines, grey).unwrap();
        assert!(one.starts_with("<svg xmlns"), "{}", pattern.name);
        assert!(one.trim_end().ends_with("</svg>"), "{}", pattern.name);
        assert!(
            one.contains("data-role=\""),
            "{}: something is drawn",
            pattern.name
        );
        assert_eq!(
            one,
            swatch(pattern, &lines, grey).unwrap(),
            "{}",
            pattern.name
        );
    }
    // The solid fill is one filled shape, and a drafting swatch is 24 by 12 mm of paper with the
    // 5 mm margin all round.
    let solid = swatch(table.by_name("solid").unwrap(), &lines, grey).unwrap();
    assert!(solid.contains("data-role=\"fill\""));
    assert!(solid.contains("width=\"34mm\" height=\"22mm\""));
    // A model pattern's swatch is the same paper size, laid at 1:50 over 1200 by 600 mm of model.
    let brick = swatch(table.by_name("brick running").unwrap(), &lines, grey).unwrap();
    assert!(brick.contains("width=\"34mm\" height=\"22mm\""));
    assert!(brick.contains("data-role=\"pattern\""));
}

/// A second clip of a picture with a solid fill is the intersection of the two (a section is cut
/// to its box and then to its crop): the fill keeps both outlines, and the output draws it inside
/// both, one `clipPath` on a `g` round the other.
#[test]
fn a_solid_fill_cut_twice_is_drawn_inside_both_cuts() {
    let pic = wall_with("solid").unwrap();
    let (first, second) = (rect(1000, -100, 3000, 300), rect(2000, 0, 3500, 100));
    let once = clip(&pic, &first).unwrap();
    let twice = clip(&once, &second).unwrap();
    assert_eq!(twice.solids.len(), 1);
    assert_eq!(twice.solids[0].crops, vec![first, second]);
    assert_eq!(twice.solids[0].loops, pic.solids[0].loops);
    let svg = Svg.document(&twice).unwrap();
    assert!(svg.contains("<clipPath id=\"solid-crop-0\"><path d=\"M 1000"));
    assert!(svg.contains("<clipPath id=\"solid-crop-0-1\"><path d=\"M 2000"));
    let outer = svg.find("<g clip-path=\"url(#solid-crop-0)\">").unwrap();
    let inner = svg.find("clip-path=\"url(#solid-crop-0-1)\"").unwrap();
    assert!(outer < inner && inner < svg.find("</g>").unwrap());
}

/// A picture is as big as what is drawn: a solid fill cut to a crop counts only inside the crop,
/// and one wholly outside it counts for nothing.
#[test]
fn a_cropped_picture_is_sized_to_what_is_drawn_not_to_the_whole_fill() {
    let pic = wall_with("solid").unwrap();
    // The wall is 4000 by 200 mm at 1:100: 40 by 2 mm of paper and 5 mm margins all round.
    let whole = Svg.document(&pic).unwrap();
    assert!(whole.contains("width=\"50mm\" height=\"12mm\""), "{whole}");
    // Cut to 1000 to 3000 mm along: 20 mm of paper, not 40.
    let cropped = clip(&pic, &rect(1000, -100, 3000, 300)).unwrap();
    let svg = Svg.document(&cropped).unwrap();
    assert!(svg.contains("width=\"30mm\" height=\"12mm\""), "{svg}");
    // Cut again to 2000 to 3500 mm along and up to 100 mm: both cuts count, 1000 mm by 100 mm.
    let twice = clip(&cropped, &rect(2000, 0, 3500, 100)).unwrap();
    let svg = Svg.document(&twice).unwrap();
    assert!(svg.contains("width=\"20mm\" height=\"11mm\""), "{svg}");
    // Cut where the wall is not: nothing is drawn, so the picture is its margins alone.
    let away = clip(&pic, &rect(5000, 0, 6000, 100)).unwrap();
    let svg = Svg.document(&away).unwrap();
    assert!(svg.contains("width=\"10mm\" height=\"10mm\""), "{svg}");
}

/// One paper-fixed family of horizontal lines `spacing` micrometres apart.
fn hairlines(spacing: i64) -> FillBody {
    FillBody::Drafting(vec![LineFamily {
        direction: [1, 0],
        origin: [
            PaperLength::from_units(0).unwrap(),
            PaperLength::from_units(0).unwrap(),
        ],
        shift: PaperLength::from_units(0).unwrap(),
        offset: PaperLength::from_units(spacing).unwrap(),
        marks: Vec::new(),
    }])
}

/// A pattern that would draw more lines than a hatch may does not stop the picture: its region
/// keeps its outline, has no hatch, and the picture says what was left out. 200 mm of wall at
/// 1:1 with lines 1 micrometre apart is 200,000 lines against a budget of 100,000.
#[test]
fn a_hatch_past_its_budget_leaves_the_region_outlined_and_says_so() {
    let (table, _) = FillPatterns::default_metric()
        .with_pattern("hairline", 1, hairlines(1))
        .unwrap();
    let pic = wall_in(&table, "hairline", 1).unwrap();
    assert_eq!(pic.hatches, vec![]);
    assert_eq!(pic.solids, vec![]);
    assert_eq!(pic.strokes.len(), 4, "the wall keeps its four edges");
    assert_eq!(pic.unhatched.len(), 1);
    let left = &pic.unhatched[0];
    assert_eq!(left.material.as_str(), "concrete-regular");
    assert_eq!(left.pattern, "hairline");
    assert!(left.lines > left.most && left.most == construct_drawing::hatch::MOST_HATCH_LINES);
    assert!(left.words().contains("hairline") && left.words().contains("concrete-regular"));
    // The same wall with a pattern that fits has no such note.
    assert_eq!(wall_with("diagonal").unwrap().unhatched, vec![]);
    // A crop keeps the note.
    let cropped = clip(&pic, &rect(0, 0, 1000, 200)).unwrap();
    assert_eq!(cropped.unhatched, pic.unhatched);
}

/// A pattern whose pen the project's pens do not have is refused by name when the picture is made,
/// whether or not the drawing uses it (it used to be checked only as not zero).
#[test]
fn a_fill_pattern_with_a_pen_the_project_does_not_have_is_refused_by_name() {
    let (table, _) = FillPatterns::default_metric()
        .with_pattern("ghost pen", 99, hairlines(1000))
        .unwrap();
    let Err(DrawingError::Style(why)) = wall_in(&table, "diagonal", 100) else {
        panic!("a pattern with pen 99 was drawn with");
    };
    assert!(why.contains("ghost pen") && why.contains("99"), "{why}");
}
