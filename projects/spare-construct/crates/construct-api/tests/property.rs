//! The property line commands through the edit log, on the test store (job 28.31, piece A231): a
//! line made from a surveyor's table and from a sketch, its name, start, form and setbacks
//! changed, every refusal in words and changing nothing, the generic commands refused where they
//! would go behind a property line, another person's claim, undo and redo, and a delete.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::{Access, ProjectCommands};
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{Project, Team};
use construct_params::{Area, Length};
use construct_property::{Bearing, Form, Point, PropertyLine, Turn, property_of};
use construct_regen::stand_in::Boxes;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::Memory;
use kit_store::{Kv, Reader, Scope, Txn, to_row};
use kit_sync::{Clock, Orderers, Reply, read_log};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const DOCUMENT: &str = "doc";
const CLAIM_MS: u64 = 30_000;
/// Grid steps in a metre.
const M: i64 = 6_400_000;

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

struct Yes;

impl Decider for Yes {
    fn decide(&self, _: &Question) -> Result<bool, String> {
        Ok(true)
    }
}

struct Fixed(AtomicU64);

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Stack {
    store: Memory,
    orderers: Orderers<Memory, ProjectCommands<Memory, Yes>>,
    clock: Arc<Fixed>,
    next: AtomicU64,
}

impl Stack {
    /// A store with a project, a team and a document with one level.
    async fn new() -> Self {
        let store = Memory::new();
        let geometry: Arc<dyn Geometry> = Arc::new(Boxes);
        let access = Arc::new(Access::new(store.clone(), Yes));
        let commands = ProjectCommands::new(store.clone(), access, CLAIM_MS, geometry.edition());
        let clock = Arc::new(Fixed(AtomicU64::new(1_000_000)));
        let orderers = Orderers::new(store.clone(), Arc::new(commands), clock.clone(), 50);
        let mut txn = store.begin().await.unwrap();
        let project = Project {
            id: i("p"),
            name: "P".to_owned(),
            hub: i("h"),
        };
        txn.put(Place::Project(i("p")).key(), to_row(&project).unwrap())
            .await
            .unwrap();
        let team = Team {
            id: i("t"),
            name: "T".to_owned(),
        };
        let place = Place::Team {
            project: i("p"),
            team: i("t"),
        };
        txn.put(place.key(), to_row(&team).unwrap()).await.unwrap();
        txn.commit().await.unwrap();
        let stack = Self {
            store,
            orderers,
            clock,
            next: AtomicU64::new(0),
        };
        let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
        stack.edit("model.add", args).await.unwrap();
        let args = json!({ "level": "L-g", "name": "Ground", "elevation": "0" });
        stack.edit("level.create", args).await.unwrap();
        stack
    }

    async fn edit_as(&self, person: &str, cmd: &str, args: Value) -> Result<u64, String> {
        let n = self.next.fetch_add(1, Ordering::SeqCst);
        self.clock.0.fetch_add(10, Ordering::SeqCst);
        let edit = Edit {
            person: i(person),
            client: i(&format!("c{n}")),
            counter: 1,
            base: 0,
            target: i(DOCUMENT),
            cmd: cmd.to_owned(),
            args,
            author_ms: 0,
        };
        match self
            .orderers
            .run(&Scope::Project(i("p")), edit)
            .await
            .unwrap()
        {
            Reply::Ack { seq, .. } => Ok(seq),
            Reply::Rejected { reason, .. } => Err(reason),
            Reply::Retry { .. } => Err("retry".to_owned()),
        }
    }

    async fn edit(&self, cmd: &str, args: Value) -> Result<u64, String> {
        self.edit_as("anna", cmd, args).await
    }

    fn later(&self) {
        self.clock.0.fetch_add(CLAIM_MS + 1, Ordering::SeqCst);
    }

    async fn record(&self, id: &str) -> Option<Element> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        construct_regen::parameters::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
            .await
            .unwrap()
            .map(|(_, record)| record)
    }

    async fn line(&self, id: &str) -> PropertyLine {
        property_of(&self.record(id).await.unwrap()).unwrap()
    }

    async fn pieces(&self) -> BTreeMap<String, Vec<u8>> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let prefix = Scope::Project(i("p")).table_prefix("piece", &[]);
        snapshot
            .scan(&prefix)
            .await
            .unwrap()
            .into_iter()
            .map(|(key, value)| (key.as_str().to_owned(), value))
            .collect()
    }

    /// Runs a command that must be refused, and checks it changed nothing.
    async fn refused(&self, cmd: &str, args: Value) -> String {
        let before = self.pieces().await;
        let why = self.edit(cmd, args).await.unwrap_err();
        assert_eq!(self.pieces().await, before, "{cmd} refused changed nothing");
        why
    }
}

/// A 30 by 20 m lot from its table: north 30 m, east 20 m, south 30 m, closed back west.
fn table() -> Value {
    json!({
        "element": "PL-1",
        "name": "Lot 1",
        "start": { "x": "0", "y": "0" },
        "rows": [
            { "distance": "30 m", "bearing": "N 0°00'00\" E" },
            { "distance": "20 m", "bearing": "N 90 E" },
            { "distance": "30000", "bearing": "S 0 E" }
        ],
        "close": true
    })
}

fn at(x_m: i64, y_m: i64) -> Point {
    Point {
        x: x_m * M,
        y: y_m * M,
    }
}

#[tokio::test]
async fn a_table_makes_a_closed_property_line_with_its_area() {
    let stack = Stack::new().await;
    stack.edit("property.create", table()).await.unwrap();
    let record = stack.record("PL-1").await.unwrap();
    assert_eq!(record.name, "Lot 1");
    assert_eq!(record.kind, "property.line");
    assert_eq!(record.props["@category"], "3100");
    let line = stack.line("PL-1").await;
    assert!(line.closed());
    assert_eq!(line.corners(), [at(0, 0), at(0, 30), at(20, 30), at(20, 0)]);
    assert_eq!(line.area(), Some(Area::from_square_steps(600 * M * M)));
    match line.form() {
        Form::Table { rows, close } => {
            assert!(*close);
            assert_eq!(rows[1].bearing, Bearing::from_units(810_000_000));
        }
        Form::Sketch(_) => panic!("a table"),
    }
}

#[tokio::test]
async fn a_sketch_makes_a_property_line_with_an_arc() {
    let stack = Stack::new().await;
    let args = json!({
        "element": "PL-2",
        "start": { "x": "0", "y": "0" },
        "sides": [
            { "x": "20 m", "y": "0" },
            { "x": "0", "y": "0", "radius": "10 m", "turn": "left" }
        ]
    });
    stack.edit("property.create", args).await.unwrap();
    let record = stack.record("PL-2").await.unwrap();
    assert_eq!(record.name, "PL-2");
    let line = stack.line("PL-2").await;
    assert!(line.closed());
    assert_eq!(line.sides()[1].arc.unwrap().turn, Turn::Left);
    assert!(!line.sides()[1].arc.unwrap().large);
}

#[tokio::test]
async fn a_property_line_is_changed_with_property_set() {
    let stack = Stack::new().await;
    stack.edit("property.create", table()).await.unwrap();
    // Its name and setbacks: one for each of its four sides.
    let args = json!({
        "element": "PL-1",
        "name": "Lot 1 DP 1234",
        "setbacks": ["6 m", "1.5 m", "3 m", "1500"]
    });
    stack.edit("property.set", args).await.unwrap();
    let record = stack.record("PL-1").await.unwrap();
    assert_eq!(record.name, "Lot 1 DP 1234");
    let line = stack.line("PL-1").await;
    assert_eq!(
        line.setbacks(),
        [
            Length::from_steps(6 * M),
            Length::from_steps(3 * M / 2),
            Length::from_steps(3 * M),
            Length::from_steps(3 * M / 2)
        ]
    );
    // Its start moves the whole lot; the rows and setbacks stay.
    let args = json!({ "element": "PL-1", "start": { "x": "5 m", "y": "-2 m" } });
    stack.edit("property.set", args).await.unwrap();
    let line = stack.line("PL-1").await;
    assert_eq!(line.corners()[2], at(25, 28));
    assert_eq!(line.setbacks().len(), 4);
    // A new form replaces the old; the setbacks no longer fit three sides, so they go with it.
    let args = json!({
        "element": "PL-1",
        "sides": [{ "x": "10 m", "y": "0" }, { "x": "10 m", "y": "10 m" }, { "x": "5 m", "y": "-2 m" }],
        "setbacks": []
    });
    stack.edit("property.set", args).await.unwrap();
    let line = stack.line("PL-1").await;
    assert!(matches!(line.form(), Form::Sketch(_)));
    assert!(line.closed());
    assert_eq!(line.setbacks(), &[] as &[Length]);
    // Its props stay as they were.
    assert_eq!(
        stack.record("PL-1").await.unwrap().props["@category"],
        "3100"
    );
}

#[tokio::test]
async fn every_refusal_is_in_words_and_changes_nothing() {
    let stack = Stack::new().await;
    stack.edit("property.create", table()).await.unwrap();
    let mut again = table();
    assert_eq!(
        stack.refused("property.create", again.clone()).await,
        "That element already exists."
    );
    again["element"] = json!("PL-9");
    again["rows"][1]["bearing"] = json!("N 91 E");
    assert_eq!(
        stack.refused("property.create", again.clone()).await,
        "row 2: the bearing \"N 91 E\" does not read: an angle from north or south is at most 90°."
    );
    again["rows"][1]["bearing"] = json!("N 90 E");
    again["rows"][1]["distance"] = json!("0");
    assert_eq!(
        stack.refused("property.create", again.clone()).await,
        "Lot 1: side 2's distance must be above zero and at most 100000000 mm."
            .replace("100000000 mm", &construct_property::MOST_LENGTH.to_string())
    );
    again["rows"][1]["distance"] = json!("twenty");
    assert!(
        stack
            .refused("property.create", again.clone())
            .await
            .starts_with("Its row 2's distance: ")
    );
    again["rows"][1]["distance"] = json!("20 m");
    again["rows"][1]["radius"] = json!("5 m");
    assert_eq!(
        stack.refused("property.create", again.clone()).await,
        "This command needs row 2's turn."
    );
    again["rows"][1]["turn"] = json!("up");
    assert_eq!(
        stack.refused("property.create", again.clone()).await,
        "row 2's turn is left or right, not up."
    );
    again["rows"][1]["turn"] = json!("left");
    assert_eq!(
        stack.refused("property.create", again.clone()).await,
        "Lot 1: side 2's radius is shorter than half its chord, so no arc joins its ends."
    );
    let both =
        json!({ "element": "PL-9", "start": { "x": "0", "y": "0" }, "rows": [], "sides": [] });
    assert_eq!(
        stack.refused("property.create", both).await,
        "Send sides or rows, not both."
    );
    let none = json!({ "element": "PL-9", "start": { "x": "0", "y": "0" } });
    assert_eq!(
        stack.refused("property.create", none).await,
        "This command needs the line's sides or rows."
    );
    let no_start = json!({ "element": "PL-9", "sides": [{ "x": "1", "y": "0" }] });
    assert_eq!(
        stack.refused("property.create", no_start).await,
        "This command needs the line's start."
    );
    let close = json!({ "element": "PL-9", "start": { "x": "0", "y": "0" }, "sides": [{ "x": "1", "y": "0" }], "close": true });
    assert_eq!(
        stack.refused("property.create", close).await,
        "close goes with rows, not sides."
    );
    let turned = json!({ "element": "PL-9", "start": { "x": "0", "y": "0" }, "sides": [{ "x": "1", "y": "0", "turn": "left" }] });
    assert_eq!(
        stack.refused("property.create", turned).await,
        "side 1 is straight: give it a radius to curve it."
    );
    let bow = json!({
        "element": "PL-9", "name": "Bow",
        "start": { "x": "0", "y": "0" },
        "sides": [
            { "x": "10 m", "y": "10 m" }, { "x": "10 m", "y": "0" },
            { "x": "0", "y": "10 m" }, { "x": "0", "y": "0" }
        ]
    });
    assert_eq!(
        stack.refused("property.create", bow).await,
        "Bow: sides 1 and 3 cross."
    );
    let open = json!({
        "element": "PL-9", "name": "Open",
        "start": { "x": "0", "y": "0" },
        "sides": [{ "x": "10 m", "y": "0" }],
        "setbacks": ["1 m"]
    });
    assert_eq!(
        stack.refused("property.create", open).await,
        "Open: the setbacks do not fit: only a line that closes has setbacks."
    );
    let unknown = json!({ "element": "PL-9", "colour": "red" });
    assert!(
        stack
            .refused("property.create", unknown)
            .await
            .starts_with("That edit isn't valid: ")
    );
    // property.set: of a line that is not there, of another kind, and a change that fails.
    assert_eq!(
        stack
            .refused("property.set", json!({ "element": "PL-9", "name": "x" }))
            .await,
        "There is no element PL-9."
    );
    assert_eq!(
        stack
            .refused("property.set", json!({ "element": "L-g", "name": "x" }))
            .await,
        "Ground is a level, not a property line."
    );
    assert_eq!(
        stack.refused("property.set", json!({ "name": "x" })).await,
        "This command needs a property line."
    );
    assert_eq!(
        stack
            .refused(
                "property.set",
                json!({ "element": "PL-1", "setbacks": ["1 m"] })
            )
            .await,
        "Lot 1: the setbacks do not fit: a closed line has one setback for each side."
    );
    assert_eq!(
        stack
            .refused("property.set", json!({ "element": "PL-1", "close": false }))
            .await,
        "close goes with rows: send the rows again."
    );
    assert_eq!(
        stack
            .refused(
                "property.set",
                json!({ "element": "PL-1", "setbacks": ["x"] })
            )
            .await
            .split(':')
            .next(),
        Some("Its side 1's setback")
    );
}

#[tokio::test]
async fn the_generic_commands_do_not_go_behind_a_property_line() {
    let stack = Stack::new().await;
    stack.edit("property.create", table()).await.unwrap();
    let by_create =
        "A property line is made with property.create, which checks it as a property line.";
    let recipe = stack.record("PL-1").await.unwrap().recipe;
    assert_eq!(
        stack
            .refused(
                "element.create",
                json!({ "element": "PL-2", "kind": "property.line", "name": "x", "level": "L-g" })
            )
            .await,
        by_create
    );
    assert_eq!(
        stack
            .refused(
                "element.create",
                json!({ "element": "PL-2", "kind": "block", "name": "x", "level": "L-g", "recipe": recipe })
            )
            .await,
        by_create
    );
    assert_eq!(
        stack
            .refused("element.set", json!({ "element": "PL-1", "name": "x" }))
            .await,
        "Lot 1 is a property line: its name, start, sides or rows and setbacks are changed \
         with property.set, which checks it as a property line."
    );
    assert_eq!(
        stack
            .refused(
                "element.move",
                json!({ "element": "PL-1", "x": 1, "y": 0, "z": 0 })
            )
            .await,
        "Lot 1 is a property line: its name, start, sides or rows and setbacks are changed \
         with property.set, which checks it as a property line."
    );
    assert_eq!(
        stack
            .refused("level.tie", json!({ "element": "PL-1", "level": "L-g" }))
            .await,
        "Lot 1 is a property line, drawn in plan on no level."
    );
    assert_eq!(
        stack
            .refused(
                "modify.move",
                json!({ "elements": ["PL-1"], "by": ["1 m", "0"] })
            )
            .await,
        "Lot 1 is a property line, which the Modify tools do not move yet: change its start \
         with property.set."
    );
    assert_eq!(
        stack
            .refused(
                "element.set",
                json!({ "element": "PL-7", "recipe": recipe })
            )
            .await,
        by_create
    );
    // Deleted as any one record is.
    stack.later();
    stack
        .edit("element.delete", json!({ "element": "PL-1" }))
        .await
        .unwrap();
    assert!(stack.record("PL-1").await.is_none());
}

#[tokio::test]
async fn another_persons_line_is_refused_and_undo_takes_each_command_back() {
    let stack = Stack::new().await;
    stack.edit("property.create", table()).await.unwrap();
    let why = stack
        .edit_as(
            "ben",
            "property.set",
            json!({ "element": "PL-1", "name": "Ben's" }),
        )
        .await
        .unwrap_err();
    assert!(why.ends_with(" is working on this."), "{why}");
    stack.later();
    stack
        .edit_as(
            "ben",
            "property.set",
            json!({ "element": "PL-1", "name": "Ben's" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.record("PL-1").await.unwrap().name, "Ben's");
    let before = stack.pieces().await;
    stack.later();
    stack
        .edit(
            "property.set",
            json!({ "element": "PL-1", "start": { "x": "1 m", "y": "0" } }),
        )
        .await
        .unwrap();
    let after = stack.pieces().await;
    assert_ne!(before, after);
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.pieces().await, before);
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(stack.pieces().await, after);
    // Setting what it holds already writes nothing new but still answers.
    stack
        .edit(
            "property.set",
            json!({ "element": "PL-1", "name": "Ben's" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.pieces().await, after);
}

#[tokio::test]
async fn each_command_records_the_claim_it_takes() {
    let stack = Stack::new().await;
    let seq = stack.edit("property.create", table()).await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let entry = read_log(&mut snapshot, &Scope::Project(i("p")), 0, seq)
        .await
        .unwrap()
        .into_iter()
        .find(|entry| entry.seq == seq)
        .unwrap();
    assert_eq!(
        entry.claims.len(),
        1,
        "the entry records the claim on the line"
    );
    assert_eq!(entry.claims[0].piece, i("PL-1"));
}

#[tokio::test]
async fn the_generic_rules_leave_other_elements_and_recipes_alone() {
    let stack = Stack::new().await;
    stack.edit("property.create", table()).await.unwrap();
    let by_create =
        "A property line is made with property.create, which checks it as a property line.";
    let recipe = stack.record("PL-1").await.unwrap().recipe;
    // Another kind with another recipe of construct's, or a property line's op of another owner:
    // not a property line, so these rules let it through to the command.
    let block = json!({ "owner": "construct", "schema": 1, "op": "block", "op_version": 1,
                        "args": { "w": "1 m" } });
    let made = stack
        .edit(
            "element.create",
            json!({ "element": "B-1", "kind": "block", "name": "Box", "level": "L-g", "recipe": block }),
        )
        .await;
    assert_ne!(
        made.as_ref().err().map(String::as_str),
        Some(by_create),
        "{made:?}"
    );
    let mut foreign = recipe.clone();
    foreign.owner = "workshop".into();
    let made = stack
        .edit(
            "element.create",
            json!({ "element": "B-2", "kind": "block", "name": "Box", "level": "L-g", "recipe": foreign }),
        )
        .await;
    assert_ne!(
        made.as_ref().err().map(String::as_str),
        Some(by_create),
        "{made:?}"
    );
    // element.set of an element that is not there, with no recipe: the command's own words.
    let missing = stack
        .refused("element.set", json!({ "element": "NOPE", "name": "x" }))
        .await;
    assert_ne!(missing, by_create);
    // A property line's recipe sent to another element that is there: refused by element.set,
    // and only by element.set.
    stack.later();
    assert_eq!(
        stack
            .refused("element.set", json!({ "element": "L-g", "recipe": recipe }))
            .await,
        by_create
    );
    let moved = stack
        .edit(
            "element.move",
            json!({ "element": "L-g", "x": 0, "y": 0, "z": 0, "recipe": recipe }),
        )
        .await;
    assert_ne!(
        moved.as_ref().err().map(String::as_str),
        Some(by_create),
        "{moved:?}"
    );
    // Another element named by element.set with no recipe is the command's to answer.
    let named = stack
        .edit(
            "element.set",
            json!({ "element": "L-g", "name": "Ground floor" }),
        )
        .await;
    assert_ne!(
        named.as_ref().err().map(String::as_str),
        Some(by_create),
        "{named:?}"
    );
}
