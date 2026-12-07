//! Stacked walls through the commands (piece A127, note CON-A4-F2-P3-stacked-walls): a stacked
//! wall type of the default 200 mm concrete wall 900 mm high under the default 115 mm partition
//! taking the rest, aligned on their exterior finish faces, made by `wall.type.stack`; a wall of
//! it drawn by `wall.draw` from the ground level to the first, 3000 mm, and read as the builders
//! read it. Every number is worked out by hand in the comments.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::{Access, ProjectCommands};
use construct_model::geometry::{Geometry, Recipe};
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Reads, Team};
use construct_params::{Length, Value};
use construct_regen::parameters::{self as records, At};
use construct_regen::regenerator::Regenerator;
use construct_regen::stack::{self, Stacked};
use construct_regen::stand_in::Boxes;
use construct_walls::default_walls;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Scope, Txn, read_row, to_row};
use kit_sync::{Clock, Orderers, Reply};
use serde_json::{Value as Json, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const DOCUMENT: &str = "doc";
const CLAIM_MS: u64 = 30_000;
const CONCRETE: &str = "wall-concrete-200";
const PARTITION: &str = "wall-partition-stud-90";
const STACKED: &str = "stacked-base";
const MM: i64 = 6_400;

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

struct Fixed(AtomicU64);

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Model {
    store: Memory,
    orderers: Orderers<Memory, ProjectCommands<Memory, Yes>>,
    regen: Regenerator<Memory, MemoryFiles>,
    clock: Arc<Fixed>,
    next: AtomicU64,
}

impl Model {
    async fn new() -> Self {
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
        let model = Self {
            store,
            orderers,
            regen,
            clock,
            next: AtomicU64::new(0),
        };
        let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
        model.edit("model.add", args).await.unwrap();
        for (id, name, elevation) in [("L-g", "Ground", "0"), ("L-1", "First", "3 m")] {
            let args = json!({ "level": id, "name": name, "elevation": elevation });
            model.edit("level.create", args).await.unwrap();
        }
        for id in [CONCRETE, PARTITION] {
            model.edit("wall.type.create", wall_type(id)).await.unwrap();
        }
        model
    }

    async fn edit(&self, cmd: &str, args: Json) -> Result<u64, String> {
        let n = self.next.fetch_add(1, Ordering::SeqCst);
        self.clock.0.fetch_add(10, Ordering::SeqCst);
        let edit = Edit {
            person: i("anna"),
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

    /// A wall's recipe as the builders read it: its parts filled.
    async fn filled(&self, wall: &str) -> Result<Recipe, String> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let record = records::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i(wall))
            .await
            .unwrap()
            .map(|(_, record)| record)
            .unwrap();
        construct_regen::joins::recipe_at(&mut snapshot, &i("p"), &i(DOCUMENT), &record, At::Now)
            .await
            .unwrap()
            .map_err(|e| format!("{}: {}", e.code, e.message))
    }

    /// An element's built bounds, in whole millimetres, or its failure in words, once the
    /// regenerator has caught up.
    async fn bounds(&self, id: &str) -> Result<([i64; 3], [i64; 3]), String> {
        self.regen.catch_up(&i("p")).await.unwrap();
        let place = Place::Built {
            project: i("p"),
            document: i(DOCUMENT),
            element: i(id),
        };
        let mut snapshot = self.store.snapshot().await.unwrap();
        let built: BuiltElement = read_row(&mut snapshot, &place.key())
            .await
            .unwrap()
            .unwrap();
        match built.result {
            BuiltResult::Shape { bounds, .. } => Ok((bounds.min, bounds.max)),
            BuiltResult::Failed { code, message } => Err(format!("{code}: {message}")),
        }
    }

    /// What an element's `reads` row lists, once the regenerator has caught up.
    async fn reads(&self, id: &str) -> Vec<String> {
        self.regen.catch_up(&i("p")).await.unwrap();
        let place = Place::Reads {
            project: i("p"),
            document: i(DOCUMENT),
            element: i(id),
        };
        let mut snapshot = self.store.snapshot().await.unwrap();
        let row: Option<Reads> = read_row(&mut snapshot, &place.key()).await.unwrap();
        row.unwrap_or_default().records.into_iter().collect()
    }

    /// Lets every claim run out.
    fn later(&self) {
        self.clock.0.fetch_add(CLAIM_MS + 1, Ordering::SeqCst);
    }
}

/// A default wall type, as `wall.type.create` takes it.
fn wall_type(id: &str) -> Json {
    let walls = default_walls().unwrap();
    let wall = walls.iter().find(|wall| wall.id == id).unwrap();
    let layers: Vec<Json> = wall
        .assembly
        .layers()
        .iter()
        .map(|layer| {
            json!({ "function": layer.function, "thickness": layer.thickness.to_string(),
                    "material": layer.material.as_str(), "wraps": layer.wraps })
        })
        .collect();
    let assembly = json!({
        "core": {
            "exterior": wall.assembly.boundary(construct_walls::Side::Exterior),
            "interior": wall.assembly.boundary(construct_walls::Side::Interior),
        },
        "layers": layers,
    });
    json!({ "type": id, "name": wall.name, "assembly": assembly })
}

/// `wall.type.stack`'s arguments: the concrete `base` high under the partition, its offset
/// `offset`.
fn stack_type(id: &str, base: &str, offset: &str) -> Json {
    json!({ "type": id, "name": "Concrete base, partition over", "stack": {
        "align": "exterior-finish-face",
        "parts": [
            { "type": CONCRETE, "height": base },
            { "type": PARTITION, "height": "rest", "offset": offset },
        ],
    }})
}

/// `wall.draw`'s arguments: 4 m along x from the ground level to the first, with `extra` (a
/// null leaves its key out).
fn drawn(id: &str, ty: &str, extra: &Json) -> Json {
    let mut args = json!({ "element": id, "type": ty, "start": ["0", "0"], "end": ["4 m", "0"],
                           "level": "L-g", "top": "L-1" });
    for (k, v) in extra.as_object().unwrap() {
        if v.is_null() {
            args.as_object_mut().unwrap().remove(k);
        } else {
            args[k] = v.clone();
        }
    }
    args
}

fn q0(steps: i64) -> Json {
    json!(Value::Length(Length::from_steps(steps)).stored())
}

/// Each layer's two faces of a part of a filled stacked recipe, in steps.
fn faces(filled: &Recipe, part: usize) -> Vec<Json> {
    filled.args[stack::PARTS][part]["layers"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|layer| [layer["exterior"].clone(), layer["interior"].clone()])
        .collect()
}

#[tokio::test]
async fn a_stacked_type_is_made_of_wall_types_and_a_wall_of_it_stands_in_bands() {
    let model = Model::new().await;
    model
        .edit("wall.type.stack", stack_type(STACKED, "900 mm", "0"))
        .await
        .unwrap();
    model
        .edit("wall.draw", drawn("W-1", STACKED, &json!({})))
        .await
        .unwrap();
    let filled = model.filled("W-1").await.unwrap();
    assert!(stack::is_stacked(&filled));
    assert_eq!(filled.args["height"], q0(3000 * MM));
    assert_eq!(filled.args[stack::PARTS][0]["type"], json!(CONCRETE));
    assert_eq!(filled.args[stack::PARTS][0]["height"], q0(900 * MM));
    assert_eq!(filled.args[stack::PARTS][1]["type"], json!(PARTITION));
    assert_eq!(filled.args[stack::PARTS][1]["height"], json!("rest"));
    // Both laid with their exterior finish faces on the line: the concrete from 0 to -200 mm,
    // the partition 0, -12.5, -102.5 and -115 mm.
    assert_eq!(faces(&filled, 0), [q0(0), q0(-200 * MM)]);
    assert_eq!(
        faces(&filled, 1),
        [
            q0(0),
            q0(-80_000),
            q0(-80_000),
            q0(-656_000),
            q0(-656_000),
            q0(-736_000)
        ]
    );
    let wall = Stacked::of(&filled).unwrap();
    let bands: Vec<(i64, i64)> = wall.parts.iter().map(|p| (p.base, p.top())).collect();
    assert_eq!(bands, [(0, 900 * MM), (900 * MM, 3000 * MM)]);
    let built = Boxes.build(&filled).unwrap();
    assert_eq!(built.bounds.max[2], 3000);
    assert_eq!(built.displays[0].parts.len(), 4);

    // A door from the floor through both parts, and a window in the partition alone, hosted on
    // its exterior; one past its top is refused as on a layered wall.
    for (id, along, up, height) in [
        ("D-1", "500 mm", "0 mm", 2100),
        ("D-2", "2500 mm", "1000 mm", 800),
    ] {
        let place = json!({ "element": id, "kind": "door", "host": "W-1", "face": "box.exterior",
                            "along": along, "up": up, "recipe": door(900, height) });
        model.edit("hosted.place", place).await.unwrap();
    }
    let place = json!({ "element": "D-3", "kind": "door", "host": "W-1", "face": "box.exterior",
                        "along": "1500 mm", "up": "3000 mm", "recipe": door(900, 800) });
    assert!(model.edit("hosted.place", place).await.is_err());
}

fn door(width: i64, height: i64) -> Json {
    serde_json::to_value(Recipe::construct(
        "door.single",
        serde_json::from_value(
            json!({ "width": width, "thickness": 200, "height": height, "axis": "x" }),
        )
        .unwrap(),
    ))
    .unwrap()
}

#[tokio::test]
async fn a_part_moves_by_its_offset_and_the_whole_stack_flips() {
    let model = Model::new().await;
    model
        .edit("wall.type.stack", stack_type(STACKED, "900 mm", "10 mm"))
        .await
        .unwrap();
    model
        .edit("wall.draw", drawn("W-1", STACKED, &json!({})))
        .await
        .unwrap();
    let filled = model.filled("W-1").await.unwrap();
    assert_eq!(faces(&filled, 0), [q0(0), q0(-200 * MM)]);
    assert_eq!(faces(&filled, 1)[0], q0(10 * MM));
    assert_eq!(faces(&filled, 1)[5], q0(10 * MM - 736_000));
    // Flipped, the exterior on the left: every offset negated, the part's own too.
    model
        .edit(
            "wall.draw",
            drawn("W-2", STACKED, &json!({ "flipped": true })),
        )
        .await
        .unwrap();
    let flipped = model.filled("W-2").await.unwrap();
    assert_eq!(faces(&flipped, 0), [q0(0), q0(200 * MM)]);
    assert_eq!(faces(&flipped, 1)[0], q0(-10 * MM));
    assert_eq!(faces(&flipped, 1)[5], q0(736_000 - 10 * MM));
}

#[tokio::test]
async fn a_stack_the_rules_refuse_is_turned_away_in_their_words() {
    let model = Model::new().await;
    let refused = |args: Json| {
        let model = &model;
        async move { model.edit("wall.type.stack", args).await.unwrap_err() }
    };
    let mut no_stack = stack_type(STACKED, "900 mm", "0");
    no_stack.as_object_mut().unwrap().remove("stack");
    assert!(refused(no_stack).await.contains("the stack"));
    let one = json!({ "type": STACKED, "name": "One", "stack": {
        "align": "wall-centre", "parts": [{ "type": CONCRETE, "height": "rest" }] }});
    assert_eq!(
        refused(one).await,
        "a stacked wall type needs at least two parts, and it has 1"
    );
    let mut bad_line = stack_type(STACKED, "900 mm", "0");
    bad_line["stack"]["align"] = json!("middle");
    assert_eq!(refused(bad_line).await, "middle is not a location line");
    let mut extra = stack_type(STACKED, "900 mm", "0");
    extra["stack"]["parts"][0]["colour"] = json!("red");
    assert!(refused(extra).await.starts_with("That stack isn't valid"));
    let mut missing = stack_type(STACKED, "900 mm", "0");
    missing["stack"]["parts"][1]["type"] = json!("no-such-type");
    assert_eq!(
        refused(missing).await,
        "Part 1: no type has id no-such-type"
    );
    assert!(
        refused(stack_type(STACKED, "nine", "0"))
            .await
            .starts_with("Part 0: ")
    );
    // A stack of stacks is refused: a part is a wall type of layers.
    model
        .edit("wall.type.stack", stack_type(STACKED, "900 mm", "0"))
        .await
        .unwrap();
    let mut of_stacks = stack_type("stack-of-stacks", "900 mm", "0");
    of_stacks["stack"]["parts"][0]["type"] = json!(STACKED);
    assert_eq!(
        refused(of_stacks).await,
        "Part 0: part 0 is not a wall type of layers: a stack is made of wall types, never of \
         another stack"
    );
    assert_eq!(
        refused(stack_type(STACKED, "900 mm", "0")).await,
        "That element already exists."
    );
    // A stacked wall runs straight; and one no taller than its fixed parts is refused as the
    // builders refuse it.
    let curved = drawn(
        "W-1",
        STACKED,
        &json!({ "end": ["0", "4 m"], "centre": ["0", "0"], "start": ["4 m", "0"] }),
    );
    assert_eq!(
        model.edit("wall.draw", curved).await.unwrap_err(),
        "W-1: a stacked wall runs straight."
    );
    let low = drawn("W-2", STACKED, &json!({ "top": null, "height": "900 mm" }));
    let refusal = model.edit("wall.draw", low).await.unwrap_err();
    assert!(
        refusal.starts_with("W-2: the wall is 900 mm tall and its fixed parts add up to 900 mm"),
        "{refusal}"
    );
    // Joins are disallowed at the ends of a layered wall, not of a stacked one; allowed, as by
    // default, it is drawn.
    let unjoined = drawn("W-3", STACKED, &json!({ "allow": false }));
    assert_eq!(
        model.edit("wall.draw", unjoined).await.unwrap_err(),
        "W-3 is of a stacked wall type: joins are allowed or disallowed at the ends of a layered wall."
    );
    model
        .edit(
            "wall.draw",
            drawn("W-3", STACKED, &json!({ "allow": true })),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn openings_are_placed_in_a_part_set_back_from_the_one_below() {
    let model = Model::new().await;
    model
        .edit("wall.type.stack", stack_type(STACKED, "900 mm", "-300 mm"))
        .await
        .unwrap();
    model
        .edit("wall.draw", drawn("W-1", STACKED, &json!({})))
        .await
        .unwrap();
    // The concrete from 0 to 200 mm across, the partition set back from 300 to 415 mm: the two
    // overlap nowhere in plan.
    let filled = model.filled("W-1").await.unwrap();
    assert_eq!(faces(&filled, 0), [q0(0), q0(-200 * MM)]);
    assert_eq!(faces(&filled, 1)[0], q0(-300 * MM));
    // A window in the partition alone is cut from it where it stands; a door from the floor
    // seated in the concrete runs up into the partition, past it in plan, and is cut from the
    // concrete alone.
    for (id, along, up, height) in [
        ("W-2", "500 mm", "1500 mm", 1000),
        ("D-1", "2500 mm", "0 mm", 2100),
    ] {
        let place = json!({ "element": id, "kind": "door", "host": "W-1", "face": "box.exterior",
                            "along": along, "up": up, "recipe": door(900, height) });
        model.edit("hosted.place", place).await.unwrap();
    }
}

#[tokio::test]
async fn a_change_to_a_parts_wall_type_builds_the_stacked_wall_again() {
    let model = Model::new().await;
    model
        .edit("wall.type.stack", stack_type(STACKED, "900 mm", "0"))
        .await
        .unwrap();
    model
        .edit("wall.draw", drawn("W-1", STACKED, &json!({})))
        .await
        .unwrap();
    let reads = model.reads("W-1").await;
    assert!(reads.contains(&CONCRETE.to_owned()), "{reads:?}");
    assert!(reads.contains(&PARTITION.to_owned()), "{reads:?}");
    assert_eq!(
        model.bounds("W-1").await,
        Ok(([0, 0, 0], [4000, 200, 3000]))
    );
    // The concrete type laid as the partition: the base part is 115 mm thick, and the wall is
    // built again with it.
    model.later();
    let thinner = json!({ "type": CONCRETE, "assembly": wall_type(PARTITION)["assembly"] });
    model.edit("wall.type.layers", thinner).await.unwrap();
    assert_eq!(
        model.bounds("W-1").await,
        Ok(([0, 0, 0], [4000, 115, 3000]))
    );
}

/// A plain opening placed by `opening.place` in a stacked wall drawn along y runs along y, as its
/// wall's line does: its record says so, and the partition it stands in, from 1200 to 2200 mm up,
/// takes it (one running along x would be refused as running across the wall).
#[tokio::test]
async fn an_opening_in_a_stacked_wall_along_y_runs_along_y() {
    let model = Model::new().await;
    model
        .edit("wall.type.stack", stack_type(STACKED, "900 mm", "0"))
        .await
        .unwrap();
    let along_y = drawn("W-1", STACKED, &json!({ "end": ["0", "4 m"] }));
    model.edit("wall.draw", along_y).await.unwrap();
    let place = json!({ "element": "O-1", "host": "W-1", "side": "exterior", "along": "1 m",
                        "sill": "1200 mm", "width": "800 mm", "height": "1000 mm" });
    model.edit("opening.place", place).await.unwrap();
    let mut snapshot = model.store.snapshot().await.unwrap();
    let (_, opening) = records::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i("O-1"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(opening.recipe.op, "opening.wall");
    assert_eq!(opening.recipe.args["axis"], "y");
}

/// Only a recipe that reads records lists them in its `reads` row: a stacked wall reads the
/// parameter table, its own type and each part's, and a door seated in it names no parameter and
/// no type, so reads neither (a change to the table builds the wall and leaves the door alone).
#[tokio::test]
async fn only_a_recipe_that_reads_records_lists_them() {
    let model = Model::new().await;
    model
        .edit("wall.type.stack", stack_type(STACKED, "900 mm", "0"))
        .await
        .unwrap();
    model
        .edit("wall.draw", drawn("W-1", STACKED, &json!({})))
        .await
        .unwrap();
    let place = json!({ "element": "D-1", "kind": "door", "host": "W-1", "face": "box.exterior",
                        "along": "500 mm", "up": "0 mm", "recipe": door(900, 2100) });
    model.edit("hosted.place", place).await.unwrap();
    let table = records::TABLE_ID.to_owned();
    let wall = model.reads("W-1").await;
    for record in [
        &table,
        &STACKED.to_owned(),
        &CONCRETE.to_owned(),
        &PARTITION.to_owned(),
    ] {
        assert!(wall.contains(record), "{record}: {wall:?}");
    }
    let door = model.reads("D-1").await;
    assert!(!door.contains(&table), "{door:?}");
    assert!(!door.contains(&STACKED.to_owned()), "{door:?}");
}

/// A stacked wall's top is tied to a level as any wall's is, its kind being of the walls category:
/// tied to a level 6 m up it stands 6000 mm tall, the partition taking the 5100 mm over the
/// concrete; with the tie taken away it keeps that height, written as a stored length, and no tie.
/// (Its kind once named no category, so `level.top` refused every stacked wall as not a wall.)
#[tokio::test]
async fn a_stacked_walls_top_tie_is_changed_and_taken_away() {
    let model = Model::new().await;
    model
        .edit("wall.type.stack", stack_type(STACKED, "900 mm", "0"))
        .await
        .unwrap();
    model
        .edit("wall.draw", drawn("W-1", STACKED, &json!({})))
        .await
        .unwrap();
    let second = json!({ "level": "L-2", "name": "Second", "elevation": "6 m" });
    model.edit("level.create", second).await.unwrap();
    model.later();
    model
        .edit("level.top", json!({ "element": "W-1", "level": "L-2" }))
        .await
        .unwrap();
    let filled = model.filled("W-1").await.unwrap();
    assert_eq!(filled.args["height"], q0(6000 * MM));
    let wall = Stacked::of(&filled).unwrap();
    let bands: Vec<(i64, i64)> = wall.parts.iter().map(|p| (p.base, p.top())).collect();
    assert_eq!(bands, [(0, 900 * MM), (900 * MM, 6000 * MM)]);
    assert_eq!(
        model.bounds("W-1").await,
        Ok(([0, 0, 0], [4000, 200, 6000]))
    );
    model.later();
    model
        .edit("level.top", json!({ "element": "W-1", "level": null }))
        .await
        .unwrap();
    let mut snapshot = model.store.snapshot().await.unwrap();
    let (_, record) = records::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i("W-1"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(record.recipe.args["height"], q0(6000 * MM));
    assert!(!record.props.contains_key(construct_levels::TOP_KEY));
    assert_eq!(
        model.bounds("W-1").await,
        Ok(([0, 0, 0], [4000, 200, 6000]))
    );
}
