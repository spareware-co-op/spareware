//! Wall types and layered walls through the edit log, on the test store: a wall type made with
//! the wall parameters defined and bound once, in the same entry; a wall drawn between two points
//! of a chosen type, tied to levels, as the builders take it; a type edit building its walls
//! again, a door hosted on a drawn wall and following it; every refusal in words; undo and redo
//! of every wall command; and the log replayed from empty to the same bytes.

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
use construct_api::cloud::{Access, ProjectCommands, walls};
use construct_categories::WALLS;
use construct_model::element::Element;
use construct_model::geometry::{Built, Edition, Geometry, GeometryError, Hosted, Recipe};
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Team};
use construct_regen::parameters::{self as records, Context};
use construct_regen::regenerator::Regenerator;
use construct_regen::stand_in::Boxes;
use construct_types::ElementType;
use construct_walls::{Assembly, Extends, FLIPPED, LOCATION_LINE, assembly_of, default_walls};
use kit_core::Id;
use kit_ops::{Decider, Edit, Question, sha256_hex};
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Place as StorePlace, Reader, Scope, Txn, read_row, to_row};
use kit_sync::{Clock, Orderers, Reply, read_log};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const DOCUMENT: &str = "doc";
/// How long a claim lasts here, as the server's setting would.
const CLAIM_MS: u64 = 30_000;
const PARTITION: &str = "wall-partition-stud-90";
const CONCRETE: &str = "wall-concrete-200";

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

/// The stand-in, on its own edition, except that a host built with what is hosted on it lists
/// each hosted element's key and where it sits in the host's frame.
struct Cutter;

impl Geometry for Cutter {
    fn edition(&self) -> Edition {
        Boxes.edition()
    }

    fn build(&self, recipe: &Recipe) -> Result<Built, GeometryError> {
        Boxes.build(recipe)
    }

    fn build_hosting(&self, host: &Recipe, hosted: &[Hosted<'_>]) -> Result<Built, GeometryError> {
        let mut built = Boxes.build(host)?;
        let cuts: Vec<Value> = hosted
            .iter()
            .map(|h| json!({ "key": h.key, "at": [h.at.x, h.at.y, h.at.z] }))
            .collect();
        built.body = serde_json::to_vec(&json!({ "cut": cuts })).unwrap();
        Ok(built)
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
        let geometry: Arc<dyn Geometry> = Arc::new(Cutter);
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
    async fn wall_type(&self, id: &str) -> ElementType {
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

    /// Where each door sat in a wall it was built with.
    async fn cuts(&self, id: &str) -> Vec<(String, [i64; 3])> {
        let BuiltResult::Shape { body, .. } = self.built(id).await.result else {
            panic!("{id} did not build");
        };
        let place = Place::Body {
            project: i("p"),
            id: body.clone(),
        };
        let mut snapshot = self.store.snapshot().await.unwrap();
        let stored = read_row(&mut snapshot, &place.key())
            .await
            .unwrap()
            .unwrap();
        let bytes = self.regen.read_bytes(&stored, &body).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        body["cut"]
            .as_array()
            .map(|cuts| {
                cuts.iter()
                    .map(|c| {
                        let at = |n: usize| c["at"][n].as_i64().unwrap();
                        (c["key"].as_str().unwrap().to_owned(), [at(0), at(1), at(2)])
                    })
                    .collect()
            })
            .unwrap_or_default()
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

/// A default wall type's layers and core, as `wall.type.create` and `wall.type.layers` take them.
fn layers_of(default: &str) -> Value {
    let walls = default_walls().unwrap();
    let wall = walls.iter().find(|wall| wall.id == default).unwrap();
    sent(&wall.assembly)
}

/// Layers and a core as a person sends them: each thickness as typed text.
fn sent(assembly: &Assembly) -> Value {
    let layers: Vec<Value> = assembly
        .layers()
        .iter()
        .map(|layer| {
            json!({ "function": layer.function, "thickness": layer.thickness.to_string(),
                    "material": layer.material.as_str(), "wraps": layer.wraps })
        })
        .collect();
    json!({
        "core": {
            "exterior": assembly.boundary(construct_walls::Side::Exterior),
            "interior": assembly.boundary(construct_walls::Side::Interior),
        },
        "layers": layers,
    })
}

/// `wall.type.create`'s arguments for the default wall type `default`, under its own ID.
fn wall_type(default: &str) -> Value {
    let walls = default_walls().unwrap();
    let wall = walls.iter().find(|wall| wall.id == default).unwrap();
    json!({ "type": default, "name": wall.name, "assembly": layers_of(default) })
}

/// A walls type without layers under `id`, as a document made before `type.create` of a walls type
/// was refused holds one: its record and pointer as `type.create` wrote them then.
async fn an_older_plain_type(stack: &Stack, id: &str) {
    let context = stack.context().await;
    let record = ElementType::new(i(id), "Plain", WALLS, &context.categories)
        .unwrap()
        .to_record(&i(DOCUMENT));
    let bytes = to_row(&record).unwrap();
    let hash = Id::parse(&sha256_hex(&bytes)).unwrap();
    let mut txn = stack.store.begin().await.unwrap();
    let at = StorePlace::Record {
        project: i("p"),
        hash: hash.clone(),
    };
    txn.put(at.key(), bytes).await.unwrap();
    let pointer = StorePlace::Piece {
        project: i("p"),
        document: i(DOCUMENT),
        piece: i(id),
    };
    txn.put(pointer.key(), to_row(&hash.as_str()).unwrap())
        .await
        .unwrap();
    txn.commit().await.unwrap();
}

/// Ground at 0 and First at 3 m.
async fn two_levels(stack: &Stack) {
    for (id, name, elevation) in [("L-g", "Ground", "0"), ("L-1", "First", "3 m")] {
        let args = json!({ "level": id, "name": name, "elevation": elevation });
        stack.edit("level.create", args).await.unwrap();
    }
}

/// `wall.draw`'s arguments: wall `id` of type `ty` from `start` to `end`, on Ground, its top on
/// First.
fn draw(id: &str, ty: &str, start: [&str; 2], end: [&str; 2]) -> Value {
    json!({ "element": id, "type": ty, "start": start, "end": end, "level": "L-g", "top": "L-1" })
}

/// Two levels, the partition, and `W-1` of it along x from 0 to 4 m, Ground to First.
async fn a_partition(stack: &Stack) {
    two_levels(stack).await;
    stack
        .edit("wall.type.create", wall_type(PARTITION))
        .await
        .unwrap();
    stack
        .edit(
            "wall.draw",
            draw("W-1", PARTITION, ["0", "0"], ["4 m", "0"]),
        )
        .await
        .unwrap();
}

/// The first wall type defines the two wall parameters in the document's table and binds them to
/// walls, in the same entry, and a walls type already there lists them from then on; the type
/// holds its layers in its wall block and lists both. A second wall type leaves the table as it
/// is. A table that holds either ID as another parameter, layers construct-walls refuses, a name
/// taken and an ID taken are each refused in words.
#[tokio::test]
async fn a_wall_type_is_made_with_the_wall_parameters_once() {
    let stack = Stack::new().await;
    an_older_plain_type(&stack, "T-plain").await;
    assert!(stack.record("parameters").await.is_none());
    stack
        .edit("wall.type.create", wall_type(PARTITION))
        .await
        .unwrap();
    let context = stack.context().await;
    for parameter in [LOCATION_LINE, FLIPPED] {
        let (_, categories) = context.table.binding(&i(parameter)).unwrap();
        assert_eq!(categories, [WALLS], "{parameter}");
    }
    let partition = stack.wall_type(PARTITION).await;
    assert_eq!(
        assembly_of(&partition).unwrap(),
        default_walls().unwrap()[0].assembly
    );
    assert!(partition.has(&i(LOCATION_LINE)) && partition.has(&i(FLIPPED)));
    let plain = stack.wall_type("T-plain").await;
    assert!(plain.has(&i(LOCATION_LINE)) && plain.has(&i(FLIPPED)));
    assert!(plain.system().is_none(), "a plain type stays plain");

    let table = stack.record("parameters").await;
    stack
        .edit("wall.type.create", wall_type(CONCRETE))
        .await
        .unwrap();
    assert_eq!(stack.record("parameters").await, table);
    assert_eq!(
        assembly_of(&stack.wall_type(CONCRETE).await).unwrap(),
        default_walls().unwrap()[1].assembly
    );

    let mut taken = wall_type(CONCRETE);
    taken["type"] = json!("T-2");
    let refused = stack.edit("wall.type.create", taken).await.unwrap_err();
    assert_eq!(
        refused,
        "category 100 already has a type named \"Concrete 200\""
    );
    let refused = stack
        .edit("wall.type.create", wall_type(CONCRETE))
        .await
        .unwrap_err();
    assert_eq!(refused, "That element already exists.");
    let mut wraps =
        json!({ "type": "T-3", "name": "Wrapped core", "assembly": layers_of(CONCRETE) });
    wraps["assembly"]["layers"][0]["wraps"] = json!(true);
    let refused = stack.edit("wall.type.create", wraps).await.unwrap_err();
    assert_eq!(
        refused,
        "layer 0 is in the core and so cannot wrap; only a shell layer wraps"
    );
    let mut odd = json!({ "type": "T-4", "name": "Odd", "assembly": layers_of(CONCRETE) });
    odd["assembly"]["layers"][0]["thickness"] = json!("two hundred");
    let refused = stack.edit("wall.type.create", odd).await.unwrap_err();
    assert!(refused.starts_with("layer 0's thickness: "), "{refused}");

    // A document that holds a wall parameter's ID as another parameter has no wall types.
    let other = Stack::new().await;
    let flipped = json!({ "definition": { "id": FLIPPED, "name": "Flipped", "kind": "text",
                                          "holder": "instance", "choices": [] } });
    other.edit("parameter.define", flipped).await.unwrap();
    let refused = other
        .edit("wall.type.create", wall_type(PARTITION))
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "wall.flipped is another parameter in this model, so a wall type cannot read it."
    );
    assert!(other.record(PARTITION).await.is_none());
}

/// A wall is drawn between two points of a chosen type: its record holds its line as stored
/// lengths, its layers read from its type, its ties and its type, and it is built from them; one
/// on its exterior finish face, flipped, lies on the other side of its line; a level moved moves
/// its top. Every refusal is in words and writes nothing.
#[tokio::test]
async fn a_wall_is_drawn_between_two_points_of_a_chosen_type() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    let wall = stack.record("W-1").await.unwrap();
    assert_eq!(wall.kind, "wall");
    assert_eq!(wall.level, 0);
    assert_eq!(
        [wall.placement.x, wall.placement.y, wall.placement.z],
        [0, 0, 0]
    );
    assert_eq!(wall.recipe.op, "wall.layered");
    assert_eq!(
        serde_json::to_value(&wall.recipe.args).unwrap(),
        json!({
            "start": ["length:q0:0", "length:q0:0"],
            "end": ["length:q0:25600000", "length:q0:0"],
            "height": { "tie": "top" },
            "layers": { "wall": "type" },
            // Both ends came in the log's fifth entry (piece A259: the wall there first runs
            // through at a corner).
            "joining": { "arrived": [5, 5] },
        })
    );
    assert_eq!(wall.props["@type"], PARTITION);
    assert_eq!(wall.props["@category"], records::write_category(WALLS));
    assert_eq!(wall.props["@level"], "L-g");
    assert_eq!(wall.props["@top.level"], "L-1");
    assert!(!wall.props.contains_key(LOCATION_LINE));
    // 115 mm thick about its line, each face to the nearest millimetre; Ground to First.
    assert_eq!(
        stack.bounds("W-1").await,
        Ok(([0, -58, 0], [4000, 58, 3000]))
    );

    let args = json!({ "element": "W-2", "name": "Flipped", "type": PARTITION,
                       "start": ["0", "5 m"], "end": ["4000", "5000"], "height": "2.7 m",
                       "line": "exterior-finish-face", "flipped": true });
    stack.edit("wall.draw", args).await.unwrap();
    let flipped = stack.record("W-2").await.unwrap();
    assert_eq!(flipped.name, "Flipped");
    assert_eq!(flipped.recipe.args["height"], "length:q0:17280000");
    assert_eq!(flipped.props[LOCATION_LINE], "choice:exterior-finish-face");
    assert_eq!(flipped.props[FLIPPED], "yesno:yes");
    assert!(!flipped.props.contains_key("@level"));
    assert_eq!(
        stack.bounds("W-2").await,
        Ok(([0, 4885, 0], [4000, 5000, 2700]))
    );

    // First moved up: W-1 is built to it again; its record is not written.
    stack.later();
    stack
        .edit(
            "level.elevation",
            json!({ "level": "L-1", "elevation": "3.2 m" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.record("W-1").await.unwrap(), wall);
    assert_eq!(
        stack.bounds("W-1").await,
        Ok(([0, -58, 0], [4000, 58, 3200]))
    );

    stack
        .edit(
            "type.create",
            json!({ "type": "T-door", "name": "Door", "category": 300 }),
        )
        .await
        .unwrap();
    an_older_plain_type(&stack, "T-plain").await;
    let base = draw("W-9", PARTITION, ["0", "0"], ["1 m", "0"]);
    let with = |key: &str, value: Value| {
        let mut args = base.clone();
        if value.is_null() {
            args.as_object_mut().unwrap().remove(key);
        } else {
            args[key] = value;
        }
        args
    };
    for (args, words) in [
        (
            with("end", json!(["0", "0"])),
            "W-9's start and end are the same point: a wall has a length.",
        ),
        (with("type", json!("T-none")), "no type has id T-none"),
        (
            with("type", json!("T-door")),
            "an instance of category 100 cannot take a type of category 300",
        ),
        (
            with("type", json!("T-plain")),
            "not a stored wall type: a wall type carries a \"wall\" system block",
        ),
        (
            with("top", json!("L-g")),
            "W-9's top would be 0 mm from its base: a top is above its base.",
        ),
        (
            with("height", json!("2.7 m")),
            "A wall's top is tied to a level or given as a height, not both.",
        ),
        (
            with("top", Value::Null),
            "A wall needs its top tied to a level or a height.",
        ),
        (
            with("level", json!("L-none")),
            "There is no level L-none in this model.",
        ),
        (
            with("line", json!("middle")),
            "\"middle\" is not a location line.",
        ),
        (
            with("element", json!("W-1")),
            "That element already exists.",
        ),
    ] {
        let refused = stack.edit("wall.draw", args).await.unwrap_err();
        assert_eq!(refused, words);
    }
    let no_top = json!({ "element": "W-9", "type": PARTITION, "start": ["0", "0"],
                         "end": ["1 m", "0"], "height": "0" });
    let refused = stack.edit("wall.draw", no_top).await.unwrap_err();
    assert_eq!(refused, "W-9 would be 0 mm high: a top is above its base.");
    assert!(stack.record("W-9").await.is_none());

    // The generic element commands do not go behind the wall's own; a straight wall is still
    // theirs.
    let layered = stack.record("W-1").await.unwrap();
    let recipe = layered.recipe.clone();
    let straight = json!({ "owner": "construct", "schema": 1, "op": "wall.straight",
                           "op_version": 1,
                           "args": { "length": 3000, "thickness": 200, "height": 3000 } });
    let set_words = format!(
        "{} is a layered wall, drawn with wall.draw, which checks it as a wall.",
        layered.name
    );
    for (cmd, args, words) in [
        (
            "element.create",
            json!({ "element": "W-x", "kind": "wall", "placement": { "x": 0, "y": 0, "z": 0 },
                    "recipe": recipe }),
            "A layered wall is drawn with wall.draw, which checks it as a wall.",
        ),
        (
            "element.set",
            json!({ "element": "W-1", "recipe": straight }),
            set_words.as_str(),
        ),
    ] {
        let refused = stack.edit(cmd, args).await.unwrap_err();
        assert_eq!(refused, words, "{cmd}");
    }
    stack
        .edit(
            "element.create",
            json!({ "element": "W-s", "kind": "wall", "level": null,
                    "placement": { "x": 0, "y": 5000, "z": 0 }, "recipe": straight }),
        )
        .await
        .unwrap();
    let refused = stack
        .edit("element.set", json!({ "element": "W-s", "recipe": recipe }))
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "A layered wall is drawn with wall.draw, which checks it as a wall."
    );
    stack
        .edit(
            "element.set",
            json!({ "element": "W-1", "name": "North wall" }),
        )
        .await
        .unwrap();
    assert!(stack.record("W-x").await.is_none());
}

/// A change to a wall type's layers builds every wall of it again with the new layers, its record
/// unwritten, and a door hosted on it sits flush with its new side; a wall type renamed, copied
/// with its layers, and deleted only when no wall is of it; the wall type commands refuse a type
/// that is not a wall type.
#[tokio::test]
async fn a_change_to_a_wall_type_builds_its_walls_again() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    let wall = stack.record("W-1").await.unwrap();
    let door = json!({ "element": "D-1", "host": "W-1", "face": "box.exterior", "along": "1200 mm",
                       "recipe": { "owner": "construct", "schema": 1, "op": "door.single",
                                   "op_version": 1,
                                   "args": { "width": 900, "thickness": 100, "height": 2100 } } });
    stack.edit("hosted.place", door).await.unwrap();
    assert_eq!(
        stack.cuts("W-1").await,
        [("D-1".to_owned(), [1200, -58, 0])]
    );
    let placed = stack.record("D-1").await.unwrap();

    stack.later();
    let concrete = json!({ "type": PARTITION, "assembly": layers_of(CONCRETE) });
    stack.edit("wall.type.layers", concrete).await.unwrap();
    assert_eq!(stack.record("W-1").await.unwrap(), wall);
    assert_eq!(
        stack.bounds("W-1").await,
        Ok(([0, -100, 0], [4000, 100, 3000]))
    );
    assert_eq!(
        stack.cuts("W-1").await,
        [("D-1".to_owned(), [1200, -100, 0])]
    );
    assert_eq!(
        stack.record("D-1").await.unwrap(),
        placed,
        "no door was written"
    );

    stack
        .edit(
            "wall.type.rename",
            json!({ "type": PARTITION, "name": "Was a partition" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.wall_type(PARTITION).await.name(), "Was a partition");
    stack
        .edit(
            "wall.type.duplicate",
            json!({ "type": PARTITION, "new": "T-copy", "name": "Copy" }),
        )
        .await
        .unwrap();
    assert_eq!(
        assembly_of(&stack.wall_type("T-copy").await).unwrap(),
        default_walls().unwrap()[1].assembly
    );
    let refused = stack
        .edit("wall.type.delete", json!({ "type": PARTITION }))
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "type \"Was a partition\" cannot be deleted: 1 instances use it"
    );
    stack
        .edit("wall.type.delete", json!({ "type": "T-copy" }))
        .await
        .unwrap();
    assert!(stack.record("T-copy").await.is_none());

    stack
        .edit(
            "type.create",
            json!({ "type": "T-door", "name": "Door", "category": 300 }),
        )
        .await
        .unwrap();
    for (cmd, args) in [
        (
            "wall.type.layers",
            json!({ "type": "T-door", "assembly": layers_of(CONCRETE) }),
        ),
        ("wall.type.rename", json!({ "type": "T-door", "name": "D" })),
        (
            "wall.type.duplicate",
            json!({ "type": "T-door", "new": "T-d2", "name": "D2" }),
        ),
        ("wall.type.delete", json!({ "type": "T-door" })),
    ] {
        let refused = stack.edit(cmd, args).await.unwrap_err();
        assert_eq!(
            refused, "a type of category 300 is not a wall type",
            "{cmd}"
        );
    }
    let refused = stack
        .edit(
            "wall.type.layers",
            json!({ "type": "T-none", "assembly": layers_of(CONCRETE) }),
        )
        .await
        .unwrap_err();
    assert_eq!(refused, "no type has id T-none");

    // The generic type commands do not go behind them; a walls type without layers, which only
    // an older document holds, is still the type commands' own.
    for (cmd, args, words) in [
        (
            "type.create",
            json!({ "type": "T-w", "name": "Plain wall", "category": WALLS.0 }),
            "A wall type is made with wall.type.create, which checks it as a wall.",
        ),
        (
            "type.rename",
            json!({ "type": PARTITION, "name": "P" }),
            "A wall type is renamed with wall.type.rename, which checks it as a wall.",
        ),
        (
            "type.duplicate",
            json!({ "type": PARTITION, "new": "T-p2", "name": "P2" }),
            "A wall type is copied with wall.type.duplicate, which checks it as a wall.",
        ),
        (
            "type.delete",
            json!({ "type": PARTITION }),
            "A wall type is deleted with wall.type.delete, which checks it as a wall.",
        ),
    ] {
        let refused = stack.edit(cmd, args).await.unwrap_err();
        assert_eq!(refused, words, "{cmd}");
    }
    assert!(stack.record("T-w").await.is_none());
    stack
        .edit("type.rename", json!({ "type": "T-door", "name": "Doors" }))
        .await
        .unwrap();
    an_older_plain_type(&stack, "T-plain").await;
    stack
        .edit(
            "type.rename",
            json!({ "type": "T-plain", "name": "Old plain" }),
        )
        .await
        .unwrap();
    stack
        .edit("type.delete", json!({ "type": "T-plain" }))
        .await
        .unwrap();
    assert!(stack.record("T-plain").await.is_none());

    // Ben may not change the type while Anna is working on it.
    let refused = stack
        .edit_as(
            "ben",
            "wall.type.layers",
            json!({ "type": PARTITION, "assembly": layers_of(PARTITION) }),
        )
        .await
        .unwrap_err();
    assert_eq!(refused, "anna is working on this.");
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
async fn every_wall_command_is_undone_and_redone() {
    let stack = Stack::new().await;
    two_levels(&stack).await;
    // The first wall type writes the table and the type in one entry; one undo takes back both.
    undone_and_redone(&stack, "wall.type.create", wall_type(PARTITION)).await;
    for (cmd, args) in [
        ("wall.type.create", wall_type(CONCRETE)),
        (
            "wall.draw",
            draw("W-1", PARTITION, ["0", "0"], ["4 m", "0"]),
        ),
        (
            "wall.type.layers",
            json!({ "type": PARTITION, "assembly": layers_of(CONCRETE) }),
        ),
        (
            "wall.type.rename",
            json!({ "type": PARTITION, "name": "Renamed" }),
        ),
        (
            "wall.type.duplicate",
            json!({ "type": CONCRETE, "new": "T-copy", "name": "Copy" }),
        ),
        ("wall.type.delete", json!({ "type": "T-copy" })),
    ] {
        undone_and_redone(&stack, cmd, args).await;
    }
    // Undone back past drawing it, the wall is gone; past the first wall type, so is the table.
    for _ in 0..5 {
        stack.edit("edit.undo", json!({})).await.unwrap();
    }
    assert!(stack.record("W-1").await.is_none());
    assert!(stack.record("parameters").await.is_some());
    stack.edit("edit.undo", json!({})).await.unwrap();
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert!(stack.record("parameters").await.is_none());
    assert!(stack.record(PARTITION).await.is_none());
}

#[tokio::test]
async fn replaying_the_log_from_empty_gives_the_same_bytes() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    for (cmd, args) in [
        ("wall.type.create", wall_type(CONCRETE)),
        (
            "wall.draw",
            draw("W-2", CONCRETE, ["4 m", "0"], ["4 m", "3.5 m"]),
        ),
        (
            "wall.draw",
            json!({ "element": "W-3", "type": PARTITION, "start": ["0", "0"],
                    "end": ["0", "0"], "height": "2.4 m" }),
        ),
        (
            "wall.type.layers",
            json!({ "type": PARTITION, "assembly": layers_of(CONCRETE) }),
        ),
        ("edit.undo", json!({})),
        (
            "wall.type.duplicate",
            json!({ "type": CONCRETE, "new": "T-copy", "name": "Copy" }),
        ),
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

/// The defaults' `wall.type.create` arguments make construct-walls' default wall types, each under
/// its own ID; the document's wall types are then listed by name with their layers as the commands
/// take them, beside the materials the layers are drawn in and the defaults. A plain type of walls,
/// with no layers, is not a wall type and is not listed.
#[tokio::test]
async fn the_default_wall_types_are_made_through_the_log_and_listed_with_their_layers() {
    let stack = Stack::new().await;
    let read = || async {
        let mut snapshot = stack.store.snapshot().await.unwrap();
        walls::read_wall_types(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap()
            .unwrap()
    };
    let empty = read().await;
    assert!(empty.types.is_empty());
    let defaults = walls::default_type_args().unwrap();
    assert_eq!(empty.defaults, defaults);
    assert_eq!(defaults[0], wall_type(PARTITION));
    assert_eq!(defaults[1], wall_type(CONCRETE));

    an_older_plain_type(&stack, "T-plain").await;
    for args in &defaults {
        stack.edit("wall.type.create", args.clone()).await.unwrap();
    }
    for wall in default_walls().unwrap() {
        assert_eq!(
            assembly_of(&stack.wall_type(wall.id).await).unwrap(),
            wall.assembly
        );
    }
    let listed = read().await;
    let names: Vec<&str> = listed.types.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Brick veneer, 40 cavity, 90 timber frame, 10 plasterboard",
            "Concrete 200",
            "Partition, 90 timber stud, 12.5 plasterboard both sides",
        ]
    );
    let partition = &listed.types[2];
    assert_eq!(partition.id, PARTITION);
    assert_eq!(partition.thickness, "115 mm");
    assert_eq!(partition.assembly, layers_of(PARTITION));
    assert_eq!(listed.types[0].thickness, "250 mm");
    let concrete = listed
        .materials
        .iter()
        .find(|m| m.id == "concrete-regular")
        .unwrap();
    assert_eq!(
        (concrete.surface.as_str(), concrete.cut.as_str()),
        ("#969696", "#5a5a5a")
    );
}

/// Joins and wrapping chosen through the log (job 6.1): a joint's choice is kept once, by the
/// wall of the lower ID, and claimed like any other edit; a mitre at a corner is kept as any other
/// choice (a corner with none is a butt, piece A259), with the joint's order; a joint's display (job
/// 28.36, piece A215) is kept for each view apart from its kind, at a corner or a T, and `view`
/// takes it away; a T has nothing to choose and a cross is only ever a butt; joins are allowed or
/// not at each end; a wall's own wrapping goes over its type's and `type` takes it away; a wall
/// type's wrapping is its text's version 2. Each is refused in words where it does not apply, and
/// each is one undo.
#[tokio::test]
async fn joins_and_wrapping_are_chosen_kept_claimed_and_undone() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    for (id, start, end) in [
        ("W-2", ["4 m", "0"], ["4 m", "3 m"]),
        ("W-3", ["2 m", "0"], ["2 m", "-3 m"]),
        ("W-4", ["3 m", "1.5 m"], ["5 m", "1.5 m"]),
        ("W-9", ["10 m", "10 m"], ["12 m", "10 m"]),
    ] {
        stack
            .edit("wall.draw", draw(id, PARTITION, start, end))
            .await
            .unwrap();
    }
    stack.later();
    // Each end's arrival (piece A259) is read once here; the joining's choices are what this
    // test is about.
    assert_eq!(
        stack.record("W-2").await.unwrap().recipe.args["joining"]["arrived"],
        json!([6, 6])
    );
    let joining = |record: &Element| {
        let mut value = record.recipe.args.get("joining").cloned()?;
        let choices = value.as_object_mut()?;
        choices.remove("arrived");
        (!choices.is_empty()).then_some(value)
    };
    // W-1 and W-2 meet at a corner; W-1 keeps the choice, whichever is named first.
    let butt = json!({ "element": "W-2", "with": "W-1", "kind": "butt", "first": "W-2" });
    undone_and_redone(&stack, "wall.join", butt.clone()).await;
    assert_eq!(
        joining(&stack.record("W-1").await.unwrap()),
        Some(json!({ "with": { "W-2": { "first": "W-2", "kind": "butt" } } }))
    );
    assert_eq!(joining(&stack.record("W-2").await.unwrap()), None);
    // Ben cannot change the joint while Anna holds the wall that keeps it.
    let refused = stack.edit_as("ben", "wall.join", butt).await.unwrap_err();
    assert_eq!(refused, "anna is working on this.");
    stack.later();
    // A mitre at a corner is kept, no wall running through: a corner with no choice is a butt
    // (piece A259), so the mitre is a choice like any other. It keeps the butt's order (W-2 named
    // first), which a mitre does not draw.
    let mitre = json!({ "element": "W-1", "with": "W-2", "kind": "mitre" });
    stack.edit_as("ben", "wall.join", mitre).await.unwrap();
    assert_eq!(
        joining(&stack.record("W-1").await.unwrap()),
        Some(json!({ "with": { "W-2": { "first": "W-2", "kind": "mitre" } } }))
    );
    assert_eq!(
        filled_joins(&stack, "W-1").await["through"].get("W-2"),
        None
    );
    // A mitre keeps the joint's order (the other program's Previous and Next stay on at a mitre,
    // read 13 Dec 2026): the wall named first, kept by a later mitre that names none, and run
    // through by a later butt; the mitre itself has no wall running through.
    let order = json!({ "element": "W-1", "with": "W-2", "kind": "mitre", "first": "W-2" });
    stack.edit_as("ben", "wall.join", order).await.unwrap();
    let mitre = json!({ "element": "W-1", "with": "W-2", "kind": "mitre" });
    stack.edit_as("ben", "wall.join", mitre).await.unwrap();
    assert_eq!(
        joining(&stack.record("W-1").await.unwrap()),
        Some(json!({ "with": { "W-2": { "first": "W-2", "kind": "mitre" } } }))
    );
    assert_eq!(
        filled_joins(&stack, "W-1").await["through"].get("W-2"),
        None
    );
    // Its display, the Wall Joins tool's Don't clean join, is kept for the view it is set in
    // (each view its own, read 13 Dec 2026), beside the kind, which stays; at a T too, where there
    // is no kind to choose; `view` takes a view's away, and the joint's when none is left.
    for (view, name) in [("V-1", "Plan one"), ("V-2", "Plan two")] {
        let made = json!({ "view": view, "kind": "floor_plan", "name": name, "level": "L-g" });
        stack.edit("view.create", made).await.unwrap();
    }
    stack.later();
    let shown = json!({ "element": "W-2", "with": "W-1", "display": "dont-clean", "view": "V-1" });
    undone_and_redone(&stack, "wall.join", shown).await;
    assert_eq!(
        joining(&stack.record("W-1").await.unwrap()),
        Some(json!({
            "display": { "W-2": { "V-1": "dont-clean" } },
            "with": { "W-2": { "first": "W-2", "kind": "mitre" } }
        }))
    );
    let other_view = json!({ "element": "W-1", "with": "W-2", "display": "clean", "view": "V-2" });
    stack.edit("wall.join", other_view).await.unwrap();
    let tee = json!({ "element": "W-3", "with": "W-1", "display": "clean", "view": "V-1" });
    stack.edit("wall.join", tee).await.unwrap();
    assert_eq!(
        joining(&stack.record("W-1").await.unwrap()).unwrap()["display"],
        json!({ "W-2": { "V-1": "dont-clean", "V-2": "clean" }, "W-3": { "V-1": "clean" } })
    );
    let both = json!({ "element": "W-1", "with": "W-2", "kind": "butt", "display": "view", "view": "V-1" });
    stack.edit("wall.join", both).await.unwrap();
    assert_eq!(
        joining(&stack.record("W-1").await.unwrap()),
        Some(json!({
            "display": { "W-2": { "V-2": "clean" }, "W-3": { "V-1": "clean" } },
            "with": { "W-2": { "first": "W-2", "kind": "butt" } }
        }))
    );
    for (with, view) in [("W-2", "V-2"), ("W-3", "V-1")] {
        let clear = json!({ "element": "W-1", "with": with, "display": "view", "view": view });
        stack.edit("wall.join", clear).await.unwrap();
    }
    let mitre = json!({ "element": "W-1", "with": "W-2", "kind": "mitre" });
    stack.edit("wall.join", mitre).await.unwrap();
    assert_eq!(
        joining(&stack.record("W-1").await.unwrap()),
        Some(json!({ "with": { "W-2": { "first": "W-2", "kind": "mitre" } } }))
    );
    // A cross is a butt, either wall first; W-2 keeps it.
    let cross = json!({ "element": "W-4", "with": "W-2", "kind": "butt", "first": "W-4" });
    undone_and_redone(&stack, "wall.join", cross).await;
    assert_eq!(
        joining(&stack.record("W-2").await.unwrap()),
        Some(json!({ "with": { "W-4": { "first": "W-4", "kind": "butt" } } }))
    );
    for (args, words) in [
        (
            json!({ "element": "W-1", "with": "W-3", "kind": "butt" }),
            "meet at a T",
        ),
        (
            json!({ "element": "W-2", "with": "W-4", "kind": "mitre" }),
            "a cross is a butt",
        ),
        (
            json!({ "element": "W-1", "with": "W-9", "kind": "butt" }),
            "do not meet",
        ),
        (
            json!({ "element": "W-1", "with": "W-2", "kind": "butt", "first": "W-3" }),
            "runs through is",
        ),
        (
            json!({ "element": "W-1", "with": "W-2", "kind": "glued" }),
            "not a kind of joint",
        ),
        (
            json!({ "element": "W-1", "with": "W-1", "kind": "butt" }),
            "not joined with itself",
        ),
        (
            json!({ "element": "W-1", "with": "W-2" }),
            "needs a kind of joint or a display",
        ),
        (
            json!({ "element": "W-1", "with": "W-2", "display": "tidy", "view": "V-1" }),
            "not a display of a joint",
        ),
        (
            json!({ "element": "W-1", "with": "W-2", "display": "clean", "first": "W-2", "view": "V-1" }),
            "chosen with a kind of joint",
        ),
        (
            json!({ "element": "W-1", "with": "W-9", "display": "clean", "view": "V-1" }),
            "do not meet",
        ),
        (
            json!({ "element": "W-1", "with": "W-2", "display": "clean" }),
            "the view the display is for",
        ),
        (
            json!({ "element": "W-1", "with": "W-2", "kind": "butt", "view": "V-1" }),
            "A view is named with a display",
        ),
        (
            json!({ "element": "W-1", "with": "W-2", "display": "clean", "view": "W-3" }),
            "W-3 is not a view",
        ),
        (
            json!({ "element": "W-1", "with": "W-2", "display": "clean", "view": "V-77" }),
            "V-77 is not in this model",
        ),
    ] {
        let refused = stack.edit("wall.join", args.clone()).await.unwrap_err();
        assert!(refused.contains(words), "{args}: {refused}");
    }
    // Joins not allowed at an end.
    let end = json!({ "element": "W-2", "at": "end", "allow": false });
    undone_and_redone(&stack, "wall.join.end", end).await;
    let w2 = joining(&stack.record("W-2").await.unwrap()).unwrap();
    assert_eq!(w2["disallow"], json!(["end"]));
    let refused = stack
        .edit(
            "wall.join.end",
            json!({ "element": "W-2", "at": "middle", "allow": false }),
        )
        .await
        .unwrap_err();
    assert!(refused.contains("not an end"), "{refused}");
    // The ends of every wall at one joint, in one edit and one undo (the Wall Joins tool's Disallow
    // join, piece A215), each wall's record claimed; refused in words where the joint is not named
    // once.
    let joint = json!({
        "joint": [{ "element": "W-1", "at": "end" }, { "element": "W-2", "at": "start" }],
        "allow": false
    });
    undone_and_redone(&stack, "wall.join.end", joint).await;
    assert_eq!(
        joining(&stack.record("W-1").await.unwrap()).unwrap()["disallow"],
        json!(["end"])
    );
    assert_eq!(
        joining(&stack.record("W-2").await.unwrap()).unwrap()["disallow"],
        json!(["start", "end"])
    );
    let again = json!({
        "joint": [{ "element": "W-1", "at": "end" }, { "element": "W-2", "at": "start" }],
        "allow": true
    });
    stack.edit("wall.join.end", again).await.unwrap();
    assert_eq!(
        joining(&stack.record("W-2").await.unwrap()).unwrap()["disallow"],
        json!(["end"])
    );
    let refused = stack
        .edit_as(
            "ben",
            "wall.join.end",
            json!({ "joint": [{ "element": "W-1", "at": "end" }], "allow": false }),
        )
        .await
        .unwrap_err();
    assert_eq!(refused, "anna is working on this.");
    for (args, words) in [
        (
            json!({ "joint": [], "allow": false }),
            "names no wall's end",
        ),
        (
            json!({ "joint": [{ "element": "W-1", "at": "end" }, { "element": "W-1", "at": "start" }], "allow": false }),
            "named twice",
        ),
        (
            json!({ "joint": [{ "element": "W-1", "at": "side" }], "allow": false }),
            "not an end",
        ),
        (
            json!({ "element": "W-1", "at": "end", "joint": [{ "element": "W-1", "at": "end" }], "allow": false }),
            "not both",
        ),
        (
            json!({ "joint": [{ "element": "W-1", "at": "end" }] }),
            "whether joins are allowed",
        ),
        (
            json!({ "joint": [{ "element": "W-1", "at": "end" }, { "element": "W-77", "at": "end" }], "allow": false }),
            "not in this model",
        ),
    ] {
        let refused = stack.edit("wall.join.end", args.clone()).await.unwrap_err();
        assert!(refused.contains(words), "{args}: {refused}");
    }
    // A wall's wrapping at an end is refused while its type does not wrap at ends, in the other
    // program's words (Ben's claim on W-1 run out).
    stack.later();
    let refused = stack
        .edit(
            "wall.wrap",
            json!({ "element": "W-1", "at": "start", "wrap": false }),
        )
        .await
        .unwrap_err();
    assert!(
        refused.contains("End wrapping is disabled in wall type."),
        "{refused}"
    );
    // A wall type's wrapping: version 2 of its text, listed with its layers, kept by an edit of
    // its layers that sends none.
    let wrap = json!({ "type": PARTITION, "ends": "exterior", "inserts": "both" });
    undone_and_redone(&stack, "wall.type.wrap", wrap).await;
    let assembly = assembly_of(&stack.wall_type(PARTITION).await).unwrap();
    assert_eq!(assembly.wrap().ends, construct_walls::AtEnds::Exterior);
    assert_eq!(assembly.wrap().inserts, construct_walls::AtInserts::Both);
    stack.later();
    stack
        .edit(
            "wall.type.layers",
            json!({ "type": PARTITION, "assembly": layers_of(PARTITION) }),
        )
        .await
        .unwrap();
    let kept = assembly_of(&stack.wall_type(PARTITION).await).unwrap();
    assert_eq!(
        kept.wrap(),
        assembly.wrap(),
        "the layers sent without a wrap keep it"
    );
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let view = walls::read_wall_types(&mut snapshot, &i("p"), &i(DOCUMENT))
        .await
        .unwrap()
        .unwrap();
    let listed = view.types.iter().find(|t| t.id == PARTITION).unwrap();
    assert_eq!(
        listed.assembly["wrap"],
        json!({ "ends": "exterior", "inserts": "both" })
    );
    // Its type wrapping at ends now, W-1's wrapping is switched off at its start: one entry, kept
    // as the end it names; at its end too, both kept; switched on again at both, nothing kept.
    let off = json!({ "element": "W-1", "at": "start", "wrap": false });
    undone_and_redone(&stack, "wall.wrap", off).await;
    let wrapping = |record: &Element| record.recipe.args.get("wrapping").cloned();
    assert_eq!(
        wrapping(&stack.record("W-1").await.unwrap()),
        Some(json!({ "off": ["start"] }))
    );
    stack
        .edit(
            "wall.wrap",
            json!({ "element": "W-1", "at": "end", "wrap": false }),
        )
        .await
        .unwrap();
    assert_eq!(
        wrapping(&stack.record("W-1").await.unwrap()),
        Some(json!({ "off": ["start", "end"] }))
    );
    assert!(stack.bounds("W-1").await.is_ok());
    for at in ["start", "end"] {
        stack
            .edit(
                "wall.wrap",
                json!({ "element": "W-1", "at": at, "wrap": true }),
            )
            .await
            .unwrap();
    }
    assert_eq!(wrapping(&stack.record("W-1").await.unwrap()), None);
    for (args, words) in [
        (
            json!({ "element": "W-1", "at": "middle", "wrap": false }),
            "not an end",
        ),
        (
            json!({ "element": "W-1", "wrap": false }),
            "an end: start or end",
        ),
        (
            json!({ "element": "W-1", "at": "start" }),
            "whether that end wraps",
        ),
        (
            json!({ "element": PARTITION, "at": "start", "wrap": false }),
            "not a layered wall",
        ),
    ] {
        let refused = stack.edit("wall.wrap", args.clone()).await.unwrap_err();
        assert!(refused.contains(words), "{args}: {refused}");
    }
    // A wall of it is filled with the wrapping, and builds.
    assert!(stack.bounds("W-1").await.is_ok());
}

/// A point as a wall's recipe holds it: two stored lengths, from millimetres.
/// The walls `id`'s filled recipe's joints, as construct-regen's joins build them.
async fn filled_joins(stack: &Stack, id: &str) -> Value {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let record = stack.record(id).await.unwrap();
    let filled = construct_regen::joins::recipe_at(
        &mut snapshot,
        &i("p"),
        &i(DOCUMENT),
        &record,
        construct_regen::parameters::At::Now,
    )
    .await
    .unwrap()
    .unwrap();
    filled.args["joins"].clone()
}

/// The wall at a corner first runs through it (job 28.1, piece A259), as the other program's
/// does (read in its 2027, 12 Dec 2026): a wall drawn from another's end butts it, whatever their
/// IDs, and so does a wall whose end is moved there on its own. Each end is stamped with the entry
/// that brought it ([`construct_walls::Joining::arrived`]); an end carried along by the joint it
/// is in keeps its stamp, and an undo or a redo puts the stamps back with the ends.
#[tokio::test]
async fn the_wall_at_a_corner_first_runs_through_it() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    let arrived = |record: &Element| record.recipe.args["joining"]["arrived"].clone();
    let first = stack.record("W-1").await.unwrap();
    let [drawn, again] = [0, 1].map(|end| arrived(&first)[end].as_u64().unwrap());
    assert!(drawn > 0 && drawn == again, "{first:?}");

    // A-0, of the lower ID, drawn from W-1's end: W-1 was there first and runs through.
    let late = stack
        .edit(
            "wall.draw",
            draw("A-0", PARTITION, ["4 m", "0"], ["4 m", "3 m"]),
        )
        .await
        .unwrap();
    assert_eq!(
        arrived(&stack.record("A-0").await.unwrap()),
        json!([late, late])
    );
    assert_eq!(
        filled_joins(&stack, "W-1").await["through"],
        json!({ "A-0": "W-1" })
    );
    assert_eq!(
        filled_joins(&stack, "A-0").await["through"],
        json!({ "W-1": "W-1" })
    );

    // A-2 drawn apart, then its end moved on its own onto W-1's start: W-1 runs through there.
    stack
        .edit(
            "wall.draw",
            draw("A-2", PARTITION, ["-3 m", "-3 m"], ["-1 m", "-3 m"]),
        )
        .await
        .unwrap();
    let apart = stack.record("A-2").await.unwrap();
    let moved = stack
        .edit("wall.ends", json!({ "element": "A-2", "end": ["0", "0"] }))
        .await
        .unwrap();
    let there = stack.record("A-2").await.unwrap();
    assert_eq!(arrived(&there)[0], arrived(&apart)[0], "its start stayed");
    assert_eq!(arrived(&there)[1], json!(moved));
    assert_eq!(
        filled_joins(&stack, "A-2").await["through"],
        json!({ "W-1": "W-1" })
    );

    // W-1's end dragged a metre on takes A-0's start with it: the joint is carried, and neither
    // end's stamp changes, so W-1 still runs through.
    stack
        .edit(
            "wall.ends",
            json!({ "element": "W-1", "end": ["5 m", "0"] }),
        )
        .await
        .unwrap();
    assert_eq!(
        arrived(&stack.record("W-1").await.unwrap()),
        json!([drawn, drawn])
    );
    assert_eq!(
        arrived(&stack.record("A-0").await.unwrap()),
        json!([late, late])
    );
    assert_eq!(
        filled_joins(&stack, "W-1").await["through"]["A-0"],
        json!("W-1")
    );

    // Undone, both moves put back exactly, stamps and all; redone, the same again.
    stack.edit("edit.undo", json!({})).await.unwrap();
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.record("A-2").await.unwrap(), apart);
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(stack.record("A-2").await.unwrap(), there);
}

fn stored_at(x: i64, y: i64) -> Value {
    let length = |mm: i64| {
        let steps = mm * construct_params::Length::STEPS_PER_MM;
        construct_params::Value::Length(construct_params::Length::from_steps(steps)).stored()
    };
    json!([length(x), length(y)])
}

/// A selected wall's handles (plan job 25.5, piece A153). Its far end dragged a metre on takes the
/// wall at the corner with it and leaves its door where it was; its near end dragged back keeps
/// the door where it was in the model, its offset along the wall grown by what the wall grew; a
/// drag that would leave the door off the wall is refused in the builder's words and writes
/// nothing. A flip turns the wall's side over, and its door goes with its face. Each is one entry,
/// undone and redone; another person's claim refuses it; and what construct-modify refuses comes
/// back in its words.
#[tokio::test]
async fn a_walls_handles_move_its_ends_and_flip_it() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    stack
        .edit(
            "wall.draw",
            draw("W-2", PARTITION, ["4 m", "0"], ["4 m", "3 m"]),
        )
        .await
        .unwrap();
    let door = json!({ "element": "D-1", "host": "W-1", "face": "box.exterior", "along": "1200 mm",
                       "recipe": { "owner": "construct", "schema": 1, "op": "door.single",
                                   "op_version": 1,
                                   "args": { "width": 900, "thickness": 100, "height": 2100 } } });
    stack.edit("hosted.place", door).await.unwrap();
    let placed = stack.record("D-1").await.unwrap();
    let ends = |record: &Element| {
        [
            record.recipe.args["start"].clone(),
            record.recipe.args["end"].clone(),
        ]
    };

    stack
        .edit(
            "wall.ends",
            json!({ "element": "W-1", "end": ["5 m", "0"] }),
        )
        .await
        .unwrap();
    let wall = stack.record("W-1").await.unwrap();
    assert_eq!(ends(&wall), [stored_at(0, 0), stored_at(5000, 0)]);
    let corner = stack.record("W-2").await.unwrap();
    assert_eq!(ends(&corner), [stored_at(5000, 0), stored_at(4000, 3000)]);
    assert_eq!(stack.record("D-1").await.unwrap(), placed);
    assert_eq!(
        stack.cuts("W-1").await,
        [("D-1".to_owned(), [1200, -58, 0])]
    );

    stack
        .edit(
            "wall.ends",
            json!({ "element": "W-1", "start": ["-1 m", "0"] }),
        )
        .await
        .unwrap();
    let wall = stack.record("W-1").await.unwrap();
    assert_eq!(ends(&wall), [stored_at(-1000, 0), stored_at(5000, 0)]);
    assert_eq!(
        stack.record("D-1").await.unwrap().props["@host.along"],
        construct_params::Value::Length(construct_params::Length::from_steps(
            2200 * construct_params::Length::STEPS_PER_MM
        ))
        .stored()
    );
    assert_eq!(
        stack.cuts("W-1").await,
        [("D-1".to_owned(), [1200, -58, 0])]
    );

    // The door, 900 mm wide at 1200 mm in the model, left wholly off the wall's new start (one left
    // only partly past an end is cut clean through there, by the builder's rules).
    for (cmd, args, words) in [
        (
            "wall.ends",
            json!({ "element": "W-1", "start": ["3 m", "0"] }),
            "door D-1: it lies outside its wall: an opening is cut inside the wall that hosts it",
        ),
        (
            "wall.ends",
            json!({ "element": "W-1" }),
            "This command needs a start, an end or both.",
        ),
        (
            "wall.ends",
            json!({ "element": "W-1", "end": ["5 m", "0"] }),
            "W-1: it already ends there",
        ),
        (
            "wall.ends",
            json!({ "element": "W-9", "end": ["5 m", "0"] }),
            "There is no element W-9 in this model.",
        ),
        ("wall.flip", json!({}), "This command needs a wall."),
        (
            "wall.flip",
            json!({ "element": "D-1" }),
            "D-1: it is not a layered wall, which is what flip arrows flip",
        ),
    ] {
        assert_eq!(
            stack.edit(cmd, args.clone()).await,
            Err(words.to_owned()),
            "{cmd} {args}"
        );
    }
    assert_eq!(
        stack.record("W-1").await.unwrap(),
        wall,
        "nothing was written"
    );

    stack
        .edit("wall.flip", json!({ "element": "W-1" }))
        .await
        .unwrap();
    assert_eq!(
        stack.record("W-1").await.unwrap().props[FLIPPED],
        construct_params::Value::YesNo(true).stored()
    );
    // The door goes with its face, now at 57.5 mm: its 100 mm cut runs from there to -42.5 mm, so
    // the cut's low corner is at -43 (it was at the face, -58, before); and the door's record is
    // seated where it is cut, as the page draws it (left alone it kept -58, the old face).
    assert_eq!(
        stack.cuts("W-1").await,
        [("D-1".to_owned(), [1200, -43, 0])]
    );
    let door = stack.record("D-1").await.unwrap().placement;
    assert_eq!([door.x, door.y, door.z], [1200, -43, 0]);
    let refused = stack
        .edit_as("ben", "wall.flip", json!({ "element": "W-1" }))
        .await
        .unwrap_err();
    assert_eq!(refused, "anna is working on this.");

    undone_and_redone(&stack, "wall.flip", json!({ "element": "W-1" })).await;
    undone_and_redone(
        &stack,
        "wall.ends",
        json!({ "element": "W-1", "end": ["6 m", "0"] }),
    )
    .await;
}

/// A wall dragged by its body (piece A240), as the other program drags one (construct-standard
/// 02-walls, read 12 Dec 2026): of a pull 500 mm along it and a metre across, only the metre
/// counts; the wall at its corner goes with it and one abutting it at a T keeps abutting it, each
/// far end staying; its door keeps its place along it. A pull along its line, and none, are refused
/// in words and write nothing; the drag is one entry, undone and redone.
#[tokio::test]
async fn a_wall_dragged_moves_square_to_its_line_with_the_walls_joined_to_it() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    for (id, from, to) in [
        ("W-2", ["4 m", "0"], ["4 m", "3 m"]),
        ("W-3", ["2 m", "3 m"], ["2 m", "0"]),
    ] {
        stack
            .edit("wall.draw", draw(id, PARTITION, from, to))
            .await
            .unwrap();
    }
    let door = json!({ "element": "D-1", "host": "W-1", "face": "box.exterior", "along": "1200 mm",
                       "recipe": { "owner": "construct", "schema": 1, "op": "door.single",
                                   "op_version": 1,
                                   "args": { "width": 900, "thickness": 100, "height": 2100 } } });
    stack.edit("hosted.place", door).await.unwrap();
    let along = stack.record("D-1").await.unwrap().props["@host.along"].clone();
    let ends = |record: &Element| {
        [
            record.recipe.args["start"].clone(),
            record.recipe.args["end"].clone(),
        ]
    };
    let before = stack.record("W-1").await.unwrap();
    for (args, words) in [
        (
            json!({ "element": "W-1", "by": ["700 mm", "0"] }),
            "W-1: the pull is along its line, and a wall dragged moves only square to its line",
        ),
        (json!({ "element": "W-1" }), "This command needs a pull."),
        (
            json!({ "element": "D-1", "by": ["0", "1 m"] }),
            "D-1: it is not a straight wall, which is what a drag of a wall moves",
        ),
    ] {
        assert_eq!(
            stack.edit("wall.drag", args.clone()).await,
            Err(words.to_owned()),
            "{args}"
        );
    }
    assert_eq!(
        stack.record("W-1").await.unwrap(),
        before,
        "nothing was written"
    );

    stack
        .edit(
            "wall.drag",
            json!({ "element": "W-1", "by": ["500 mm", "1 m"] }),
        )
        .await
        .unwrap();
    let wall = |id: &str| {
        let stack = &stack;
        let id = id.to_owned();
        async move { ends(&stack.record(&id).await.unwrap()) }
    };
    assert_eq!(
        wall("W-1").await,
        [stored_at(0, 1000), stored_at(4000, 1000)]
    );
    assert_eq!(
        wall("W-2").await,
        [stored_at(4000, 1000), stored_at(4000, 3000)]
    );
    assert_eq!(
        wall("W-3").await,
        [stored_at(2000, 3000), stored_at(2000, 1000)]
    );
    assert_eq!(
        stack.record("D-1").await.unwrap().props["@host.along"],
        along
    );
    undone_and_redone(
        &stack,
        "wall.drag",
        json!({ "element": "W-1", "by": ["0", "-500 mm"] }),
    )
    .await;
}

/// The walls `id`'s filled recipe says it is joined with, as construct-regen's joins build it.
async fn trim_joins_of(stack: &Stack, id: &str) -> Value {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let record = stack.record(id).await.unwrap();
    let filled = construct_regen::joins::recipe_at(
        &mut snapshot,
        &i("p"),
        &i(DOCUMENT),
        &record,
        construct_regen::parameters::At::Now,
    )
    .await
    .unwrap()
    .unwrap();
    filled.args["joins"]["with"].clone()
}

/// Trim, extend and split (plan job 25.7): two walls short of a corner both run to it and are
/// joined there; a wall run to a boundary; a wall split between its doors, the door past the cut
/// on the new piece, still cut by it; a split with a gap disallows joins at the gap. Each is one
/// entry, undone and redone; a door left off a wall cut back is refused in the builder's words and
/// writes nothing; another person's claim refuses it; and what construct-modify refuses, and an
/// edit that is not one of the commands' shapes, come back in words.
#[tokio::test]
async fn walls_are_trimmed_extended_and_split() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    for (id, start, end) in [
        ("W-2", ["6 m", "1 m"], ["6 m", "3 m"]),
        ("W-3", ["0", "5 m"], ["8 m", "5 m"]),
        ("W-6", ["-3 m", "8 m"], ["-1 m", "8 m"]),
    ] {
        stack
            .edit("wall.draw", draw(id, PARTITION, start, end))
            .await
            .unwrap();
    }
    let ends = |record: &Element| {
        [
            record.recipe.args["start"].clone(),
            record.recipe.args["end"].clone(),
        ]
    };
    let corner = json!({ "walls": [
        { "element": "W-1", "keep": ["2 m", "0"] },
        { "element": "W-2", "keep": ["6 m", "2 m"] },
    ] });
    stack.edit("modify.trim", corner.clone()).await.unwrap();
    assert_eq!(
        ends(&stack.record("W-1").await.unwrap()),
        [stored_at(0, 0), stored_at(6000, 0)]
    );
    assert_eq!(
        ends(&stack.record("W-2").await.unwrap()),
        [stored_at(6000, 0), stored_at(6000, 3000)]
    );
    assert_eq!(trim_joins_of(&stack, "W-1").await, json!(["W-2"]));

    // Trim/Extend Single: W-6 runs to the line of grid-like x = 0.
    let to_line = json!({ "line": [["0", "-1 m"], ["0", "9 m"]],
                          "walls": [{ "element": "W-6", "keep": ["-2 m", "8 m"] }] });
    stack.edit("modify.trim", to_line).await.unwrap();
    assert_eq!(
        ends(&stack.record("W-6").await.unwrap()),
        [stored_at(-3000, 8000), stored_at(0, 8000)]
    );

    // Split between two doors: the far door goes onto the new piece, 2 m along it, still cut there.
    for (door, along) in [("D-1", "2000 mm"), ("D-2", "6000 mm")] {
        let placed = json!({ "element": door, "host": "W-3", "face": "box.exterior",
                             "along": along,
                             "recipe": { "owner": "construct", "schema": 1, "op": "door.single",
                                         "op_version": 1,
                                         "args": { "width": 900, "thickness": 100,
                                                   "height": 2100 } } });
        stack.edit("hosted.place", placed).await.unwrap();
    }
    let split = json!({ "element": "W-3", "at": ["4 m", "5 m"], "piece": "W-4" });
    stack.edit("modify.split", split).await.unwrap();
    let kept = stack.record("W-3").await.unwrap();
    let piece = stack.record("W-4").await.unwrap();
    assert_eq!(ends(&kept), [stored_at(0, 5000), stored_at(4000, 5000)]);
    assert_eq!(ends(&piece), [stored_at(4000, 5000), stored_at(8000, 5000)]);
    assert_eq!(piece.props["@type"], kept.props["@type"]);
    assert_eq!(piece.name, "W-4");
    assert_eq!(stack.cuts("W-3").await.len(), 1);
    assert_eq!(stack.cuts("W-4").await.len(), 1);
    assert_eq!(stack.cuts("W-4").await[0].0, "D-2");

    // A 25 mm gap at 6 m, on the new piece: joins disallowed at the two ends at it.
    let gap = json!({ "element": "W-4", "at": ["7 m", "5 m"], "gap": "25 mm", "piece": "W-5" });
    stack.edit("modify.split", gap).await.unwrap();
    // Each end's arrival (piece A259): the log's entry it came where it is. W-4's start came with
    // the first split (13), its end with this one (14); W-5's start came now and its end is W-3's
    // drawn end handed on, which came when W-3 was drawn (7).
    assert_eq!(
        stack.record("W-4").await.unwrap().recipe.args["joining"],
        json!({ "arrived": [13, 14], "disallow": ["end"] })
    );
    assert_eq!(
        stack.record("W-5").await.unwrap().recipe.args["joining"],
        json!({ "arrived": [14, 7], "disallow": ["start"] })
    );

    // Split through a door: as in the other program (read 7 Dec), the door stays on the piece its
    // insertion point is on, its opening cut through that piece's end.
    let through = json!({ "element": "W-3", "at": ["2300 mm", "5 m"], "piece": "W-7" });
    stack.edit("modify.split", through).await.unwrap();
    assert_eq!(
        ends(&stack.record("W-3").await.unwrap()),
        [stored_at(0, 5000), stored_at(2300, 5000)]
    );
    let door = stack.record("D-1").await.unwrap();
    assert_eq!(construct_regen::hosting::host_of(&door), Some(i("W-3")));
    assert_eq!(stack.cuts("W-3").await[0].0, "D-1");

    let before = stack.rows("piece").await;
    for (cmd, args, words) in [
        (
            "modify.trim",
            json!({ "line": [["1 m", "4 m"], ["1 m", "6 m"]],
                    "walls": [{ "element": "W-3", "keep": ["0.5 m", "5 m"] }] }),
            "door D-1: it lies outside its wall: an opening is cut inside the wall that hosts it",
        ),
        (
            "modify.trim",
            json!({ "walls": [{ "element": "W-1", "keep": ["2 m", "0"] }] }),
            "Trim to a corner takes two walls; to a boundary, a line and one or more walls.",
        ),
        (
            "modify.trim",
            corner.clone(),
            "W-1: it already meets W-2 at that corner",
        ),
        (
            "modify.trim",
            json!({ "element": "W-1", "walls": [] }),
            "modify.trim takes walls and a line: modify.split cuts a wall.",
        ),
        (
            "modify.split",
            json!({ "element": "W-1", "at": ["1 m", "0"], "gap": "25 mm", "to": ["2 m", "0"],
                    "piece": "W-9" }),
            "A split is at a point, with a gap, or with the part between two points cut away: \
             one of the three.",
        ),
        (
            "modify.split",
            json!({ "element": "W-1", "at": ["1 m", "0"] }),
            "This command needs the new piece's ID (piece).",
        ),
        (
            "modify.split",
            json!({ "element": "W-1", "at": ["6 m", "0"], "piece": "W-9" }),
            "W-1: the cut is at or past an end of it: cut it between its ends",
        ),
        (
            "modify.split",
            json!({ "element": "W-1", "at": ["1 m", "0"], "piece": "W-2" }),
            "An element W-2 is already in this model: give the copies another key.",
        ),
    ] {
        assert_eq!(
            stack.edit(cmd, args.clone()).await,
            Err(words.to_owned()),
            "{cmd} {args}"
        );
    }
    assert_eq!(stack.rows("piece").await, before, "nothing was written");
    let refused = stack
        .edit_as(
            "ben",
            "modify.split",
            json!({ "element": "W-1", "at": ["1 m", "0"], "piece": "W-9" }),
        )
        .await
        .unwrap_err();
    assert_eq!(refused, "anna is working on this.");

    undone_and_redone(
        &stack,
        "modify.split",
        json!({ "element": "W-1", "at": ["1 m", "0"], "piece": "W-9" }),
    )
    .await;
    undone_and_redone(
        &stack,
        "modify.trim",
        json!({ "line": [["5 m", "-1 m"], ["5 m", "9 m"]],
                "walls": [{ "element": "W-6", "keep": ["-2 m", "8 m"] }] }),
    )
    .await;
}

/// A wall's top attached to a pitched roof is one sloped face in the roof's underside plane, as
/// the other program's is (construct-standard 02-walls, read in it, 2027, 12 Dec 2026): a
/// mono-pitch roof on First (3 m), 30 degrees, rising from its edge at y -7 m, over a wall across
/// its eave along y from -6.8 m to -4.7 m on Ground. The regenerator fills the roof's underside as
/// one plane through three points (`through`) over its footprint; the plane gives the wall's top
/// 3115.47 mm and 4327.91 mm at its ends, the other program's own heights there, to a hundredth of
/// a millimetre. Its face on its line is the trapezoid between them, 2.1 m long. A roof is named
/// in the refusal for a target that is not one.
#[tokio::test]
async fn a_walls_top_attached_to_a_pitched_roof_is_one_sloped_face_in_its_underside() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    stack
        .edit(
            "wall.draw",
            draw("W-2", PARTITION, ["7.5 m", "-6.8 m"], ["7.5 m", "-4.7 m"]),
        )
        .await
        .unwrap();
    stack.edit("roof.defaults", json!({})).await.unwrap();
    let corner = |id: &str, x: &str, y: &str| json!({ "id": id, "at": [x, y] });
    let footprint = json!({ "outer": [corner("e0", "-0.5 m", "-7 m"), corner("e1", "8 m", "-7 m"),
                                      corner("e2", "8 m", "-4.5 m"), corner("e3", "-0.5 m", "-4.5 m")] });
    stack
        .edit(
            "roof.create",
            json!({ "element": "R-1", "type": "roof-concrete-200-insulated", "level": "L-1",
                    "footprint": footprint, "form": "mono", "pitch": "30°", "eaves": ["e0"] }),
        )
        .await
        .unwrap();
    undone_and_redone(
        &stack,
        "wall.attach",
        json!({ "element": "W-2", "attach": "top", "to": "R-1" }),
    )
    .await;
    let wall = stack.record("W-2").await.unwrap();
    assert_eq!(wall.recipe.args["attached"], json!({ "top": ["R-1"] }));
    let mut reader = stack.store.begin().await.unwrap();
    let filled = construct_regen::joins::recipe_at(
        &mut reader,
        &i("p"),
        &i(DOCUMENT),
        &wall,
        construct_regen::parameters::At::Now,
    )
    .await
    .unwrap()
    .unwrap();
    let tops = filled.args["tops"].as_array().unwrap();
    assert_eq!(tops.len(), 1, "one plane, one flat piece: {tops:?}");
    let steps = |v: &Value| match construct_params::Value::from_stored(v.as_str().unwrap()) {
        Some(construct_params::Value::Length(l)) => l.steps(),
        other => panic!("not a length: {other:?}"),
    };
    let through: Vec<[i64; 3]> = tops[0]["through"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let p = p.as_array().unwrap();
            [steps(&p[0]), steps(&p[1]), steps(&p[2])]
        })
        .collect();
    let plane = construct_walls::Height::plane([through[0], through[1], through[2]]).unwrap();
    // The wall's line ends, in its frame (its placement taken off), in steps.
    let mm = construct_params::Length::from_mm(1).steps();
    let frame = |x: i64, y: i64| [(x - wall.placement.x) * mm, (y - wall.placement.y) * mm];
    // In hundredths of a millimetre, each within one hundredth of the other program's.
    let near = |got: i64, hundredths: i64| (got * 100 - hundredths * mm).abs() <= mm;
    let (low, high) = (
        plane.corner(frame(7500, -6800)).unwrap(),
        plane.corner(frame(7500, -4700)).unwrap(),
    );
    assert!(near(low, 311_547), "{low} steps");
    assert!(near(high, 432_791), "{high} steps");
    // Its face: 2100 mm long, from 3115.47 to 4327.91 mm high.
    let units = construct_params::Units::default();
    let rows = construct_regen::wall_measure::read_only_view(
        &mut reader,
        &i("p"),
        &i(DOCUMENT),
        &wall,
        &units,
    )
    .await
    .unwrap();
    let value = |id: &str| {
        rows.iter()
            .find(|row| row.id == id)
            .and_then(|row| row.value.clone())
            .unwrap_or_else(|| panic!("no {id}"))
    };
    assert_eq!(value("wall.top-attached"), "yesno:yes");
    let Some(construct_params::Value::Area(area)) =
        construct_params::Value::from_stored(&value("wall.area"))
    else {
        panic!("the area is an area");
    };
    // 2100 x (3115.47 + 4327.91) / 2 mm², in half square steps (two to a square step), within 25 mm².
    let square_mm = i128::from(mm) * i128::from(mm);
    let expected = 2100 * (311_547 + 432_791) * square_mm / 100;
    let face = area.half_square_steps();
    assert!(
        (face - expected).abs() < 25 * 2 * square_mm,
        "{face} half square steps against {expected}"
    );
}

/// A floor `id` of the default concrete 200 type on First, a rectangle from (`x0`, `y0`) to
/// (`x1`, `y1`) mm, its edges named after it.
fn floor_on_first(id: &str, [x0, y0]: [i64; 2], [x1, y1]: [i64; 2]) -> Value {
    let at = |edge: &str, x: i64, y: i64| json!({ "id": format!("{id}-{edge}"), "at": [x.to_string(), y.to_string()] });
    json!({ "element": id, "type": "floor-concrete-200", "level": "L-1",
            "boundary": { "outer": [at("a", x0, y0), at("b", x1, y0), at("c", x1, y1),
                                    at("d", x0, y1)] } })
}

/// A wall's top is attached to a floor over part of it and kept in its recipe's `attached`; the
/// regenerator's filled recipe gives the floor's underside (First's 3 m less the floor's 200 mm)
/// over the floor's outline in the wall's frame, and the builder parts the wall there (job 28.4).
/// An attachment the wall already has, a level, a wall and an element not in the model are
/// refused in words; a base attached where it would meet the top is refused in the other
/// program's words, and nothing is written. Detach takes one element at both ends, or all;
/// detaching what is not attached is refused. Each is one step of undo.
#[tokio::test]
async fn a_walls_top_and_base_are_attached_to_floors_and_detached() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    stack
        .edit(
            "floor.create",
            floor_on_first("F-1", [-1000, -1000], [2000, 1000]),
        )
        .await
        .unwrap();
    stack
        .edit(
            "floor.create",
            floor_on_first("F-2", [3000, -1000], [5000, 1000]),
        )
        .await
        .unwrap();
    let top = json!({ "element": "W-1", "attach": "top", "to": "F-1" });

    undone_and_redone(&stack, "wall.attach", top.clone()).await;
    let wall = stack.record("W-1").await.unwrap();
    assert_eq!(wall.recipe.args["attached"], json!({ "top": ["F-1"] }));
    let mut reader = stack.store.begin().await.unwrap();
    let filled = construct_regen::joins::recipe_at(
        &mut reader,
        &i("p"),
        &i(DOCUMENT),
        &wall,
        construct_regen::parameters::At::Now,
    )
    .await
    .unwrap()
    .unwrap();
    let mm = |v: i32| {
        Value::String(
            construct_params::Value::Length(construct_params::Length::from_mm(v)).stored(),
        )
    };
    let corner = |x: i32, y: i32| json!([mm(x), mm(y)]);
    assert_eq!(
        filled.args["tops"],
        json!([{ "at": mm(2800), "outline": [corner(-1000, -1000), corner(2000, -1000),
                                             corner(2000, 1000), corner(-1000, 1000)] }])
    );
    assert!(!filled.args.contains_key("bases"));
    // The palette reads Top is Attached Yes and Base is Attached No, read only.
    let units = construct_params::Units::default();
    let rows = construct_regen::wall_measure::read_only_view(
        &mut reader,
        &i("p"),
        &i(DOCUMENT),
        &wall,
        &units,
    )
    .await
    .unwrap();
    let value = |id: &str| {
        rows.iter()
            .find(|row| row.id == id)
            .and_then(|row| row.value.clone())
    };
    assert_eq!(value("wall.top-attached").as_deref(), Some("yesno:yes"));
    assert_eq!(value("wall.base-attached").as_deref(), Some("yesno:no"));
    let top_row = rows
        .iter()
        .find(|row| row.id == "wall.top-attached")
        .unwrap();
    assert_eq!(top_row.name, "Top is Attached");
    assert_eq!(top_row.from, "read-only");

    let again = stack.edit("wall.attach", top.clone()).await.unwrap_err();
    assert_eq!(again, "W-1's top is already attached to F-1.");
    for (to, refusal) in [
        (
            "L-1",
            "A wall's top or base is attached to a floor, a ceiling or a roof; First is not one.",
        ),
        (
            "W-1",
            "A wall's top or base is attached to a floor, a ceiling or a roof; W-1 is not one.",
        ),
        ("F-9", "F-9 is not in this model."),
    ] {
        let args = json!({ "element": "W-1", "attach": "top", "to": to });
        assert_eq!(stack.edit("wall.attach", args).await.unwrap_err(), refusal);
    }
    let side = json!({ "element": "W-1", "attach": "side", "to": "F-2" });
    assert_eq!(
        stack.edit("wall.attach", side).await.unwrap_err(),
        "A wall is attached at its top or its base, not side."
    );

    // F-2's top is First, 3 m: the wall's base there would be at its top.
    let before = stack.rows("piece").await;
    let base = json!({ "element": "W-1", "attach": "base", "to": "F-2" });
    assert_eq!(
        stack.edit("wall.attach", base).await.unwrap_err(),
        "Joining the highlighted wall to the highlighted element moves the wall's top below its bottom or its bottom above its top, or interferes with wall joins or holes in the wall."
    );
    assert_eq!(stack.rows("piece").await, before, "nothing written");

    stack
        .edit(
            "wall.attach",
            json!({ "element": "W-1", "attach": "top", "to": "F-2" }),
        )
        .await
        .unwrap();
    let wall = stack.record("W-1").await.unwrap();
    assert_eq!(
        wall.recipe.args["attached"],
        json!({ "top": ["F-1", "F-2"] })
    );

    undone_and_redone(
        &stack,
        "wall.detach",
        json!({ "element": "W-1", "to": "F-1" }),
    )
    .await;
    let wall = stack.record("W-1").await.unwrap();
    assert_eq!(wall.recipe.args["attached"], json!({ "top": ["F-2"] }));
    let missing = json!({ "element": "W-1", "to": "F-1" });
    assert_eq!(
        stack.edit("wall.detach", missing).await.unwrap_err(),
        "W-1 is not attached to F-1."
    );
    undone_and_redone(&stack, "wall.detach", json!({ "element": "W-1" })).await;
    let wall = stack.record("W-1").await.unwrap();
    assert!(!wall.recipe.args.contains_key("attached"));
    assert_eq!(
        stack
            .edit("wall.detach", json!({ "element": "W-1" }))
            .await
            .unwrap_err(),
        "W-1 is not attached to anything."
    );
}

/// A wall's Base and Top Extension Distance (job 28.35), as the other program's 2027 has them
/// (construct-standard 02-walls, read 12 Dec 2026): each is refused in words while the wall's type
/// has no layer unlocked at that edge; with the exterior finish unlocked at its top and the
/// interior finish at its bottom, 400 mm and -300 mm take the wall's bounds from -300 to 3400 mm;
/// each is kept in the wall's recipe and left out at 0; the type locked again keeps them and they
/// do nothing; one entry, undone and redone. The type gives each layer's `extends` back, and a
/// membrane's is refused, writing nothing.
#[tokio::test]
async fn a_walls_extension_distances_move_its_unlocked_layers() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    let set = |args: Value| {
        let stack = &stack;
        let mut args = args;
        args["element"] = json!("W-1");
        async move { stack.edit("wall.levels", args).await }
    };
    for (args, words) in [
        (
            json!({ "top_extension": "400 mm" }),
            "W-1's type has no layer unlocked at its top, so its Top Extension Distance cannot be set.",
        ),
        (
            json!({ "base_extension": "-300 mm" }),
            "W-1's type has no layer unlocked at its bottom, so its Base Extension Distance cannot be set.",
        ),
    ] {
        assert_eq!(set(args.clone()).await, Err(words.to_owned()), "{args}");
    }
    let mut unlocked = layers_of(PARTITION);
    let last = unlocked["layers"].as_array().unwrap().len() - 1;
    unlocked["layers"][0]["extends"] = json!("top");
    unlocked["layers"][last]["extends"] = json!("bottom");
    let unlock = json!({ "type": PARTITION, "assembly": unlocked });
    stack
        .edit("wall.type.layers", unlock.clone())
        .await
        .unwrap();
    let extends: Vec<Extends> = assembly_of(&stack.wall_type(PARTITION).await)
        .unwrap()
        .layers()
        .iter()
        .map(|layer| layer.extends)
        .collect();
    assert_eq!(extends, [Extends::Top, Extends::None, Extends::Bottom]);
    let listed = walls::assembly_args(&assembly_of(&stack.wall_type(PARTITION).await).unwrap());
    assert_eq!(listed["layers"][0]["extends"], "top");
    assert!(listed["layers"][1].get("extends").is_none());
    assert_eq!(
        set(json!({ "top_extension": "a lot" })).await,
        Err("Elevation: \"a lot\" is not a number".to_owned())
    );

    set(json!({ "top_extension": "400 mm" })).await.unwrap();
    assert_eq!(
        stack.bounds("W-1").await,
        Ok(([0, -58, 0], [4000, 58, 3400]))
    );
    set(json!({ "base_extension": "-300 mm" })).await.unwrap();
    assert_eq!(
        stack.bounds("W-1").await,
        Ok(([0, -58, -300], [4000, 58, 3400]))
    );
    let kept = || async {
        stack
            .record("W-1")
            .await
            .unwrap()
            .recipe
            .args
            .get("extension")
            .cloned()
    };
    let stored = |mm: i64| json!(format!("length:q0:{}", mm * 6400));
    assert_eq!(
        kept().await,
        Some(json!({ "base": stored(-300), "top": stored(400) }))
    );
    set(json!({ "base_extension": "0" })).await.unwrap();
    assert_eq!(kept().await, Some(json!({ "top": stored(400) })));
    assert_eq!(
        stack.bounds("W-1").await,
        Ok(([0, -58, 0], [4000, 58, 3400]))
    );

    // Locked again: the wall keeps its distance, and it does nothing.
    stack
        .edit(
            "wall.type.layers",
            json!({ "type": PARTITION, "assembly": layers_of(PARTITION) }),
        )
        .await
        .unwrap();
    assert_eq!(kept().await, Some(json!({ "top": stored(400) })));
    assert_eq!(
        stack.bounds("W-1").await,
        Ok(([0, -58, 0], [4000, 58, 3000]))
    );
    stack.edit("wall.type.layers", unlock).await.unwrap();
    assert_eq!(
        stack.bounds("W-1").await,
        Ok(([0, -58, 0], [4000, 58, 3400]))
    );
    set(json!({ "top_extension": "0 mm" })).await.unwrap();
    assert_eq!(kept().await, None);

    let mut membrane = layers_of(PARTITION);
    membrane["layers"].as_array_mut().unwrap().insert(
        1,
        json!({ "function": "membrane", "thickness": "0", "material": "membrane-polyethylene",
                "wraps": false, "extends": "both" }),
    );
    membrane["core"]["exterior"] = json!(2);
    membrane["core"]["interior"] = json!(3);
    let before = stack.record(PARTITION).await.unwrap();
    assert_eq!(
        stack
            .edit(
                "wall.type.layers",
                json!({ "type": PARTITION, "assembly": membrane })
            )
            .await,
        Err(
            "layer 1 is 0 thick and so has no region to extend past the wall's top or base"
                .to_owned()
        )
    );
    assert_eq!(
        stack.record(PARTITION).await.unwrap(),
        before,
        "nothing was written"
    );
    undone_and_redone(
        &stack,
        "wall.levels",
        json!({ "element": "W-1", "top_extension": "250 mm", "base_extension": "-50 mm" }),
    )
    .await;
}

/// A wall's base and top are set after it is drawn, as the other program's Constraints and its
/// shape arrows set them (piece A243, construct-standard 02-walls, read in its 2027 on 12 Dec
/// 2026): the top's offset on its level, the base's offset with the top staying on its level, an
/// unconnected height, the base arrow keeping an unconnected top where it was (offset and height
/// together), the base moved to another level keeping its offset, and the top tied again; each
/// one entry, undone and redone; every refusal in words, writing nothing.
#[tokio::test]
async fn a_walls_base_and_top_are_set_as_its_constraints_and_its_shape_arrows_set_them() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    let set = |args: Value| {
        let stack = &stack;
        let mut args = args;
        args["element"] = json!("W-1");
        async move { stack.edit("wall.levels", args).await }
    };
    let props = |key: &str| {
        let stack = &stack;
        let key = key.to_owned();
        async move { stack.record("W-1").await.unwrap().props.get(&key).cloned() }
    };
    // Where its base stands on its level, and how high it is built: its bounds are its own, from
    // its base up.
    let span = || async {
        let base = props("@level.offset").await;
        let steps = |text: String| text.rsplit(':').next().unwrap().parse::<i64>().unwrap();
        let base = base.map_or(0, |text| steps(text) / 6400);
        stack
            .bounds("W-1")
            .await
            .map(|(lo, hi)| [base, hi[2] - lo[2]])
    };
    assert_eq!(span().await, Ok([0, 3000]));

    // The top arrow of a wall up to a level: its top offset, the level kept.
    set(json!({ "top_offset": "450 mm" })).await.unwrap();
    assert_eq!(span().await, Ok([0, 3450]));
    assert_eq!(props("@top.level").await.as_deref(), Some("L-1"));
    // Its base arrow: the base offset alone, the top staying on its level.
    set(json!({ "offset": "250 mm" })).await.unwrap();
    assert_eq!(span().await, Ok([250, 3200]));
    // Unconnected Height: the top unconnected at that height above the base.
    set(json!({ "height": "2500 mm" })).await.unwrap();
    assert_eq!(span().await, Ok([250, 2500]));
    assert_eq!(props("@top.level").await, None);
    // The base arrow of an unconnected wall keeps its top: offset and height together.
    set(json!({ "offset": "-350 mm", "height": "3100 mm" }))
        .await
        .unwrap();
    assert_eq!(span().await, Ok([-350, 3100]));
    // Its top arrow: the height alone.
    set(json!({ "height": "2900 mm" })).await.unwrap();
    assert_eq!(span().await, Ok([-350, 2900]));
    // The base on another level keeps its offset, and an unconnected top its height.
    set(json!({ "level": "L-1" })).await.unwrap();
    assert_eq!(span().await, Ok([-350, 2900]));
    assert_eq!(props("@level").await.as_deref(), Some("L-1"));
    // Back on Ground, its top tied to First again, at a top offset given.
    set(json!({ "level": "L-g", "top": "L-1", "top_offset": "100 mm" }))
        .await
        .unwrap();
    assert_eq!(span().await, Ok([-350, 3450]));
    // A top tied again with no offset given keeps the one it has.
    set(json!({ "top": "L-1" })).await.unwrap();
    assert_eq!(span().await, Ok([-350, 3450]));

    let before = stack.record("W-1").await.unwrap();
    for (args, words) in [
        (
            json!({}),
            "This command needs a base (`level`, `offset`), a top (`top`, `top_offset`, `height`) or an extension distance (`base_extension`, `top_extension`).",
        ),
        (
            json!({ "top": "L-1", "height": "2 m" }),
            "A wall's top is tied to a level or given as a height, not both.",
        ),
        (
            json!({ "height": "2 m", "top_offset": "100 mm" }),
            "A top offset is measured from a top level; an unconnected top has none.",
        ),
        (
            json!({ "height": "0" }),
            "W-1 would be 0 mm high: a top is above its base.",
        ),
        (
            json!({ "offset": "a lot" }),
            "Elevation: \"a lot\" is not a number",
        ),
        (
            json!({ "offset": "4 m" }),
            "W-1's top would be -900 mm from its base: a top is above its base.",
        ),
        (
            json!({ "level": "L-9" }),
            "There is no level L-9 in this model.",
        ),
    ] {
        assert_eq!(set(args.clone()).await, Err(words.to_owned()), "{args}");
    }
    assert_eq!(
        stack
            .edit("wall.levels", json!({ "element": "L-g", "offset": "1 m" }))
            .await,
        Err("Ground is not a wall with a top, so it has no base and top to set.".to_owned())
    );
    assert_eq!(
        stack
            .edit("wall.levels", json!({ "element": "W-9", "offset": "1 m" }))
            .await,
        Err("W-9 is not in this model.".to_owned())
    );
    assert_eq!(
        stack.record("W-1").await.unwrap(),
        before,
        "nothing was written"
    );
    // An unconnected top has no top offset to change.
    set(json!({ "height": "2 m" })).await.unwrap();
    assert_eq!(
        set(json!({ "top_offset": "100 mm" })).await,
        Err(
            "W-1's top is unconnected, so it has no top offset: tie it to a level first."
                .to_owned()
        )
    );
    undone_and_redone(
        &stack,
        "wall.levels",
        json!({ "element": "W-1", "offset": "-100 mm", "height": "1850 mm" }),
    )
    .await;
}

/// Job 28.32, piece A253: a wall's Cross-Section Definition, as the other program's (read in its
/// 2027, 12 Dec 2026): Slanted starts at 0, an angle leans its top toward its interior for a
/// positive value, its base widened across by 1/cos about its line; Vertical removes the angle,
/// and Slanted again starts at 0 again; out of range is refused in the other program's words.
#[tokio::test]
async fn a_walls_cross_section_slants_it_by_its_angle_from_vertical() {
    let stack = Stack::new().await;
    a_partition(&stack).await;
    let set = |args: Value| {
        let stack = &stack;
        let mut args = args;
        args["element"] = json!("W-1");
        async move { stack.edit("wall.slant", args).await }
    };
    let kept = || async {
        stack
            .record("W-1")
            .await
            .unwrap()
            .recipe
            .args
            .get("slant")
            .cloned()
    };
    let upright = Ok(([0, -58, 0], [4000, 58, 3000]));
    assert_eq!(
        set(json!({ "angle": "10" })).await,
        Err("W-1 is vertical, so it has no Angle From Vertical: make its Cross-Section Slanted first.".to_owned())
    );
    assert_eq!(
        set(json!({})).await,
        Err("This command needs a Cross-Section (`cross_section`) or an Angle From Vertical (`angle`).".to_owned())
    );
    assert_eq!(
        set(json!({ "cross_section": "tapered" })).await,
        Err("Cross-Section is vertical or slanted, not tapered.".to_owned())
    );

    set(json!({ "cross_section": "slanted" })).await.unwrap();
    assert_eq!(kept().await, Some(json!("angle:0")));
    assert_eq!(stack.bounds("W-1").await, upright);
    // 10 degrees: each face 58 mm from the line becomes 58 / cos 10 = 58.894 mm at the base, and
    // the top leans 3000 tan 10 = 528.98 mm toward the interior (+y): 587.88 mm on that side.
    set(json!({ "angle": "10°" })).await.unwrap();
    assert_eq!(kept().await, Some(json!("angle:90000000")));
    assert_eq!(
        stack.bounds("W-1").await,
        Ok(([0, -59, 0], [4000, 588, 3000]))
    );
    // It turns about its base level: lifted 500 by its Base Offset, its base moves 500 tan 10 =
    // 88.16 mm across toward the interior, as the other program's (88.2, read 12 Dec 2026).
    stack
        .edit(
            "wall.levels",
            json!({ "element": "W-1", "offset": "500 mm" }),
        )
        .await
        .unwrap();
    // Its top stays on the level above, so it is 2500 high: the base 29.27..147.05 across, the top
    // that and 2500 tan 10 = 440.82 more, 470.09..587.87.
    assert_eq!(
        stack.bounds("W-1").await,
        Ok(([0, 29, 0], [4000, 588, 2500]))
    );
    stack
        .edit("wall.levels", json!({ "element": "W-1", "offset": "0" }))
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("W-1").await,
        Ok(([0, -59, 0], [4000, 588, 3000]))
    );
    set(json!({ "angle": "-10" })).await.unwrap();
    assert_eq!(
        stack.bounds("W-1").await,
        Ok(([0, -588, 0], [4000, 59, 3000]))
    );
    for out in ["90", "-90", "135"] {
        assert_eq!(
            set(json!({ "angle": out })).await,
            Err("Please enter a value between -90.0° and 90.0°.".to_owned()),
            "{out}"
        );
    }
    assert_eq!(kept().await, Some(json!("angle:-90000000")));
    // Kept Slanted with no angle given, it keeps its angle.
    set(json!({ "cross_section": "slanted" })).await.unwrap();
    assert_eq!(kept().await, Some(json!("angle:-90000000")));

    set(json!({ "cross_section": "vertical" })).await.unwrap();
    assert_eq!(kept().await, None);
    assert_eq!(stack.bounds("W-1").await, upright);
    set(json!({ "cross_section": "slanted" })).await.unwrap();
    assert_eq!(kept().await, Some(json!("angle:0")));

    // Joined with another wall at an end, it is slanted and both build (piece A254: the other
    // program keeps a slanted wall joined, each cut by the other's faces where they stand).
    set(json!({ "cross_section": "vertical" })).await.unwrap();
    stack
        .edit(
            "wall.draw",
            draw("W-2", PARTITION, ["4 m", "0"], ["4 m", "3 m"]),
        )
        .await
        .unwrap();
    set(json!({ "cross_section": "slanted" })).await.unwrap();
    set(json!({ "angle": "10°" })).await.unwrap();
    assert_eq!(kept().await, Some(json!("angle:90000000")));
    assert!(stack.bounds("W-2").await.is_ok());
    // Undone, the slant, the angle and the other wall go, and the joint with it.
    for _ in 0..3 {
        stack.edit("edit.undo", json!({})).await.unwrap();
    }
    assert_eq!(kept().await, None);
    // What a slanted wall cannot have yet is refused, naming the piece that builds it.
    let mut unlocked = layers_of(PARTITION);
    unlocked["layers"][0]["extends"] = json!("top");
    stack
        .edit(
            "wall.type.layers",
            json!({ "type": PARTITION, "assembly": unlocked }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "wall.levels",
            json!({ "element": "W-1", "top_extension": "400 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(
        set(json!({ "cross_section": "slanted" })).await,
        Err("W-1 cannot be slanted yet while it has layers run past its top or base (job 28.32, piece A258).".to_owned())
    );
    // Undone, its layers end at its top and base again; a door in it is refused.
    for _ in 0..2 {
        stack.edit("edit.undo", json!({})).await.unwrap();
    }
    let door = json!({ "element": "D-1", "host": "W-1", "face": "box.exterior", "along": "1200 mm",
                       "recipe": { "owner": "construct", "schema": 1, "op": "door.single",
                                   "op_version": 1,
                                   "args": { "width": 900, "thickness": 100, "height": 2100 } } });
    stack.edit("hosted.place", door).await.unwrap();
    assert_eq!(
        set(json!({ "cross_section": "slanted" })).await,
        Err("W-1 cannot be slanted yet while it has doors, windows or openings in it (job 28.32, piece A255).".to_owned())
    );
    // Undone, the door goes; its top attached to a roof is refused.
    stack.edit("edit.undo", json!({})).await.unwrap();
    stack.edit("roof.defaults", json!({})).await.unwrap();
    let corner = |id: &str, x: &str, y: &str| json!({ "id": id, "at": [x, y] });
    let footprint = json!({ "outer": [corner("e0", "-0.5 m", "-1 m"), corner("e1", "4.5 m", "-1 m"),
                                      corner("e2", "4.5 m", "1 m"), corner("e3", "-0.5 m", "1 m")] });
    stack
        .edit(
            "roof.create",
            json!({ "element": "R-1", "type": "roof-concrete-200-insulated", "level": "L-1",
                    "footprint": footprint, "form": "mono", "pitch": "30°", "eaves": ["e0"] }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "wall.attach",
            json!({ "element": "W-1", "attach": "top", "to": "R-1" }),
        )
        .await
        .unwrap();
    assert_eq!(
        set(json!({ "cross_section": "slanted" })).await,
        Err("W-1 cannot be slanted yet while it has its top or base attached (job 28.32, piece A258).".to_owned())
    );
    assert_eq!(kept().await, None);
}

/// A two-layer type, a 20 finish over a 200 structure, with `vertical` when given.
fn finish_over_structure(finish: &str, vertical: Option<Value>) -> Value {
    let mut assembly = json!({
        "core": { "exterior": 1, "interior": 2 },
        "layers": [
            { "function": "finish", "thickness": finish, "material": "plasterboard-gypsum", "wraps": false },
            { "function": "structure", "thickness": "200 mm", "material": "concrete-regular", "wraps": false },
        ],
    });
    if let Some(vertical) = vertical {
        assembly["vertical"] = vertical;
    }
    assembly
}

/// A wall type's vertical structure (job 28.35) goes through the log as the other program's Edit
/// Assembly makes it: the structure's middle, from 2000 up to 1500 down, given to the finish, the
/// type drawn at 8000 with its cut-off at 6500 (read 12 Dec 2026). It is listed as it was sent;
/// layers sent without it keep it, unless a thickness changes; a cut-off its boundaries do not
/// keep is refused in words; a plain type's new Sample Height moves its cut-off to its top, and
/// its layers set anew put it back at half.
#[tokio::test]
async fn a_wall_types_vertical_structure_is_sent_kept_and_listed() {
    let stack = Stack::new().await;
    let listed = || async {
        let mut snapshot = stack.store.snapshot().await.unwrap();
        let view = walls::read_wall_types(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap()
            .unwrap();
        view.types
            .iter()
            .find(|t| t.id == "T-split")
            .map(|t| t.assembly.clone())
            .unwrap()
    };
    let vertical = json!({
        "sample": "8000 mm",
        "cutoff": "6500 mm",
        "regions": [
            { "layer": 0, "across": ["0 mm", "20 mm"], "up": [{ "base": "0 mm" }, { "top": "0 mm" }] },
            { "layer": 0, "across": ["20 mm", "220 mm"], "up": [{ "base": "2000 mm" }, { "top": "1500 mm" }] },
            { "layer": 1, "across": ["20 mm", "220 mm"], "up": [{ "base": "0 mm" }, { "base": "2000 mm" }] },
            { "layer": 1, "across": ["20 mm", "220 mm"], "up": [{ "top": "1500 mm" }, { "top": "0 mm" }] },
        ],
    });
    let split = finish_over_structure("20 mm", Some(vertical.clone()));
    stack
        .edit(
            "wall.type.create",
            json!({ "type": "T-split", "name": "Split", "assembly": split }),
        )
        .await
        .unwrap();
    assert_eq!(listed().await, split);
    let ty = assembly_of(&stack.wall_type("T-split").await).unwrap();
    assert_eq!(ty.regions().len(), 4);
    assert_eq!(ty.least_height(), construct_params::Length::from_mm(3500));

    // A change of a layer's material, sent without the vertical structure, keeps it.
    let mut painted = finish_over_structure("20 mm", None);
    painted["layers"][0]["material"] = json!("timber-douglas-fir");
    stack
        .edit(
            "wall.type.layers",
            json!({ "type": "T-split", "assembly": painted }),
        )
        .await
        .unwrap();
    let mut expected = painted.clone();
    expected["vertical"] = vertical.clone();
    assert_eq!(listed().await, expected);

    // A thickness changed without the regions is refused; so is a cut-off at a boundary kept
    // from the base, and a Sample Height no taller than the least a wall may be.
    let thicker = finish_over_structure("25 mm", None);
    assert_eq!(
        stack
            .edit(
                "wall.type.layers",
                json!({ "type": "T-split", "assembly": thicker }),
            )
            .await
            .unwrap_err(),
        "a type whose layers change up its height takes a change of its layers' thicknesses with its regions"
    );
    let mut low = vertical.clone();
    low["cutoff"] = json!("2000 mm");
    assert_eq!(
        stack
            .edit(
                "wall.type.layers",
                json!({ "type": "T-split", "assembly": finish_over_structure("20 mm", Some(low)) }),
            )
            .await
            .unwrap_err(),
        "a cut-off height of 2000 mm is not between 0 and the Sample Height 8000 mm, above every boundary kept from the wall's base and at or below every boundary kept from its top"
    );
    let mut short = vertical.clone();
    short["sample"] = json!("3500 mm");
    short["cutoff"] = json!("2000 mm");
    assert_eq!(
        stack
            .edit(
                "wall.type.layers",
                json!({ "type": "T-split", "assembly": finish_over_structure("20 mm", Some(short)) }),
            )
            .await
            .unwrap_err(),
        "a Sample Height of 3500 mm is not above 3500 mm, the least a wall of this type may be"
    );

    // An empty vertical structure is the plain type at 6000: nothing is listed.
    let plain = finish_over_structure("20 mm", Some(json!({})));
    stack
        .edit(
            "wall.type.layers",
            json!({ "type": "T-split", "assembly": plain }),
        )
        .await
        .unwrap();
    assert_eq!(listed().await, finish_over_structure("20 mm", None));
    // A cut-off left out is half the Sample Height. A plain type drawn at 8000 with its cut-off at
    // its top, as the other program's moves it there: layers set anew keep the Sample Height and
    // put the cut-off back at half.
    let halved = finish_over_structure("20 mm", Some(json!({ "sample": "8000 mm" })));
    stack
        .edit(
            "wall.type.layers",
            json!({ "type": "T-split", "assembly": halved }),
        )
        .await
        .unwrap();
    assert_eq!(listed().await["vertical"], json!({ "sample": "8000 mm" }));
    let tall = finish_over_structure(
        "20 mm",
        Some(json!({ "sample": "8000 mm", "cutoff": "8000 mm" })),
    );
    stack
        .edit(
            "wall.type.layers",
            json!({ "type": "T-split", "assembly": tall }),
        )
        .await
        .unwrap();
    assert_eq!(
        listed().await["vertical"],
        json!({ "sample": "8000 mm", "cutoff": "8000 mm" })
    );
    stack
        .edit(
            "wall.type.layers",
            json!({ "type": "T-split", "assembly": finish_over_structure("20 mm", None) }),
        )
        .await
        .unwrap();
    assert_eq!(listed().await["vertical"], json!({ "sample": "8000 mm" }));
}

/// A wall no taller than its type's regions allow (the structure's middle from 2000 up to 1500 down:
/// 3500) is refused when drawn, in the other program's words after the wall's name as every refused
/// drawing is (read 12 Dec 2026), as the builders
/// refuse it; one 4000 tall is taken, and its height set to 3500 or its top tied to a level 3000
/// up is refused the same, writing nothing. Before, the command took the wall and only the build
/// failed.
#[tokio::test]
async fn a_wall_no_taller_than_its_types_regions_allow_is_refused_when_drawn_or_lowered() {
    let stack = Stack::new().await;
    two_levels(&stack).await;
    let vertical = json!({
        "sample": "8000 mm",
        "cutoff": "6500 mm",
        "regions": [
            { "layer": 0, "across": ["0 mm", "20 mm"], "up": [{ "base": "0 mm" }, { "top": "0 mm" }] },
            { "layer": 0, "across": ["20 mm", "220 mm"], "up": [{ "base": "2000 mm" }, { "top": "1500 mm" }] },
            { "layer": 1, "across": ["20 mm", "220 mm"], "up": [{ "base": "0 mm" }, { "base": "2000 mm" }] },
            { "layer": 1, "across": ["20 mm", "220 mm"], "up": [{ "top": "1500 mm" }, { "top": "0 mm" }] },
        ],
    });
    let split = finish_over_structure("20 mm", Some(vertical));
    stack
        .edit(
            "wall.type.create",
            json!({ "type": "T-split", "name": "Split", "assembly": split }),
        )
        .await
        .unwrap();
    let refused = stack
        .edit(
            "wall.draw",
            draw("W-1", "T-split", ["0", "0"], ["4 m", "0"]),
        )
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "W-1: Wall is shorter than minimum height allowed by its type. It is 3000 and must be at least 3500."
    );
    assert!(stack.record("W-1").await.is_none());

    let mut tall = draw("W-1", "T-split", ["0", "0"], ["4 m", "0"]);
    tall.as_object_mut().unwrap().remove("top");
    tall["height"] = json!("4000 mm");
    stack.edit("wall.draw", tall).await.unwrap();
    let before = stack.record("W-1").await.unwrap();
    for (args, height) in [
        (json!({ "element": "W-1", "height": "3500 mm" }), 3500),
        (json!({ "element": "W-1", "top": "L-1" }), 3000),
    ] {
        assert_eq!(
            stack.edit("wall.levels", args).await.unwrap_err(),
            format!(
                "Wall is shorter than minimum height allowed by its type. It is {height} and must be at least 3500."
            )
        );
        assert_eq!(stack.record("W-1").await.unwrap(), before);
    }
    stack
        .edit(
            "wall.levels",
            json!({ "element": "W-1", "height": "3501 mm" }),
        )
        .await
        .unwrap();
}
