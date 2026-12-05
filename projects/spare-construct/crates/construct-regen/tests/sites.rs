//! A site (job 14.16) as the regenerator fills it and both builders read it: its recipe filled
//! from its own points with nothing else read, the filled recipe read strictly ([`SitePlan`]),
//! every refusal with its code, and the stand-in's answer. The kernel's own site is the kernel
//! suite's (`tests/kernel_suite`), run on the server's engine.

#![cfg(feature = "server")]
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_materials::MaterialId;
use construct_model::geometry::Recipe;
use construct_params::Length;
use construct_regen::parameters::At;
use construct_regen::site_plan::{OP, OP_VERSION, SitePlan, is_site};
use construct_regen::{joins, levels, parameters, sites};
use construct_site::{ContourRule, Points, Site, site_recipe, site_record};
use kit_core::Id;
use kit_store::Kv;
use kit_store::memory::Memory;
use serde_json::{Value, json};

const MM: i64 = 6400;

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// A 6 m square at 0 with a 3 m hill at its middle, 1 m thick, of average earth.
fn hill() -> Site {
    let at = [
        (0, 0, 0),
        (6000, 0, 0),
        (6000, 6000, 0),
        (0, 6000, 0),
        (3000, 3000, 3000),
    ];
    let points: Vec<Value> = at
        .iter()
        .enumerate()
        .map(|(n, (x, y, z))| {
            json!({
                "at": [x * MM, y * MM],
                "elevation": construct_params::Value::Length(Length::from_steps(z * MM)).stored(),
                "id": format!("p{n}"),
            })
        })
        .collect();
    Site::new(
        Points::from_value(&Value::Array(points)).unwrap(),
        Length::from_mm(1000),
        MaterialId::parse("earth-average").unwrap(),
        ContourRule::DEFAULT,
    )
    .unwrap()
}

fn filled() -> Recipe {
    sites::filled(&site_recipe(&hill())).unwrap()
}

/// A recipe's code and words when it is refused.
fn refused(recipe: &Recipe) -> (String, String) {
    let e = SitePlan::of(recipe).unwrap_err();
    (e.code, e.message)
}

/// The regenerator fills a site from its own points, as construct-site does, and reads no other
/// record: on an empty store, through the parameters, the levels and the joins alike.
#[tokio::test]
async fn a_site_is_filled_from_its_own_points() {
    let record = site_record(&i("s1"), &i("doc"), "Site", &hill());
    let expected = construct_site::filled(&record.recipe).unwrap();
    let store = Memory::new();
    let mut snapshot = store.snapshot().await.unwrap();
    let (p, d) = (i("p"), i("doc"));
    for at in [At::Now, At::Regenerated] {
        let by_parameters = parameters::recipe_at(&mut snapshot, &p, &d, &record, at)
            .await
            .unwrap();
        assert_eq!(by_parameters, Ok(expected.clone()));
    }
    let by_levels = levels::recipe_at(&mut snapshot, &p, &d, &record, At::Now)
        .await
        .unwrap();
    assert_eq!(by_levels, Ok(expected.clone()));
    let by_joins = joins::recipe_at(&mut snapshot, &p, &d, &record, At::Now)
        .await
        .unwrap();
    assert_eq!(by_joins, Ok(expected));
    assert!(!parameters::reads_records(&record.recipe));
}

/// A site construct-site refuses is refused with its words under `BadSite`.
#[tokio::test]
async fn a_site_that_does_not_fill_says_why() {
    let mut record = site_record(&i("s1"), &i("doc"), "Site", &hill());
    record.recipe.args.insert("note".to_owned(), json!("x"));
    let store = Memory::new();
    let mut snapshot = store.snapshot().await.unwrap();
    let failed = parameters::recipe_at(&mut snapshot, &i("p"), &i("doc"), &record, At::Now)
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(failed.code, "BadSite");
    assert_eq!(
        failed.message,
        "the site's stored form does not read: the site's recipe is not in its one spelling"
    );
    assert!(sites::is_site(&record.recipe));
    let mut later = record.recipe.clone();
    later.op_version = 2;
    assert!(sites::is_site(&later));
    later.op = "floor".to_owned();
    assert!(!sites::is_site(&later));
}

/// The filled recipe read: its faces, outline, bottom and material as construct-site worked them
/// out, and its face names' roles.
#[test]
fn the_filled_site_reads_as_its_plan() {
    let full = filled();
    assert!(is_site(&full));
    assert_eq!((OP, OP_VERSION), ("site", 1));
    let plan = SitePlan::of(&full).unwrap();
    let surface = hill().surface().unwrap();
    let faces: Vec<[[i64; 3]; 3]> = surface.faces().iter().map(|f| f.corners).collect();
    assert_eq!(plan.faces, faces);
    assert_eq!(plan.faces.len(), 4);
    assert_eq!(plan.outline, surface.outline());
    assert_eq!(plan.bottom, -1000 * MM);
    assert_eq!(plan.material, "earth-average");
    assert_eq!(
        plan.roles(),
        ["bottom", "top", "side.0", "side.1", "side.2", "side.3"]
    );
}

/// What the builders refuse, each with its code: another operation or version, a site not filled
/// yet, and each argument not as it is written.
#[test]
fn a_filled_site_not_as_written_is_refused_with_its_code() {
    let with = |key: &str, value: Value| {
        let mut recipe = filled();
        recipe.args.insert(key.to_owned(), value);
        recipe
    };
    let mut other = filled();
    other.op = "room".to_owned();
    assert_eq!(
        refused(&other),
        (
            "NotASite".to_owned(),
            "a recipe of construct/room version 1 is not a site's".to_owned()
        )
    );
    let mut later = filled();
    later.op_version = 2;
    assert_eq!(refused(&later).0, "NotASite");
    assert_eq!(
        refused(&site_recipe(&hill())),
        (
            "Unfilled".to_owned(),
            "its ground is worked out from its points, and was not before building".to_owned()
        )
    );
    let far = 1_099_511_627_776_i64;
    for (recipe, code, words) in [
        (
            with("faces", json!({})),
            "MissingArgument",
            "faces must be triangles of three grid points [x,y,z]",
        ),
        (
            with("faces", json!([[[0, 0, 0], [1, 0, 0]]])),
            "MissingArgument",
            "faces must be triangles of three grid points [x,y,z]",
        ),
        (
            with("faces", json!([[[0, 0, 0], [1, 0, 0], [0, 1]]])),
            "MissingArgument",
            "faces must be triangles of three grid points [x,y,z]",
        ),
        (
            with("faces", json!([[[0, 0, 0], [far, 0, 0], [0, 1, 0]]])),
            "MissingArgument",
            "faces must be triangles of three grid points [x,y,z]",
        ),
        (
            with("faces", json!([[[0, 0, 0], [1, 0, 0.5], [0, 1, 0]]])),
            "MissingArgument",
            "faces must be triangles of three grid points [x,y,z]",
        ),
        (
            with("outline", json!([[0, 0]])),
            "MissingArgument",
            "outline must be grid points [x,y,z]",
        ),
        (
            with("outline", json!("x")),
            "MissingArgument",
            "outline must be grid points [x,y,z]",
        ),
        (
            with("bottom", json!("-1")),
            "MissingArgument",
            "bottom must be a height in grid steps",
        ),
        (
            with("bottom", json!(-far)),
            "MissingArgument",
            "bottom must be a height in grid steps",
        ),
        (
            with("material", json!("")),
            "MissingArgument",
            "material must be a material's ID",
        ),
        (
            with("material", json!(5)),
            "MissingArgument",
            "material must be a material's ID",
        ),
    ] {
        assert_eq!(
            refused(&recipe),
            (code.to_owned(), words.to_owned()),
            "{:?}",
            recipe.args
        );
    }
}

/// A filled site whose ground could not stand is refused with its code: no face, too short an
/// outline, a face clockwise or flat, and a bottom not below every corner, the outline's too.
#[test]
fn a_filled_site_that_cannot_stand_is_refused_with_its_code() {
    let with = |key: &str, value: Value| {
        let mut recipe = filled();
        recipe.args.insert(key.to_owned(), value);
        recipe
    };
    for (recipe, code, words) in [
        (
            with("faces", json!([])),
            "EmptyShape",
            "a site has at least one face",
        ),
        (
            with("outline", json!([[0, 0, 0], [1, 0, 0]])),
            "EmptyShape",
            "a site's outline has at least three corners",
        ),
        (
            with("faces", json!([[[0, 0, 0], [0, 1, 0], [1, 0, 0]]])),
            "NotAnticlockwise",
            "each face of a site runs anticlockwise seen from above",
        ),
        (
            with("faces", json!([[[0, 0, 0], [1, 0, 0], [2, 0, 0]]])),
            "NotAnticlockwise",
            "each face of a site runs anticlockwise seen from above",
        ),
        (
            with("bottom", json!(0)),
            "NoDepth",
            "a site's bottom is below every point of its ground",
        ),
        (
            with("bottom", json!(1)),
            "NoDepth",
            "a site's bottom is below every point of its ground",
        ),
    ] {
        assert_eq!(
            refused(&recipe),
            (code.to_owned(), words.to_owned()),
            "{:?}",
            recipe.args
        );
    }
    // The bottom is checked against the outline's corners as well as the faces'.
    let mut low_rim = filled();
    low_rim.args.insert("bottom".to_owned(), json!(-10));
    low_rim.args.insert(
        "outline".to_owned(),
        json!([[0, 0, -10], [1, 0, 0], [0, 1, 0]]),
    );
    assert_eq!(refused(&low_rim).0, "NoDepth");
    low_rim.args.insert("bottom".to_owned(), json!(-11));
    assert!(SitePlan::of(&low_rim).is_ok());
}

/// The stand-in builds no site: it answers as it does for any operation it does not know, as the
/// browser's stand-in does, so the two never differ; the kernel builds it.
#[test]
fn the_stand_in_does_not_build_a_site() {
    let failed = construct_regen::geometry().build(&filled()).unwrap_err();
    assert_eq!(failed.code, "UnknownOperation");
}
