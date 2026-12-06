//! Placed families through the edit log, on the test store (job 7.1, piece A64): a door or a window
//! of the library placed on a wall's side (`family.place`), changed to another type
//! (`family.retype`), moved along its wall or to another (`family.move`), flipped (`family.flip`),
//! given values of its own (`family.set`) and deleted (`family.delete`), each with undo and redo,
//! each refusal in words, the generic commands turned away naming the right one, and the library
//! as the page lists it. Then the families a document holds (job 7.6, piece A73): loaded from the
//! library and as text (`family.load`), loaded when first placed, built from the document with no
//! library, reloaded with every copy kept (`family.reload`), swapped (`family.swap`), generated
//! (`family.generate`) and removed (`family.remove`), each refusal in words and each undone and
//! redone.
//!
//! The builder is the stand-in on its own edition, except that a wall built with what is hosted
//! on it lists each hosted element's key and its place in the wall in the body's bytes. The
//! kernel's builder cuts real openings on the same calls in the server's `tests/kernel.rs`.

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

use construct_api::cloud::{Access, ProjectCommands, walls};
use construct_model::element::Element;
use construct_model::geometry::{Built, Edition, Geometry, GeometryError, Hosted, Recipe};
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Team};
use construct_regen::regenerator::Regenerator;
use construct_regen::stand_in::Boxes;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Reader, Scope, Txn, read_row, to_row};
use kit_sync::{Clock, Orderers, Reply};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const DOCUMENT: &str = "doc";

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

/// The orderer's time, set by the test.
struct Fixed(AtomicU64);

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// The stand-in, on its own edition, except that a host built with what is hosted in it lists
/// each hosted element in its body: its key, where it sits in the host's frame and its width.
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
            .map(|h| {
                json!({ "key": h.key, "at": [h.at.x, h.at.y, h.at.z],
                        "width": h.recipe.args.get("turn") })
            })
            .collect();
        built.body = serde_json::to_vec(&json!({ "host": host.op, "cut": cuts })).unwrap();
        Ok(built)
    }
}

struct Stack {
    store: Memory,
    orderers: Orderers<Memory, ProjectCommands<Memory, Yes>>,
    regen: Regenerator<Memory, MemoryFiles>,
    #[allow(dead_code)]
    files: MemoryFiles,
    clock: Arc<Fixed>,
    next: AtomicU64,
}

impl Stack {
    async fn new(geometry: Arc<dyn Geometry>) -> Self {
        let store = Memory::new();
        let files = MemoryFiles::default();
        let access = Arc::new(Access::new(store.clone(), Yes));
        let commands = ProjectCommands::new(store.clone(), access, 30_000, geometry.edition());
        let clock = Arc::new(Fixed(AtomicU64::new(1_000_000)));
        let orderers = Orderers::new(store.clone(), Arc::new(commands), clock.clone(), 50);
        let regen = Regenerator::new(store.clone(), files.clone(), geometry)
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
        let stack = Self {
            store,
            orderers,
            regen,
            files,
            clock,
            next: AtomicU64::new(0),
        };
        let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
        stack.edit("model.add", args).await.unwrap();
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

    async fn record(&self, id: &str) -> Option<(String, Element)> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let pointer = kit_store::Place::Piece {
            project: i("p"),
            document: i(DOCUMENT),
            piece: i(id),
        };
        let hash: String = read_row(&mut snapshot, &pointer.key()).await.unwrap()?;
        let record = kit_store::Place::Record {
            project: i("p"),
            hash: i(&hash),
        };
        let element = read_row(&mut snapshot, &record.key()).await.unwrap()?;
        Some((hash, element))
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

    /// A body's bytes, once regenerated.
    async fn body(&self, id: &str) -> Value {
        let row = self.built(id).await;
        let BuiltResult::Shape { body, .. } = row.result else {
            panic!("{id} did not build: {:?}", row.result);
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
        serde_json::from_slice(&bytes).unwrap()
    }

    /// What a wall was cut by: each door's key, where it sits in the wall and its width.
    async fn cuts(&self, id: &str) -> Vec<(String, [i64; 3], i64)> {
        let body = self.body(id).await;
        body["cut"]
            .as_array()
            .map(|cuts| {
                cuts.iter()
                    .map(|c| {
                        let at = |n: usize| c["at"][n].as_i64().unwrap();
                        let key = c["key"].as_str().unwrap().to_owned();
                        (key, [at(0), at(1), at(2)], c["width"].as_i64().unwrap())
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Every derived row of the project, as bytes.
    #[allow(dead_code)]
    async fn derived(&self) -> BTreeMap<String, Vec<u8>> {
        let mut rows = BTreeMap::new();
        let mut snapshot = self.store.snapshot().await.unwrap();
        for table in ["body", "display", "built", "area", "kind", "reads"] {
            let prefix = Scope::Project(i("p")).table_prefix(table, &[]);
            for (key, value) in snapshot.scan(&prefix).await.unwrap() {
                rows.insert(key.as_str().to_owned(), value);
            }
        }
        rows
    }
}

const WINDOW: &str = "library.doors-windows.fixed-window";
const DOOR: &str = "library.doors-windows.single-swing-door";

/// A layered wall `id` of the default partition, 4 m along x from (1000, 2000), 2.7 m high on
/// level 1, drawn as a person draws one.
async fn a_layered_wall(stack: &Stack, id: &str) {
    let partition = walls::default_type_args().unwrap().remove(0);
    let ty = partition["type"].clone();
    // a second wall of the same type finds its type already made
    let _ = stack.edit("wall.type.create", partition).await;
    let draw = json!({ "element": id, "type": ty, "start": ["1000 mm", "2000 mm"],
                       "end": ["5000 mm", "2000 mm"], "level": 1, "height": "2700 mm" });
    stack.edit("wall.draw", draw).await.unwrap();
}

/// `family.place`'s arguments: family `family` of type `ty`, as `id`, on the `side` of `host`,
/// `along` it.
fn place(id: &str, family: &str, ty: &str, host: &str, side: &str, along: &str) -> Value {
    json!({ "element": id, "family": family, "type": ty, "host": host, "side": side,
            "along": along })
}

async fn window_on_wall() -> Stack {
    let stack = Stack::new(Arc::new(Cutter)).await;
    a_layered_wall(&stack, "W-1").await;
    stack
        .edit(
            "family.place",
            place("F-1", WINDOW, "w1200x1200", "W-1", "exterior", "1200 mm"),
        )
        .await
        .unwrap();
    stack
}

/// A window of the library is placed on a wall's side: its record names the family by its content
/// id and its type, its wall by the face, its offsets as stored lengths, and carries its family's
/// category (windows), not generic models; the wall is built with it, seated on the wall's centre
/// plane; undo takes it away and redo puts it back, the same bytes.
#[tokio::test]
async fn a_window_is_placed_on_a_wall_with_its_familys_category() {
    let stack = window_on_wall().await;
    let (_, window) = stack.record("F-1").await.unwrap();
    assert_eq!(window.kind, "window");
    assert_eq!(window.props["@category"], "400");
    assert_eq!(window.props["@host.along"], "length:q0:7680000");
    assert_eq!(window.props["@host.up"], "length:q0:0");
    assert_eq!(window.recipe.op, "family.instance");
    assert_eq!(window.recipe.args["type"], "w1200x1200");
    assert!(
        window.recipe.args["family"]
            .as_str()
            .unwrap()
            .starts_with("sha256:")
    );
    assert_eq!(window.references.len(), 1);
    assert_eq!(window.references[0].element.as_str(), "W-1");
    assert_eq!(window.references[0].kind, "face");
    assert_eq!(window.references[0].signature.as_deref(), Some("exterior"));
    // on the centre plane of the wall (y 2000), 1200 along from x 1000
    assert_eq!(
        [window.placement.x, window.placement.y, window.placement.z],
        [2200, 2000, 0]
    );
    assert_eq!(
        stack.cuts("W-1").await,
        [("F-1".to_owned(), [2200, 2000, 0], 2)]
    );
    let (hash, _) = stack.record("F-1").await.unwrap();
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert!(stack.record("F-1").await.is_none());
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(stack.record("F-1").await.unwrap().0, hash);
    let door = place("F-2", DOOR, "d900x2100", "W-1", "interior", "3 m");
    stack.edit("family.place", door).await.unwrap();
    let (_, door) = stack.record("F-2").await.unwrap();
    assert_eq!(door.kind, "door");
    assert_eq!(door.props["@category"], "300");
}

/// A family is changed to another type of its own: a type it does not have is refused saying what
/// it has, the same type is refused, a type is undone and redone; a type too wide for its place is
/// refused.
#[tokio::test]
async fn a_family_is_retyped_with_undo_and_redo() {
    let stack = window_on_wall().await;
    let (before, _) = stack.record("F-1").await.unwrap();
    let nothing = stack
        .edit("family.retype", json!({ "element": "F-1", "type": "w1x1" }))
        .await
        .unwrap_err();
    assert!(
        nothing.starts_with("Fixed window has no type w1x1; its types are 600 x 600 (w600x600)"),
        "{nothing}"
    );
    let same = stack
        .edit(
            "family.retype",
            json!({ "element": "F-1", "type": "w1200x1200" }),
        )
        .await
        .unwrap_err();
    assert_eq!(same, "F-1 is already of type w1200x1200.");
    stack
        .edit(
            "family.retype",
            json!({ "element": "F-1", "type": "w1800x1200" }),
        )
        .await
        .unwrap();
    let (_, window) = stack.record("F-1").await.unwrap();
    assert_eq!(window.recipe.args["type"], "w1800x1200");
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.record("F-1").await.unwrap().0, before);
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(stack.record("F-1").await.unwrap().1, window);
    // at 4100 mm along a 4 m wall its point is past the wall's end
    stack
        .edit(
            "family.move",
            json!({ "element": "F-1", "along": "4100 mm" }),
        )
        .await
        .unwrap_err();
}

/// A family moves along its wall, to another wall, and is flipped to the other side at the same
/// place; its point past the wall's end is refused in words; each can be undone and redone.
#[tokio::test]
async fn a_family_is_moved_flipped_and_refused_past_the_walls_end() {
    let stack = window_on_wall().await;
    stack
        .edit("family.move", json!({ "element": "F-1", "along": "2 m" }))
        .await
        .unwrap();
    let (_, moved) = stack.record("F-1").await.unwrap();
    assert_eq!(moved.props["@host.along"], "length:q0:12800000");
    assert_eq!(moved.placement.x, 3000);
    let refused = stack
        .edit(
            "family.move",
            json!({ "element": "F-1", "along": "4100 mm" }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "family F-1: its point is past the wall's end, off the wall that hosts it"
    );
    assert_eq!(stack.record("F-1").await.unwrap().1, moved);
    stack
        .edit("family.flip", json!({ "element": "F-1" }))
        .await
        .unwrap();
    let (_, flipped) = stack.record("F-1").await.unwrap();
    assert_eq!(flipped.references[0].signature.as_deref(), Some("interior"));
    assert_eq!(flipped.props["@host.along"], moved.props["@host.along"]);
    stack
        .edit("family.flip", json!({ "element": "F-1" }))
        .await
        .unwrap();
    assert_eq!(
        stack.record("F-1").await.unwrap().1.references[0]
            .signature
            .as_deref(),
        Some("exterior")
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.record("F-1").await.unwrap().1, flipped);
    stack.edit("edit.redo", json!({})).await.unwrap();
    // to another wall
    let ty = walls::default_type_args().unwrap()[0]["type"].clone();
    stack
        .edit(
            "wall.draw",
            json!({ "element": "W-2", "type": ty,
                    "start": ["1000 mm", "6000 mm"], "end": ["3000 mm", "6000 mm"],
                    "level": 1, "height": "2700 mm" }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "family.move",
            json!({ "element": "F-1", "host": "W-2", "along": "1 m" }),
        )
        .await
        .unwrap();
    let (_, other) = stack.record("F-1").await.unwrap();
    assert_eq!(other.references[0].element.as_str(), "W-2");
    assert_eq!(other.placement.y, 6000);
    let nowhere = stack
        .edit("family.move", json!({ "element": "F-1" }))
        .await
        .unwrap_err();
    assert!(nowhere.starts_with("A move needs"), "{nowhere}");
}

/// A window's sill height is its own value: set in words a person types, refused for a value its
/// type holds, for one it has not, for one that is worked out and for one that is not a length;
/// taken away, it reads its default again; each is undone and redone.
#[tokio::test]
async fn an_instance_value_is_set_changed_and_refused() {
    let stack = window_on_wall().await;
    let (plain, _) = stack.record("F-1").await.unwrap();
    stack
        .edit(
            "family.set",
            json!({ "element": "F-1", "values": { "sill_height": "1.1 m" } }),
        )
        .await
        .unwrap();
    let (_, window) = stack.record("F-1").await.unwrap();
    assert_eq!(window.recipe.args["value.sill_height"], "length:q0:7040000");
    let held = stack
        .edit(
            "family.set",
            json!({ "element": "F-1", "values": { "width": "1 m" } }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        held,
        "Width belongs to the type of Fixed window: change its type to change it."
    );
    let none = stack
        .edit(
            "family.set",
            json!({ "element": "F-1", "values": { "colour": "red" } }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        none,
        "Fixed window has no value called colour to set on a placed one."
    );
    let formula = stack
        .edit(
            "family.set",
            json!({ "element": "F-1", "values": { "glass_width": "1 m" } }),
        )
        .await
        .unwrap_err();
    assert_eq!(formula, "Glass width is worked out, so nothing sets it.");
    let text = stack
        .edit(
            "family.set",
            json!({ "element": "F-1", "values": { "sill_height": "high" } }),
        )
        .await
        .unwrap_err();
    assert!(text.contains("Sill height"), "{text}");
    stack
        .edit(
            "family.set",
            json!({ "element": "F-1", "values": { "sill_height": null } }),
        )
        .await
        .unwrap();
    let (reset, back) = stack.record("F-1").await.unwrap();
    assert!(!back.recipe.args.contains_key("value.sill_height"));
    assert_eq!(reset, plain);
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.record("F-1").await.unwrap().1, window);
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(stack.record("F-1").await.unwrap().0, plain);
}

/// A family is deleted with its own command and the delete is undone; the generic commands refuse
/// a family and name the right one.
#[tokio::test]
async fn the_generic_commands_refuse_a_family_and_name_its_own() {
    let stack = window_on_wall().await;
    let (hash, window) = stack.record("F-1").await.unwrap();
    let made = stack
        .edit(
            "element.create",
            json!({ "element": "F-9", "kind": "window", "placement": { "x": 0, "y": 0, "z": 0 },
                    "recipe": window.recipe }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        made,
        "A placed family is made with family.place, which seats it on its wall."
    );
    for (cmd, args, want) in [
        (
            "element.delete",
            json!({ "element": "F-1" }),
            "F-1 is a placed family: delete it with family.delete.",
        ),
        (
            "element.move",
            json!({ "element": "F-1", "placement": { "x": 0, "y": 0, "z": 0 } }),
            "F-1 is a placed family: move it along its wall or to another wall with family.move.",
        ),
        (
            "element.set",
            json!({ "element": "F-1", "name": "Window" }),
            "F-1 is a placed family: change its type with family.retype or its values with \
             family.set.",
        ),
        (
            "hosted.move",
            json!({ "element": "F-1", "along": "1 m" }),
            "F-1 is a placed family: move it along its wall or to another wall with family.move.",
        ),
    ] {
        assert_eq!(stack.edit(cmd, args).await.unwrap_err(), want, "{cmd}");
    }
    let hosted = stack
        .edit(
            "hosted.place",
            json!({ "element": "F-8", "host": "W-1", "face": "x", "along": "1 m",
                    "recipe": window.recipe }),
        )
        .await
        .unwrap_err();
    assert!(hosted.starts_with("A placed family is made with family.place"));
    // the wall that hosts it is not deleted; the family is, and the delete is undone
    let wall = stack
        .edit("element.delete", json!({ "element": "W-1" }))
        .await
        .unwrap_err();
    assert_eq!(
        wall,
        "W-1 still hosts 1 element: delete them, or host them elsewhere, first."
    );
    stack
        .edit("family.delete", json!({ "element": "F-1" }))
        .await
        .unwrap();
    assert!(stack.record("F-1").await.is_none());
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.record("F-1").await.unwrap().0, hash);
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert!(stack.record("F-1").await.is_none());
    let gone = stack
        .edit("family.delete", json!({ "element": "F-1" }))
        .await
        .unwrap_err();
    assert_eq!(gone, "That element no longer exists.");
    stack
        .edit("element.delete", json!({ "element": "W-1" }))
        .await
        .unwrap();
}

/// Every refusal of placing one, in words: a wall that is not there or not a wall, a side that is
/// not one, a family or a type the library lacks, an offset that is not a length, a family whose
/// point is past the wall's end, one on top of another; nothing is written by a refusal.
#[tokio::test]
async fn placing_a_family_is_refused_in_words() {
    let stack = window_on_wall().await;
    let mut refusals = Vec::new();
    for args in [
        place("F-2", WINDOW, "w1200x1200", "W-9", "exterior", "1 m"),
        place("F-2", WINDOW, "w1200x1200", "W-1", "top", "1 m"),
        place("F-2", "library.nothing", "x", "W-1", "exterior", "1 m"),
        place("F-2", WINDOW, "w1x1", "W-1", "exterior", "1 m"),
        place("F-2", WINDOW, "w1200x1200", "W-1", "exterior", "far"),
        place("F-2", WINDOW, "w1200x1200", "W-1", "exterior", "4100 mm"),
        place("F-2", WINDOW, "w1200x1200", "W-1", "exterior", "1300 mm"),
        place("F-1", WINDOW, "w1200x1200", "W-1", "exterior", "3 m"),
        json!({ "element": "F-2" }),
    ] {
        refusals.push(stack.edit("family.place", args).await.unwrap_err());
    }
    assert_eq!(
        refusals[0],
        "There is no element W-9 in this model to host it."
    );
    assert!(
        refusals[1].contains("top is not one of its sides"),
        "{}",
        refusals[1]
    );
    assert!(
        refusals[2].starts_with("There is no family library.nothing in the library; it has "),
        "{}",
        refusals[2]
    );
    assert!(
        refusals[3].starts_with("Fixed window has no type w1x1;"),
        "{}",
        refusals[3]
    );
    assert_ne!(refusals[4], "");
    assert_eq!(
        refusals[5],
        "family F-2: its point is past the wall's end, off the wall that hosts it"
    );
    assert_eq!(
        refusals[6],
        "family F-1 and family F-2: their openings overlap"
    );
    assert_eq!(refusals[7], "That element already exists.");
    assert!(refusals[8].starts_with("A placed family needs"));
    assert!(stack.record("F-2").await.is_none());
    let door_wall = stack
        .edit(
            "family.place",
            place("F-3", DOOR, "d900x2100", "F-1", "exterior", "1 m"),
        )
        .await
        .unwrap_err();
    assert_eq!(
        door_wall,
        "F-1 is not a wall: only a wall hosts a door or a window."
    );
}

/// The library as the page lists it: its fifteen families, each with its category, types and the
/// values each placed one holds.
#[test]
fn the_library_lists_its_families_for_the_page() {
    let all = construct_api::cloud::families::read_library();
    assert_eq!(all.len(), 15);
    assert_eq!(all.iter().filter(|f| f.hosting == "wall").count(), 3);
    assert_eq!(all.iter().filter(|f| f.hosting == "face").count(), 2);
    assert_eq!(all.iter().filter(|f| f.hosting == "unhosted").count(), 10);
    let desk = all.iter().find(|f| f.id == DESK).unwrap();
    assert_eq!(desk.kind, "family");
    assert_eq!(desk.category_name, "Furniture");
    assert_eq!(desk.types.len(), 3);
    let cabinet = all.iter().find(|f| f.id == CABINET).unwrap();
    assert_eq!(cabinet.values[0].key, "mount_height");
    assert_eq!(cabinet.values[0].shown, "1450 mm");
    let window = all.iter().find(|f| f.id == WINDOW).unwrap();
    assert_eq!(window.kind, "window");
    assert_eq!(window.category, 400);
    assert_eq!(window.category_name, "Windows");
    assert_eq!(window.types.len(), 8);
    assert_eq!(window.values[0].key, "sill_height");
    assert_eq!(window.values[0].shown, "900 mm");
    let door = all.iter().find(|f| f.id == DOOR).unwrap();
    assert_eq!(door.kind, "door");
    assert_eq!(door.values[0].key, "swing");
    assert_eq!(door.values[0].choices.len(), 2);
}

// Families a document holds (job 7.6, piece A73): loaded, reloaded keeping their copies, swapped,
// generated, removed, each refusal in words, each command undone and redone.

/// The library's fixed window as recipe text, changed by `change`.
fn window_text(change: impl FnOnce(&mut construct_families::Recipe)) -> String {
    let (_, recipe) = construct_regen::families::Library::baked()
        .family(WINDOW)
        .unwrap();
    let mut recipe = (*recipe).clone();
    change(&mut recipe);
    recipe.to_json()
}

/// The office window: the fixed window under another id and name, so a family no library holds.
fn office_window() -> String {
    window_text(|recipe| {
        recipe.id = i("office.window");
        "Office window".clone_into(&mut recipe.name);
    })
}

/// A width as stored text: `mm` millimetres of 6400 grid steps each, and `steps` more.
fn stored_mm(mm: i64, steps: i64) -> String {
    format!("length:q0:{}", mm * 6400 + steps)
}

/// The value of column `column` of type row `ty` set to `stored`.
fn set_row(recipe: &mut construct_families::Recipe, ty: &str, column: &str, stored: &str) {
    let table = recipe.type_table.as_mut().unwrap();
    let at = table
        .columns
        .iter()
        .position(|c| c.as_str() == column)
        .unwrap();
    let row = table
        .rows
        .iter_mut()
        .find(|r| r.key.as_str() == ty)
        .unwrap();
    stored.clone_into(&mut row.values[at]);
}

/// The keys of the types a family's record holds.
fn keys_of(record: &Element) -> Vec<String> {
    construct_regen::families::read_record(record)
        .unwrap()
        .type_keys()
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// A family is loaded from the library by its id and as recipe text: its record holds the recipe
/// in its one written form, its content id and its source, and has no shape; loading it again is
/// refused; each load is undone and redone.
#[tokio::test]
async fn a_family_is_loaded_from_the_library_and_as_text_with_undo_and_redo() {
    let stack = Stack::new(Arc::new(Cutter)).await;
    stack
        .edit("family.load", json!({ "family": WINDOW }))
        .await
        .unwrap();
    let (hash, record) = stack.record(WINDOW).await.unwrap();
    assert_eq!(record.kind, "family.recipe");
    assert_eq!(record.name, "Fixed window");
    assert_eq!(
        record.props["@family.source"],
        "library:library.doors-windows.fixed-window"
    );
    let family = construct_regen::families::read_record(&record).unwrap();
    assert_eq!(record.props["@family.content"], family.content.as_str());
    assert_eq!(record.props["@family.recipe"], family.text());
    let again = stack
        .edit("family.load", json!({ "family": WINDOW }))
        .await
        .unwrap_err();
    assert_eq!(
        again,
        "Fixed window (library.doors-windows.fixed-window) is already in this document: bring in \
         another version with family.reload."
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert!(stack.record(WINDOW).await.is_none());
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(stack.record(WINDOW).await.unwrap().0, hash);
    stack
        .edit("family.load", json!({ "recipe": office_window() }))
        .await
        .unwrap();
    let (_, office) = stack.record("office.window").await.unwrap();
    assert_eq!(office.props["@family.source"], "text");
    // a family's record has no shape, so the regenerator builds nothing for it
    stack.regen.catch_up(&i("p")).await.unwrap();
    let place = Place::Built {
        project: i("p"),
        document: i(DOCUMENT),
        element: i("office.window"),
    };
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let built: Option<BuiltElement> = read_row(&mut snapshot, &place.key()).await.unwrap();
    assert!(built.is_none());
}

/// Placing a library family the document does not hold loads it in the same entry: the copy
/// names the family in the document, and one undo takes both away.
#[tokio::test]
async fn placing_loads_a_library_family_on_first_use() {
    let stack = window_on_wall().await;
    let (_, window) = stack.record("F-1").await.unwrap();
    assert_eq!(window.recipe.args["family_id"], WINDOW);
    let (_, record) = stack.record(WINDOW).await.unwrap();
    assert_eq!(
        window.recipe.args["family"],
        record.props["@family.content"].as_str()
    );
    // the builder is handed the document's recipe; the record keeps only its name and version
    assert!(!window.recipe.args.contains_key("recipe"));
    assert_eq!(stack.cuts("W-1").await.len(), 1);
    stack
        .edit(
            "family.place",
            place("F-2", WINDOW, "w600x600", "W-1", "exterior", "3 m"),
        )
        .await
        .unwrap();
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert!(stack.record(WINDOW).await.is_some());
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert!(stack.record("F-1").await.is_none());
    assert!(stack.record(WINDOW).await.is_none());
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert!(stack.record(WINDOW).await.is_some());
    assert!(stack.record("F-1").await.is_some());
}

/// A family the document holds and no library does is placed, cut in its wall and built from the
/// document's record alone; a rebuild from the log gives the same bytes.
#[tokio::test]
async fn a_documents_own_family_builds_without_the_library() {
    use construct_regen::families::FamilySource;
    let stack = Stack::new(Arc::new(Cutter)).await;
    a_layered_wall(&stack, "W-1").await;
    stack
        .edit("family.load", json!({ "recipe": office_window() }))
        .await
        .unwrap();
    let (_, record) = stack.record("office.window").await.unwrap();
    let content = construct_families::ContentId::parse(&record.props["@family.content"]).unwrap();
    assert!(
        construct_regen::families::Library::baked()
            .recipe(&content)
            .is_none()
    );
    stack
        .edit(
            "family.place",
            place(
                "F-1",
                "office.window",
                "w1200x1200",
                "W-1",
                "exterior",
                "1200 mm",
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.cuts("W-1").await,
        [("F-1".to_owned(), [2200, 2000, 0], 2)]
    );
    let built = stack.built("F-1").await;
    assert!(
        matches!(built.result, BuiltResult::Shape { .. }),
        "{:?}",
        built.result
    );
    let before = stack.derived().await;
    stack.regen.rebuild(&i("p")).await.unwrap();
    assert_eq!(stack.derived().await, before);
}

/// A reload brings in a newer version: every copy keeps its place, host and type and names the
/// new version, its wall is cut again; the reload is undone and redone as one step.
#[tokio::test]
async fn a_reload_keeps_every_copy_with_undo_and_redo() {
    let stack = window_on_wall().await;
    stack
        .edit(
            "family.place",
            place("F-2", WINDOW, "w600x600", "W-1", "interior", "3 m"),
        )
        .await
        .unwrap();
    let (f1, one) = stack.record("F-1").await.unwrap();
    let (f2, two) = stack.record("F-2").await.unwrap();
    let newer = || window_text(|recipe| "Fixed window, second issue".clone_into(&mut recipe.name));
    stack
        .edit(
            "family.reload",
            json!({ "family": WINDOW, "recipe": newer() }),
        )
        .await
        .unwrap();
    let (_, record) = stack.record(WINDOW).await.unwrap();
    assert_eq!(record.name, "Fixed window, second issue");
    assert_eq!(record.props["@family.source"], "text");
    for (id, old) in [("F-1", &one), ("F-2", &two)] {
        let (_, now) = stack.record(id).await.unwrap();
        assert_eq!(
            now.recipe.args["family"],
            record.props["@family.content"].as_str()
        );
        assert_eq!(now.recipe.args["type"], old.recipe.args["type"]);
        assert_eq!(now.references, old.references);
        assert_eq!(now.props, old.props);
        assert_eq!(now.placement, old.placement);
    }
    assert_eq!(stack.cuts("W-1").await.len(), 2);
    let same = stack
        .edit(
            "family.reload",
            json!({ "family": WINDOW, "recipe": newer() }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        same,
        "Fixed window, second issue is already this version in this document."
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.record("F-1").await.unwrap().0, f1);
    assert_eq!(stack.record("F-2").await.unwrap().0, f2);
    assert_eq!(stack.record(WINDOW).await.unwrap().1.name, "Fixed window");
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(
        stack.record(WINDOW).await.unwrap().1.name,
        "Fixed window, second issue"
    );
    // a family given as text is reloaded only from text
    let back = stack
        .edit("family.reload", json!({ "family": WINDOW }))
        .await
        .unwrap_err();
    assert_eq!(
        back,
        "Fixed window, second issue did not come from the library: send its new recipe."
    );
}

/// A reload that would break a copy is refused by name and changes nothing: a type the new
/// version no longer has, a type that would no longer fit its wall; so is a recipe of another
/// family, and a family the document does not hold.
#[tokio::test]
async fn a_reload_that_would_break_a_copy_is_refused_by_name() {
    let stack = window_on_wall().await;
    let (f1, _) = stack.record("F-1").await.unwrap();
    let (family, _) = stack.record(WINDOW).await.unwrap();
    let no_type = window_text(|recipe| {
        let table = recipe.type_table.as_mut().unwrap();
        table.rows.retain(|r| r.key.as_str() != "w1200x1200");
    });
    // 2400 mm less two grid steps wide, its middle 1200 mm along: its start jamb a step inside the
    // wall's start, a sliver no face may make.
    let sliver = stored_mm(2400, -2);
    let wide = window_text(|recipe| set_row(recipe, "w1200x1200", "width", &sliver));
    let mut said = Vec::new();
    for args in [
        json!({ "family": WINDOW, "recipe": no_type }),
        json!({ "family": WINDOW, "recipe": wide }),
        json!({ "family": WINDOW, "recipe": office_window() }),
        json!({ "family": "shop.window" }),
    ] {
        said.push(stack.edit("family.reload", args).await.unwrap_err());
    }
    assert_eq!(
        said[0],
        "Fixed window no longer has type w1200x1200, which F-1 is: keep that type in the new \
         version, or change F-1 to another type first."
    );
    assert!(
        said[1].starts_with(
            "F-1 would no longer cut its wall cleanly at the new version: family F-1: its \
             jamb.start lies within the engine's tolerance"
        ) && said[1].ends_with("of the wall's end0 without being on it"),
        "{}",
        said[1]
    );
    assert_eq!(
        said[2],
        "That recipe is family office.window, not library.doors-windows.fixed-window."
    );
    assert!(
        said[3].starts_with("There is no family shop.window in this document; it has Fixed window"),
        "{}",
        said[3]
    );
    assert_eq!(stack.record("F-1").await.unwrap().0, f1);
    assert_eq!(stack.record(WINDOW).await.unwrap().0, family);
}

/// A recipe the document does not take is refused before anything is written: one over the
/// length a document takes, one that does not read, one the checker refuses, a family the library
/// lacks, and nothing named at all.
#[tokio::test]
async fn a_recipe_over_the_limits_is_refused() {
    let stack = Stack::new(Arc::new(Cutter)).await;
    let long = format!("{}{}", office_window(), " ".repeat(300_000));
    let bad_category = window_text(|recipe| {
        recipe.id = i("odd.window");
        recipe.category = construct_categories::CategoryId(999_999);
    });
    let mut said = Vec::new();
    for args in [
        json!({ "recipe": long }),
        json!({ "recipe": "{}" }),
        json!({ "recipe": bad_category }),
        json!({ "family": "library.doors-windows.round-window" }),
        json!({}),
    ] {
        said.push(stack.edit("family.load", args).await.unwrap_err());
    }
    assert!(
        said[0].starts_with("That recipe can't be loaded: the recipe is ")
            && said[0].ends_with(" bytes, over the 262144 a document takes."),
        "{}",
        said[0]
    );
    assert!(
        said[1].starts_with("That recipe can't be loaded: the recipe does not read"),
        "{}",
        said[1]
    );
    assert!(
        said[2].starts_with("Fixed window (odd.window): the recipe does not check: "),
        "{}",
        said[2]
    );
    assert!(
        said[3].starts_with(
            "There is no family library.doors-windows.round-window in the library; it has "
        ),
        "{}",
        said[3]
    );
    assert_eq!(
        said[4],
        "Which family? Name one of the library by its id, or send its recipe."
    );
    assert!(stack.record("odd.window").await.is_none());
}

/// Copies are swapped, one by its id or every copy of one type, to another type or family of the
/// same kind, keeping their place and host; a door family for a window is refused, and so are a
/// type the family lacks and a family no one holds; a swap is undone and redone.
#[tokio::test]
async fn copies_are_swapped_to_another_type_or_family() {
    let stack = window_on_wall().await;
    stack
        .edit(
            "family.place",
            place("F-2", WINDOW, "w1200x1200", "W-1", "interior", "3 m"),
        )
        .await
        .unwrap();
    stack
        .edit("family.load", json!({ "recipe": office_window() }))
        .await
        .unwrap();
    let (before, one) = stack.record("F-1").await.unwrap();
    stack
        .edit(
            "family.swap",
            json!({ "element": "F-1", "to_family": "office.window", "to_type": "w600x600" }),
        )
        .await
        .unwrap();
    let (_, swapped) = stack.record("F-1").await.unwrap();
    assert_eq!(swapped.recipe.args["family_id"], "office.window");
    assert_eq!(swapped.recipe.args["type"], "w600x600");
    assert_eq!(swapped.references, one.references);
    assert_eq!(swapped.props["@host.along"], one.props["@host.along"]);
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.record("F-1").await.unwrap().0, before);
    stack.edit("edit.redo", json!({})).await.unwrap();
    // every copy of a type: only F-2 is still a w1200x1200 of the fixed window
    stack
        .edit(
            "family.swap",
            json!({ "family": WINDOW, "type": "w1200x1200", "to_family": WINDOW,
                    "to_type": "w1800x1200" }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.record("F-2").await.unwrap().1.recipe.args["type"],
        "w1800x1200"
    );
    assert_eq!(
        stack.record("F-1").await.unwrap().1.recipe.args["type"],
        "w600x600"
    );
    let mut said = Vec::new();
    for args in [
        json!({ "element": "F-1", "to_family": DOOR, "to_type": "d900x2100" }),
        json!({ "element": "F-1", "to_family": "office.window", "to_type": "w1x1" }),
        json!({ "element": "F-1", "to_family": "office.window", "to_type": "w600x600" }),
        json!({ "family": WINDOW, "type": "w600x600", "to_family": WINDOW,
                "to_type": "w900x900" }),
        json!({ "element": "W-1", "to_family": WINDOW, "to_type": "w600x600" }),
        json!({ "element": "F-1", "to_family": "shop.window", "to_type": "w600x600" }),
    ] {
        said.push(stack.edit("family.swap", args).await.unwrap_err());
    }
    assert_eq!(
        said[0],
        "F-1 is a window: it is swapped only for another window family, and Single swing door is \
         a door one."
    );
    assert!(
        said[1].starts_with("Office window has no type w1x1; its types are"),
        "{}",
        said[1]
    );
    assert_eq!(said[2], "F-1 is already Office window of type w600x600.");
    assert_eq!(
        said[3],
        "No copy of library.doors-windows.fixed-window is of type w600x600."
    );
    assert!(said[4].ends_with("is not a placed family."), "{}", said[4]);
    assert!(
        said[5].starts_with("There is no family shop.window in the library"),
        "{}",
        said[5]
    );
    // the door family a refused swap named is not left loaded
    assert!(stack.record(DOOR).await.is_none());
}

/// A spec made into a type by the generator is stored as a family of the document, and a second
/// spec adds a type to it, every copy kept; a mark it already has, a spec the generator refuses,
/// a family it did not make and a template it lacks are refused in words; each is undone and
/// redone.
#[tokio::test]
async fn generated_types_are_stored_as_a_family_and_added_to_it() {
    let stack = Stack::new(Arc::new(Cutter)).await;
    a_layered_wall(&stack, "W-1").await;
    let spec = |mark: &str, width: &str| json!({ "template": "fixed-window", "mark": mark, "width": width, "height": "1200 mm" });
    stack
        .edit(
            "family.generate",
            json!({ "family": "gen.windows", "name": "Generated windows",
                    "spec": spec("W01", "1200 mm") }),
        )
        .await
        .unwrap();
    let (first, record) = stack.record("gen.windows").await.unwrap();
    assert_eq!(record.props["@family.source"], "generated:fixed-window");
    assert_eq!(keys_of(&record), ["w01"]);
    stack
        .edit(
            "family.place",
            place("F-1", "gen.windows", "w01", "W-1", "exterior", "1200 mm"),
        )
        .await
        .unwrap();
    stack
        .edit(
            "family.generate",
            json!({ "family": "gen.windows", "spec": spec("W02", "900 mm") }),
        )
        .await
        .unwrap();
    let (_, record) = stack.record("gen.windows").await.unwrap();
    assert_eq!(keys_of(&record), ["w01", "w02"]);
    let (_, copy) = stack.record("F-1").await.unwrap();
    assert_eq!(
        copy.recipe.args["family"],
        record.props["@family.content"].as_str()
    );
    assert_eq!(copy.recipe.args["type"], "w01");
    stack
        .edit("family.load", json!({ "family": WINDOW }))
        .await
        .unwrap();
    let mut said = Vec::new();
    for args in [
        json!({ "family": "gen.windows", "spec": spec("W01", "600 mm") }),
        json!({ "family": "gen.windows", "spec": spec("W03", "100 mm") }),
        json!({ "family": "gen.other", "spec": spec("W01", "600 mm") }),
        json!({ "family": WINDOW, "spec": spec("W09", "600 mm") }),
        json!({ "family": "gen.windows", "spec": { "template": "arched-window", "mark": "A",
                "width": "1 m", "height": "1 m" } }),
    ] {
        said.push(stack.edit("family.generate", args).await.unwrap_err());
    }
    assert_eq!(said[0], "Generated windows already has a type w01.");
    assert!(
        said[1].starts_with("The generator refused it: "),
        "{}",
        said[1]
    );
    assert_eq!(
        said[2],
        "A new generated family needs a name; gen.other is not in this document."
    );
    assert!(
        said[3].starts_with(
            "Fixed window was not made by the generator from that template (the library"
        ),
        "{}",
        said[3]
    );
    assert!(
        said[4].starts_with("There is no template arched-window"),
        "{}",
        said[4]
    );
    stack.edit("edit.undo", json!({})).await.unwrap(); // the load
    stack.edit("edit.undo", json!({})).await.unwrap(); // the second type
    let (_, record) = stack.record("gen.windows").await.unwrap();
    assert_eq!(keys_of(&record), ["w01"]);
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(
        keys_of(&stack.record("gen.windows").await.unwrap().1),
        ["w01", "w02"]
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    stack.edit("edit.undo", json!({})).await.unwrap(); // the copy
    stack.edit("edit.undo", json!({})).await.unwrap(); // the family
    assert!(stack.record("gen.windows").await.is_none());
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(stack.record("gen.windows").await.unwrap().0, first);
}

/// A family still placed is not removed, naming its copies; once none is, it is, and the remove
/// is undone and redone.
#[tokio::test]
async fn a_family_still_placed_is_not_removed() {
    let stack = window_on_wall().await;
    let placed = stack
        .edit("family.remove", json!({ "family": WINDOW }))
        .await
        .unwrap_err();
    assert_eq!(
        placed,
        "Fixed window is still placed (1 copies: F-1): delete them or swap them to another \
         family first."
    );
    stack
        .edit("family.delete", json!({ "element": "F-1" }))
        .await
        .unwrap();
    let (hash, _) = stack.record(WINDOW).await.unwrap();
    stack
        .edit("family.remove", json!({ "family": WINDOW }))
        .await
        .unwrap();
    assert!(stack.record(WINDOW).await.is_none());
    let gone = stack
        .edit("family.remove", json!({ "family": WINDOW }))
        .await
        .unwrap_err();
    assert_eq!(
        gone,
        "There is no family library.doors-windows.fixed-window in this document; it has none."
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.record(WINDOW).await.unwrap().0, hash);
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert!(stack.record(WINDOW).await.is_none());
}

/// The generic commands are no back door to a family's record, and an undo may not leave a copy
/// without its family.
#[tokio::test]
async fn the_generic_commands_are_no_back_door_to_a_family() {
    let stack = Stack::new(Arc::new(Cutter)).await;
    a_layered_wall(&stack, "W-1").await;
    stack
        .edit("family.load", json!({ "family": WINDOW }))
        .await
        .unwrap();
    let (_, record) = stack.record(WINDOW).await.unwrap();
    let made = stack
        .edit(
            "element.create",
            json!({ "element": "fam.copy", "kind": "family.recipe",
                    "placement": { "x": 0, "y": 0, "z": 0 }, "recipe": record.recipe }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        made,
        "A family is brought into a document with family.load, which checks its recipe."
    );
    for (cmd, args) in [
        ("element.delete", json!({ "element": WINDOW })),
        (
            "element.set",
            json!({ "element": WINDOW, "name": "Window" }),
        ),
        (
            "element.move",
            json!({ "element": WINDOW, "placement": { "x": 1, "y": 0, "z": 0 } }),
        ),
    ] {
        assert_eq!(
            stack.edit(cmd, args).await.unwrap_err(),
            "Fixed window is a family of this document: bring in another version with \
             family.reload, or take it out with family.remove.",
            "{cmd}"
        );
    }
    // another person places a copy; the load is then not undone
    stack
        .edit_as(
            "ben",
            "family.place",
            place("F-1", WINDOW, "w600x600", "W-1", "exterior", "1 m"),
        )
        .await
        .unwrap();
    let undo = stack.edit("edit.undo", json!({})).await.unwrap_err();
    assert_eq!(
        undo,
        "That can't be undone: F-1 would be left without its family, \
         library.doors-windows.fixed-window."
    );
    assert!(stack.record(WINDOW).await.is_some());
}

/// The families route's list: the document's own families first, with where each came from and
/// how many are placed, then the library's it does not hold.
#[tokio::test]
async fn the_document_lists_its_families_then_the_librarys() {
    let stack = window_on_wall().await;
    stack
        .edit("family.load", json!({ "recipe": office_window() }))
        .await
        .unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let all = construct_api::cloud::loading::read_families(&mut snapshot, &i("p"), &i(DOCUMENT))
        .await
        .unwrap()
        .unwrap();
    let ids: Vec<&str> = all.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids[..2], [WINDOW, "office.window"]);
    // The two the document holds, then the fourteen of the library's fifteen it does not hold.
    assert_eq!(all.len(), 16);
    assert!(all[0].in_document && all[1].in_document && !all[2].in_document);
    assert_eq!(all[0].placed, 1);
    assert_eq!(all[1].placed, 0);
    assert_eq!(all[1].source, "text");
    assert_eq!(all[0].source, "library:library.doors-windows.fixed-window");
    assert!(all[2..].iter().all(|f| f.source.is_empty()));
}

/// A family that stands on a floor or hangs from a ceiling (job 14.17, piece A141) is loaded and
/// listed with what it is hosted on, and placing one with no host is refused in words asking for
/// it (piece A148 places it on the host named, `tests/families_on_floors.rs`); nothing is written by
/// the refusal.
#[tokio::test]
async fn a_family_on_a_floor_or_a_ceiling_is_listed_and_asks_for_its_host() {
    for (host, word, id, name, sits) in [
        (
            construct_families::Hosting::Floor,
            "floor",
            "office.waste",
            "Office waste",
            "sits on a floor",
        ),
        (
            construct_families::Hosting::Ceiling,
            "ceiling",
            "office.downlight",
            "Office downlight",
            "hangs from a floor or a ceiling",
        ),
    ] {
        let stack = Stack::new(Arc::new(Cutter)).await;
        let text = window_text(|recipe| {
            recipe.id = i(id);
            name.clone_into(&mut recipe.name);
            recipe.hosting = host;
        });
        stack
            .edit("family.load", json!({ "recipe": text }))
            .await
            .unwrap();
        let mut snapshot = stack.store.snapshot().await.unwrap();
        let all =
            construct_api::cloud::loading::read_families(&mut snapshot, &i("p"), &i(DOCUMENT))
                .await
                .unwrap()
                .unwrap();
        assert_eq!(all[0].id, id);
        assert!(all[0].in_document);
        assert_eq!(all[0].hosting, word);
        let refused = stack
            .edit(
                "family.place",
                json!({ "element": "F-1", "family": id, "type": "w1200x1200" }),
            )
            .await
            .unwrap_err();
        assert_eq!(
            refused,
            format!("{name} {sits}: which one? Name it as its host.")
        );
        assert!(stack.record("F-1").await.is_none());
    }
}

/// The example floor waste's recipe (construct-families' `recipes`).
const WASTE: &str = include_str!("../../construct-families/recipes/floor-waste.json");

/// The floor waste as `name` (`id`), hosted by `hosting`, without its voids unless `voids`.
fn waste_as(id: &str, name: &str, hosting: construct_families::Hosting, voids: bool) -> String {
    let mut recipe = construct_families::Recipe::from_json(WASTE).unwrap();
    recipe.id = i(id);
    name.clone_into(&mut recipe.name);
    recipe.hosting = hosting;
    if !voids {
        recipe.voids.clear();
    }
    recipe.to_json()
}

/// A family with voids its host does not cut yet (until the pieces of job 14.17 that cut them
/// land) is loaded and listed, but is not placed, and no copy is moved to it: the floor waste as
/// a niche in a wall's face, as a void family hosted on nothing, and the fixed window with its
/// opening as a void too, each refused at `family.place` in words naming the job; a placed niche
/// without voids is neither reloaded to the version with them nor swapped to it, naming the copy.
/// Nothing is written by a refusal.
#[tokio::test]
async fn a_family_whose_voids_its_host_does_not_cut_yet_is_not_placed() {
    use construct_families::Hosting;
    let stack = Stack::new(Arc::new(Cutter)).await;
    a_layered_wall(&stack, "W-1").await;
    let niche = waste_as("office.niche", "Office niche", Hosting::Face, true);
    let void = waste_as("office.void", "Office void", Hosting::Unhosted, true);
    let window = window_text(|recipe| {
        recipe.id = i("office.window");
        "Office window".clone_into(&mut recipe.name);
        let Hosting::Wall { opening } = &recipe.hosting else {
            panic!("the window is hosted in a wall");
        };
        recipe.voids.push(construct_families::Void {
            key: construct_families::Key::parse("cut").unwrap(),
            sketch: opening.sketch.clone(),
            profile: opening.profile.clone(),
            start: "0 mm".to_owned(),
            end: "50 mm".to_owned(),
        });
    });
    for text in [&niche, &void, &window] {
        stack
            .edit("family.load", json!({ "recipe": text }))
            .await
            .unwrap();
    }
    for (args, want) in [
        (
            place("N-1", "office.niche", "w100", "W-1", "exterior", "1 m"),
            "Office niche has voids, which the face it hangs on does not cut yet (job 14.17): \
             placed, they would cut nothing.",
        ),
        (
            stand("N-1", "office.void", "w100", "2 m", "3 m"),
            "Office void has voids and is hosted on nothing: it is a void family, which cuts only \
             what it is told to, and telling it is not built yet (job 14.17), so it is not placed.",
        ),
        (
            place(
                "N-1",
                "office.window",
                "w1200x1200",
                "W-1",
                "exterior",
                "2 m",
            ),
            "Office window has voids, which its wall does not cut yet (job 14.17): a wall cuts a \
             family's opening only, so placed, its voids would cut nothing.",
        ),
    ] {
        assert_eq!(stack.edit("family.place", args).await.unwrap_err(), want);
        assert!(stack.record("N-1").await.is_none());
    }

    // A niche with no voids hangs on the face; it does not take the version with them, nor is it
    // swapped to the niche that has them.
    let plain = waste_as("office.plain", "Office plain", Hosting::Face, false);
    stack
        .edit("family.load", json!({ "recipe": plain }))
        .await
        .unwrap();
    stack
        .edit(
            "family.place",
            place("P-1", "office.plain", "w100", "W-1", "exterior", "1 m"),
        )
        .await
        .unwrap();
    let (before, _) = stack.record("P-1").await.unwrap();
    let (family, _) = stack.record("office.plain").await.unwrap();
    let with_voids = waste_as("office.plain", "Office plain", Hosting::Face, true);
    let reload = stack
        .edit(
            "family.reload",
            json!({ "family": "office.plain", "recipe": with_voids }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        reload,
        "P-1 cannot take the new version: Office plain has voids, which the face it hangs on does \
         not cut yet (job 14.17): placed, they would cut nothing."
    );
    let swap = stack
        .edit(
            "family.swap",
            json!({ "element": "P-1", "to_family": "office.niche", "to_type": "w100" }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        swap,
        "P-1 cannot be swapped to Office niche: Office niche has voids, which the face it hangs \
         on does not cut yet (job 14.17): placed, they would cut nothing."
    );
    assert_eq!(stack.record("P-1").await.unwrap().0, before);
    assert_eq!(stack.record("office.plain").await.unwrap().0, family);
}

// Families that stand on a level, and casework and fixtures hung on a wall's face (job 14.9,
// piece A90): the library's furniture, lighting, casework and plumbing, placed as the page places
// them.

const DESK: &str = "library.furniture.desk";
const LIGHT: &str = "library.lighting.ceiling-light";
const CABINET: &str = "library.casework.wall-cabinet";
const BASIN: &str = "library.plumbing.basin";

/// `family.place`'s arguments for a family that stands on level 1: family `family` of type `ty`,
/// as `id`, at `x`, `y`.
fn stand(id: &str, family: &str, ty: &str, x: &str, y: &str) -> Value {
    json!({ "element": id, "family": family, "type": ty, "x": x, "y": y, "level": 1 })
}

/// A desk stands on a level at a point, turned, raised by an offset: its record has its family's
/// category (furniture), no wall, its point as its placement, its turn as a stored angle and its
/// level tie; the builder is handed the turn it is built at. It is moved, turned (by whole quarter
/// turns, as is built today), retyped and deleted, each undone and redone to the same record.
#[tokio::test]
async fn a_desk_stands_on_a_level_and_is_moved_turned_retyped_and_deleted_with_undo() {
    let stack = Stack::new(Arc::new(Cutter)).await;
    let mut place = stand("D-1", DESK, "d1500x750", "2 m", "3 m");
    place["turn"] = json!("90");
    place["up"] = json!("50 mm");
    stack.edit("family.place", place).await.unwrap();
    let (placed, desk) = stack.record("D-1").await.unwrap();
    assert_eq!(desk.kind, "family");
    assert_eq!(desk.props["@category"], "1700");
    assert_eq!(desk.props["@place.turn"], "angle:810000000");
    assert_eq!(
        [desk.placement.x, desk.placement.y, desk.placement.z],
        [2000, 3000, 0]
    );
    assert!(desk.references.is_empty(), "a desk is hosted on nothing");
    assert_eq!(desk.recipe.args["type"], "d1500x750");
    let tie = construct_levels::base_of(&desk).unwrap().unwrap();
    assert_eq!(Some(tie.level), construct_levels::implied_id(1));
    assert_eq!(tie.offset, construct_levels::Length::from_mm(50));
    assert_eq!(stack.body("D-1").await["turn"], 1);

    // Moved to another point and another offset: a point alone leaves the offset, an offset alone
    // leaves the point.
    stack
        .edit(
            "family.move",
            json!({ "element": "D-1", "x": "2500 mm", "up": "100 mm" }),
        )
        .await
        .unwrap();
    let (_, moved) = stack.record("D-1").await.unwrap();
    assert_eq!([moved.placement.x, moved.placement.y], [2500, 3000]);
    let tie = construct_levels::base_of(&moved).unwrap().unwrap();
    assert_eq!(tie.offset, construct_levels::Length::from_mm(100));
    stack
        .edit("family.move", json!({ "element": "D-1", "y": "3500 mm" }))
        .await
        .unwrap();
    let (_, moved) = stack.record("D-1").await.unwrap();
    assert_eq!([moved.placement.x, moved.placement.y], [2500, 3500]);
    assert_eq!(
        construct_levels::base_of(&moved).unwrap().unwrap().offset,
        construct_levels::Length::from_mm(100)
    );

    // Turned: by whole quarter turns, either way round; a turn it already has is refused.
    stack
        .edit("family.turn", json!({ "element": "D-1", "turn": "180" }))
        .await
        .unwrap();
    let (_, half) = stack.record("D-1").await.unwrap();
    assert_eq!(half.props["@place.turn"], "angle:1620000000");
    assert_eq!(stack.body("D-1").await["turn"], 2);
    stack
        .edit("family.turn", json!({ "element": "D-1", "turn": "-90" }))
        .await
        .unwrap();
    assert_eq!(stack.body("D-1").await["turn"], 3);
    stack
        .edit("family.turn", json!({ "element": "D-1", "turn": "0" }))
        .await
        .unwrap();
    assert!(
        !stack
            .record("D-1")
            .await
            .unwrap()
            .1
            .props
            .contains_key("@place.turn"),
        "no turn is no key"
    );
    assert_eq!(stack.body("D-1").await["turn"], 0);
    let same = stack
        .edit("family.turn", json!({ "element": "D-1", "turn": "360" }))
        .await
        .unwrap_err();
    assert_eq!(same, "D-1 already faces that way.");
    let odd = stack
        .edit("family.turn", json!({ "element": "D-1", "turn": "45" }))
        .await
        .unwrap_err();
    assert!(odd.contains("whole quarter turns"), "{odd}");

    // Retyped.
    let (before, _) = stack.record("D-1").await.unwrap();
    stack
        .edit(
            "family.retype",
            json!({ "element": "D-1", "type": "d1800x800" }),
        )
        .await
        .unwrap();
    let (_, retyped) = stack.record("D-1").await.unwrap();
    assert_eq!(retyped.recipe.args["type"], "d1800x800");
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.record("D-1").await.unwrap().0, before);
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(stack.record("D-1").await.unwrap().1, retyped);

    // Undo steps back through every change to the placing.
    for _ in 0..6 {
        stack.edit("edit.undo", json!({})).await.unwrap();
    }
    assert_eq!(stack.record("D-1").await.unwrap().0, placed);
    for _ in 0..6 {
        stack.edit("edit.redo", json!({})).await.unwrap();
    }
    assert_eq!(stack.record("D-1").await.unwrap().1, retyped);

    // Deleted, and put back.
    stack
        .edit("family.delete", json!({ "element": "D-1" }))
        .await
        .unwrap();
    assert!(stack.record("D-1").await.is_none());
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.record("D-1").await.unwrap().1, retyped);
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert!(stack.record("D-1").await.is_none());
}

/// A ceiling light hangs at the height its instance value says; a value of another kind is
/// refused; the value is taken away again to read its default.
#[tokio::test]
async fn a_ceiling_light_holds_the_height_it_hangs_at() {
    let stack = Stack::new(Arc::new(Cutter)).await;
    let mut light = stand("L-1", LIGHT, "panel600", "1 m", "1 m");
    light["values"] = json!({ "mount_height": "2.7 m" });
    stack.edit("family.place", light).await.unwrap();
    let (_, placed) = stack.record("L-1").await.unwrap();
    assert_eq!(placed.props["@category"], "2000");
    assert_eq!(
        placed.recipe.args["value.mount_height"],
        "length:q0:17280000"
    );
    let bad = stack
        .edit(
            "family.set",
            json!({ "element": "L-1", "values": { "width": "1 m" } }),
        )
        .await
        .unwrap_err();
    assert_ne!(bad, "");
    stack
        .edit(
            "family.set",
            json!({ "element": "L-1", "values": { "mount_height": null } }),
        )
        .await
        .unwrap();
    assert!(
        !stack
            .record("L-1")
            .await
            .unwrap()
            .1
            .recipe
            .args
            .contains_key("value.mount_height")
    );
}

/// Every refusal of placing a family that stands on a level, in words; nothing is written by one.
#[tokio::test]
async fn standing_a_family_is_refused_in_words() {
    let stack = Stack::new(Arc::new(Cutter)).await;
    a_layered_wall(&stack, "W-1").await;
    let mut cases = Vec::new();
    let no_point = json!({ "element": "D-9", "family": DESK, "type": "d1500x750", "x": "1 m" });
    cases.push(no_point);
    cases.push(stand("D-9", DESK, "d1500x750", "1 m", "1.0005 m"));
    let mut wall = stand("D-9", DESK, "d1500x750", "1 m", "1 m");
    wall["host"] = json!("W-1");
    cases.push(wall);
    let mut turned = stand("D-9", DESK, "d1500x750", "1 m", "1 m");
    turned["turn"] = json!("30");
    cases.push(turned);
    let mut level = stand("D-9", DESK, "d1500x750", "1 m", "1 m");
    level["level"] = json!("L-none");
    cases.push(level);
    let mut offset = stand("D-9", DESK, "d1500x750", "1 m", "1 m");
    offset["level"] = json!(null);
    offset["up"] = json!("1 m");
    cases.push(offset);
    cases.push(stand("D-9", DESK, "d1x1", "1 m", "1 m"));
    let mut refusals = Vec::new();
    for args in cases {
        refusals.push(stack.edit("family.place", args).await.unwrap_err());
    }
    assert_eq!(refusals[0], "Desk needs the point it stands at: x and y.");
    assert!(
        refusals[1].contains("is not a whole number of millimetres"),
        "{}",
        refusals[1]
    );
    assert_eq!(
        refusals[2],
        "Desk stands on a level: it takes a point (x and y), a turn and a level, not a wall."
    );
    assert!(
        refusals[3].contains("whole quarter turns"),
        "{}",
        refusals[3]
    );
    assert_ne!(refusals[4], "");
    assert_eq!(
        refusals[5],
        "An offset is measured from a level, and none is given."
    );
    assert!(
        refusals[6].starts_with("Desk has no type d1x1;"),
        "{}",
        refusals[6]
    );
    assert!(stack.record("D-9").await.is_none());
    // A family that hangs on a wall is not put on a level, and one that stands is not hung.
    let hung = stack
        .edit("family.place", stand("C-9", CABINET, "w600", "1 m", "1 m"))
        .await
        .unwrap_err();
    assert!(hung.starts_with("A placed family needs"), "{hung}");
    stack
        .edit(
            "family.place",
            stand("D-1", DESK, "d1500x750", "1 m", "1 m"),
        )
        .await
        .unwrap();
    // The generic commands name the family commands, and a desk is not moved along a wall.
    let generic = stack
        .edit("element.move", json!({ "element": "D-1", "x": 5 }))
        .await
        .unwrap_err();
    assert!(generic.contains("family.move"), "{generic}");
    let along = stack
        .edit("family.move", json!({ "element": "D-1", "along": "1 m" }))
        .await
        .unwrap_err();
    assert!(along.contains("stands on a level"), "{along}");
    let flip = stack
        .edit("family.flip", json!({ "element": "D-1" }))
        .await
        .unwrap_err();
    assert_eq!(flip, "D-1 is not hosted on a face of a wall.");
    let nowhere = stack
        .edit("family.move", json!({ "element": "D-1" }))
        .await
        .unwrap_err();
    assert!(nowhere.starts_with("A move needs a point"), "{nowhere}");
}

/// A wall cabinet and a basin hang against a wall's face: each seated with its origin on that
/// face (the two sides a wall's thickness apart, the exterior's below the wall's line), turned to
/// face out of it, at the height its instance value says; moved along the wall, flipped, retyped
/// and refused past the wall's end, in words, each with undo and redo.
#[tokio::test]
async fn casework_and_a_basin_hang_on_a_walls_face() {
    let stack = Stack::new(Arc::new(Cutter)).await;
    a_layered_wall(&stack, "W-1").await;
    let mut cabinet = place("C-1", CABINET, "w600", "W-1", "exterior", "1 m");
    cabinet["values"] = json!({ "mount_height": "1.5 m" });
    stack.edit("family.place", cabinet).await.unwrap();
    stack
        .edit(
            "family.place",
            place("B-1", BASIN, "standard", "W-1", "interior", "3 m"),
        )
        .await
        .unwrap();
    let (_, cabinet) = stack.record("C-1").await.unwrap();
    assert_eq!(cabinet.kind, "family");
    assert_eq!(cabinet.props["@category"], "1800");
    assert_eq!(cabinet.references[0].signature.as_deref(), Some("exterior"));
    assert_eq!(
        cabinet.recipe.args["value.mount_height"],
        "length:q0:9600000"
    );
    let (_, basin) = stack.record("B-1").await.unwrap();
    assert_eq!(basin.props["@category"], "1900");
    // On the wall's faces: along the line from its start, across it a half thickness each way.
    // The partition is 115 mm thick, its line in the middle: each face 57.5 mm off it, to the
    // nearest millimetre as a placement holds it.
    assert_eq!(cabinet.placement.y, 1943);
    assert_eq!(basin.placement.y, 2058);
    let half = 2000 - cabinet.placement.y;
    assert_eq!([cabinet.placement.x, basin.placement.x], [2000, 4000]);
    let mut cuts = stack.cuts("W-1").await;
    cuts.sort();
    // The exterior one is turned half a turn, the interior one not turned: each faces out.
    assert_eq!(cuts[0].0, "B-1");
    assert_eq!(cuts[0].2, 0);
    assert_eq!(cuts[1].0, "C-1");
    assert_eq!(cuts[1].2, 2);

    // Moved along its wall, flipped and put back, retyped.
    let (before, _) = stack.record("C-1").await.unwrap();
    stack
        .edit("family.move", json!({ "element": "C-1", "along": "2 m" }))
        .await
        .unwrap();
    assert_eq!(stack.record("C-1").await.unwrap().1.placement.x, 3000);
    stack
        .edit("family.flip", json!({ "element": "C-1" }))
        .await
        .unwrap();
    let (_, flipped) = stack.record("C-1").await.unwrap();
    assert_eq!(flipped.placement.y, 2058);
    assert_eq!(half, 57);
    stack
        .edit("family.retype", json!({ "element": "C-1", "type": "w900" }))
        .await
        .unwrap();
    for _ in 0..3 {
        stack.edit("edit.undo", json!({})).await.unwrap();
    }
    assert_eq!(stack.record("C-1").await.unwrap().0, before);
    for _ in 0..3 {
        stack.edit("edit.redo", json!({})).await.unwrap();
    }
    assert_eq!(
        stack.record("C-1").await.unwrap().1.recipe.args["type"],
        "w900"
    );

    // Words: past the wall's end, a turn of a family a wall turns, a desk as a wall.
    let past = stack
        .edit(
            "family.place",
            place("C-2", CABINET, "w600", "W-1", "exterior", "3900 mm"),
        )
        .await
        .unwrap_err();
    assert_eq!(past, "family C-2: it crosses the wall's end");
    let turn = stack
        .edit("family.turn", json!({ "element": "C-1", "turn": "90" }))
        .await
        .unwrap_err();
    assert!(turn.contains("flip it"), "{turn}");
    stack
        .edit(
            "family.place",
            stand("D-1", DESK, "d1500x750", "1 m", "1 m"),
        )
        .await
        .unwrap();
    let host = stack
        .edit(
            "family.place",
            place("C-3", CABINET, "w600", "D-1", "exterior", "1 m"),
        )
        .await
        .unwrap_err();
    assert_eq!(
        host,
        "D-1 is not a wall: only a wall hosts casework or a fixture."
    );
    assert!(stack.record("C-2").await.is_none());
    assert!(stack.record("C-3").await.is_none());
}
