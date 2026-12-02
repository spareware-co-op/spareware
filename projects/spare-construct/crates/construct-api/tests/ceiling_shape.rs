//! A ceiling's top face shape-edited through the edit log, on the test store (piece A121): a dome
//! raised 100 mm in the middle of a plaster ceiling, built 100 mm higher under it with its tie
//! unmoved; a ridge by a split line and its height; a wall picked as a support; a point removed
//! with its lines; a reset back to the plain ceiling's bytes, its grid and all; the grid and the
//! outline changed on an edited ceiling, the edits kept or refused in words; the floor's commands
//! refused on a ceiling and the ceiling's on a floor; two people editing one ceiling, the second
//! turned back while the first holds it; and undo and redo of every shape command.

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
use construct_api::cloud::{Access, ProjectCommands, ceilings};
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Team};
use construct_params::Units;
use construct_regen::parameters::{self as records, Context};
use construct_regen::regenerator::Regenerator;
use construct_regen::slabs::read_only_view;
use construct_regen::stand_in::Boxes;
use construct_slabs::{Point, ceiling_shape_of, grid_of, is_ceiling};
use construct_types::ElementType;
use construct_walls::default_walls;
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
const CLAIM_MS: u64 = 30_000;
const PLASTER: &str = "ceiling-plaster-13";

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
    regen: Regenerator<Memory, MemoryFiles>,
    clock: Arc<Fixed>,
    next: AtomicU64,
}

impl Stack {
    /// A store with a project, a team and a model, Ground at 0 and First at 3 m, and the default
    /// ceiling and floor types.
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
        let stack = Self {
            store,
            orderers,
            regen,
            clock,
            next: AtomicU64::new(0),
        };
        let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
        stack.edit("model.add", args).await.unwrap();
        for (id, name, elevation) in [("L-g", "Ground", "0"), ("L-1", "First", "3 m")] {
            let args = json!({ "level": id, "name": name, "elevation": elevation });
            stack.edit("level.create", args).await.unwrap();
        }
        stack.edit("ceiling.defaults", json!({})).await.unwrap();
        stack.edit("floor.defaults", json!({})).await.unwrap();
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

    /// Lets every claim run out.
    fn later(&self) {
        self.clock.0.fetch_add(CLAIM_MS + 1, Ordering::SeqCst);
    }

    async fn record(&self, id: &str) -> Element {
        let mut snapshot = self.store.snapshot().await.unwrap();
        records::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
            .await
            .unwrap()
            .map(|(_, record)| record)
            .unwrap()
    }

    async fn context(&self) -> Context {
        let mut snapshot = self.store.snapshot().await.unwrap();
        records::read_context(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap()
            .unwrap()
    }

    async fn ceiling_type(&self, id: &str) -> ElementType {
        let context = self.context().await;
        let record = self.record(id).await;
        ElementType::from_record(&record, &context.params, &context.categories).unwrap()
    }

    /// An element's built bounds in its own frame, whole millimetres, or its failure in words.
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

    /// What a page's palette reads of a ceiling: each read-only parameter's ID and shown value.
    async fn rows(&self, id: &str, ty: &str) -> BTreeMap<String, String> {
        let record = self.record(id).await;
        let ty = self.ceiling_type(ty).await;
        read_only_view(&record, Some(&ty), &Units::default())
            .into_iter()
            .map(|row| (row.id, row.shown.unwrap_or_default()))
            .collect()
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

    async fn state(&self, person: &str) -> State {
        let mut snapshot = self.store.snapshot().await.unwrap();
        undo::state(&mut snapshot, &i("p"), &i(DOCUMENT), &i(person))
            .await
            .unwrap()
    }

    /// Runs a command, undoes it and redoes it: the undo puts every piece back as it was before
    /// the command, and the redo as it was after.
    async fn undone_and_redone(&self, cmd: &str, args: Value) {
        let before = self.pieces().await;
        self.edit(cmd, args)
            .await
            .unwrap_or_else(|why| panic!("{cmd}: {why}"));
        let after = self.pieces().await;
        assert_ne!(before, after, "{cmd} changed something");
        assert_eq!(
            self.state("anna").await.undo.map(|step| step.cmd),
            Some(cmd.to_owned())
        );
        self.edit("edit.undo", json!({})).await.unwrap();
        assert_eq!(self.pieces().await, before, "{cmd} undone");
        self.edit("edit.redo", json!({})).await.unwrap();
        assert_eq!(self.pieces().await, after, "{cmd} redone");
    }
}

/// A rectangle from (0, 0) to `x` by `y` mm, as a command takes it, its edges `r0` to `r3`.
fn rectangle(x: i64, y: i64) -> Value {
    let at = |id: &str, x: i64, y: i64| json!({ "id": id, "at": [x.to_string(), y.to_string()] });
    json!({ "outer": [at("r0", 0, 0), at("r1", x, 0), at("r2", x, y), at("r3", 0, y)] })
}

/// A ceiling of plaster over First, its exposed face 2.7 m up, with a 600 mm by 1,200 mm grid.
fn create(id: &str, boundary: &Value) -> Value {
    json!({ "element": id, "type": PLASTER, "level": "L-1", "offset": "2700 mm",
            "boundary": boundary, "grid": { "width": "600 mm", "depth": "1200 mm" } })
}

/// A dome: a point in the middle of a 4 m by 3 m ceiling, 100 mm up.
fn dome(id: &str) -> Value {
    json!({ "element": id, "point": "w", "at": ["2 m", "1500"], "height": "100 mm" })
}

/// A ceiling raised 100 mm at the middle of a 4 m by 3 m outline: four falls of 100 mm over 2 m
/// and 1.5 m, so the plaster, 13 mm square to them, is 13.03 mm deep, and the box goes out to 14
/// mm under the corners and up to 100 mm at the dome. Its tie is unmoved: its elevation is its
/// plain upper face's. Each of its read-only rows says where its exposed face is.
#[tokio::test]
async fn a_dome_raises_the_ceiling_and_leaves_its_tie() {
    let stack = Stack::new().await;
    stack
        .edit("ceiling.create", create("C-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    let (plain, plain_props) = {
        let record = stack.record("C-1").await;
        (record.recipe, record.props)
    };
    assert_eq!(
        stack.bounds("C-1").await,
        Ok(([0, 0, -13], [4000, 3000, 0]))
    );
    stack
        .undone_and_redone("ceiling.shape.point", dome("C-1"))
        .await;
    let record = stack.record("C-1").await;
    assert_eq!(record.recipe.op, "ceiling");
    assert_eq!(record.recipe.op_version, 3);
    // Nothing but the recipe changed: the tie and the type are as they were.
    assert_eq!(record.props, plain_props);
    assert_eq!(
        stack.bounds("C-1").await,
        Ok(([0, 0, -14], [4000, 3000, 100]))
    );
    let shape = ceiling_shape_of(&record.recipe).unwrap();
    assert_eq!(shape.top().unwrap().faces().len(), 4);
    assert!(
        grid_of(&record.recipe).unwrap().is_some(),
        "the grid is kept"
    );
    // Its exposed face, from its tie: just under 0 at the corners and just under 100 mm at the
    // dome (the plaster is 13 mm measured square to its falls, a little more than 13 mm plumb).
    let rows = stack.rows("C-1", PLASTER).await;
    let shown = |id: &str| rows.get(id).cloned().unwrap_or_default();
    assert_eq!(shown("ceiling.lowest"), "0 mm");
    assert_eq!(shown("ceiling.highest"), "100 mm");
    // The area is the plan's, whatever the top does; the volume holds the falls.
    assert_eq!(shown("ceiling.area"), "12.00 m²");
    assert_eq!(shown("ceiling.volume"), "0.16 m³");

    // Reset: the plain ceiling's recipe, byte for byte, grid and all, and its plain bounds.
    stack
        .undone_and_redone("ceiling.shape.reset", json!({ "element": "C-1" }))
        .await;
    assert_eq!(stack.record("C-1").await.recipe, plain);
    assert_eq!(
        stack.bounds("C-1").await,
        Ok(([0, 0, -13], [4000, 3000, 0]))
    );
    let rows = stack.rows("C-1", PLASTER).await;
    assert!(
        !rows.contains_key("ceiling.highest"),
        "a plain ceiling reads none"
    );
}

/// A ridge: a split line across the middle of a 4 m by 3 m ceiling from edge to edge, its height
/// 150 mm. Its ends are new points on the edges at the top's height there (0), so nothing moves
/// until its height is set; set, the top folds up along the ridge, 150 mm over 1.5 m each side.
/// A point removed takes its lines with it. A point added on an edge divides the edge there (a
/// point on `r0` at x = 1 m), and edits survive a change of the grid.
#[tokio::test]
async fn a_ridge_a_split_edge_and_a_regrid() {
    let stack = Stack::new().await;
    stack
        .edit("ceiling.create", create("C-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    let ridge = json!({ "element": "C-1", "from": ["0", "1500"], "to": ["4 m", "1500"] });
    stack.undone_and_redone("ceiling.shape.split", ridge).await;
    assert_eq!(
        stack.bounds("C-1").await,
        Ok(([0, 0, -13], [4000, 3000, 0]))
    );
    let up = json!({ "element": "C-1", "split": "s0", "height": "150 mm" });
    stack.undone_and_redone("ceiling.shape.height", up).await;
    assert_eq!(
        stack.bounds("C-1").await,
        Ok(([0, 0, -14], [4000, 3000, 150]))
    );
    let edge = json!({ "element": "C-1", "at": ["1 m", "0"], "height": "30 mm" });
    stack.undone_and_redone("ceiling.shape.point", edge).await;
    let shape = ceiling_shape_of(&stack.record("C-1").await.recipe).unwrap();
    // The edge r0 is divided at the new point: five triangles' worth of vertices on the outline.
    assert_eq!(shape.edits().unwrap().points().len(), 3);
    assert!(shape.top().unwrap().height_at(Point::mm(1000, 0)).is_some());
    // The whole edge r0 raised to 60 mm: the point on it is set to it and each end gets a point.
    let raise = json!({ "element": "C-1", "edge": "r0", "height": "60 mm" });
    stack.undone_and_redone("ceiling.shape.edge", raise).await;
    let shape = ceiling_shape_of(&stack.record("C-1").await.recipe).unwrap();
    let points = shape.edits().unwrap().points();
    let along: Vec<_> = points.iter().filter(|p| p.at.y == 0).collect();
    assert_eq!(along.len(), 3, "the two ends and the point between");
    assert!(along.iter().all(|p| p.height.steps() == 60 * 6400));
    assert_eq!(points.len(), 5);
    let no_edge = json!({ "element": "C-1", "edge": "nope", "height": "1 mm" });
    assert_eq!(
        stack.edit("ceiling.shape.edge", no_edge).await.unwrap_err(),
        "C-1's shape: there is no edge nope"
    );
    let regrid = json!({ "element": "C-1", "grid": { "width": "300 mm", "depth": "300 mm" } });
    stack.undone_and_redone("ceiling.grid", regrid).await;
    assert_eq!(stack.record("C-1").await.recipe.op_version, 3);
    let remove = json!({ "element": "C-1", "point": "p0" });
    stack
        .undone_and_redone("ceiling.shape.remove", remove)
        .await;
    let shape = ceiling_shape_of(&stack.record("C-1").await.recipe).unwrap();
    let edits = shape.edits().unwrap();
    assert_eq!(edits.splits().len(), 0, "the ridge went with its end");
    assert_eq!(edits.points().len(), 4);
}

/// A split line's ends on a raised and on a lowered dome's falls are new points at the top's height
/// there, to the nearest grid step: halfway from a corner to the dome the top is 50 mm up (or down),
/// and an end that lands where it already is takes the point's own ID.
#[tokio::test]
async fn a_split_lines_ends_take_the_tops_height() {
    for (sign, id) in [(1_i64, "C-1"), (-1, "C-2")] {
        let stack = Stack::new().await;
        stack
            .edit("ceiling.create", create(id, &rectangle(4000, 3000)))
            .await
            .unwrap();
        let up = json!({ "element": id, "point": "w", "at": ["2 m", "1500"],
                         "height": format!("{} mm", 100 * sign) });
        stack.edit("ceiling.shape.point", up).await.unwrap();
        let split = json!({ "element": id, "from": ["1 m", "750"], "to": ["3 m", "2250"] });
        stack.edit("ceiling.shape.split", split).await.unwrap();
        let shape = ceiling_shape_of(&stack.record(id).await.recipe).unwrap();
        let points = shape.edits().unwrap().points();
        let height_at = |x: i32, y: i32| {
            points
                .iter()
                .find(|p| p.at == Point::mm(x, y))
                .map(|p| p.height.steps())
        };
        assert_eq!(height_at(1000, 750), Some(50 * sign * 6400), "{id}");
        assert_eq!(height_at(3000, 2250), Some(50 * sign * 6400), "{id}");
        assert_eq!(height_at(2000, 1500), Some(100 * sign * 6400), "{id}");
        let ids: Vec<_> = points.iter().map(|p| p.id.to_string()).collect();
        assert_eq!(
            ids,
            ["w", "p0", "p1"],
            "each new point took the first free ID"
        );
    }
}

/// A split line given an ID that is taken replaces the line that had it, and no other.
#[tokio::test]
async fn a_split_line_with_a_taken_id_replaces_that_line_only() {
    let stack = Stack::new().await;
    stack
        .edit("ceiling.create", create("C-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    let line = |id: &str, y: &str| json!({ "element": "C-1", "split": id, "from": ["0", y], "to": ["4 m", y] });
    stack
        .edit("ceiling.shape.split", line("s0", "1 m"))
        .await
        .unwrap();
    stack
        .edit("ceiling.shape.split", line("s1", "2 m"))
        .await
        .unwrap();
    stack
        .edit("ceiling.shape.split", line("s0", "1500"))
        .await
        .unwrap();
    let shape = ceiling_shape_of(&stack.record("C-1").await.recipe).unwrap();
    let edits = shape.edits().unwrap();
    let ids: Vec<_> = edits.splits().iter().map(|s| s.id.to_string()).collect();
    assert_eq!(ids, ["s1", "s0"], "s1 kept, s0 replaced and now last");
    let at = |id: &Id| edits.points().iter().find(|p| p.id == *id).unwrap().at;
    let s0 = edits.splits().iter().find(|s| s.id == i("s0")).unwrap();
    assert_eq!(at(&s0.from), Point::mm(0, 1500));
    assert_eq!(at(&s0.to), Point::mm(4000, 1500));
}

/// A point or a split line is removed by its ID: a point with the lines that end at it and no
/// others, a line alone with its ends left; an ID nobody has, or neither or both asked for, is
/// refused in words and changes nothing.
#[tokio::test]
async fn a_point_or_a_split_line_is_removed_by_its_id() {
    let stack = Stack::new().await;
    stack
        .edit("ceiling.create", create("C-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    for (id, y) in [("s0", "1 m"), ("s1", "2 m")] {
        let line = json!({ "element": "C-1", "split": id, "from": ["0", y], "to": ["4 m", y] });
        stack.edit("ceiling.shape.split", line).await.unwrap();
    }
    let state = async || {
        let shape = ceiling_shape_of(&stack.record("C-1").await.recipe).unwrap();
        let edits = shape.edits().unwrap();
        let ids = |ids: Vec<&Id>| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        (
            ids(edits.points().iter().map(|p| &p.id).collect()),
            ids(edits.splits().iter().map(|s| &s.id).collect()),
        )
    };
    let (points, splits) = state().await;
    assert_eq!(points, ["p0", "p1", "p2", "p3"]);
    assert_eq!(splits, ["s0", "s1"]);
    let before = stack.pieces().await;
    for (args, why) in [
        (
            json!({ "element": "C-1", "point": "nope" }),
            "there is no point nope",
        ),
        (
            json!({ "element": "C-1", "split": "nope" }),
            "there is no split line nope",
        ),
        (
            json!({ "element": "C-1" }),
            "This command needs a point or a split line.",
        ),
        (
            json!({ "element": "C-1", "point": "p0", "split": "s0" }),
            "This command needs a point or a split line.",
        ),
    ] {
        let refused = stack.edit("ceiling.shape.remove", args).await.unwrap_err();
        assert!(refused.ends_with(why), "{refused}");
    }
    assert_eq!(stack.pieces().await, before, "refusals change nothing");
    let line = json!({ "element": "C-1", "split": "s0" });
    stack.edit("ceiling.shape.remove", line).await.unwrap();
    let (points, splits) = state().await;
    assert_eq!(points, ["p0", "p1", "p2", "p3"], "a line's ends stay");
    assert_eq!(splits, ["s1"]);
    let apart = json!({ "element": "C-1", "point": "p0" });
    stack.edit("ceiling.shape.remove", apart).await.unwrap();
    let (points, splits) = state().await;
    assert_eq!(points, ["p1", "p2", "p3"]);
    assert_eq!(splits, ["s1"], "a line not ending there stays");
    let end = json!({ "element": "C-1", "point": "p2" });
    stack.edit("ceiling.shape.remove", end).await.unwrap();
    let (points, splits) = state().await;
    assert_eq!(points, ["p1", "p3"]);
    assert!(splits.is_empty(), "a line ending there goes with it");
}

/// Adds the default wall type to the model, and returns its ID as a command takes it.
async fn add_wall_type(stack: &Stack) -> Value {
    let walls = default_walls().unwrap();
    let wall = &walls[0];
    let layers: Vec<Value> = wall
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
    stack
        .edit(
            "wall.type.create",
            json!({ "type": wall.id, "name": wall.name, "assembly": assembly }),
        )
        .await
        .unwrap();
    json!(wall.id)
}

/// A wall across the ceiling at a slant, from (1 m, -1 m) to (3 m, 4 m): its line meets the
/// outline's left and right sides' lines out beyond the ceiling, which count for nothing; the
/// split line runs between where it crosses the bottom and the top edges, (1.4 m, 0) and
/// (2.6 m, 3 m).
#[tokio::test]
async fn a_slanted_wall_is_a_support_between_the_edges_it_crosses() {
    let stack = Stack::new().await;
    stack
        .edit("ceiling.create", create("C-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    let wall_type = add_wall_type(&stack).await;
    let draw = json!({ "element": "W-1", "type": wall_type, "start": ["1 m", "-1 m"],
                       "end": ["3 m", "4 m"], "level": "L-g", "top": "L-1" });
    stack.edit("wall.draw", draw).await.unwrap();
    let support = json!({ "element": "C-1", "wall": "W-1" });
    stack.edit("ceiling.shape.support", support).await.unwrap();
    let shape = ceiling_shape_of(&stack.record("C-1").await.recipe).unwrap();
    let edits = shape.edits().unwrap();
    let held = edits.splits().last().unwrap();
    let at = |id: &Id| edits.point(id).unwrap().at;
    assert_eq!(
        (at(&held.from), at(&held.to)),
        (Point::mm(1400, 0), Point::mm(2600, 3000))
    );
    assert_eq!(edits.splits().len(), 1);
}

/// A wall that starts inside the ceiling and leaves it by the top edge, from (2 m, 1 m) to (2 m,
/// 4 m): the split line is the part inside, from where the wall starts to the top edge; and a wall
/// wholly outside it is refused in words.
#[tokio::test]
async fn a_wall_that_ends_inside_is_a_support_as_far_as_the_edge() {
    let stack = Stack::new().await;
    stack
        .edit("ceiling.create", create("C-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    let wall_type = add_wall_type(&stack).await;
    for (id, start, end) in [
        ("W-1", ["2 m", "1 m"], ["2 m", "4 m"]),
        ("W-2", ["6 m", "-1 m"], ["6 m", "4 m"]),
    ] {
        let draw = json!({ "element": id, "type": wall_type, "start": start, "end": end,
                           "level": "L-g", "top": "L-1" });
        stack.edit("wall.draw", draw).await.unwrap();
    }
    let outside = json!({ "element": "C-1", "wall": "W-2" });
    assert_eq!(
        stack
            .edit("ceiling.shape.support", outside)
            .await
            .unwrap_err(),
        "C-1's shape: point p0 is not on the ceiling: it is outside it or in a hole"
    );
    let support = json!({ "element": "C-1", "wall": "W-1" });
    stack.edit("ceiling.shape.support", support).await.unwrap();
    let shape = ceiling_shape_of(&stack.record("C-1").await.recipe).unwrap();
    let edits = shape.edits().unwrap();
    let held = edits.splits().last().unwrap();
    let at = |id: &Id| edits.point(id).unwrap().at;
    assert_eq!(
        (at(&held.from), at(&held.to)),
        (Point::mm(2000, 1000), Point::mm(2000, 3000))
    );
    assert_eq!(edits.splits().len(), 1);
}

/// A wall across the ceiling, from (2 m, -1 m) to (2 m, 4 m), picked as a support: a split line
/// along its location line over the ceiling, from (2 m, 0) to (2 m, 3 m), its ends new points at
/// the top's height there. A beam is not in the model: a ceiling is no wall.
#[tokio::test]
async fn a_wall_is_picked_as_a_support() {
    let stack = Stack::new().await;
    stack
        .edit("ceiling.create", create("C-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    let wall_type = add_wall_type(&stack).await;
    let draw = json!({ "element": "W-1", "type": wall_type, "start": ["2 m", "-1 m"],
                       "end": ["2 m", "4 m"], "level": "L-g", "top": "L-1" });
    stack.edit("wall.draw", draw).await.unwrap();
    let support = json!({ "element": "C-1", "wall": "W-1" });
    stack
        .undone_and_redone("ceiling.shape.support", support)
        .await;
    let shape = ceiling_shape_of(&stack.record("C-1").await.recipe).unwrap();
    let edits = shape.edits().unwrap();
    let held = edits.splits().last().unwrap();
    let at = |id: &Id| edits.point(id).unwrap().at;
    assert_eq!(
        (at(&held.from), at(&held.to)),
        (Point::mm(2000, 0), Point::mm(2000, 3000))
    );
    let not_a_wall = json!({ "element": "C-1", "wall": "C-1" });
    assert_eq!(
        stack
            .edit("ceiling.shape.support", not_a_wall)
            .await
            .unwrap_err(),
        "C-1's shape: C-1 is not a layered wall: only a wall is picked as a support (beams are not in the model yet)"
    );
}

/// Every refusal is in words and changes nothing: a point off the ceiling (in the ceiling's own
/// words, not a floor's), a height of 10 m or more, an outline that would leave a point outside
/// it, a floor's command on a ceiling and a ceiling's on a floor, an element that is not there,
/// and a ceiling that is not there.
#[tokio::test]
async fn what_is_refused() {
    let stack = Stack::new().await;
    stack
        .edit("ceiling.create", create("C-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    stack
        .edit(
            "floor.create",
            json!({ "element": "F-1", "type": "floor-concrete-200", "level": "L-1",
                    "boundary": rectangle(4000, 3000) }),
        )
        .await
        .unwrap();
    stack
        .edit("ceiling.shape.point", dome("C-1"))
        .await
        .unwrap();
    let before = stack.pieces().await;
    let refuse = |cmd: &'static str, args: Value, words: &'static str| {
        let stack = &stack;
        async move {
            let refused = stack.edit(cmd, args).await.expect_err(cmd);
            assert_eq!(refused, words, "{cmd}");
        }
    };
    refuse(
        "ceiling.shape.point",
        json!({ "element": "C-1", "at": ["5 m", "1 m"], "height": "0" }),
        "C-1's shape: point p0 is not on the ceiling: it is outside it or in a hole",
    )
    .await;
    refuse(
        "ceiling.shape.height",
        json!({ "element": "C-1", "point": "w", "height": "10001 mm" }),
        "C-1's shape: point w is more than 10 m from the ceiling's top face",
    )
    .await;
    refuse(
        "ceiling.shape.height",
        json!({ "element": "C-1", "point": "nobody", "height": "1 mm" }),
        "C-1's shape: there is no point nobody",
    )
    .await;
    refuse(
        "ceiling.shape.remove",
        json!({ "element": "C-1" }),
        "C-1's shape: This command needs a point or a split line.",
    )
    .await;
    refuse(
        "ceiling.shape.point",
        json!({ "element": "F-1", "at": ["1 m", "1 m"], "height": "0" }),
        "F-1 is not a ceiling.",
    )
    .await;
    refuse(
        "floor.shape.point",
        json!({ "element": "C-1", "at": ["1 m", "1 m"], "height": "0" }),
        "C-1 is not a floor.",
    )
    .await;
    refuse(
        "ceiling.shape.reset",
        json!({ "element": "nothing" }),
        "That element no longer exists.",
    )
    .await;
    refuse(
        "ceiling.shape.point",
        json!({ "at": ["1 m", "1 m"] }),
        "This command needs an element.",
    )
    .await;
    // The outline drawn so small that the dome's point is off it.
    let small = json!({ "element": "C-1", "boundary": rectangle(1000, 1000) });
    let refused = stack.edit("ceiling.boundary", small).await.unwrap_err();
    assert_eq!(
        refused,
        "point w is not on the ceiling: it is outside it or in a hole"
    );
    // A bigger one keeps the dome.
    let big = json!({ "element": "C-1", "boundary": rectangle(6000, 4000) });
    stack.edit("ceiling.boundary", big).await.unwrap();
    let record = stack.record("C-1").await;
    assert_eq!(record.recipe.op_version, 3);
    assert!(record.recipe.args.contains_key("top"));
    assert!(is_ceiling(&record));
    // Refusals before the outline change left every piece as it was.
    assert_ne!(
        stack.pieces().await,
        before,
        "the bigger outline was written"
    );
}

/// Two people editing one ceiling: Anna's edit claims it, so Ben's, made at once, is turned back
/// in words and changes nothing; once her claim has run out his lands, on top of hers, so both
/// points are in the ceiling.
#[tokio::test]
async fn two_people_edit_one_ceiling() {
    let stack = Stack::new().await;
    stack
        .edit("ceiling.create", create("C-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    stack
        .edit("ceiling.shape.point", dome("C-1"))
        .await
        .unwrap();
    let before = stack.pieces().await;
    let bens = json!({ "element": "C-1", "point": "b", "at": ["1 m", "1 m"], "height": "-20 mm" });
    let refused = stack
        .edit_as("ben", "ceiling.shape.point", bens.clone())
        .await
        .unwrap_err();
    assert_eq!(refused, "anna is working on this.");
    assert_eq!(stack.pieces().await, before);
    stack.later();
    stack
        .edit_as("ben", "ceiling.shape.point", bens)
        .await
        .unwrap();
    let shape = ceiling_shape_of(&stack.record("C-1").await.recipe).unwrap();
    let ids: Vec<&str> = shape
        .edits()
        .unwrap()
        .points()
        .iter()
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(ids, ["w", "b"]);
    // Ben's undo is his: it takes his point away and leaves Anna's.
    stack.edit_as("ben", "edit.undo", json!({})).await.unwrap();
    let shape = ceiling_shape_of(&stack.record("C-1").await.recipe).unwrap();
    assert_eq!(shape.edits().unwrap().points().len(), 1);
}

/// What the ceiling tool takes as its own: its shape commands and its plain ones, and nothing of
/// another kind's.
#[test]
fn the_ceiling_tool_knows_its_commands() {
    for cmd in [
        "ceiling.shape.point",
        "ceiling.shape.height",
        "ceiling.shape.edge",
        "ceiling.shape.split",
        "ceiling.shape.support",
        "ceiling.shape.remove",
        "ceiling.shape.reset",
        "ceiling.create",
        "ceiling.type.layers",
    ] {
        assert!(ceilings::is_command(cmd), "{cmd}");
    }
    for cmd in [
        "floor.shape.point",
        "floor.create",
        "ceiling.shape.bogus",
        "",
    ] {
        assert!(!ceilings::is_command(cmd), "{cmd}");
    }
}
