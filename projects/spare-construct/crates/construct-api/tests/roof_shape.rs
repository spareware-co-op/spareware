//! A flat roof's top face shape-edited through the edit log, on the test store (piece A121): an
//! outlet 30 mm below the roof's plain top, the falls to it built; a ridge by a split line, an edge
//! raised by a height set on a split line and a point put on an edge; a wall picked as a support; a
//! point removed with its lines; a reset back to the plain roof's bytes; an overhang, a footprint
//! and a form changed on an edited roof, the edits kept or refused in words; a pitched roof
//! refused in words; two people editing one roof, the second turned back while the first holds
//! it; and undo and redo of every shape command.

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
use construct_api::cloud::{Access, ProjectCommands, roofs};
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Team};
use construct_params::Units;
use construct_regen::parameters::{self as records, Context};
use construct_regen::regenerator::Regenerator;
use construct_regen::roofs::read_only_view;
use construct_regen::stand_in::Boxes;
use construct_roofs::{roof_of, slab_shape};
use construct_slabs::Point;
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
const CONCRETE: &str = "roof-concrete-200-insulated";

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
    /// roof and floor types.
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
        stack.edit("roof.defaults", json!({})).await.unwrap();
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

    async fn roof_type(&self, id: &str) -> ElementType {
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

    /// What a page's palette reads of a roof: each read-only parameter's ID and shown value.
    async fn rows(&self, id: &str, ty: &str) -> BTreeMap<String, String> {
        let record = self.record(id).await;
        let ty = self.roof_type(ty).await;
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

/// A flat roof of 100 mm insulation on a 200 mm concrete slab, its base on First.
fn create(id: &str, footprint: &Value) -> Value {
    json!({ "element": id, "type": CONCRETE, "level": "L-1", "footprint": footprint,
            "form": "flat" })
}

/// An outlet: a point in the middle of a 4 m by 3 m roof, 30 mm below its plain top.
fn outlet(id: &str) -> Value {
    json!({ "element": id, "point": "w", "at": ["2 m", "1500"], "height": "-30 mm" })
}

/// A roof lowered 30 mm at an outlet in its middle: its top is 300 mm over its base (100 mm of
/// insulation on 200 mm of concrete), 270 mm at the outlet, four falls of 30 mm over 2 m and 1.5 m,
/// and every layer follows, so it is built down to 30 mm and a little under its base at the outlet
/// (the layers' thickness measured square to the falls is a little more than plumb: 300.02 mm), boxed
/// to 31 mm, and up to 300 mm at the corners. The rows give its top face's highest and lowest
/// points; its slope area is not claimed.
#[tokio::test]
async fn an_outlet_gives_a_flat_roof_its_falls() {
    let stack = Stack::new().await;
    stack
        .edit("roof.create", create("R-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    let (plain, plain_props) = {
        let record = stack.record("R-1").await;
        (record.recipe, record.props)
    };
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([0, 0, 0], [4000, 3000, 300]))
    );
    let before = stack.rows("R-1", CONCRETE).await;
    assert!(before.contains_key("roof.slope-area"));
    stack
        .undone_and_redone("roof.shape.point", outlet("R-1"))
        .await;
    let record = stack.record("R-1").await;
    assert_eq!(record.recipe.op, "roof");
    assert_eq!(record.recipe.op_version, 2);
    assert_eq!(
        record.props, plain_props,
        "the tie and the type are as they were"
    );
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([0, 0, -31], [4000, 3000, 300]))
    );
    let roof = roof_of(&record.recipe).unwrap();
    assert_eq!(slab_shape(&roof).unwrap().top().unwrap().faces().len(), 4);
    let rows = stack.rows("R-1", CONCRETE).await;
    let shown = |id: &str| rows.get(id).cloned().unwrap_or_default();
    assert_eq!(shown("roof.highest"), "300 mm");
    assert_eq!(shown("roof.lowest"), "270 mm");
    assert_eq!(shown("roof.area"), "12.00 m²");
    assert!(
        !rows.contains_key("roof.slope-area"),
        "no slope area is claimed"
    );

    // Reset: the plain roof's recipe, byte for byte, and its plain bounds and rows.
    stack
        .undone_and_redone("roof.shape.reset", json!({ "element": "R-1" }))
        .await;
    assert_eq!(stack.record("R-1").await.recipe, plain);
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([0, 0, 0], [4000, 3000, 300]))
    );
    assert_eq!(stack.rows("R-1", CONCRETE).await, before);
}

/// A ridge falling to both eaves, an edge raised, and a point put on an edge: a split line across
/// the middle of a 4 m by 3 m roof, its ends on the long sides (so each end is a point on an edge,
/// which splits it); a height set on a split line sets both its ends, so an edge is raised or
/// lowered, 80 mm; the new point on an edge is 20 mm down.
#[tokio::test]
async fn a_ridge_an_edge_raised_and_a_split_edge() {
    let stack = Stack::new().await;
    stack
        .edit("roof.create", create("R-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    let ridge = json!({ "element": "R-1", "from": ["0", "1500"], "to": ["4 m", "1500"] });
    stack.undone_and_redone("roof.shape.split", ridge).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([0, 0, 0], [4000, 3000, 300]))
    );
    let up = json!({ "element": "R-1", "split": "s0", "height": "80 mm" });
    stack.undone_and_redone("roof.shape.height", up).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([0, 0, -1], [4000, 3000, 380]))
    );
    let edge = json!({ "element": "R-1", "at": ["1 m", "0"], "height": "-20 mm" });
    stack.undone_and_redone("roof.shape.point", edge).await;
    let record = stack.record("R-1").await;
    let shape = slab_shape(&roof_of(&record.recipe).unwrap()).unwrap();
    assert_eq!(shape.edits().unwrap().points().len(), 3);
    // The roof's own rows say where its top face is highest and lowest.
    let rows = stack.rows("R-1", CONCRETE).await;
    assert_eq!(rows["roof.highest"], "380 mm");
    assert_eq!(rows["roof.lowest"], "280 mm");
    // The whole edge r0 lowered to 40 mm down: the point on it is set to it and each end gets one,
    // so the lowest point is now 260 mm over the base.
    let lower = json!({ "element": "R-1", "edge": "r0", "height": "-40 mm" });
    stack.undone_and_redone("roof.shape.edge", lower).await;
    let rows = stack.rows("R-1", CONCRETE).await;
    assert_eq!(rows["roof.lowest"], "260 mm");
    assert_eq!(rows["roof.highest"], "380 mm");
    let remove = json!({ "element": "R-1", "point": "p0" });
    stack.undone_and_redone("roof.shape.remove", remove).await;
    let shape = slab_shape(&roof_of(&stack.record("R-1").await.recipe).unwrap()).unwrap();
    let edits = shape.edits().unwrap();
    assert_eq!((edits.points().len(), edits.splits().len()), (4, 0));
}

/// A wall across the roof, from (2 m, -1 m) to (2 m, 4 m), picked as a support: a split line from
/// (2 m, 0) to (2 m, 3 m), its ends new points at the top's height there.
#[tokio::test]
async fn a_wall_is_picked_as_a_support() {
    let stack = Stack::new().await;
    stack
        .edit("roof.create", create("R-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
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
    let draw = json!({ "element": "W-1", "type": wall.id, "start": ["2 m", "-1 m"],
                       "end": ["2 m", "4 m"], "level": "L-g", "top": "L-1" });
    stack.edit("wall.draw", draw).await.unwrap();
    let support = json!({ "element": "R-1", "wall": "W-1" });
    stack.undone_and_redone("roof.shape.support", support).await;
    let shape = slab_shape(&roof_of(&stack.record("R-1").await.recipe).unwrap()).unwrap();
    let edits = shape.edits().unwrap();
    let held = edits.splits().last().unwrap();
    let at = |id: &Id| edits.point(id).unwrap().at;
    assert_eq!(
        (at(&held.from), at(&held.to)),
        (Point::mm(2000, 0), Point::mm(2000, 3000))
    );
}

/// An overhang takes the eaves outline out, where points may stand: a point 100 mm outside the
/// footprint is on the roof with a 200 mm overhang and off it without. A change of overhang or
/// footprint keeps the edits and checks them again; a form that rises from an edge is refused in
/// words, as is every shape command on a pitched roof, and a footprint left without the outlet.
#[tokio::test]
async fn the_roofs_own_commands_keep_or_refuse_its_edits() {
    let stack = Stack::new().await;
    stack
        .edit("roof.create", create("R-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    let out =
        json!({ "element": "R-1", "point": "o", "at": ["-100 mm", "1500"], "height": "-10 mm" });
    assert_eq!(
        stack
            .edit("roof.shape.point", out.clone())
            .await
            .unwrap_err(),
        "R-1's shape: point o is not on the roof: it is outside it or in a hole"
    );
    stack
        .edit(
            "roof.overhang",
            json!({ "element": "R-1", "overhang": "200 mm" }),
        )
        .await
        .unwrap();
    stack.edit("roof.shape.point", out).await.unwrap();
    stack.edit("roof.shape.point", outlet("R-1")).await.unwrap();
    // The overhang changed again keeps both points; made so small that the first is off, refused.
    stack
        .edit(
            "roof.overhang",
            json!({ "element": "R-1", "overhang": "150 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.record("R-1").await.recipe.op_version, 2);
    let refused = stack
        .edit(
            "roof.overhang",
            json!({ "element": "R-1", "overhang": "50 mm" }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "point o is not on the roof: it is outside it or in a hole"
    );
    // A pitch is one plane, the edits are many: refused, either way round.
    let words = "a roof either rises from an edge at a pitch or has its shape edited, not both: take the pitch off, or reset the shape";
    let to_mono = json!({ "element": "R-1", "form": "mono", "pitch": "1:4" });
    assert_eq!(stack.edit("roof.form", to_mono).await.unwrap_err(), words);
    stack
        .edit(
            "roof.create",
            json!({ "element": "R-3", "type": CONCRETE, "level": "L-1",
                    "footprint": rectangle(4000, 3000), "form": "mono", "pitch": "1:4" }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack
            .edit("roof.shape.point", outlet("R-3"))
            .await
            .unwrap_err(),
        format!("R-3's shape: {words}")
    );
    // The footprint changed to one the outlet is off: refused in the roof's words.
    let small = json!({ "element": "R-1", "footprint": rectangle(1000, 1000) });
    assert_eq!(
        stack.edit("roof.footprint", small).await.unwrap_err(),
        "point o is not on the roof: it is outside it or in a hole"
    );
    // A footprint that keeps them is taken, the edits kept.
    let big = json!({ "element": "R-1", "footprint": rectangle(6000, 4000) });
    stack.edit("roof.footprint", big).await.unwrap();
    assert_eq!(stack.record("R-1").await.recipe.op_version, 2);
}

/// Every refusal is in words and changes nothing: a height of 10 m or more, a point that is
/// not there, a floor's command on a roof and a roof's on a floor, a roof that is not there.
#[tokio::test]
async fn what_is_refused() {
    let stack = Stack::new().await;
    stack
        .edit("roof.create", create("R-1", &rectangle(4000, 3000)))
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
    stack.edit("roof.shape.point", outlet("R-1")).await.unwrap();
    let before = stack.pieces().await;
    let refuse = |cmd: &'static str, args: Value, words: &'static str| {
        let stack = &stack;
        async move {
            let refused = stack.edit(cmd, args).await.expect_err(cmd);
            assert_eq!(refused, words, "{cmd}");
        }
    };
    refuse(
        "roof.shape.height",
        json!({ "element": "R-1", "point": "w", "height": "10001 mm" }),
        "R-1's shape: point w is more than 10 m from the roof's top face",
    )
    .await;
    refuse(
        "roof.shape.height",
        json!({ "element": "R-1", "point": "nobody", "height": "1 mm" }),
        "R-1's shape: there is no point nobody",
    )
    .await;
    refuse(
        "roof.shape.point",
        json!({ "element": "F-1", "at": ["1 m", "1 m"], "height": "0" }),
        "F-1 is not a roof.",
    )
    .await;
    refuse(
        "floor.shape.point",
        json!({ "element": "R-1", "at": ["1 m", "1 m"], "height": "0" }),
        "R-1 is not a floor.",
    )
    .await;
    refuse(
        "roof.shape.reset",
        json!({ "element": "nothing" }),
        "That element no longer exists.",
    )
    .await;
    assert_eq!(stack.pieces().await, before, "no refusal changed anything");
}

/// Two people editing one roof: the second is turned back while the first holds it, and his edit
/// lands once her claim has run out, on top of hers.
#[tokio::test]
async fn two_people_edit_one_roof() {
    let stack = Stack::new().await;
    stack
        .edit("roof.create", create("R-1", &rectangle(4000, 3000)))
        .await
        .unwrap();
    stack.edit("roof.shape.point", outlet("R-1")).await.unwrap();
    let before = stack.pieces().await;
    let bens = json!({ "element": "R-1", "point": "b", "at": ["1 m", "1 m"], "height": "-10 mm" });
    let refused = stack
        .edit_as("ben", "roof.shape.point", bens.clone())
        .await
        .unwrap_err();
    assert_eq!(refused, "anna is working on this.");
    assert_eq!(stack.pieces().await, before);
    stack.later();
    stack
        .edit_as("ben", "roof.shape.point", bens)
        .await
        .unwrap();
    let shape = slab_shape(&roof_of(&stack.record("R-1").await.recipe).unwrap()).unwrap();
    let ids: Vec<&str> = shape
        .edits()
        .unwrap()
        .points()
        .iter()
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(ids, ["w", "b"]);
    stack.edit_as("ben", "edit.undo", json!({})).await.unwrap();
    let shape = slab_shape(&roof_of(&stack.record("R-1").await.recipe).unwrap()).unwrap();
    assert_eq!(shape.edits().unwrap().points().len(), 1);
}

/// What the roof tool takes as its own: its shape commands and its plain ones, and nothing of
/// another kind's.
#[test]
fn the_roof_tool_knows_its_commands() {
    for cmd in [
        "roof.shape.point",
        "roof.shape.height",
        "roof.shape.edge",
        "roof.shape.split",
        "roof.shape.support",
        "roof.shape.remove",
        "roof.shape.reset",
        "roof.create",
        "roof.type.layers",
    ] {
        assert!(roofs::is_command(cmd), "{cmd}");
    }
    for cmd in ["floor.shape.point", "floor.create", "roof.shape.bogus", ""] {
        assert!(!roofs::is_command(cmd), "{cmd}");
    }
}
