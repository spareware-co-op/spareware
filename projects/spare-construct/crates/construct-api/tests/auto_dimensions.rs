//! Auto dimensions through the edit log, on the test store (CON-A9-F1-P3, piece A131): one
//! `dimension.auto` step dimensions a wall's openings, its ends and the walls and grids that meet
//! it; walls side by side; or a run of grid lines; as one string bound to the model's references,
//! whose values follow the model and which one undo takes back. Curved, stacked and curtain walls,
//! and everything a step cannot measure exactly, are refused in words. Also the two new references
//! (a wall's centre line and its ends) made by hand, and making segments equal with them.

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::indexing_slicing,
    clippy::assert_is_empty,
    clippy::unnecessary_wraps,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::dimensions::{self, DimensionView};
use construct_api::cloud::{Access, ProjectCommands, walls};
use construct_model::element::Element;
use construct_model::geometry::{Geometry, Recipe};
use construct_model::keys::Place;
use construct_model::rows::{Project, Team};
use construct_params::{Length, Units, Value as Param};
use construct_regen::stand_in::Boxes;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::Memory;
use kit_store::{Kv, Reader, Scope, Txn, to_row};
use kit_sync::{Clock, Orderers, Reply};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const DOCUMENT: &str = "doc";
/// How long a claim lasts here, as the server's setting would.
const CLAIM_MS: u64 = 30_000;
/// Grid steps in a millimetre.
const MM: i64 = 6_400;
/// The default curtain wall type of 1.5 m by 1 m cells.
const CURTAIN: &str = "curtain-1500x1000";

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

struct Stack {
    store: Memory,
    orderers: Orderers<Memory, ProjectCommands<Memory, Yes>>,
    clock: Arc<Fixed>,
    next: AtomicU64,
}

impl Stack {
    /// A model with the levels `L-g` (0) and `L-1` (3 m), the plan `V-g` on the ground, a drafting
    /// view `V-d`, the default wall types and the default curtain wall types.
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
        for (id, name, elevation) in [("L-g", "Ground", "0"), ("L-1", "First", "3 m")] {
            let args = json!({ "level": id, "name": name, "elevation": elevation });
            stack.edit("level.create", args).await.unwrap();
        }
        let plan =
            json!({ "view": "V-g", "kind": "floor_plan", "name": "Ground floor", "level": "L-g" });
        stack.edit("view.create", plan).await.unwrap();
        let drafting = json!({ "view": "V-d", "kind": "drafting", "name": "Detail" });
        stack.edit("view.create", drafting).await.unwrap();
        for args in walls::default_type_args().unwrap() {
            stack.edit("wall.type.create", args).await.unwrap();
        }
        stack.edit("curtain.defaults", json!({})).await.unwrap();
        stack
    }

    async fn edit(&self, cmd: &str, args: Value) -> Result<u64, String> {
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

    async fn record(&self, id: &str) -> Element {
        let mut snapshot = self.store.snapshot().await.unwrap();
        construct_regen::parameters::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
            .await
            .unwrap()
            .unwrap()
            .1
    }

    async fn exists(&self, id: &str) -> bool {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let pointer = kit_store::Place::Piece {
            project: i("p"),
            document: i(DOCUMENT),
            piece: i(id),
        };
        snapshot.get(&pointer.key()).await.unwrap().is_some()
    }

    /// The dimension `id` of the plan as a page reads it.
    async fn shown(&self, id: &str) -> DimensionView {
        let mut snapshot = self.store.snapshot().await.unwrap();
        dimensions::listing(&mut snapshot, &i("p"), &i(DOCUMENT), &i("V-g"))
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .dimensions
            .into_iter()
            .find(|d| d.id == id)
            .unwrap_or_else(|| panic!("no dimension {id} in the view"))
    }

    /// A refusal's words.
    async fn refused(&self, cmd: &str, args: Value) -> String {
        self.edit(cmd, args).await.unwrap_err()
    }

    /// A straight layered wall of the default partition (115 mm, its line on its centre), from
    /// `start` to `end` in millimetres, on the ground level.
    async fn wall(&self, id: &str, start: (i32, i32), end: (i32, i32)) {
        self.wall_on(id, start, end, "L-g").await;
    }

    async fn wall_on(&self, id: &str, start: (i32, i32), end: (i32, i32), level: &str) {
        let draw = json!({ "element": id, "type": partition(), "start": at(start), "end": at(end),
                           "level": level, "height": "2700 mm" });
        self.edit("wall.draw", draw).await.unwrap();
    }

    /// A door 900 wide on `wall`, `along` millimetres from its start.
    async fn door(&self, id: &str, wall: &str, along: i32) {
        let args = json!({ "element": id, "host": wall, "face": "box.exterior",
                           "along": format!("{along} mm"), "recipe": door_recipe(900) });
        self.edit("hosted.place", args).await.unwrap();
    }

    /// A grid line from `from` to `to` in millimetres.
    async fn grid(&self, id: &str, from: (i32, i32), to: (i32, i32)) {
        let args = json!({ "grid": id, "name": id, "x0": from.0.to_string(),
                           "y0": from.1.to_string(), "x1": to.0.to_string(),
                           "y1": to.1.to_string() });
        self.edit("grid.create", args).await.unwrap();
    }
}

fn at((x, y): (i32, i32)) -> Value {
    json!([format!("{x} mm"), format!("{y} mm")])
}

/// The default partition type's ID.
fn partition() -> Value {
    walls::default_type_args().unwrap().remove(0)["type"].clone()
}

fn recipe(op: &str, args: Value) -> Recipe {
    Recipe::construct(op, serde_json::from_value(args).unwrap())
}

fn door_recipe(width: i64) -> Recipe {
    recipe(
        "door.single",
        json!({ "width": width, "thickness": 100, "height": 2100 }),
    )
}

/// A box wall `id`, 4 m long and 200 mm thick, its lowest corner at (`x`, `y`).
fn box_wall(id: &str, x: i64, y: i64, axis: &str) -> Value {
    let args = json!({ "length": 4000, "thickness": 200, "height": 2700, "axis": axis });
    json!({ "element": id, "kind": "wall", "level": 1,
            "placement": { "x": x, "y": y, "z": 0 }, "recipe": recipe("wall.straight", args) })
}

/// `dimension.auto` of `what` through (`x`, `y`) millimetres in the plan, with `more`.
fn auto(id: &str, what: &str, through: (i32, i32), more: &Value) -> Value {
    let mut args = json!({ "dimension": id, "view": "V-g", "what": what,
                           "through": { "x": through.0.to_string(), "y": through.1.to_string() } });
    for (key, value) in more.as_object().unwrap() {
        args[key] = value.clone();
    }
    args
}

fn steps(n: i64) -> Option<String> {
    Some(Param::Length(Length::from_steps(n)).stored())
}

fn mm(n: i64) -> Option<String> {
    steps(n * MM)
}

fn values(view: &DimensionView) -> Vec<Option<String>> {
    view.segments.iter().map(|s| s.value.clone()).collect()
}

/// Each reference as `feature element`.
fn references(view: &DimensionView) -> Vec<String> {
    view.references
        .iter()
        .map(|r| format!("{} {}", r.feature, r.element))
        .collect()
}

/// `count` wall IDs no model here has: `W-n0`, `W-n1` and on.
fn many(count: usize) -> Vec<String> {
    (0..count).map(|n| format!("W-n{n}")).collect()
}

#[tokio::test]
async fn one_step_dimensions_a_walls_openings_and_ends_and_follows_them() {
    let stack = Stack::new().await;
    stack.wall("W-1", (1000, 2000), (5000, 2000)).await;
    // A door 900 wide, 1200 along from the wall's start (x 1000): edges 2200 and 3100, centre 2650.
    stack.door("D-1", "W-1", 1200).await;
    stack
        .edit(
            "dimension.auto",
            auto("DA-1", "openings", (0, 1000), &json!({ "walls": ["W-1"] })),
        )
        .await
        .unwrap();
    let first = stack.shown("DA-1").await;
    assert_eq!(
        references(&first),
        ["wall.end.start W-1", "centre D-1", "wall.end.end W-1"]
    );
    assert_eq!(values(&first), [mm(1650), mm(2350)]);
    assert!(first.segments.iter().all(|s| s.exact));
    assert!(first.warnings.is_empty());
    assert_eq!(first.note, None, "nothing is left out");
    assert_eq!(first.layout.kind, "horizontal");
    let record = stack.record("DA-1").await;
    assert_eq!(record.kind, "dimension");
    assert_eq!(record.props["@dimension.view"], "V-g");
    assert_eq!(
        record.props["@dimension.y"],
        Param::Length(Length::from_mm(1000)).stored()
    );
    // Its edges, in a second string.
    stack
        .edit(
            "dimension.auto",
            auto(
                "DA-2",
                "openings",
                (0, 1500),
                &json!({ "walls": ["W-1"], "openings": "edges" }),
            ),
        )
        .await
        .unwrap();
    let edges = stack.shown("DA-2").await;
    assert_eq!(
        references(&edges),
        [
            "wall.end.start W-1",
            "edge.start D-1",
            "edge.end D-1",
            "wall.end.end W-1"
        ]
    );
    assert_eq!(values(&edges), [mm(1200), mm(900), mm(1900)]);
    // The door moves along its wall: both follow, their records untouched.
    stack
        .edit(
            "hosted.move",
            json!({ "element": "D-1", "along": "2000 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.record("DA-1").await, record);
    assert_eq!(values(&stack.shown("DA-1").await), [mm(2450), mm(1550)]);
    assert_eq!(
        values(&stack.shown("DA-2").await),
        [mm(2000), mm(900), mm(1100)]
    );
    // The wall moves 500 along x and 300 along y, its door with it: the witness lines of its ends
    // follow it, the record untouched and the values the same.
    let [x, y, z] = stack.record("W-1").await.placement.whole_mm().unwrap();
    let moved = json!({ "element": "W-1",
        "placement": { "x": x + 500, "y": y + 300, "z": z } });
    stack.edit("element.move", moved).await.unwrap();
    assert_eq!(stack.record("DA-1").await, record);
    let followed = stack.shown("DA-1").await;
    assert_eq!(values(&followed), [mm(2450), mm(1550)]);
    let witness = |reference: usize| {
        followed
            .witnesses
            .iter()
            .find(|w| w.reference == reference)
            .map(|w| (w.from.x.clone(), w.to.x.clone(), w.to.y.clone()))
    };
    let (from_x, to_y) = (mm(1500).unwrap(), mm(1000).unwrap());
    assert_eq!(witness(0), Some((from_x.clone(), from_x, to_y.clone())));
    let end_x = mm(5500).unwrap();
    assert_eq!(witness(2), Some((end_x.clone(), end_x, to_y)));
    // Without openings, the wall's ends alone.
    stack
        .edit(
            "dimension.auto",
            auto(
                "DA-3",
                "openings",
                (0, 500),
                &json!({ "walls": ["W-1"], "openings": "none" }),
            ),
        )
        .await
        .unwrap();
    assert_eq!(values(&stack.shown("DA-3").await), [mm(4000)]);
    // One step: one undo takes the string back, one redo puts it back.
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert!(!stack.exists("DA-3").await);
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert!(stack.exists("DA-3").await);
}

#[tokio::test]
async fn walls_that_meet_the_run_are_measured_and_cover_the_ends_they_meet() {
    let stack = Stack::new().await;
    stack.wall("W-1", (1000, 2000), (5000, 2000)).await;
    // A corner at W-1's end, a T in its middle, a wall that carries the run on from its start,
    // and a wall across it on the level above.
    stack.wall("W-2", (5000, 2000), (5000, 5000)).await;
    stack.wall("W-3", (3000, 2000), (3000, 5000)).await;
    stack.wall("W-5", (-1000, 2000), (1000, 2000)).await;
    stack.wall_on("W-6", (4000, 0), (4000, 5000), "L-1").await;
    let with = |id: &str, meeting: &str| {
        auto(
            id,
            "openings",
            (0, 1000),
            &json!({ "walls": ["W-1"], "meeting": meeting }),
        )
    };
    stack
        .edit(
            "dimension.auto",
            auto("DA-1", "openings", (0, 1000), &json!({ "walls": ["W-1"] })),
        )
        .await
        .unwrap();
    // Walked up y, each wall's exterior face is on its right (+x), 57.5 mm from its line. W-1's
    // end at x 5000 lies between W-2's faces, so the string measures to W-2 and not to the end.
    let faces = stack.shown("DA-1").await;
    assert_eq!(
        references(&faces),
        [
            "wall.end.start W-1",
            "wall.face.interior W-3",
            "wall.face.exterior W-3",
            "wall.face.interior W-2",
            "wall.face.exterior W-2"
        ]
    );
    assert_eq!(
        values(&faces),
        [
            steps(1942 * MM + MM / 2),
            mm(115),
            steps(1885 * MM),
            mm(115)
        ]
    );
    stack
        .edit("dimension.auto", with("DA-2", "centres"))
        .await
        .unwrap();
    let centres = stack.shown("DA-2").await;
    assert_eq!(
        references(&centres),
        ["wall.end.start W-1", "wall.centre W-3", "wall.centre W-2"]
    );
    assert_eq!(values(&centres), [mm(2000), mm(2000)]);
    stack
        .edit("dimension.auto", with("DA-3", "lines"))
        .await
        .unwrap();
    assert_eq!(
        references(&stack.shown("DA-3").await),
        ["wall.end.start W-1", "wall.line W-3", "wall.line W-2"]
    );
    stack
        .edit("dimension.auto", with("DA-4", "none"))
        .await
        .unwrap();
    let alone = stack.shown("DA-4").await;
    assert_eq!(
        references(&alone),
        ["wall.end.start W-1", "wall.end.end W-1"]
    );
    assert_eq!(values(&alone), [mm(4000)]);
}

#[tokio::test]
async fn a_box_wall_runs_and_meets_as_a_layered_one_does() {
    let stack = Stack::new().await;
    // Along x from (1000, 2000), 200 thick: its line at y 2100, from x 1000 to 5000. Along y from
    // (4900, 2000): its faces at x 4900 and 5100, so it covers the first one's end.
    stack
        .edit("element.create", box_wall("W-X", 1000, 2000, "x"))
        .await
        .unwrap();
    stack
        .edit("element.create", box_wall("W-Y", 4900, 2000, "y"))
        .await
        .unwrap();
    stack
        .edit(
            "dimension.auto",
            auto("DA-1", "openings", (0, 1000), &json!({ "walls": ["W-X"] })),
        )
        .await
        .unwrap();
    let run = stack.shown("DA-1").await;
    assert_eq!(
        references(&run),
        [
            "wall.end.start W-X",
            "wall.face.interior W-Y",
            "wall.face.exterior W-Y"
        ]
    );
    assert_eq!(values(&run), [mm(3900), mm(200)]);
}

#[tokio::test]
async fn grids_that_cross_the_run_are_taken_when_asked_and_kept_before_an_end() {
    let stack = Stack::new().await;
    stack.wall("W-1", (1000, 2000), (5000, 2000)).await;
    stack.door("D-1", "W-1", 1200).await;
    // G-A on the wall's start, G-B across its middle, G-C past its end, G-H along it.
    stack.grid("G-A", (1000, -1000), (1000, 7000)).await;
    stack.grid("G-B", (4000, 7000), (4000, -1000)).await;
    stack.grid("G-C", (9000, -1000), (9000, 7000)).await;
    stack.grid("G-H", (0, 3000), (9000, 3000)).await;
    stack
        .edit(
            "dimension.auto",
            auto(
                "DA-1",
                "openings",
                (0, 1000),
                &json!({ "walls": ["W-1"], "grids": true }),
            ),
        )
        .await
        .unwrap();
    let string = stack.shown("DA-1").await;
    assert_eq!(
        references(&string),
        [
            "grid.line G-A",
            "centre D-1",
            "grid.line G-B",
            "wall.end.end W-1"
        ]
    );
    assert_eq!(values(&string), [mm(1650), mm(1350), mm(1000)]);
    // Grids are left out unless asked for.
    stack
        .edit(
            "dimension.auto",
            auto(
                "DA-2",
                "openings",
                (0, 1000),
                &json!({ "walls": ["W-1"], "grids": false }),
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        references(&stack.shown("DA-2").await),
        ["wall.end.start W-1", "centre D-1", "wall.end.end W-1"]
    );
}

#[tokio::test]
async fn walls_side_by_side_are_dimensioned_across_with_the_grids_between() {
    let stack = Stack::new().await;
    for (id, y) in [("W-1", 2000), ("W-2", 5000), ("W-3", 9000)] {
        stack.wall(id, (1000, y), (5000, y)).await;
    }
    stack.grid("G-1", (0, 3500), (9000, 3500)).await;
    stack.grid("G-2", (0, 12_000), (9000, 12_000)).await;
    stack.grid("G-V", (0, 0), (0, 12_000)).await;
    stack
        .edit(
            "dimension.auto",
            auto(
                "DA-1",
                "walls",
                (500, 0),
                &json!({ "walls": ["W-3", "W-1", "W-2"] }),
            ),
        )
        .await
        .unwrap();
    // Walked along x, each wall's exterior is on its right (-y).
    let faces = stack.shown("DA-1").await;
    assert_eq!(faces.layout.kind, "vertical");
    assert_eq!(
        references(&faces),
        [
            "wall.face.exterior W-1",
            "wall.face.interior W-1",
            "wall.face.exterior W-2",
            "wall.face.interior W-2",
            "wall.face.exterior W-3",
            "wall.face.interior W-3"
        ]
    );
    assert_eq!(
        values(&faces),
        [mm(115), mm(2885), mm(115), mm(3885), mm(115)]
    );
    stack
        .edit(
            "dimension.auto",
            auto(
                "DA-2",
                "walls",
                (500, 0),
                &json!({ "walls": ["W-1", "W-2", "W-3"], "measure": "centres", "grids": true }),
            ),
        )
        .await
        .unwrap();
    let centres = stack.shown("DA-2").await;
    assert_eq!(
        references(&centres),
        [
            "wall.centre W-1",
            "grid.line G-1",
            "wall.centre W-2",
            "wall.centre W-3"
        ]
    );
    assert_eq!(values(&centres), [mm(1500), mm(1500), mm(4000)]);
    stack
        .edit(
            "dimension.auto",
            auto(
                "DA-3",
                "walls",
                (500, 0),
                &json!({ "walls": ["W-1", "W-2"], "measure": "lines" }),
            ),
        )
        .await
        .unwrap();
    let lines = stack.shown("DA-3").await;
    assert_eq!(references(&lines), ["wall.line W-1", "wall.line W-2"]);
    assert_eq!(values(&lines), [mm(3000)]);
}

#[tokio::test]
async fn a_grid_and_every_straight_grid_that_runs_with_it_are_one_string() {
    let stack = Stack::new().await;
    stack.grid("G-1", (0, -1000), (0, 7000)).await;
    stack.grid("G-2", (6000, -1000), (6000, 7000)).await;
    stack.grid("G-3", (8000, 7000), (8000, -1000)).await;
    stack.grid("G-H", (0, 3000), (9000, 3000)).await;
    let arc = json!({ "grid": "G-C", "name": "C", "cx": "1000", "cy": "2000", "radius": "5000",
                      "start": "0", "end": "90" });
    stack.edit("grid.create", arc).await.unwrap();
    let plane = json!({ "plane": "P-1", "name": "Mid", "x0": "3000", "y0": "0", "x1": "3000",
                        "y1": "1000" });
    stack.edit("plane.create", plane).await.unwrap();
    stack
        .edit(
            "dimension.auto",
            auto("DA-1", "grid", (0, 9000), &json!({ "grid": "G-2" })),
        )
        .await
        .unwrap();
    let string = stack.shown("DA-1").await;
    assert_eq!(string.layout.kind, "horizontal");
    assert_eq!(
        references(&string),
        ["grid.line G-1", "grid.line G-2", "grid.line G-3"]
    );
    assert_eq!(values(&string), [mm(6000), mm(2000)]);
    let grid = |id: &str| auto("DA-2", "grid", (0, 9000), &json!({ "grid": id }));
    assert_eq!(
        stack.refused("dimension.auto", grid("G-C")).await,
        "G-C is a curved grid line: a string of linear dimensions measures straight grid lines."
    );
    assert_eq!(
        stack.refused("dimension.auto", grid("P-1")).await,
        "P-1 is not a grid line."
    );
    assert_eq!(
        stack.refused("dimension.auto", grid("G-9")).await,
        "There is no grid G-9 in this model."
    );
    assert_eq!(
        stack.refused("dimension.auto", grid("G-H")).await,
        "There is only one place there to measure to, and a dimension measures between two at \
         least."
    );
    assert!(!stack.exists("DA-2").await);
}

#[tokio::test]
async fn a_wall_along_a_slant_is_measured_exactly_by_its_ends() {
    let stack = Stack::new().await;
    // 3-4-5: from the origin to (3000, 4000), 5000 long.
    stack.wall("W-1", (0, 0), (3000, 4000)).await;
    stack
        .edit(
            "dimension.auto",
            auto(
                "DA-1",
                "openings",
                (-800, 600),
                &json!({ "walls": ["W-1"] }),
            ),
        )
        .await
        .unwrap();
    let string = stack.shown("DA-1").await;
    assert_eq!(string.layout.kind, "aligned");
    assert_eq!(
        references(&string),
        ["wall.end.start W-1", "wall.end.end W-1"]
    );
    assert_eq!(values(&string), [mm(5000)]);
    assert!(string.segments[0].exact);
    // The same two references by hand.
    let made = json!({ "dimension": "DH-1", "view": "V-g",
                       "layout": { "kind": "aligned", "through": { "x": "0", "y": "0" },
                                   "direction": { "x": "3", "y": "4" } },
                       "references": [{ "element": "W-1", "feature": "wall.end.end" },
                                      { "element": "W-1", "feature": "wall.end.start" }] });
    stack.edit("dimension.create", made).await.unwrap();
    assert_eq!(values(&stack.shown("DH-1").await), [mm(5000)]);
}

#[tokio::test]
async fn an_embedded_curtain_wall_is_one_of_its_walls_openings() {
    let stack = Stack::new().await;
    stack.wall("W-1", (1000, 2000), (5000, 2000)).await;
    let embed = json!({ "element": "CW-e", "type": CURTAIN, "host": "W-1", "along": "1 m",
                        "length": "1.5 m", "height": "2.4 m" });
    stack.edit("curtain.embed", embed).await.unwrap();
    stack
        .edit(
            "dimension.auto",
            auto(
                "DA-1",
                "openings",
                (0, 1000),
                &json!({ "walls": ["W-1"], "openings": "edges" }),
            ),
        )
        .await
        .unwrap();
    let edges = stack.shown("DA-1").await;
    assert_eq!(
        references(&edges),
        [
            "wall.end.start W-1",
            "edge.start CW-e",
            "edge.end CW-e",
            "wall.end.end W-1"
        ]
    );
    assert_eq!(values(&edges), [mm(1000), mm(1500), mm(1500)]);
    stack
        .edit(
            "dimension.auto",
            auto("DA-2", "openings", (0, 1000), &json!({ "walls": ["W-1"] })),
        )
        .await
        .unwrap();
    assert_eq!(values(&stack.shown("DA-2").await), [mm(1750), mm(2250)]);
    assert_eq!(
        stack
            .refused(
                "dimension.auto",
                auto("DA-3", "openings", (0, 1000), &json!({ "walls": ["CW-e"] }))
            )
            .await,
        "CW-e is a curtain wall in a wall: it is measured as one of that wall's openings (`what` \
         openings, with its host picked)."
    );
}

#[tokio::test]
async fn only_the_openings_hosted_on_a_run_wall_are_measured() {
    let stack = Stack::new().await;
    stack.wall("W-1", (1000, 2000), (5000, 2000)).await;
    stack.door("D-1", "W-1", 1200).await;
    // A door on a wall that is not picked, and a curtain system on the run wall's other face:
    // hosted, but not one of the run's openings.
    stack.wall("W-2", (1000, 6000), (5000, 6000)).await;
    stack.door("D-2", "W-2", 2200).await;
    let system = json!({ "element": "CS-1", "type": CURTAIN, "host": "W-1", "side": "interior" });
    stack.edit("curtain.face", system).await.unwrap();
    stack
        .edit(
            "dimension.auto",
            auto(
                "DA-1",
                "openings",
                (0, 1000),
                &json!({ "walls": ["W-1"], "meeting": "none" }),
            ),
        )
        .await
        .unwrap();
    let string = stack.shown("DA-1").await;
    assert_eq!(
        references(&string),
        ["wall.end.start W-1", "centre D-1", "wall.end.end W-1"]
    );
    assert_eq!(values(&string), [mm(1650), mm(2350)]);
}

#[tokio::test]
async fn curved_stacked_and_curtain_walls_are_refused_in_words() {
    let stack = Stack::new().await;
    stack.wall("W-1", (1000, 2000), (5000, 2000)).await;
    // A curved wall from W-1's end, about (8000, 2000), 3 m round: it leaves W-1 square to it.
    let curved = json!({ "element": "W-c", "type": partition(), "start": at((5000, 2000)),
                         "through": at((8000, 5000)), "end": at((11_000, 2000)), "level": "L-g",
                         "height": "2700 mm" });
    stack.edit("wall.draw", curved).await.unwrap();
    let along = |id: &str, walls: &[&str], more: &Value| {
        let mut args = auto(id, "openings", (0, 1000), more);
        args["walls"] = json!(walls);
        args
    };
    let curved_words = "W-c is a curved wall: a string of linear dimensions has no straight line \
                        to measure to on it.";
    assert_eq!(
        stack
            .refused("dimension.auto", along("DA-1", &["W-c"], &json!({})))
            .await,
        curved_words
    );
    assert_eq!(
        stack
            .refused(
                "dimension.auto",
                auto("DA-1", "walls", (0, 0), &json!({ "walls": ["W-c"] }))
            )
            .await,
        curved_words
    );
    assert_eq!(
        stack
            .refused("dimension.auto", along("DA-1", &["W-1"], &json!({})))
            .await,
        "W-c meets W-1 and is a curved wall: a string of linear dimensions has no straight line to \
         measure to on it. Leave the walls that meet out (`meeting` none) to dimension the rest."
    );
    // Without the walls that meet, the run is measured.
    stack
        .edit(
            "dimension.auto",
            along("DA-1", &["W-1"], &json!({ "meeting": "none" })),
        )
        .await
        .unwrap();
    assert_eq!(values(&stack.shown("DA-1").await), [mm(4000)]);

    // A stacked wall: concrete 900 high under the partition.
    let stacked = json!({ "type": "stacked-base", "name": "Concrete base, partition over",
                          "stack": { "align": "exterior-finish-face", "parts": [
                              { "type": "wall-concrete-200", "height": "900 mm" },
                              { "type": "wall-partition-stud-90", "height": "rest", "offset": "0" },
                          ] } });
    stack.edit("wall.type.stack", stacked).await.unwrap();
    // It meets W-4's start, 20 m from the curved wall.
    stack.wall("W-4", (1000, 20_000), (5000, 20_000)).await;
    let draw = json!({ "element": "W-s", "type": "stacked-base", "start": at((1000, 15_000)),
                       "end": at((1000, 20_000)), "level": "L-g", "top": "L-1" });
    stack.edit("wall.draw", draw).await.unwrap();
    let stacked_words = "a stacked wall: its parts' faces lie at different places at different \
                         heights, and an auto dimension does not measure stacked walls yet";
    assert_eq!(
        stack
            .refused("dimension.auto", along("DA-2", &["W-s"], &json!({})))
            .await,
        format!("W-s is {stacked_words}.")
    );
    assert_eq!(
        stack
            .refused("dimension.auto", along("DA-2", &["W-4"], &json!({})))
            .await,
        format!(
            "W-s meets W-4 and is {stacked_words}. Leave the walls that meet out (`meeting` none) \
             to dimension the rest."
        )
    );

    // A curtain wall on its own line, ending on W-7's middle, 40 m from the others.
    stack.wall("W-7", (1000, 40_000), (5000, 40_000)).await;
    let curtain = json!({ "element": "CW-1", "type": CURTAIN, "start": at((3000, 37_000)),
                          "end": at((3000, 40_000)), "level": "L-g", "height": "3 m" });
    stack.edit("curtain.draw", curtain).await.unwrap();
    let curtain_words = "a curtain wall: an auto dimension does not measure curtain walls, and one \
                         embedded in a wall is measured as one of that wall's openings";
    assert_eq!(
        stack
            .refused(
                "dimension.auto",
                auto("DA-3", "walls", (0, 0), &json!({ "walls": ["CW-1"] }))
            )
            .await,
        format!("CW-1 is {curtain_words}.")
    );
    assert_eq!(
        stack
            .refused("dimension.auto", along("DA-3", &["W-7"], &json!({})))
            .await,
        format!(
            "CW-1 meets W-7 and is {curtain_words}. Leave the walls that meet out (`meeting` none) \
             to dimension the rest."
        )
    );
    // Without them, each run is measured.
    for (id, wall) in [("DA-2", "W-4"), ("DA-3", "W-7")] {
        stack
            .edit(
                "dimension.auto",
                along(id, &[wall], &json!({ "meeting": "none" })),
            )
            .await
            .unwrap();
        assert_eq!(values(&stack.shown(id).await), [mm(4000)]);
    }

    // A curtain wall that carries W-8 straight on, 60 m from the others, has no place along it:
    // it is passed over, not refused, and leaves nothing out.
    stack.wall("W-8", (1000, 60_000), (5000, 60_000)).await;
    let on = json!({ "element": "CW-2", "type": CURTAIN, "start": at((5000, 60_000)),
                     "end": at((8000, 60_000)), "level": "L-g", "height": "3 m" });
    stack.edit("curtain.draw", on).await.unwrap();
    stack
        .edit("dimension.auto", along("DA-4", &["W-8"], &json!({})))
        .await
        .unwrap();
    let carried = stack.shown("DA-4").await;
    assert_eq!(
        references(&carried),
        ["wall.end.start W-8", "wall.end.end W-8"]
    );
    assert_eq!(values(&carried), [mm(4000)]);
    assert_eq!(carried.note, None);
}

#[tokio::test]
async fn walls_and_grids_at_an_angle_to_the_run_are_left_out_wherever_it_is_put() {
    let stack = Stack::new().await;
    stack.wall("W-1", (1000, 2000), (5000, 2000)).await;
    // W-2 meets W-1's middle at 45 degrees; G-B crosses W-1 at x 4000 at 45 degrees; G-A crosses
    // it square at x 2000.
    stack.wall("W-2", (3000, 2000), (6000, 5000)).await;
    stack.grid("G-A", (2000, -1000), (2000, 7000)).await;
    stack.grid("G-B", (1000, -1000), (6000, 4000)).await;
    let note = "2 left out, as a string of linear dimensions measures only to lines square to it: \
                W-2 meets W-1 at an angle; grid G-B crosses W-1 at an angle.";
    // The same string whichever place it is put through.
    for (id, through) in [("DA-1", (0, 1000)), ("DA-2", (2500, -500))] {
        stack
            .edit(
                "dimension.auto",
                auto(
                    id,
                    "openings",
                    through,
                    &json!({ "walls": ["W-1"], "grids": true }),
                ),
            )
            .await
            .unwrap();
        let string = stack.shown(id).await;
        assert_eq!(
            references(&string),
            ["wall.end.start W-1", "grid.line G-A", "wall.end.end W-1"],
            "{id}"
        );
        assert_eq!(values(&string), [mm(1000), mm(3000)], "{id}");
        assert_eq!(string.note.as_deref(), Some(note), "{id}");
    }
    // The note says what the string was made with: taking a reference away drops it.
    stack
        .edit(
            "dimension.reference.remove",
            json!({ "dimension": "DA-2", "at": 1 }),
        )
        .await
        .unwrap();
    let changed = stack.shown("DA-2").await;
    assert_eq!(values(&changed), [mm(4000)]);
    assert_eq!(changed.note, None);
    assert!(
        !stack
            .record("DA-2")
            .await
            .props
            .contains_key("@dimension.note")
    );
}

#[tokio::test]
async fn a_walls_centre_is_half_its_thickness_from_a_line_on_its_face() {
    let stack = Stack::new().await;
    stack.wall("W-1", (1000, 2000), (5000, 2000)).await;
    // W-3 meets W-1's middle square, drawn by its exterior finish face at x 3000. Walked up y its
    // exterior is on its right (+x), so the partition, 115 mm thick, lies on the left of its line,
    // from x 2885 to 3000, and its centre is 57.5 mm left of the line, at x 2942.5.
    let draw = json!({ "element": "W-3", "type": partition(), "start": at((3000, 2000)),
                       "end": at((3000, 5000)), "level": "L-g", "height": "2700 mm",
                       "line": "exterior-finish-face" });
    stack.edit("wall.draw", draw).await.unwrap();
    let with = |id: &str, meeting: &str| {
        auto(
            id,
            "openings",
            (0, 1000),
            &json!({ "walls": ["W-1"], "meeting": meeting }),
        )
    };
    stack
        .edit("dimension.auto", with("DA-1", "lines"))
        .await
        .unwrap();
    let lines = stack.shown("DA-1").await;
    assert_eq!(
        references(&lines),
        ["wall.end.start W-1", "wall.line W-3", "wall.end.end W-1"]
    );
    assert_eq!(values(&lines), [mm(2000), mm(2000)]);
    stack
        .edit("dimension.auto", with("DA-2", "centres"))
        .await
        .unwrap();
    let centres = stack.shown("DA-2").await;
    assert_eq!(
        references(&centres),
        ["wall.end.start W-1", "wall.centre W-3", "wall.end.end W-1"]
    );
    assert_eq!(
        values(&centres),
        [steps(1942 * MM + MM / 2), steps(2057 * MM + MM / 2)]
    );
    stack
        .edit("dimension.auto", with("DA-3", "faces"))
        .await
        .unwrap();
    assert_eq!(
        values(&stack.shown("DA-3").await),
        [mm(1885), mm(115), mm(2000)]
    );
}

#[tokio::test]
async fn a_centre_line_between_two_steps_is_refused_and_the_faces_are_exact() {
    let stack = Stack::new().await;
    // The partition with its first layer one step thicker, drawn with its line on its exterior
    // finish face: its faces are an odd number of steps apart, so its centre is half a step off.
    let mut odd = walls::default_type_args().unwrap().remove(0);
    odd["type"] = json!("wall-odd");
    odd["name"] = json!("Odd");
    let units = Units::default();
    let first = odd["assembly"]["layers"][0]["thickness"]
        .as_str()
        .unwrap()
        .to_owned();
    let thicker = construct_levels::parse_length(&first, &units)
        .unwrap()
        .steps()
        + 1;
    odd["assembly"]["layers"][0]["thickness"] = json!(Length::from_steps(thicker).to_string());
    stack.edit("wall.type.create", odd).await.unwrap();
    for (id, y) in [("W-1", 2000), ("W-2", 5000)] {
        let draw = json!({ "element": id, "type": "wall-odd", "start": at((1000, y)),
                           "end": at((5000, y)), "level": "L-g", "height": "2700 mm",
                           "line": "exterior-finish-face" });
        stack.edit("wall.draw", draw).await.unwrap();
    }
    let across = |id: &str, measure: &str| {
        auto(
            id,
            "walls",
            (500, 0),
            &json!({ "walls": ["W-1", "W-2"], "measure": measure }),
        )
    };
    assert_eq!(
        stack
            .refused("dimension.auto", across("DA-1", "centres"))
            .await,
        "The centre line of W-1 cannot be found: its centre line falls halfway between two steps \
         of the kernel's grid, so it has no exact place: dimension to its faces or its reference \
         line."
    );
    stack
        .edit("dimension.auto", across("DA-1", "faces"))
        .await
        .unwrap();
    let faces = stack.shown("DA-1").await;
    let thickness = 115 * MM + 1;
    assert_eq!(
        values(&faces),
        [
            steps(thickness),
            steps(3000 * MM - thickness),
            steps(thickness)
        ]
    );
    assert!(faces.segments.iter().all(|s| s.exact));
}

#[tokio::test]
async fn walls_that_do_not_run_one_way_and_bad_arguments_are_refused_by_name() {
    let stack = Stack::new().await;
    stack.wall("W-1", (1000, 2000), (5000, 2000)).await;
    stack.wall("W-2", (8000, 0), (8000, 4000)).await;
    stack.grid("G-A", (0, -1000), (0, 7000)).await;
    let walls = |what: &str, ids: &Value| auto("DA-1", what, (0, 1000), &json!({ "walls": ids }));
    for (args, words) in [
        (
            walls("openings", &json!(["W-1", "W-2"])),
            "W-2 does not run the way W-1 does: one string measures along walls that run one way.",
        ),
        (
            walls("walls", &json!(["W-1", "W-2"])),
            "W-2 does not run the way W-1 does: a string across walls measures walls that run one \
             way.",
        ),
        (
            walls("openings", &json!([])),
            "This command needs at least one wall.",
        ),
        (
            auto("DA-1", "openings", (0, 1000), &json!({})),
            "This command needs the walls (`walls`).",
        ),
        (
            walls("openings", &json!(["W-1", "W-1"])),
            "W-1 is listed twice.",
        ),
        // As many walls as a string holds references are read on, one more is refused by count.
        (
            walls("openings", &json!(many(64))),
            "There is no wall W-n0 in this model.",
        ),
        (
            walls("openings", &json!(many(65))),
            "This command takes at most 64 walls, and 65 were sent.",
        ),
        (walls("openings", &json!(["G-A"])), "G-A is not a wall."),
        (
            walls("openings", &json!(["W-9"])),
            "There is no wall W-9 in this model.",
        ),
        (
            json!({ "dimension": "DA-1", "view": "V-g", "through": { "x": "0", "y": "0" } }),
            "This command needs what to measure (`what`).",
        ),
        (
            auto("DA-1", "rooms", (0, 0), &json!({})),
            "\"rooms\" is not what an auto dimension measures: openings, walls or grid.",
        ),
        (
            auto(
                "DA-1",
                "grid",
                (0, 0),
                &json!({ "grid": "G-A", "walls": ["W-1"] }),
            ),
            "An auto dimension of grid does not read `walls`.",
        ),
        (
            auto(
                "DA-1",
                "grid",
                (0, 0),
                &json!({ "grid": "G-A", "grids": true }),
            ),
            "An auto dimension of grid does not read `grids`.",
        ),
        (
            auto(
                "DA-1",
                "openings",
                (0, 0),
                &json!({ "walls": ["W-1"], "grid": "G-A" }),
            ),
            "An auto dimension of openings does not read `grid`.",
        ),
        (
            auto(
                "DA-1",
                "openings",
                (0, 0),
                &json!({ "walls": ["W-1"], "measure": "faces" }),
            ),
            "An auto dimension of openings does not read `measure`.",
        ),
        (
            auto(
                "DA-1",
                "walls",
                (0, 0),
                &json!({ "walls": ["W-1"], "openings": "edges" }),
            ),
            "An auto dimension of walls does not read `openings`.",
        ),
        (
            auto(
                "DA-1",
                "walls",
                (0, 0),
                &json!({ "walls": ["W-1"], "meeting": "faces" }),
            ),
            "An auto dimension of walls does not read `meeting`.",
        ),
        (
            auto("DA-1", "grid", (0, 0), &json!({})),
            "This command needs a grid line (`grid`).",
        ),
        (
            auto(
                "DA-1",
                "openings",
                (0, 0),
                &json!({ "walls": ["W-1"], "openings": "middles" }),
            ),
            "\"middles\" is not which places of openings to measure: centres, edges or none.",
        ),
        (
            auto(
                "DA-1",
                "openings",
                (0, 0),
                &json!({ "walls": ["W-1"], "meeting": "sides" }),
            ),
            "\"sides\" is not which lines of the walls that meet to measure: faces, centres, lines \
             or none.",
        ),
        (
            auto(
                "DA-1",
                "walls",
                (0, 0),
                &json!({ "walls": ["W-1"], "measure": "none" }),
            ),
            "\"none\" is not which lines of the walls to measure: faces, centres or lines.",
        ),
        (
            json!({ "dimension": "DA-1", "view": "V-g", "what": "openings", "walls": ["W-1"] }),
            "This command needs a point to put the string through (`through`).",
        ),
        (
            json!({ "view": "V-g", "what": "openings", "walls": ["W-1"],
                    "through": { "x": "0", "y": "0" } }),
            "This command needs a dimension.",
        ),
        (
            json!({ "dimension": "DA-1", "view": "V-9", "what": "openings", "walls": ["W-1"],
                    "through": { "x": "0", "y": "0" } }),
            "There is no view V-9 in this model.",
        ),
        (
            json!({ "dimension": "DA-1", "view": "V-g", "what": "openings", "walls": ["W-1"],
                    "through": { "x": "0", "y": "0" }, "style": "S-9" }),
            "There is no dimension style S-9 in this model.",
        ),
        (
            json!({ "dimension": "W-1", "view": "V-g", "what": "openings", "walls": ["W-1"],
                    "through": { "x": "0", "y": "0" } }),
            "That element already exists.",
        ),
    ] {
        assert_eq!(stack.refused("dimension.auto", args).await, words);
    }
    let drafting = json!({ "dimension": "DA-1", "view": "V-d", "what": "openings",
                           "walls": ["W-1"], "through": { "x": "0", "y": "0" } });
    let refused = stack.refused("dimension.auto", drafting).await;
    assert!(
        refused.contains("dimensions are made in plans for now"),
        "{refused}"
    );
    let unknown = json!({ "dimension": "DA-1", "view": "V-g", "what": "openings",
                          "walls": ["W-1"], "through": { "x": "0", "y": "0" }, "colour": "red" });
    let refused = stack.refused("dimension.auto", unknown).await;
    assert!(refused.starts_with("That edit isn't valid:"), "{refused}");
    assert!(!stack.exists("DA-1").await);
    // In a style that is there, the string is made in it.
    stack
        .edit(
            "dimension.auto",
            json!({ "dimension": "DA-1", "view": "V-g", "what": "openings", "walls": ["W-1"],
                    "through": { "x": "0", "y": "0" }, "style": "dimension-style.ticks" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.shown("DA-1").await.style, "dimension-style.ticks");
}

#[tokio::test]
async fn a_centre_line_moves_its_wall_to_make_segments_equal_and_an_end_does_not() {
    let stack = Stack::new().await;
    stack.grid("G-1", (0, -1000), (0, 7000)).await;
    stack.grid("G-2", (8000, -1000), (8000, 7000)).await;
    stack.wall("W-Y", (3000, 0), (3000, 4000)).await;
    stack.wall("W-1", (1000, 5000), (5000, 5000)).await;
    let made = |id: &str, references: &Value| {
        json!({ "dimension": id, "view": "V-g", "layout": { "kind": "horizontal", "y": "6000" },
                "references": references })
    };
    let middle = json!([{ "element": "G-1", "feature": "grid.line" },
                        { "element": "W-Y", "feature": "wall.centre" },
                        { "element": "G-2", "feature": "grid.line" }]);
    stack
        .edit("dimension.create", made("DM-1", &middle))
        .await
        .unwrap();
    assert_eq!(values(&stack.shown("DM-1").await), [mm(3000), mm(5000)]);
    stack
        .edit(
            "dimension.equalize",
            json!({ "dimension": "DM-1", "groups": [[0, 1]] }),
        )
        .await
        .unwrap();
    assert_eq!(values(&stack.shown("DM-1").await), [mm(4000), mm(4000)]);
    let end = json!([{ "element": "G-1", "feature": "grid.line" },
                     { "element": "W-1", "feature": "wall.end.end" },
                     { "element": "G-2", "feature": "grid.line" }]);
    stack
        .edit("dimension.create", made("DM-2", &end))
        .await
        .unwrap();
    let refused = stack
        .refused(
            "dimension.equalize",
            json!({ "dimension": "DM-2", "groups": [[0, 1]] }),
        )
        .await;
    assert!(
        refused.contains(
            "the end of a wall does not move to make segments equal: change the wall's length \
             instead"
        ),
        "{refused}"
    );
}
