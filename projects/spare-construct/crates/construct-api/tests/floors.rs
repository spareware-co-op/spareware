//! Floor types and floors through the edit log, on the test store: the default floor types made
//! where the document lacks them, and floor types made and changed by their own commands; a floor
//! drawn from a closed boundary with a hole, of a chosen type, on a level, as the builders take it;
//! its boundary changed; a type edit and a level move building it again; the generic commands
//! refused where a floor's own exist; every refusal in words; undo and redo of every floor
//! command; and the log replayed from empty to the same bytes.

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::undo::{self, State};
use construct_api::cloud::{Access, ProjectCommands};
use construct_categories::FLOORS;
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Team};
use construct_regen::parameters::{self as records, Context};
use construct_regen::regenerator::Regenerator;
use construct_regen::stand_in::Boxes;
use construct_slabs::{boundary_of, default_floors, layers_of};
use construct_types::ElementType;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Reader, Scope, Txn, read_row, to_row};
use kit_sync::{Clock, Orderers, Reply, read_log};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const DOCUMENT: &str = "doc";
/// How long a claim lasts here, as the server's setting would.
const CLAIM_MS: u64 = 30_000;
const CONCRETE: &str = "floor-concrete-200";
const SCREED: &str = "floor-concrete-150-screed-50";
const TIMBER: &str = "floor-timber-joist-240";

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// Says yes. Access has tests of its own, in the server, against the real rules.
struct Yes;

impl Decider for Yes {
    fn decide(&self, _: &Question) -> Result<bool, String> {
        Ok(true)
    }
}

/// The orderer's time, set by the test, so a replay can run every edit at its recorded time.
struct Fixed(AtomicU64);

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Stack {
    store: Memory,
    orderers: Orderers<Memory, ProjectCommands<Memory, Yes>>,
    regen: Regenerator<Memory, MemoryFiles>,
    clock: Arc<Fixed>,
    next: AtomicU64,
}

impl Stack {
    /// A store with the rows the directory would have written, and no model yet.
    async fn bare() -> Self {
        let store = Memory::new();
        let geometry: Arc<dyn Geometry> = Arc::new(Boxes);
        let access = Arc::new(Access::new(store.clone(), Yes));
        let commands = ProjectCommands::new(store.clone(), access, CLAIM_MS, geometry.edition());
        let clock = Arc::new(Fixed(AtomicU64::new(1_000_000)));
        let orderers = Orderers::new(store.clone(), Arc::new(commands), clock.clone(), 50);
        let regen = Regenerator::new(store.clone(), MemoryFiles::default(), geometry)
            .with_bounds(construct_api::cloud::Tools::bounds());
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
        Self {
            store,
            orderers,
            regen,
            clock,
            next: AtomicU64::new(0),
        }
    }

    async fn new() -> Self {
        let stack = Self::bare().await;
        let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
        stack.edit("model.add", args).await.unwrap();
        stack
    }

    async fn run(&self, edit: Edit) -> Result<u64, String> {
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
        self.run(edit).await
    }

    async fn edit(&self, cmd: &str, args: Value) -> Result<u64, String> {
        self.edit_as("anna", cmd, args).await
    }

    /// Lets every claim run out.
    fn later(&self) {
        self.clock.0.fetch_add(CLAIM_MS + 1, Ordering::SeqCst);
    }

    async fn record(&self, id: &str) -> Option<Element> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        records::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
            .await
            .unwrap()
            .map(|(_, record)| record)
    }

    async fn context(&self) -> Context {
        let mut snapshot = self.store.snapshot().await.unwrap();
        records::read_context(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap()
            .unwrap()
    }

    /// A type of the document, read as construct-types reads it.
    async fn floor_type(&self, id: &str) -> ElementType {
        let context = self.context().await;
        let record = self.record(id).await.unwrap();
        ElementType::from_record(&record, &context.params, &context.categories).unwrap()
    }

    async fn built(&self, id: &str) -> BuiltElement {
        self.regen.catch_up(&i("p")).await.unwrap();
        let place = Place::Built {
            project: i("p"),
            document: i(DOCUMENT),
            element: i(id),
        };
        let mut snapshot = self.store.snapshot().await.unwrap();
        read_row(&mut snapshot, &place.key())
            .await
            .unwrap()
            .unwrap()
    }

    /// An element's built bounds, in whole millimetres, or its failure in words.
    async fn bounds(&self, id: &str) -> Result<([i64; 3], [i64; 3]), String> {
        match self.built(id).await.result {
            BuiltResult::Shape { bounds, .. } => Ok((bounds.min, bounds.max)),
            BuiltResult::Failed { code, message } => Err(format!("{code}: {message}")),
        }
    }

    /// Every row under a table of the project, as bytes.
    async fn rows(&self, table: &str) -> BTreeMap<String, Vec<u8>> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let prefix = Scope::Project(i("p")).table_prefix(table, &[]);
        snapshot
            .scan(&prefix)
            .await
            .unwrap()
            .into_iter()
            .map(|(key, value)| (key.as_str().to_owned(), value))
            .collect()
    }

    async fn derived(&self) -> BTreeMap<String, Vec<u8>> {
        let mut rows = BTreeMap::new();
        for table in ["body", "display", "built", "area", "kind", "reads"] {
            rows.extend(self.rows(table).await);
        }
        rows
    }

    async fn state(&self, person: &str) -> State {
        let mut snapshot = self.store.snapshot().await.unwrap();
        undo::state(&mut snapshot, &i("p"), &i(DOCUMENT), &i(person))
            .await
            .unwrap()
    }
}

/// A default floor type's layers, as `floor.type.create` and `floor.type.layers` take them: each
/// thickness as typed text.
fn layers(default: &str) -> Value {
    let floors = default_floors().unwrap();
    let floor = floors.iter().find(|floor| floor.id == default).unwrap();
    let layers: Vec<Value> = floor
        .layers
        .layers()
        .iter()
        .map(|layer| {
            json!({ "function": layer.function, "thickness": layer.thickness.to_string(),
                    "material": layer.material.as_str() })
        })
        .collect();
    Value::Array(layers)
}

/// A corner of a boundary as a command takes it: its edge's ID and where it is, in millimetres as
/// typed text.
fn at(id: &str, x: i64, y: i64) -> Value {
    json!({ "id": id, "at": [x.to_string(), y.to_string()] })
}

/// The L-shaped floor, 8 m by 8 m less its notch, with a 2 m square hole at (1 m, 1 m).
fn l_with_hole() -> Value {
    json!({
        "outer": [at("e0", 0, 0), at("e1", 8000, 0), at("e2", 8000, 4000), at("e3", 4000, 4000),
                  at("e4", 4000, 8000), at("e5", 0, 8000)],
        "holes": [[at("h0", 1000, 1000), at("h1", 3000, 1000), at("h2", 3000, 3000),
                   at("h3", 1000, 3000)]],
    })
}

/// A rectangle from (0, 0) to `x` by `y` mm, its edges `r0` to `r3`.
fn rectangle(x: i64, y: i64) -> Value {
    json!({ "outer": [at("r0", 0, 0), at("r1", x, 0), at("r2", x, y), at("r3", 0, y)] })
}

/// Ground at 0 and First at 3 m.
async fn two_levels(stack: &Stack) {
    for (id, name, elevation) in [("L-g", "Ground", "0"), ("L-1", "First", "3 m")] {
        let args = json!({ "level": id, "name": name, "elevation": elevation });
        stack.edit("level.create", args).await.unwrap();
    }
}

/// `floor.create`'s arguments: floor `id` of type `ty` on First, with `boundary`.
fn create(id: &str, ty: &str, boundary: &Value) -> Value {
    json!({ "element": id, "type": ty, "level": "L-1", "boundary": boundary })
}

/// The default floor types are made where the document lacks them, in one entry, each listing
/// every parameter bound to floors, and the parameter table is left as it is; asked again, nothing
/// is written and it is no step. A floor type is made, its layers changed, renamed, copied with
/// its layers and deleted only when no floor is of it, by its own commands, each refusal in words;
/// the generic type commands refuse a floor type, naming the floor command.
#[tokio::test]
async fn floor_types_are_made_and_changed_by_their_own_commands() {
    let stack = Stack::new().await;
    let note = json!({ "definition": { "id": "P-note", "name": "Note", "kind": "text",
                                       "holder": "type", "choices": [] } });
    stack.edit("parameter.define", note).await.unwrap();
    let bind = json!({ "parameter": "P-note", "categories": [FLOORS.0], "default": "none" });
    stack.edit("parameter.bind", bind).await.unwrap();
    let table = stack.record("parameters").await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    assert_eq!(stack.record("parameters").await, table);
    for default in default_floors().unwrap() {
        let ty = stack.floor_type(default.id).await;
        assert_eq!(ty.name(), default.name);
        assert_eq!(ty.category(), FLOORS);
        assert_eq!(layers_of(&ty).unwrap(), default.layers);
        assert!(
            ty.has(&i("P-note")),
            "{} lists the floors' parameters",
            default.id
        );
    }
    let made = stack.state("anna").await.undo;
    let rows = stack.rows("piece").await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    assert_eq!(stack.rows("piece").await, rows, "nothing more to make");
    assert_eq!(stack.state("anna").await.undo, made, "and no step");

    // A type of its own: its layers in its floor block; a name or ID taken, layers construct-slabs
    // refuses and text that is no length are refused in words.
    let own = json!({ "type": "F-own", "name": "Own", "layers": layers(TIMBER) });
    stack.edit("floor.type.create", own).await.unwrap();
    assert_eq!(
        layers_of(&stack.floor_type("F-own").await).unwrap(),
        layers_of(&stack.floor_type(TIMBER).await).unwrap()
    );
    for (args, words) in [
        (
            json!({ "type": "F-2", "name": "Concrete 200", "layers": layers(CONCRETE) }),
            "category 500 already has a type named \"Concrete 200\"",
        ),
        (
            json!({ "type": CONCRETE, "name": "Again", "layers": layers(CONCRETE) }),
            "That element already exists.",
        ),
        (
            json!({ "type": "F-3", "name": "Empty", "layers": [] }),
            "a floor type needs at least one layer",
        ),
        (
            json!({ "type": "F-4", "name": "Flat", "layers": [{ "function": "structure",
                    "thickness": "0", "material": "concrete-regular" }] }),
            "layer 0 is 0 thick; only a membrane or a structural deck may be 0",
        ),
        (
            json!({ "type": "F-5", "name": "Odd", "layers": [{ "function": "structure",
                    "thickness": "two hundred", "material": "concrete-regular" }] }),
            "",
        ),
    ] {
        let refused = stack.edit("floor.type.create", args).await.unwrap_err();
        if words.is_empty() {
            assert!(refused.starts_with("layer 0's thickness: "), "{refused}");
        } else {
            assert_eq!(refused, words);
        }
    }

    stack
        .edit(
            "floor.type.layers",
            json!({ "type": "F-own", "layers": layers(SCREED) }),
        )
        .await
        .unwrap();
    assert_eq!(
        layers_of(&stack.floor_type("F-own").await).unwrap(),
        layers_of(&stack.floor_type(SCREED).await).unwrap()
    );
    stack
        .edit(
            "floor.type.rename",
            json!({ "type": "F-own", "name": "Mine" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.floor_type("F-own").await.name(), "Mine");
    stack
        .edit(
            "floor.type.duplicate",
            json!({ "type": "F-own", "new": "F-copy", "name": "Copy" }),
        )
        .await
        .unwrap();
    assert_eq!(
        layers_of(&stack.floor_type("F-copy").await).unwrap(),
        layers_of(&stack.floor_type(SCREED).await).unwrap()
    );
    stack
        .edit("floor.type.delete", json!({ "type": "F-copy" }))
        .await
        .unwrap();
    assert!(stack.record("F-copy").await.is_none());
    two_levels(&stack).await;
    stack
        .edit(
            "floor.create",
            create("F-1", "F-own", &rectangle(4000, 3000)),
        )
        .await
        .unwrap();
    let refused = stack
        .edit("floor.type.delete", json!({ "type": "F-own" }))
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "type \"Mine\" cannot be deleted: 1 instances use it"
    );

    // The floor type commands refuse a type that is not a floor type.
    stack
        .edit(
            "type.create",
            json!({ "type": "T-door", "name": "Door", "category": 300 }),
        )
        .await
        .unwrap();
    for (cmd, args) in [
        (
            "floor.type.layers",
            json!({ "type": "T-door", "layers": layers(CONCRETE) }),
        ),
        (
            "floor.type.rename",
            json!({ "type": "T-door", "name": "D" }),
        ),
        (
            "floor.type.duplicate",
            json!({ "type": "T-door", "new": "T-d2", "name": "D2" }),
        ),
        ("floor.type.delete", json!({ "type": "T-door" })),
    ] {
        let refused = stack.edit(cmd, args).await.unwrap_err();
        assert_eq!(
            refused, "a type of category 300 is not a floor type",
            "{cmd}"
        );
    }

    // The generic type commands do not go behind them.
    for (cmd, args, words) in [
        (
            "type.create",
            json!({ "type": "T-f", "name": "Plain floor", "category": FLOORS.0 }),
            "A floor type is made with floor.type.create, which checks it as a floor.",
        ),
        (
            "type.rename",
            json!({ "type": CONCRETE, "name": "C" }),
            "A floor type is renamed with floor.type.rename, which checks it as a floor.",
        ),
        (
            "type.duplicate",
            json!({ "type": CONCRETE, "new": "T-c2", "name": "C2" }),
            "A floor type is copied with floor.type.duplicate, which checks it as a floor.",
        ),
        (
            "type.delete",
            json!({ "type": CONCRETE }),
            "A floor type is deleted with floor.type.delete, which checks it as a floor.",
        ),
    ] {
        let refused = stack.edit(cmd, args).await.unwrap_err();
        assert_eq!(refused, words, "{cmd}");
    }
    stack
        .edit("type.rename", json!({ "type": "T-door", "name": "Doors" }))
        .await
        .unwrap();

    // Ben may not change a floor type while Anna is working on it.
    let refused = stack
        .edit_as(
            "ben",
            "floor.type.layers",
            json!({ "type": "F-own", "layers": layers(CONCRETE) }),
        )
        .await
        .unwrap_err();
    assert_eq!(refused, "anna is working on this.");
}

/// A floor is drawn from a closed boundary with a hole, of a chosen type, on a level: its record
/// holds its boundary in its stored form, its layers read from its type, its tie and its type, and
/// it is built from them; a change to its type's layers and a move of its level build it again,
/// its record unwritten. Every refusal is in words, a boundary's naming the loop and the edge,
/// and writes nothing; the generic element commands do not go behind it.
#[tokio::test]
async fn a_floor_is_drawn_from_a_closed_boundary_with_holes() {
    let stack = Stack::new().await;
    two_levels(&stack).await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    let args = json!({ "element": "F-1", "name": "First floor", "type": SCREED, "level": "L-1",
                       "offset": "-20 mm", "boundary": l_with_hole() });
    stack.edit("floor.create", args).await.unwrap();
    let floor = stack.record("F-1").await.unwrap();
    assert_eq!(floor.kind, "floor");
    assert_eq!(floor.name, "First floor");
    assert_eq!(floor.level, 0);
    assert_eq!(
        [floor.placement.x, floor.placement.y, floor.placement.z],
        [0, 0, 0]
    );
    assert_eq!(floor.recipe.op, "floor");
    assert_eq!(floor.recipe.args["layers"], json!({ "type": "layers" }));
    let boundary = boundary_of(&floor.recipe).unwrap();
    let outer: Vec<&str> = boundary.outer().iter().map(|s| s.id.as_str()).collect();
    assert_eq!(outer, ["e0", "e1", "e2", "e3", "e4", "e5"]);
    assert_eq!(boundary.holes().len(), 1);
    assert_eq!(floor.props["@type"], SCREED);
    assert_eq!(floor.props["@category"], records::write_category(FLOORS));
    assert_eq!(floor.props["@level"], "L-1");
    // The stand-in's box around the L, its top face at 0 and its 200 mm below; standing 20 mm
    // below First.
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -200], [8000, 8000, 0]))
    );
    let row = stack.built("F-1").await;
    assert_eq!(row.level, Some(i("L-1")));
    assert_eq!(row.elevation.as_deref(), Some("length:q0:19072000"));

    // Its type's layers changed: built again, 260 mm deep; its record is not written.
    stack
        .edit(
            "floor.type.layers",
            json!({ "type": SCREED, "layers": layers(TIMBER) }),
        )
        .await
        .unwrap();
    assert_eq!(stack.record("F-1").await.unwrap(), floor);
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -260], [8000, 8000, 0]))
    );
    // First moved up: the floor stands on it again; its record is not written.
    stack
        .edit(
            "level.elevation",
            json!({ "level": "L-1", "elevation": "3.2 m" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.record("F-1").await.unwrap(), floor);
    let row = stack.built("F-1").await;
    assert_eq!(row.elevation.as_deref(), Some("length:q0:20352000"));

    stack
        .edit(
            "type.create",
            json!({ "type": "T-door", "name": "Door", "category": 300 }),
        )
        .await
        .unwrap();
    let base = create("F-9", CONCRETE, &rectangle(1000, 1000));
    let with = |key: &str, value: Value| {
        let mut args = base.clone();
        if value.is_null() {
            args.as_object_mut().unwrap().remove(key);
        } else {
            args[key] = value;
        }
        args
    };
    let bow = json!({ "outer": [at("b0", 0, 0), at("b1", 1000, 1000), at("b2", 1000, 0),
                                at("b3", 0, 1000)] });
    let outside = json!({ "outer": rectangle(1000, 1000)["outer"],
                          "holes": [[at("x0", 2000, 2000), at("x1", 3000, 2000),
                                     at("x2", 3000, 3000)]] });
    let same = json!({ "outer": [at("s0", 0, 0), at("s0", 1000, 0), at("s2", 0, 1000)] });
    for (args, words) in [
        (with("type", json!("T-none")), "no type has id T-none"),
        (
            with("type", json!("T-door")),
            "an instance of category 500 cannot take a type of category 300",
        ),
        (
            with("level", Value::Null),
            "A floor stands on a level: this command needs a level.",
        ),
        (
            with("level", json!("L-none")),
            "There is no level L-none in this model.",
        ),
        (
            with("element", json!("F-1")),
            "That element already exists.",
        ),
        (
            with(
                "boundary",
                json!({ "outer": [at("t0", 0, 0), at("t1", 1000, 0)] }),
            ),
            "F-9's boundary: the outer loop has 2 edges; a loop needs at least three",
        ),
        (
            with("boundary", outside),
            "F-9's boundary: hole 0 is outside the outer loop",
        ),
        (
            with("boundary", same),
            "F-9's boundary: two edges of the floor are both s0",
        ),
        (
            with("boundary", Value::Null),
            "This command needs a boundary.",
        ),
    ] {
        let refused = stack.edit("floor.create", args).await.unwrap_err();
        assert_eq!(refused, words);
    }
    let refused = stack
        .edit("floor.create", with("boundary", bow))
        .await
        .unwrap_err();
    assert!(
        refused.starts_with("F-9's boundary: the outer loop crosses or touches itself where edges"),
        "{refused}"
    );
    let typed = json!({ "outer": [{ "at": ["0", "0"] }, { "at": ["two", "0"] },
                                  { "at": ["0", "1"] }] });
    let refused = stack
        .edit("floor.create", with("boundary", typed))
        .await
        .unwrap_err();
    // Text that is no length is refused in construct-levels' words.
    let words = construct_levels::parse_length("two", &construct_params::Units::default())
        .unwrap_err()
        .to_string();
    assert_eq!(refused, words);
    assert!(stack.record("F-9").await.is_none());

    // Corners without IDs take the default ones.
    let plain = json!({ "outer": [{ "at": ["0", "0"] }, { "at": ["1 m", "0"] },
                                  { "at": ["1 m", "1 m"] }] });
    stack
        .edit("floor.create", with("boundary", plain))
        .await
        .unwrap();
    let defaulted = boundary_of(&stack.record("F-9").await.unwrap().recipe).unwrap();
    let ids: Vec<&str> = defaulted.outer().iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["o0", "o1", "o2"]);

    // The generic element commands do not go behind the floor's own.
    let recipe = floor.recipe.clone();
    for (cmd, args, words) in [
        (
            "element.create",
            json!({ "element": "F-x", "kind": "floor", "placement": { "x": 0, "y": 0, "z": 0 },
                    "recipe": recipe }),
            "A floor is made with floor.create, which checks it as a floor.",
        ),
        (
            "element.set",
            json!({ "element": "F-1", "recipe": recipe }),
            "First floor's boundary, slope and slab edges are changed with floor.boundary, floor.dimension, floor.slope or floor.edge, which check it as a floor.",
        ),
    ] {
        let refused = stack.edit(cmd, args).await.unwrap_err();
        assert_eq!(refused, words, "{cmd}");
    }
    stack
        .edit(
            "element.set",
            json!({ "element": "F-1", "name": "Level one" }),
        )
        .await
        .unwrap();
}

/// Piece A103: corners off whole millimetres that leave half a square step, as a real model's
/// often do, make a floor like any other: taken, built, and its area exact to the half step,
/// stored in its one spelling.
#[tokio::test]
async fn a_floor_whose_corners_leave_half_a_square_step_is_drawn_and_built() {
    let stack = Stack::new().await;
    two_levels(&stack).await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    // One grid step is 0.00015625 mm: legs of 1000 mm and one step are 6,400,001 steps, an odd
    // number, so the triangle is 20,480,006,400,000.5 square steps.
    let leg = "1000.00015625";
    let boundary = json!({ "outer": [
        { "id": "t0", "at": ["0", "0"] },
        { "id": "t1", "at": [leg, "0"] },
        { "id": "t2", "at": ["0", leg] },
    ] });
    stack
        .edit("floor.create", create("F-h", CONCRETE, &boundary))
        .await
        .unwrap();
    let floor = stack.record("F-h").await.unwrap();
    let area = construct_slabs::area(&boundary_of(&floor.recipe).unwrap()).unwrap();
    assert_eq!(
        area,
        construct_params::Area::from_half_square_steps(6_400_001 * 6_400_001)
    );
    assert_eq!(
        construct_params::Value::Area(area).stored(),
        "area:q0:20480006400000.5"
    );
    assert!(stack.bounds("F-h").await.is_ok(), "it builds");
}

/// A floor's boundary is changed by its own command: built again to the new one, its edges' IDs
/// its sides' names; a boundary construct-slabs refuses and an element that is not a floor are
/// refused in words, and another person's claim turns it back.
#[tokio::test]
async fn a_floors_boundary_is_changed_by_its_own_command() {
    let stack = Stack::new().await;
    two_levels(&stack).await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    stack
        .edit("floor.create", create("F-1", CONCRETE, &l_with_hole()))
        .await
        .unwrap();
    stack
        .edit(
            "floor.boundary",
            json!({ "element": "F-1", "boundary": rectangle(4000, 3000) }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -200], [4000, 3000, 0]))
    );
    let BuiltResult::Shape { names, .. } = stack.built("F-1").await.result else {
        panic!("F-1 builds");
    };
    let roles: Vec<&str> = names.iter().map(|n| n.role.as_str()).collect();
    assert_eq!(
        roles,
        ["top", "bottom", "side.r0", "side.r1", "side.r2", "side.r3"]
    );

    let crossing = json!({ "outer": rectangle(4000, 3000)["outer"],
                           "holes": [[at("k0", 3000, 1000), at("k1", 5000, 1000),
                                      at("k2", 5000, 2000)]] });
    let refused = stack
        .edit(
            "floor.boundary",
            json!({ "element": "F-1", "boundary": crossing }),
        )
        .await
        .unwrap_err();
    assert!(
        refused
            .starts_with("F-1's boundary: hole 0 crosses or touches the outer loop where its edge"),
        "{refused}"
    );
    stack
        .edit(
            "level.create",
            json!({ "level": "L-2", "name": "Second", "elevation": "6 m" }),
        )
        .await
        .unwrap();
    let refused = stack
        .edit(
            "floor.boundary",
            json!({ "element": "L-2", "boundary": rectangle(1000, 1000) }),
        )
        .await
        .unwrap_err();
    assert_eq!(refused, "Second is not a floor.");
    let refused = stack
        .edit(
            "floor.boundary",
            json!({ "element": "F-none", "boundary": rectangle(1000, 1000) }),
        )
        .await
        .unwrap_err();
    assert_eq!(refused, "That element no longer exists.");
    let refused = stack
        .edit_as(
            "ben",
            "floor.boundary",
            json!({ "element": "F-1", "boundary": rectangle(1000, 1000) }),
        )
        .await
        .unwrap_err();
    assert_eq!(refused, "anna is working on this.");
    stack.later();
    stack
        .edit_as(
            "ben",
            "floor.boundary",
            json!({ "element": "F-1", "boundary": rectangle(1000, 1000) }),
        )
        .await
        .unwrap();
}

/// A line of sketch mode's sketch as the floor commands take it: its ID and its two ends, in
/// millimetres as typed text.
fn sketch_line(id: &str, from: (i64, i64), to: (i64, i64)) -> Value {
    json!({ "id": id, "from": [from.0.to_string(), from.1.to_string()],
            "to": [to.0.to_string(), to.1.to_string()] })
}

/// A floor drawn in sketch mode (piece A244): its loose lines in any order and either way round
/// make its outline, each side face named by its line; a sketch that makes none is refused in the
/// other program's own words alone, and so is a changed outline; nothing is written.
#[tokio::test]
async fn a_floor_is_made_and_changed_from_sketch_modes_loose_lines() {
    let stack = Stack::new().await;
    two_levels(&stack).await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    let square = json!([
        sketch_line("s-top", (0, 3000), (4000, 3000)),
        sketch_line("s-bottom", (0, 0), (4000, 0)),
        sketch_line("s-left", (0, 0), (0, 3000)),
        sketch_line("s-right", (4000, 3000), (4000, 0)),
    ]);
    let args = json!({ "element": "F-1", "type": CONCRETE, "level": "L-1", "lines": square });
    stack.edit("floor.create", args).await.unwrap();
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -200], [4000, 3000, 0]))
    );
    let BuiltResult::Shape { names, .. } = stack.built("F-1").await.result else {
        panic!("F-1 builds");
    };
    let mut roles: Vec<&str> = names.iter().map(|n| n.role.as_str()).collect();
    roles.sort_unstable();
    assert_eq!(
        roles,
        [
            "bottom",
            "side.s-bottom",
            "side.s-left",
            "side.s-right",
            "side.s-top",
            "top"
        ]
    );

    let before = stack.rows("piece").await;
    let open = json!([
        sketch_line("o-1", (0, 0), (2000, 0)),
        sketch_line("o-2", (2000, 0), (2000, 2000)),
        sketch_line("o-3", (2000, 2000), (0, 2000)),
    ]);
    for (args, words) in [
        (
            json!({ "element": "F-2", "type": CONCRETE, "level": "L-1", "lines": open }),
            "Lines must be in closed loops. The highlighted lines are open on one end.",
        ),
        (
            json!({ "element": "F-2", "type": CONCRETE, "level": "L-1", "lines": [] }),
            "Sketch is empty.",
        ),
        (
            json!({ "element": "F-2", "type": CONCRETE, "level": "L-1", "lines": square,
                    "boundary": rectangle(1000, 1000) }),
            "A floor's outline is its loops (`boundary`) or its sketch's lines (`lines`), not both.",
        ),
    ] {
        let refused = stack.edit("floor.create", args).await.unwrap_err();
        assert_eq!(refused, words);
    }
    let crossing = json!([
        sketch_line("x-1", (0, 0), (2000, 2000)),
        sketch_line("x-2", (2000, 0), (0, 2000)),
        sketch_line("x-3", (0, 0), (2000, 0)),
        sketch_line("x-4", (0, 2000), (2000, 2000)),
    ]);
    let refused = stack
        .edit(
            "floor.boundary",
            json!({ "element": "F-1", "lines": crossing }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "Lines cannot intersect each other. The highlighted lines currently intersect."
    );
    assert_eq!(stack.rows("piece").await, before);

    let smaller = json!([
        sketch_line("t-1", (0, 0), (1000, 0)),
        sketch_line("t-2", (1000, 0), (1000, 1000)),
        sketch_line("t-3", (1000, 1000), (0, 1000)),
        sketch_line("t-4", (0, 1000), (0, 0)),
    ]);
    stack
        .edit(
            "floor.boundary",
            json!({ "element": "F-1", "lines": smaller }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -200], [1000, 1000, 0]))
    );
}

/// Runs a command, undoes it and redoes it: the undo puts every piece back as it was before the
/// command, and the redo as it was after.
async fn undone_and_redone(stack: &Stack, cmd: &str, args: Value) {
    let before = stack.rows("piece").await;
    stack
        .edit(cmd, args)
        .await
        .unwrap_or_else(|why| panic!("{cmd}: {why}"));
    let after = stack.rows("piece").await;
    assert_ne!(before, after, "{cmd} changed something");
    assert_eq!(
        stack.state("anna").await.undo.map(|step| step.cmd),
        Some(cmd.to_owned())
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.rows("piece").await, before, "{cmd} undone");
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(stack.rows("piece").await, after, "{cmd} redone");
}

#[tokio::test]
async fn every_floor_command_is_undone_and_redone() {
    let stack = Stack::new().await;
    two_levels(&stack).await;
    // The three default types in one entry; one undo takes back all three.
    undone_and_redone(&stack, "floor.defaults", json!({})).await;
    for (cmd, args) in [
        (
            "floor.type.create",
            json!({ "type": "F-own", "name": "Own", "layers": layers(TIMBER) }),
        ),
        ("floor.create", create("F-1", CONCRETE, &l_with_hole())),
        (
            "floor.boundary",
            json!({ "element": "F-1", "boundary": rectangle(4000, 3000) }),
        ),
        (
            "floor.type.layers",
            json!({ "type": CONCRETE, "layers": layers(SCREED) }),
        ),
        (
            "floor.type.rename",
            json!({ "type": CONCRETE, "name": "Renamed" }),
        ),
        (
            "floor.type.duplicate",
            json!({ "type": "F-own", "new": "F-copy", "name": "Copy" }),
        ),
        ("floor.type.delete", json!({ "type": "F-copy" })),
    ] {
        undone_and_redone(&stack, cmd, args).await;
    }
    // Undone back past drawing it, the floor is gone; past the defaults, so are they.
    for _ in 0..6 {
        stack.edit("edit.undo", json!({})).await.unwrap();
    }
    assert!(stack.record("F-1").await.is_none());
    assert!(stack.record(CONCRETE).await.is_some());
    stack.edit("edit.undo", json!({})).await.unwrap();
    stack.edit("edit.undo", json!({})).await.unwrap();
    for default in [CONCRETE, SCREED, TIMBER] {
        assert!(stack.record(default).await.is_none(), "{default}");
    }
}

#[tokio::test]
async fn replaying_the_log_from_empty_gives_the_same_bytes() {
    let stack = Stack::new().await;
    two_levels(&stack).await;
    for (cmd, args) in [
        ("floor.defaults", json!({})),
        ("floor.create", create("F-1", SCREED, &l_with_hole())),
        (
            "floor.create",
            json!({ "element": "F-2", "type": CONCRETE, "level": "L-g",
                    "boundary": rectangle(0, 3000) }),
        ),
        (
            "floor.create",
            json!({ "element": "F-3", "type": CONCRETE, "level": "L-g",
                    "boundary": rectangle(6000, 3000) }),
        ),
        (
            "floor.type.layers",
            json!({ "type": SCREED, "layers": layers(TIMBER) }),
        ),
        ("edit.undo", json!({})),
        (
            "floor.boundary",
            json!({ "element": "F-3", "boundary": rectangle(5000, 3000) }),
        ),
        ("floor.defaults", json!({})),
        (
            "level.elevation",
            json!({ "level": "L-1", "elevation": "2.95 m" }),
        ),
    ] {
        let _ = stack.edit(cmd, args).await;
    }
    stack.regen.catch_up(&i("p")).await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let head: u64 = read_row(&mut snapshot, &Scope::Project(i("p")).head())
        .await
        .unwrap()
        .unwrap();
    let entries = read_log(&mut snapshot, &Scope::Project(i("p")), 0, head)
        .await
        .unwrap();
    assert!(entries.iter().any(|entry| entry.failed.is_some()));

    let again = Stack::bare().await;
    for entry in &entries {
        again.clock.0.store(entry.orderer_ms, Ordering::SeqCst);
        let edit = Edit {
            person: entry.author.clone(),
            client: entry.client.clone(),
            counter: entry.counter,
            base: entry.base,
            target: entry.target.clone(),
            cmd: entry.cmd.clone(),
            args: entry.args.clone(),
            author_ms: entry.author_ms,
        };
        let _ = again.run(edit).await;
    }
    again.regen.catch_up(&i("p")).await.unwrap();
    for table in ["record", "piece"] {
        assert_eq!(again.rows(table).await, stack.rows(table).await, "{table}");
    }
    assert_eq!(again.derived().await, stack.derived().await);
    let mut replayed = again.store.snapshot().await.unwrap();
    let after = read_log(&mut replayed, &Scope::Project(i("p")), 0, head)
        .await
        .unwrap();
    assert_eq!(after, entries);
    // Built from empty, the derived rows are the same bytes.
    let incremental = stack.derived().await;
    stack.regen.rebuild(&i("p")).await.unwrap();
    assert_eq!(stack.derived().await, incremental);
}

/// A 4 m by 3 m floor `F-1` on First, of the 200 mm concrete type.
async fn plain_floor(stack: &Stack) {
    two_levels(stack).await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    stack
        .edit(
            "floor.create",
            create("F-1", CONCRETE, &rectangle(4000, 3000)),
        )
        .await
        .unwrap();
}

/// A slope falling 40 mm along x over the floor's 4 m.
fn fall() -> Value {
    json!({ "element": "F-1", "slope": { "tail": ["0", "0"], "head": ["4000", "0"],
                                         "at_tail": "0", "at_head": "-40 mm" } })
}

/// A 300 mm wide downturn 400 mm deep on edge `edge` of `F-1`.
fn downturn(edge: &str) -> Value {
    json!({ "element": "F-1", "edge": edge,
            "profile": { "kind": "downturn", "width": "300 mm", "depth": "400 mm" } })
}

/// A floor's slope is set, changed and cleared by its own commands, one step each; the floor is
/// built from it (its lowest point 40 mm down, and the type's 200 mm below that measured square
/// to the 1 in 100 slope, piece A113: 200.01 mm, so 240.01 mm, its box rounded outward to
/// 241 mm); a slope the builders cannot take, both ways of rising at once and none, are refused
/// in words and change nothing.
#[tokio::test]
async fn a_floors_slope_is_set_changed_and_cleared_by_its_own_commands() {
    let stack = Stack::new().await;
    plain_floor(&stack).await;
    let flat = stack.record("F-1").await.unwrap();
    assert_eq!(flat.recipe.op_version, 1);
    undone_and_redone(&stack, "floor.slope", fall()).await;
    let sloped = stack.record("F-1").await.unwrap();
    assert_eq!(sloped.recipe.op_version, 2);
    assert!(sloped.recipe.args.contains_key("slope"));
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -241], [4000, 3000, 0]))
    );

    // Changed: a gradient of 1 in 100 down along a 4 m arrow along x is 40 mm again.
    let gradient = json!({ "element": "F-1", "slope": { "tail": ["0", "0"], "head": ["4000", "0"],
                           "at_tail": "0", "gradient": { "rise": -1, "run": 100 } } });
    stack.edit("floor.slope", gradient).await.unwrap();
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -241], [4000, 3000, 0]))
    );
    // Cleared: the floor is its plain self again, byte for byte.
    undone_and_redone(&stack, "floor.slope.clear", json!({ "element": "F-1" })).await;
    assert_eq!(stack.record("F-1").await.unwrap(), flat);

    let slope = |tail: [&str; 2], head: [&str; 2], rest: Value| {
        let mut slope = json!({ "tail": tail, "head": head, "at_tail": "0" });
        slope
            .as_object_mut()
            .unwrap()
            .extend(rest.as_object().unwrap().clone());
        json!({ "element": "F-1", "slope": slope })
    };
    let before = stack.rows("piece").await;
    for (args, words) in [
        (
            slope(["0", "0"], ["0", "0"], json!({ "at_head": "-40 mm" })),
            "F-1's slope: ",
        ),
        (
            slope(
                ["0", "0"],
                ["3000", "1000"],
                json!({ "gradient": { "rise": 1, "run": 100 } }),
            ),
            "F-1's slope: ",
        ),
        (
            slope(
                ["0", "0"],
                ["4000", "0"],
                json!({ "at_head": "-40 mm", "gradient": { "rise": 1, "run": 100 } }),
            ),
            "F-1's slope: A slope is its height at the head or a rise over a run, not both.",
        ),
        (
            slope(["0", "0"], ["4000", "0"], json!({})),
            "F-1's slope: A slope needs its height at the head or a rise over a run.",
        ),
        (
            slope(
                ["0", "0"],
                ["4000", "0"],
                json!({ "gradient": { "rise": 1, "run": 0 } }),
            ),
            "F-1's slope: A slope's run cannot be zero.",
        ),
        (
            slope(["0", "x"], ["4000", "0"], json!({ "at_head": "1 mm" })),
            "F-1's slope: ",
        ),
        (
            json!({ "element": "F-1" }),
            "F-1's slope: This command needs a slope.",
        ),
        (
            json!({ "element": "L-1", "slope": fall()["slope"] }),
            "First is not a floor.",
        ),
        (
            json!({ "element": "F-none", "slope": fall()["slope"] }),
            "That element no longer exists.",
        ),
    ] {
        let refused = stack.edit("floor.slope", args.clone()).await.unwrap_err();
        assert!(refused.starts_with(words), "{args}: {refused}");
    }
    assert_eq!(
        stack.rows("piece").await,
        before,
        "a refusal changes nothing"
    );
}

/// Slab edges are added, changed and removed on chosen edges by their own commands, one step each,
/// and the floor is built from them (a downturn 400 mm below the 200 mm slab); a slope and slab
/// edges on one floor are refused both ways round; an edge the floor lacks, a profile that is not
/// one, an edge never added and a width that reaches the other side are refused in words.
#[tokio::test]
async fn slab_edges_are_added_changed_and_removed_by_their_own_commands() {
    let stack = Stack::new().await;
    plain_floor(&stack).await;
    undone_and_redone(&stack, "floor.edge", downturn("r0")).await;
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -600], [4000, 3000, 0]))
    );
    // Changed: the same edge, a thickened profile 500 mm deep.
    let thickened = json!({ "element": "F-1", "edge": "r0", "profile": { "kind": "thickened",
                            "width": "400 mm", "foot": "200 mm", "depth": "500 mm" } });
    undone_and_redone(&stack, "floor.edge", thickened).await;
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -700], [4000, 3000, 0]))
    );
    let shape = construct_slabs::shape_of(&stack.record("F-1").await.unwrap().recipe).unwrap();
    assert_eq!(shape.edges().len(), 1, "changed, not added");
    // A second, on the opposite side.
    stack.edit("floor.edge", downturn("r2")).await.unwrap();
    let shape = construct_slabs::shape_of(&stack.record("F-1").await.unwrap().recipe).unwrap();
    assert_eq!(shape.edges().len(), 2);
    // A slope on a floor with edges is refused by name.
    let refused = stack.edit("floor.slope", fall()).await.unwrap_err();
    assert!(refused.starts_with("F-1's slope: "), "{refused}");
    undone_and_redone(
        &stack,
        "floor.edge.remove",
        json!({ "element": "F-1", "edge": "r2" }),
    )
    .await;
    let shape = construct_slabs::shape_of(&stack.record("F-1").await.unwrap().recipe).unwrap();
    assert_eq!(shape.edges().len(), 1);
    stack
        .edit(
            "floor.edge.remove",
            json!({ "element": "F-1", "edge": "r0" }),
        )
        .await
        .unwrap();
    let shape = construct_slabs::shape_of(&stack.record("F-1").await.unwrap().recipe).unwrap();
    assert!(shape.is_plain(), "no edges left: a plain floor again");
    // Edges on a sloped floor, the other way round.
    stack.edit("floor.slope", fall()).await.unwrap();
    let refused = stack.edit("floor.edge", downturn("r0")).await.unwrap_err();
    assert!(refused.starts_with("F-1's slab edge: "), "{refused}");

    stack
        .edit("floor.slope.clear", json!({ "element": "F-1" }))
        .await
        .unwrap();
    let before = stack.rows("piece").await;
    let nonsense = |profile: Value| json!({ "element": "F-1", "edge": "r1", "profile": profile });
    for (args, words) in [
        (downturn("zz"), "F-1's slab edge: "),
        (
            nonsense(json!({ "kind": "ramp", "width": "300 mm", "depth": "400 mm" })),
            "F-1's slab edge: A slab edge is thickened or a downturn, not \"ramp\".",
        ),
        (
            nonsense(json!({ "kind": "thickened", "width": "300 mm", "depth": "400 mm" })),
            "F-1's slab edge: A thickened edge needs its foot.",
        ),
        (
            nonsense(
                json!({ "kind": "downturn", "width": "300 mm", "foot": "100 mm",
                             "depth": "400 mm" }),
            ),
            "F-1's slab edge: A downturn has a width and a depth, and no foot.",
        ),
        (
            nonsense(
                json!({ "kind": "thickened", "width": "300 mm", "foot": "400 mm",
                             "depth": "400 mm" }),
            ),
            "F-1's slab edge: ",
        ),
        (
            nonsense(json!({ "kind": "downturn", "width": "0", "depth": "400 mm" })),
            "F-1's slab edge: ",
        ),
        (
            nonsense(json!({ "kind": "downturn", "width": "4 m", "depth": "400 mm" })),
            "F-1's slab edge: ",
        ),
        (
            json!({ "element": "F-1", "edge": "r1" }),
            "F-1's slab edge: This command needs a profile.",
        ),
        (json!({ "element": "F-1" }), "This command needs an edge."),
    ] {
        let refused = stack.edit("floor.edge", args.clone()).await.unwrap_err();
        assert!(refused.starts_with(words), "{args}: {refused}");
    }
    let refused = stack
        .edit(
            "floor.edge.remove",
            json!({ "element": "F-1", "edge": "r1" }),
        )
        .await
        .unwrap_err();
    assert_eq!(refused, "F-1 has no slab edge on r1.");
    assert_eq!(stack.rows("piece").await, before);
}

/// The generic commands are no way round them: a floor's recipe set by `element.set`, and a
/// floor made by `element.create` with a shaped recipe, are refused naming the floor commands.
#[tokio::test]
async fn the_generic_commands_are_no_way_round_the_shape_commands() {
    let stack = Stack::new().await;
    plain_floor(&stack).await;
    stack.edit("floor.slope", fall()).await.unwrap();
    let shaped = stack.record("F-1").await.unwrap();
    let before = stack.rows("piece").await;
    let refused = stack
        .edit(
            "element.set",
            json!({ "element": "F-1", "recipe": shaped.recipe }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "F-1's boundary, slope and slab edges are changed with floor.boundary, floor.dimension, floor.slope or floor.edge, which check it as a floor."
    );
    let made = json!({ "element": "F-2", "kind": "floor", "name": "F-2", "level": 0,
                       "placement": { "x": 0, "y": 0, "z": 0 }, "recipe": shaped.recipe });
    let refused = stack.edit("element.create", made).await.unwrap_err();
    assert_eq!(
        refused,
        "A floor is made with floor.create, which checks it as a floor."
    );
    assert_eq!(stack.rows("piece").await, before);
}

/// A sketched outline: a rough four-sided sketch held square, its first corner fixed, 4 m along x
/// and 3 m up, is the 4 m by 3 m rectangle; `floor.dimension` changes the 3 m to 5 m and the
/// outline moves with every edge keeping its ID; a dimension that is none, a sketch the solver
/// cannot solve and a constraint of no kind are refused in words.
#[tokio::test]
async fn a_sketched_outline_is_made_from_a_sketch_and_changed_by_its_dimension() {
    let stack = Stack::new().await;
    two_levels(&stack).await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    let rough = |constraints: Value| {
        json!({ "outer": [at("s0", 0, 0), at("s1", 4100, 100), at("s2", 3900, 3100),
                          at("s3", -50, 2900)],
                "constraints": constraints })
    };
    let held = json!([
        { "kind": "fixed", "point": 0 },
        { "kind": "horizontal", "line": 0 },
        { "kind": "vertical", "line": 1 },
        { "kind": "horizontal", "line": 2 },
        { "kind": "vertical", "line": 3 },
        { "kind": "distance", "a": 0, "b": 1, "value": "4 m" },
        { "kind": "distance", "a": 1, "b": 2, "value": "3 m" },
    ]);
    let corners = |record: &Element| -> Vec<(String, i64, i64)> {
        let boundary = boundary_of(&record.recipe).unwrap();
        boundary
            .corners(construct_slabs::Ring::Outer)
            .unwrap()
            .into_iter()
            .map(|(id, at)| (id.to_string(), at.x / 6400, at.y / 6400))
            .collect()
    };
    undone_and_redone(
        &stack,
        "floor.create",
        create("F-1", CONCRETE, &rough(held.clone())),
    )
    .await;
    let floor = stack.record("F-1").await.unwrap();
    assert_eq!(
        corners(&floor),
        [
            ("s0".to_owned(), 0, 0),
            ("s1".to_owned(), 4000, 0),
            ("s2".to_owned(), 4000, 3000),
            ("s3".to_owned(), 0, 3000),
        ]
    );
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -200], [4000, 3000, 0]))
    );
    // The seventh constraint, 3 m, becomes 5 m.
    let wider = json!({ "element": "F-1", "constraint": 6, "value": "5 m" });
    undone_and_redone(&stack, "floor.dimension", wider).await;
    let floor = stack.record("F-1").await.unwrap();
    assert_eq!(
        corners(&floor),
        [
            ("s0".to_owned(), 0, 0),
            ("s1".to_owned(), 4000, 0),
            ("s2".to_owned(), 4000, 5000),
            ("s3".to_owned(), 0, 5000),
        ]
    );
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -200], [4000, 5000, 0]))
    );
    // A slope on it, then its dimension again: the slope stays, checked on the new outline.
    stack.edit("floor.slope", fall()).await.unwrap();
    let back = json!({ "element": "F-1", "constraint": 6, "value": "3 m" });
    stack.edit("floor.dimension", back).await.unwrap();
    let shape = construct_slabs::shape_of(&stack.record("F-1").await.unwrap().recipe).unwrap();
    assert!(shape.slope().is_some());

    let before = stack.rows("piece").await;
    for (args, words) in [
        (
            json!({ "element": "F-1", "constraint": 0, "value": "1 m" }),
            "F-1's boundary: constraint 0 of the floor's sketch is not a dimension to change",
        ),
        (
            json!({ "element": "F-1", "constraint": 99, "value": "1 m" }),
            "F-1's boundary: constraint 99 of the floor's sketch is not a dimension to change",
        ),
        (
            json!({ "element": "F-1", "constraint": 6 }),
            "F-1's boundary: This command needs a length.",
        ),
        (
            json!({ "element": "F-1", "value": "1 m" }),
            "F-1's boundary: This command needs a constraint.",
        ),
        (
            json!({ "element": "L-1", "constraint": 6, "value": "1 m" }),
            "First is not a floor.",
        ),
    ] {
        let refused = stack
            .edit("floor.dimension", args.clone())
            .await
            .unwrap_err();
        assert!(refused.starts_with(words), "{args}: {refused}");
    }
    assert_eq!(stack.rows("piece").await, before);
    // A sketch the solver cannot solve (two distances that cannot both hold) is refused with the
    // solver's reason; so is a constraint of a kind there is none of.
    let mut conflicting = held.as_array().unwrap().clone();
    conflicting.push(json!({ "kind": "distance", "a": 0, "b": 1, "value": "3 m" }));
    let refused = stack
        .edit(
            "floor.create",
            create("F-2", CONCRETE, &rough(json!(conflicting))),
        )
        .await
        .unwrap_err();
    assert!(
        refused.starts_with("F-2's boundary: the floor's sketch cannot be solved"),
        "{refused}"
    );
    let refused = stack
        .edit(
            "floor.create",
            create("F-2", CONCRETE, &rough(json!([{ "kind": "wobbly" }]))),
        )
        .await
        .unwrap_err();
    assert!(refused.starts_with("F-2's boundary: "), "{refused}");
    assert!(stack.record("F-2").await.is_none());
}

/// A slope arrow drawn in sketch mode (piece A247; construct-standard 04, F): sent with the
/// sketch's lines, `floor.create` makes the floor sloped in its one step, and `floor.boundary`
/// takes the sketch's arrow as the floor's slope, or clears it when the sketch has none; a slope
/// with loops rather than lines is refused; nothing refused is written.
#[tokio::test]
async fn a_sketchs_slope_arrow_slopes_the_floor_it_makes_or_edits() {
    let stack = Stack::new().await;
    two_levels(&stack).await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    let square = json!([
        sketch_line("s-1", (0, 0), (4000, 0)),
        sketch_line("s-2", (4000, 0), (4000, 3000)),
        sketch_line("s-3", (4000, 3000), (0, 3000)),
        sketch_line("s-4", (0, 3000), (0, 0)),
    ]);
    let fall =
        json!({ "tail": ["0", "0"], "head": ["4000", "0"], "at_tail": "0", "at_head": "-40 mm" });
    let args = json!({ "element": "F-1", "type": CONCRETE, "level": "L-1", "lines": square,
                       "slope": fall });
    stack.edit("floor.create", args).await.unwrap();
    let sloped = stack.record("F-1").await.unwrap();
    assert!(sloped.recipe.args.contains_key("slope"));
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -241], [4000, 3000, 0]))
    );

    // Edit Boundary with the arrow kept: still sloped; without it: flat.
    let kept = json!({ "element": "F-1", "lines": square, "slope": fall });
    stack.edit("floor.boundary", kept).await.unwrap();
    assert!(
        stack
            .record("F-1")
            .await
            .unwrap()
            .recipe
            .args
            .contains_key("slope")
    );
    stack
        .edit(
            "floor.boundary",
            json!({ "element": "F-1", "lines": square }),
        )
        .await
        .unwrap();
    assert!(
        !stack
            .record("F-1")
            .await
            .unwrap()
            .recipe
            .args
            .contains_key("slope")
    );
    assert_eq!(
        stack.bounds("F-1").await,
        Ok(([0, 0, -200], [4000, 3000, 0]))
    );

    let before = stack.rows("piece").await;
    let refused = stack
        .edit(
            "floor.boundary",
            json!({ "element": "F-1", "boundary": rectangle(4000, 3000), "slope": fall }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "A slope comes with a sketch's lines (`lines`), or by floor.slope."
    );
    let both = json!({ "tail": ["0", "0"], "head": ["4000", "0"], "at_tail": "0",
                       "at_head": "-40 mm", "gradient": { "rise": -1, "run": 100 } });
    let refused = stack
        .edit(
            "floor.create",
            json!({ "element": "F-2", "type": CONCRETE, "level": "L-1", "lines": square,
                    "slope": both }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "F-2's slope: A slope is its height at the head or a rise over a run, not both."
    );
    assert_eq!(stack.rows("piece").await, before);
}

/// Floors whose solids share some volume are each pair a `floor.overlap` warning, in the other
/// program's words, whatever their levels (piece A249; construct-standard 04, K, its cases read
/// 12 Dec 2026): overlapping in plan at one height, 1 mm of shared thickness, and on another
/// level at the same height are; heights apart, a top touching an underside, and sharing only an
/// edge are not; a floor sloped down into the one below becomes one, and so does one whose middle
/// is lowered into it by shape editing; a floor whose type has a variable screed keeps its
/// underside flat where its top is raised, so it is one while that underside is in the other.
#[tokio::test]
async fn floors_whose_solids_share_volume_are_a_warning() {
    let stack = Stack::new().await;
    two_levels(&stack).await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    let rect = |x0: i64, y0: i64, x1: i64, y1: i64| json!({ "outer": [at("r0", x0, y0), at("r1", x1, y0), at("r2", x1, y1), at("r3", x0, y1)] });
    let floor = |id: &str, level: &str, offset: &str, boundary: Value| json!({ "element": id, "type": CONCRETE, "level": level, "offset": offset, "boundary": boundary });
    // Concrete 200: a floor at offset 0 runs from 0 down to -200 below its level.
    let pairs = [
        ("F-a", "L-1", "0", 0, true),
        ("F-b", "L-1", "3000 mm", 20_000, false),
        ("F-c", "L-1", "-200 mm", 40_000, false),
        ("F-d", "L-1", "-199 mm", 60_000, true),
        ("F-e", "L-g", "3 m", 80_000, true),
    ];
    for (id, level, offset, x, _) in pairs {
        let first = floor(&format!("{id}1"), "L-1", "0", rect(x, 0, x + 4000, 3000));
        stack.edit("floor.create", first).await.unwrap();
        let second = floor(
            &format!("{id}2"),
            level,
            offset,
            rect(x + 2000, 1000, x + 6000, 4000),
        );
        stack.edit("floor.create", second).await.unwrap();
    }
    // Side by side, sharing the edge at x 104000.
    stack
        .edit(
            "floor.create",
            floor("F-f1", "L-1", "0", rect(100_000, 0, 104_000, 3000)),
        )
        .await
        .unwrap();
    stack
        .edit(
            "floor.create",
            floor("F-f2", "L-1", "0", rect(104_000, 0, 106_000, 3000)),
        )
        .await
        .unwrap();
    // Over one another 1 m apart, then the upper sloped down 1 m along x.
    stack
        .edit(
            "floor.create",
            floor("F-g1", "L-1", "0", rect(120_000, 0, 124_000, 3000)),
        )
        .await
        .unwrap();
    stack
        .edit(
            "floor.create",
            floor("F-g2", "L-1", "1000 mm", rect(120_000, 0, 124_000, 3000)),
        )
        .await
        .unwrap();

    let warnings = |stack: &Stack| {
        let store = stack.store.clone();
        async move {
            let mut snapshot = store.snapshot().await.unwrap();
            construct_api::cloud::warnings::read_warnings(&mut snapshot, &i("p"), &i(DOCUMENT))
                .await
                .unwrap()
                .warnings
                .into_iter()
                .filter(|w| w.kind == "floor.overlap")
                .map(|w| (w.identity, w.severity, w.words))
                .collect::<Vec<_>>()
        }
    };
    let expected = |ids: &[&str]| {
        ids.iter()
            .map(|id| {
                (
                    format!("floor.overlap|{id}1|{id}2"),
                    "warning",
                    "Highlighted floors overlap.".to_owned(),
                )
            })
            .collect::<Vec<_>>()
    };
    let warned: Vec<&str> = pairs.iter().filter(|p| p.4).map(|p| p.0).collect();
    assert_eq!(warnings(&stack).await, expected(&warned));

    let slope = json!({ "element": "F-g2", "slope": { "tail": ["120000", "0"], "head": ["124000", "0"],
                                                       "at_tail": "0", "at_head": "-1000 mm" } });
    stack.edit("floor.slope", slope).await.unwrap();
    let mut now = warned.clone();
    now.push("F-g");
    assert_eq!(warnings(&stack).await, expected(&now));

    // Shape-edited, every layer following the top: the upper's middle lowered 1 m into the lower.
    stack
        .edit(
            "floor.create",
            floor("F-h1", "L-1", "0", rect(140_000, 0, 144_000, 3000)),
        )
        .await
        .unwrap();
    stack
        .edit(
            "floor.create",
            floor("F-h2", "L-1", "1000 mm", rect(140_000, 0, 144_000, 3000)),
        )
        .await
        .unwrap();
    assert_eq!(warnings(&stack).await, expected(&now));
    let lowered =
        json!({ "element": "F-h2", "point": "m", "at": ["142000", "1500"], "height": "-1000 mm" });
    stack.edit("floor.shape.point", lowered).await.unwrap();
    now.push("F-h");
    assert_eq!(warnings(&stack).await, expected(&now));

    // Its screed variable, a floor 350 above raised 300 in its middle: its underside stays 150 +
    // 50 below its tied height, 3150, under the lower one's top at 3300 (offset 300).
    let screed = "floor-concrete-150-screed-50";
    let floors = default_floors().unwrap();
    let ty = floors.iter().find(|floor| floor.id == screed).unwrap();
    let layers: Vec<Value> = ty
        .layers
        .layers()
        .iter()
        .enumerate()
        .map(|(at, layer)| {
            let mut sent = json!({ "function": layer.function, "thickness": layer.thickness.to_string(),
                                   "material": layer.material.as_str() });
            if at == 0 {
                sent["variable"] = json!(true);
            }
            sent
        })
        .collect();
    stack
        .edit(
            "floor.type.layers",
            json!({ "type": screed, "layers": layers }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "floor.create",
            floor("F-i1", "L-1", "300 mm", rect(160_000, 0, 164_000, 3000)),
        )
        .await
        .unwrap();
    let upper = json!({ "element": "F-i2", "type": screed, "level": "L-1", "offset": "350 mm",
                        "boundary": rect(160_000, 0, 164_000, 3000) });
    stack.edit("floor.create", upper).await.unwrap();
    let raised =
        json!({ "element": "F-i2", "point": "m", "at": ["162000", "1500"], "height": "300 mm" });
    stack.edit("floor.shape.point", raised).await.unwrap();
    now.push("F-i");
    assert_eq!(warnings(&stack).await, expected(&now));
}

/// A floor type's core (piece A250): the floor types read it as `{"top","bottom"}`, its structure
/// layers' unless the type says otherwise; `floor.type.layers` moves it with `core`, one undo
/// step, and refuses a core with no layer or past the last layer in construct-slabs' words.
#[tokio::test]
async fn a_floor_types_core_is_read_and_moved() {
    let stack = Stack::new().await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    let core_of = |stack: &Stack, id: &'static str| {
        let store = stack.store.clone();
        async move {
            let mut snapshot = store.snapshot().await.unwrap();
            construct_api::cloud::floors::read_floor_types(&mut snapshot, &i("p"), &i(DOCUMENT))
                .await
                .unwrap()
                .unwrap()
                .types
                .into_iter()
                .find(|ty| ty.id == id)
                .unwrap()
                .core
        }
    };
    let screed = "floor-concrete-150-screed-50";
    assert_eq!(
        core_of(&stack, CONCRETE).await,
        json!({ "top": 0, "bottom": 1 })
    );
    assert_eq!(
        core_of(&stack, screed).await,
        json!({ "top": 1, "bottom": 2 })
    );
    let layers = json!([
        { "function": "finish", "thickness": "50 mm", "material": "screed-cement" },
        { "function": "structure", "thickness": "150 mm", "material": "concrete-regular" }
    ]);
    undone_and_redone(
        &stack,
        "floor.type.layers",
        json!({ "type": screed, "layers": layers, "core": { "top": 0, "bottom": 2 } }),
    )
    .await;
    assert_eq!(
        core_of(&stack, screed).await,
        json!({ "top": 0, "bottom": 2 })
    );
    let refused = |core: Value| json!({ "type": screed, "layers": layers, "core": core });
    assert_eq!(
        stack
            .edit(
                "floor.type.layers",
                refused(json!({ "top": 1, "bottom": 1 }))
            )
            .await
            .unwrap_err(),
        "the core's top boundary (1) is not above its bottom boundary (1), so the core holds no layer"
    );
    assert_eq!(
        stack
            .edit(
                "floor.type.layers",
                refused(json!({ "top": 0, "bottom": 3 }))
            )
            .await
            .unwrap_err(),
        "a core boundary below layer 3 lies past the last of the 2 layers"
    );
    assert!(
        stack
            .edit("floor.type.layers", refused(json!({ "top": 0 })))
            .await
            .is_err()
    );
}

/// A floor type's layer flags and its structural deck (piece A300): `floor.type.layers` keeps each
/// layer's Wraps tick and which layer gives the structural material (one undo step), the listing
/// gives them back, and the rules are construct-slabs' words: a core layer cannot wrap, a layer
/// outside the core cannot give the structural material, two cannot. A type sent with no
/// Structural Material tick keeps the layer its core gives; one sent with every tick off gives
/// none. A structural deck may be 0 thick.
#[tokio::test]
async fn a_floor_layers_own_flags_and_a_structural_deck() {
    let stack = Stack::new().await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    let listed = |stack: &Stack, id: &'static str| {
        let store = stack.store.clone();
        async move {
            let mut snapshot = store.snapshot().await.unwrap();
            construct_api::cloud::floors::read_floor_types(&mut snapshot, &i("p"), &i(DOCUMENT))
                .await
                .unwrap()
                .unwrap()
                .types
                .into_iter()
                .find(|ty| ty.id == id)
                .unwrap()
                .layers
        }
    };
    let ty = "floor-concrete-150-screed-50";
    // The default: its one structure layer gives the structural material; nothing wraps.
    assert_eq!(
        listed(&stack, ty).await,
        json!([
            { "function": "finish", "thickness": "50 mm", "material": "screed-cement" },
            { "function": "structure", "thickness": "150 mm", "material": "concrete-regular", "structural": true }
        ])
    );
    let three = |wraps: bool, structural: [bool; 3]| {
        json!({ "type": ty, "layers": [
            { "function": "finish", "thickness": "50 mm", "material": "screed-cement", "wraps": wraps, "structural": structural[0] },
            { "function": "structure", "thickness": "100 mm", "material": "concrete-regular", "structural": structural[1] },
            { "function": "structure", "thickness": "50 mm", "material": "concrete-regular", "structural": structural[2] }
        ] })
    };
    // The finish above the core wraps and the second core layer gives the structural material.
    undone_and_redone(&stack, "floor.type.layers", three(true, [false, false, true])).await;
    assert_eq!(
        listed(&stack, ty).await,
        json!([
            { "function": "finish", "thickness": "50 mm", "material": "screed-cement", "wraps": true },
            { "function": "structure", "thickness": "100 mm", "material": "concrete-regular" },
            { "function": "structure", "thickness": "50 mm", "material": "concrete-regular", "structural": true }
        ])
    );
    // Every tick off: no layer gives it.
    stack.edit("floor.type.layers", three(false, [false; 3])).await.unwrap();
    let none = listed(&stack, ty).await;
    assert!(
        none.as_array().unwrap().iter().all(|layer| layer.get("structural").is_none()),
        "{none}"
    );
    // No tick sent at all: the core's first structure layer gives it.
    stack
        .edit(
            "floor.type.layers",
            json!({ "type": ty, "layers": [
                { "function": "finish", "thickness": "50 mm", "material": "screed-cement" },
                { "function": "structure", "thickness": "150 mm", "material": "concrete-regular" }
            ] }),
        )
        .await
        .unwrap();
    assert_eq!(listed(&stack, ty).await[1]["structural"], json!(true));
    // The refusals.
    let core_wraps = json!({ "type": ty, "layers": [
        { "function": "finish", "thickness": "50 mm", "material": "screed-cement" },
        { "function": "structure", "thickness": "150 mm", "material": "concrete-regular", "wraps": true }
    ] });
    assert_eq!(
        stack.edit("floor.type.layers", core_wraps).await.unwrap_err(),
        "layer 1 is in the core and so cannot wrap"
    );
    assert_eq!(
        stack
            .edit("floor.type.layers", three(false, [true, false, false]))
            .await
            .unwrap_err(),
        "layer 0 is outside the core and so cannot give the structural material"
    );
    assert_eq!(
        stack
            .edit("floor.type.layers", three(false, [false, true, true]))
            .await
            .unwrap_err(),
        "layers 1 and 2 both give the structural material; one at most may"
    );
    // A deck at 0 under the concrete, in the core, as the default deck type's.
    let deck = json!({ "type": "ft-deck", "name": "Concrete on deck", "layers": [
        { "function": "structure", "thickness": "210 mm", "material": "concrete-regular" },
        { "function": "structural_deck", "thickness": "0 mm", "material": "concrete-regular" }
    ] });
    stack.edit("floor.type.create", deck).await.unwrap();
    assert_eq!(
        listed(&stack, "ft-deck").await[1],
        json!({ "function": "structural_deck", "thickness": "0 mm", "material": "concrete-regular" })
    );
}
