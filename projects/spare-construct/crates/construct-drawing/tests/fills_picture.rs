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
use construct_styles::{Colour, LineStyles, ObjectStyles, Scale};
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
    let (categories, lines, objects, fills) = (
        CategoryTable::new(),
        LineStyles::default_metric(),
        ObjectStyles::default_metric(),
        FillPatterns::default_metric(),
    );
    let styles = Styles {
        looks: None,
        categories: &categories,
        lines: &lines,
        objects: &objects,
        materials: &materials,
        fills: &fills,
    };
    picture(&drawing, styles, Scale::new(100).unwrap())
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
    assert_eq!(solid.crop, None);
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
fn a_cropped_solid_fill_is_drawn_inside_its_crop_and_only_once_cropped() {
    let pic = wall_with("solid").unwrap();
    let outline = rect(1000, -100, 3000, 300);
    let cropped = clip(&pic, &outline).unwrap();
    assert_eq!(cropped.solids.len(), 1);
    assert_eq!(cropped.solids[0].crop, Some(outline.clone()));
    assert_eq!(cropped.solids[0].loops, pic.solids[0].loops);
    let svg = Svg.document(&cropped).unwrap();
    assert!(svg.contains("<clipPath id=\"solid-crop-0\"><path d=\"M 1000"));
    assert!(svg.contains("clip-path=\"url(#solid-crop-0)\""));
    // A second crop cannot be applied exactly to an area.
    assert!(matches!(
        clip(&cropped, &rect(0, 0, 100, 100)),
        Err(DrawingError::Crop(_))
    ));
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
