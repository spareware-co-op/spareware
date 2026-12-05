//! A tool's starter edits, which a starter template that names the tool sends into a new model
//! (plan job 26.1): the wall tool's make its standard wall types, one `wall.type.create` each, in
//! their order; a tool that says none gives none; and a name no tool has is no tool's. The template
//! that sends them is tested in the server (`server/tests/projects_and_models.rs`).

// The crate denies these outside tests (Cargo.toml).
#![allow(
    clippy::unwrap_used,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::Tools;
use construct_api::cloud::walls::default_type_args;

#[test]
fn the_wall_tool_starts_a_model_with_its_standard_wall_types() {
    let starters = Tools::starters("wall").unwrap().unwrap();
    let defaults = default_type_args().unwrap();
    assert_eq!(starters.len(), defaults.len());
    for ((cmd, args), wanted) in starters.iter().zip(&defaults) {
        assert_eq!(*cmd, "wall.type.create");
        assert_eq!(args, wanted);
    }
    assert!(
        starters
            .iter()
            .any(|(_, args)| args["name"] == "Concrete 200")
    );
}

#[test]
fn a_tool_that_says_none_gives_none_and_no_tool_has_a_name_none_has() {
    for name in ["level", "grid"] {
        assert_eq!(
            Tools::starters(name).unwrap().unwrap(),
            Vec::new(),
            "{name}"
        );
    }
    assert!(Tools::starters("no-such-tool").is_none());
}
