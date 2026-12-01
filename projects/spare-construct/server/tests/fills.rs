//! The project's fill patterns as the service lists them (job 8.8): every pattern with its kind, its
//! number and a swatch, the standard set first; read behind the same access as the model; and the
//! patterns a cut's rule may name are the drafting ones.
// The server denies these outside tests (Cargo.toml); tests may use them, as service.rs does.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests; the rules are for the server's own code"
)]

mod support;

use construct_styles::{FillKind, FillPatternTable};
use kit_core::Id;
use kit_store::memory::{Memory, MemoryFiles};
use spare_server::seed::seed;
use spare_server::service::{Refusal, Service};

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

async fn seeded() -> Service<Memory, MemoryFiles> {
    let store = Memory::new();
    let files = MemoryFiles::default();
    let service = support::build(&store, &files, construct_regen::geometry());
    seed(&store, &service).await.unwrap();
    service
}

#[tokio::test(flavor = "multi_thread")]
async fn the_fill_patterns_are_listed_with_their_kinds_and_swatches() {
    let s = seeded().await;
    let (anna, project, model) = (i("anna"), i("example-1"), i("arch-model"));
    let listed = s.fill_patterns(&anna, &project, &model).await.unwrap();
    let table = FillPatternTable::default_metric();
    assert_eq!(listed.len(), table.patterns().len());
    let names: Vec<&str> = listed.iter().map(|p| p.name.as_str()).collect();
    for name in [
        "solid",
        "diagonal",
        "crosshatch",
        "concrete",
        "earth",
        "insulation",
    ] {
        assert!(names.contains(&name), "{name}");
    }
    for name in ["brick running", "block running", "tile 300", "tile 600"] {
        let pattern = listed.iter().find(|p| p.name == name).unwrap();
        assert_eq!(pattern.kind, "model", "{name}");
        assert!(!pattern.solid && pattern.families >= 1);
    }
    let solid = listed.iter().find(|p| p.name == "solid").unwrap();
    assert!(solid.solid && solid.families == 0 && solid.kind == "drafting");
    assert!(
        listed.iter().all(|p| !p.own),
        "a project has made none of its own yet"
    );
    assert!(
        listed
            .iter()
            .all(|p| p.swatch.starts_with("<svg xmlns") && p.swatch.contains("data-role=")),
        "every pattern has a swatch with something drawn in it"
    );
    // In ID order, the standard set first.
    assert!(listed.windows(2).all(|pair| pair[0].id < pair[1].id));
    // The listing serialises with the kind spelt as the table spells it.
    let json = serde_json::to_value(&listed[0]).unwrap();
    assert_eq!(json["kind"], FillKind::Drafting.key());
    // The cut rules take the drafting ones: the same names the drawing's own table has.
    assert_eq!(
        table.names(FillKind::Drafting).len(),
        listed.iter().filter(|p| p.kind == "drafting").count()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_fill_patterns_are_read_behind_the_models_access() {
    let s = seeded().await;
    let (project, model) = (i("example-1"), i("arch-model"));
    let Err(Refusal::Refused(_)) = s.fill_patterns(&i("nobody"), &project, &model).await else {
        panic!("a person with no access read the fill patterns");
    };
}

/// The server's start check passes on the standard set it ships with: every file read, every pen
/// one of the default pens.
#[test]
fn the_standard_fills_pass_the_start_check() {
    spare_server::fills::check_standard().unwrap();
}
