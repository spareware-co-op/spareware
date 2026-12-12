//! Ceilings through the edit log, on the test store (job A101): types and their defaults; a ceiling
//! sketched by its outline and tied over a level by its exposed face (its upper face a type's
//! thickness higher); a ceiling placed by clicking inside a room's walls, outlined by the very loop
//! a room is; the grid pattern and its exact count; a room's volume bounded by the ceiling over
//! it, rebuilt by regeneration alone; every refusal in words; the generic commands refused where a
//! ceiling's own exist; undo and redo of every ceiling command; and the log replayed to the same
//! bytes.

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
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Team};
use construct_params::Area;
use construct_regen::parameters as records;
use construct_regen::parameters::At;
use construct_regen::regenerator::Regenerator;
use construct_regen::rooms::found_at;
use construct_regen::stand_in::Boxes;
use construct_rooms::Outcome;
use construct_walls::default_walls;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Reader, Scope, Txn, read_row, to_row};
use kit_sync::{Clock, Orderers, Reply, read_log};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const DOCUMENT: &str = "doc";
/// How long a claim lasts here, as the server's setting would.
const CLAIM_MS: u64 = 30_000;
const PARTITION: &str = "wall-partition-stud-90";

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

/// Ground at 0 and First at 3 m.
async fn two_levels(stack: &Stack) {
    for (id, name, elevation) in [("L-g", "Ground", "0"), ("L-1", "First", "3 m")] {
        let args = json!({ "level": id, "name": name, "elevation": elevation });
        stack.edit("level.create", args).await.unwrap();
    }
}

/// The default partition wall type, as `wall.type.create` takes it.
fn partition_type() -> Value {
    let walls = default_walls().unwrap();
    let wall = walls.iter().find(|wall| wall.id == PARTITION).unwrap();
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
    json!({ "type": PARTITION, "name": wall.name, "assembly": assembly })
}

/// A wall of the partition type along its centre line, on Ground, its top on First.
async fn wall(stack: &Stack, id: &str, start: [&str; 2], end: [&str; 2]) {
    let args = json!({ "element": id, "type": PARTITION, "start": start, "end": end,
                       "level": "L-g", "top": "L-1" });
    stack.edit("wall.draw", args).await.unwrap();
}

/// Two levels, the partition type and four walls round a 4 m by 3 m box, their centre lines on
/// its edges: inside the faces it is 3885 mm by 2885 mm.
async fn a_box(stack: &Stack) {
    two_levels(stack).await;
    stack
        .edit("wall.type.create", partition_type())
        .await
        .unwrap();
    wall(stack, "W-s", ["0", "0"], ["4 m", "0"]).await;
    wall(stack, "W-e", ["4 m", "0"], ["4 m", "3 m"]).await;
    wall(stack, "W-n", ["4 m", "3 m"], ["0", "3 m"]).await;
    wall(stack, "W-w", ["0", "3 m"], ["0", "0"]).await;
}

/// `room.place`'s arguments: room `id` on Ground at (`x`, `y`) mm, up to First.
fn place(id: &str, x: i64, y: i64) -> Value {
    json!({ "element": id, "name": "Kitchen", "level": "L-g", "at": [x.to_string(), y.to_string()],
            "top": "L-1" })
}

/// What becomes of the room `id` as the document stands.
async fn outcome(stack: &Stack, id: &str) -> Outcome {
    let record = stack.record(id).await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let bounds = construct_api::cloud::Tools::bounds();
    found_at(
        &mut snapshot,
        &i("p"),
        &i(DOCUMENT),
        &record,
        At::Now,
        bounds,
    )
    .await
    .unwrap()
    .unwrap()
}

// ---- ceilings (job A101) ----

use construct_params::{Length, Volume};
use construct_slabs::{Grid, Ring, area, ceiling_boundary, grid_of, is_ceiling};

/// A rectangle's outline at (`x`, `y`) mm, `w` by `d` mm, as a command takes it.
fn rect(x: i64, y: i64, w: i64, d: i64) -> Value {
    let at = |x: i64, y: i64| json!({ "at": [format!("{x} mm"), format!("{y} mm")] });
    json!({ "outer": [at(x, y), at(x + w, y), at(x + w, y + d), at(x, y + d)] })
}

/// The 8 m by 4 m outline with 4 m by 4 m more over its left half (48 m2), as a command takes it.
fn l_shape() -> Value {
    let at = |x: i64, y: i64| json!({ "at": [format!("{x} mm"), format!("{y} mm")] });
    json!({ "outer": [at(0, 0), at(8000, 0), at(8000, 4000), at(4000, 4000), at(4000, 8000), at(0, 8000)] })
}

const PLASTER: &str = "ceiling-plaster-13";
const TIMBER: &str = "ceiling-plaster-13-timber-45";

/// `ceiling.create`'s arguments for a ceiling sketched by `boundary`, its exposed face
/// `offset` above Ground.
#[allow(
    clippy::needless_pass_by_value,
    reason = "callers hand over the shape they have just built"
)]
fn sketched(id: &str, ty: &str, offset: &str, boundary: Value) -> Value {
    json!({ "element": id, "type": ty, "level": "L-g", "offset": offset, "boundary": boundary })
}

/// `ceiling.create`'s arguments for a ceiling placed by clicking at (`x`, `y`) mm in a room's walls.
fn clicked(id: &str, offset: &str, x: i64, y: i64) -> Value {
    json!({ "element": id, "type": PLASTER, "level": "L-g", "offset": offset,
            "at": [format!("{x} mm"), format!("{y} mm")] })
}

/// A model with its levels and the default ceiling types; `walls` also draws the box of walls.
async fn with_defaults(walls: bool) -> Stack {
    let stack = Stack::new().await;
    if walls {
        a_box(&stack).await;
    } else {
        two_levels(&stack).await;
    }
    stack.edit("ceiling.defaults", json!({})).await.unwrap();
    stack
}

fn length_text(mm: i32) -> String {
    construct_params::Value::Length(Length::from_mm(mm)).stored()
}

/// The volume a room reads back, or why it has none.
async fn volume_of(stack: &Stack, id: &str) -> Volume {
    match outcome(stack, id).await {
        Outcome::Enclosed { measures, .. } => measures.volume,
        other => panic!("{id} is {}", other.word()),
    }
}

/// Ceiling types: the defaults come once, a type of one's own is made, its layers changed, and
/// every refusal is in words.
#[tokio::test]
async fn ceiling_types_are_made_by_defaults_and_by_hand() {
    let stack = Stack::new().await;
    stack.edit("ceiling.defaults", json!({})).await.unwrap();
    for id in [PLASTER, TIMBER, "ceiling-suspended-tile-15"] {
        let ty = stack.record(id).await.unwrap();
        assert_eq!(
            records::stored_category(&ty),
            Some(construct_categories::CEILINGS)
        );
    }
    let before = stack.rows("piece").await;
    stack.edit("ceiling.defaults", json!({})).await.unwrap();
    assert_eq!(
        stack.rows("piece").await,
        before,
        "nothing lacking, nothing written"
    );

    let own = json!({ "type": "ct-own", "name": "Board 16", "layers": [
        { "function": "finish", "thickness": "16 mm", "material": "plaster-gypsum" }] });
    stack
        .edit("ceiling.type.create", own.clone())
        .await
        .unwrap();
    assert_eq!(
        stack.edit("ceiling.type.create", own).await.unwrap_err(),
        "That element already exists."
    );
    let empty = json!({ "type": "ct-empty", "name": "None", "layers": [] });
    assert!(stack.edit("ceiling.type.create", empty).await.is_err());
    stack
        .edit(
            "ceiling.type.layers",
            json!({ "type": "ct-own", "layers": [
                { "function": "finish", "thickness": "20 mm", "material": "plaster-gypsum" }] }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "ceiling.type.rename",
            json!({ "type": "ct-own", "name": "Board 20" }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "ceiling.type.duplicate",
            json!({ "type": "ct-own", "new": "ct-copy", "name": "Board 20 copy" }),
        )
        .await
        .unwrap();
    stack
        .edit("ceiling.type.delete", json!({ "type": "ct-copy" }))
        .await
        .unwrap();
    // A floor type is no ceiling type, and the other way round.
    stack.edit("floor.defaults", json!({})).await.unwrap();
    assert!(
        stack
            .edit(
                "ceiling.type.layers",
                json!({ "type": "floor-concrete-200", "layers": [
                { "function": "finish", "thickness": "20 mm", "material": "plaster-gypsum" }] })
            )
            .await
            .is_err()
    );
    assert!(
        stack
            .edit(
                "floor.type.layers",
                json!({ "type": PLASTER, "layers": [
                { "function": "finish", "thickness": "20 mm", "material": "plaster-gypsum" }] })
            )
            .await
            .is_err()
    );
}

/// A sketched ceiling stands on its exposed face: tied 2700 mm over Ground, its 13 mm of plaster
/// runs from 2700 up to 2713 mm; a type of 58 mm from 2700 to 2758; a type's layers changed and
/// the tie moved rebuild it by regeneration alone.
#[tokio::test]
async fn a_sketched_ceiling_stands_on_its_exposed_face() {
    let stack = with_defaults(false).await;
    stack
        .edit(
            "ceiling.create",
            sketched("C-1", PLASTER, "2700 mm", rect(0, 0, 4000, 3000)),
        )
        .await
        .unwrap();
    let record = stack.record("C-1").await.unwrap();
    assert!(is_ceiling(&record));
    assert_eq!(
        area(&ceiling_boundary(&record.recipe).unwrap()).unwrap(),
        Area::from_mm2(4000 * 3000)
    );
    // Built in its own frame, its upper face at 0 and the plaster 13 mm below; its elevation is
    // that upper face, 13 mm over the 2700 it was tied at.
    let (low, high) = stack.bounds("C-1").await.unwrap();
    assert_eq!((low[2], high[2]), (-13, 0));
    assert_eq!(stack.built("C-1").await.elevation, Some(length_text(2713)));
    stack
        .edit(
            "ceiling.create",
            sketched("C-2", TIMBER, "2700 mm", rect(0, 4000, 4000, 3000)),
        )
        .await
        .unwrap();
    let (low, high) = stack.bounds("C-2").await.unwrap();
    assert_eq!((low[2], high[2]), (-58, 0));
    assert_eq!(stack.built("C-2").await.elevation, Some(length_text(2758)));
    // The type's layers changed: every ceiling of it stands on its face again.
    stack
        .edit(
            "ceiling.type.layers",
            json!({ "type": PLASTER, "layers": [
                { "function": "finish", "thickness": "20 mm", "material": "plaster-gypsum" }] }),
        )
        .await
        .unwrap();
    let (low, high) = stack.bounds("C-1").await.unwrap();
    assert_eq!((low[2], high[2]), (-20, 0));
    assert_eq!(stack.built("C-1").await.elevation, Some(length_text(2720)));
    // The tie moved: the exposed face follows it.
    stack
        .edit(
            "level.tie",
            json!({ "element": "C-1", "level": "L-g", "offset": "2600 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.built("C-1").await.elevation, Some(length_text(2620)));
    // Tied to First, 300 mm under it, it stands at 3 m less 300 mm.
    stack
        .edit(
            "level.tie",
            json!({ "element": "C-1", "level": "L-1", "offset": "-300 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.built("C-1").await.elevation, Some(length_text(2720)));
    // A new outline is checked and rebuilt.
    stack
        .edit(
            "ceiling.boundary",
            json!({ "element": "C-1", "boundary": rect(0, 0, 2000, 2000) }),
        )
        .await
        .unwrap();
    let record = stack.record("C-1").await.unwrap();
    assert_eq!(
        area(&ceiling_boundary(&record.recipe).unwrap()).unwrap(),
        Area::from_mm2(2000 * 2000)
    );
}

/// A ceiling placed by clicking inside four walls is outlined by the loop a room there has: the
/// same corners at the walls' faces, 3885 by 2885 mm, and it keeps its outline when the walls
/// change. Refused: a point in a wall, one not enclosed, both an outline and a point, neither.
#[tokio::test]
async fn a_ceiling_clicked_in_a_room_has_the_rooms_outline() {
    let stack = with_defaults(true).await;
    stack
        .edit("room.place", place("R-1", 2000, 1500))
        .await
        .unwrap();
    stack
        .edit("ceiling.create", clicked("C-1", "2700 mm", 2000, 1500))
        .await
        .unwrap();
    let record = stack.record("C-1").await.unwrap();
    let boundary = ceiling_boundary(&record.recipe).unwrap();
    assert_eq!(area(&boundary).unwrap(), Area::from_mm2(3885 * 2885));
    let Outcome::Enclosed { found, .. } = outcome(&stack, "R-1").await else {
        panic!("enclosed");
    };
    let mut room_corners: Vec<[i64; 2]> = found.outer.iter().map(|c| c.at).collect();
    let mut ceiling_corners: Vec<[i64; 2]> = boundary
        .corners(Ring::Outer)
        .unwrap()
        .iter()
        .map(|(_, p)| [p.x, p.y])
        .collect();
    room_corners.sort_unstable();
    ceiling_corners.sort_unstable();
    assert_eq!(ceiling_corners, room_corners);
    // The walls move on; the ceiling keeps what it was drawn as.
    stack
        .edit("element.delete", json!({ "element": "W-w" }))
        .await
        .unwrap();
    let after = stack.record("C-1").await.unwrap();
    assert_eq!(ceiling_boundary(&after.recipe).unwrap(), boundary);

    let stack = with_defaults(true).await;
    for (args, words) in [
        (clicked("C-9", "2700 mm", 0, 1500), "W-w"),
        (
            clicked("C-9", "2700 mm", 20_000, 20_000),
            "No closed loop of walls on that level round that point.",
        ),
    ] {
        let refused = stack.edit("ceiling.create", args).await.unwrap_err();
        assert!(refused.contains(words), "{refused}");
    }
    let mut both = clicked("C-9", "2700 mm", 2000, 1500);
    both["boundary"] = rect(0, 0, 1000, 1000);
    assert_eq!(
        stack.edit("ceiling.create", both).await.unwrap_err(),
        "A ceiling's outline is one of a boundary, a sketch's lines or a point in a room."
    );
    let mut neither = clicked("C-9", "2700 mm", 2000, 1500);
    neither.as_object_mut().unwrap().remove("at");
    assert_eq!(
        stack.edit("ceiling.create", neither).await.unwrap_err(),
        "This command needs a boundary, a sketch's lines or a point in a room."
    );
    assert!(stack.record("C-9").await.is_none());
}

/// A room's volume is bounded by the ceiling over it. The box is 3885 by 2885 mm inside, 11 208 225
/// mm2, up to First at 3000 mm: 33 624 675 000 mm3. A ceiling over it at 2700 mm makes it 2700
/// high: 30 262 207 500 mm3, and its built shape reaches 2700. Two ceilings: the lower rules
/// (2400 mm). One above the room's own limit, one that does not hold its point and one in an
/// opening change nothing. Undone, the room is as it was.
#[tokio::test]
async fn a_room_is_bounded_by_the_ceiling_over_it() {
    let stack = with_defaults(true).await;
    stack
        .edit("room.place", place("R-1", 2000, 1500))
        .await
        .unwrap();
    let area = 3885 * 2885_i64;
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 3000)
    );
    assert_eq!(stack.bounds("R-1").await.unwrap().1[2], 3000);

    stack
        .edit("ceiling.create", clicked("C-1", "2700 mm", 2000, 1500))
        .await
        .unwrap();
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 2700)
    );
    assert_eq!(stack.bounds("R-1").await.unwrap().1[2], 2700);

    stack
        .edit(
            "ceiling.create",
            sketched("C-2", PLASTER, "2400 mm", rect(0, 0, 4000, 3000)),
        )
        .await
        .unwrap();
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 2400)
    );
    // The lower one moves up above the other, and the first rules again.
    stack
        .edit(
            "level.tie",
            json!({ "element": "C-2", "level": "L-g", "offset": "2900 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 2700)
    );
    // Above the room's own limit, a ceiling changes nothing.
    stack
        .edit(
            "level.tie",
            json!({ "element": "C-1", "level": "L-g", "offset": "3500 mm" }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "level.tie",
            json!({ "element": "C-2", "level": "L-g", "offset": "3600 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 3000)
    );
    // A ceiling that does not hold the room's point (2 m, 1.5 m) bounds nothing.
    stack
        .edit(
            "ceiling.boundary",
            json!({ "element": "C-1", "boundary": rect(10_000, 10_000, 2000, 2000) }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "level.tie",
            json!({ "element": "C-1", "level": "L-g", "offset": "2000 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 3000)
    );
    // An opening over the point: the ceiling is not over it there.
    let mut holed = rect(0, 0, 4000, 3000);
    let at = |x: i64, y: i64| json!({ "at": [format!("{x} mm"), format!("{y} mm")] });
    holed["holes"] = json!([[
        at(1500, 1000),
        at(1500, 2000),
        at(2500, 2000),
        at(2500, 1000)
    ]]);
    stack
        .edit(
            "ceiling.boundary",
            json!({ "element": "C-1", "boundary": holed }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "level.tie",
            json!({ "element": "C-2", "level": "L-g", "offset": "2800 mm" }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "ceiling.boundary",
            json!({ "element": "C-2", "boundary": rect(0, 0, 1000, 1000) }),
        )
        .await
        .unwrap();
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 3000)
    );
    // Deleted, a ceiling no longer bounds anything; undone, it does again.
    stack
        .edit(
            "ceiling.boundary",
            json!({ "element": "C-2", "boundary": rect(0, 0, 4000, 3000) }),
        )
        .await
        .unwrap();
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 2800)
    );
    stack
        .edit("element.delete", json!({ "element": "C-2" }))
        .await
        .unwrap();
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 3000)
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 2800)
    );
}

/// The grid pattern: 600 by 1200 tiles over the L outline from its corner are 57 whole and 20
/// cut (construct-slabs' own count, worked by hand there), set at creation or later, turned,
/// moved and taken away; refused in words where it cannot be held.
#[tokio::test]
async fn a_ceilings_grid_is_set_changed_counted_and_cleared() {
    let stack = with_defaults(false).await;
    let mut args = sketched("C-1", PLASTER, "2700 mm", l_shape());
    args["grid"] = json!({ "width": "600 mm", "depth": "1200 mm" });
    stack.edit("ceiling.create", args).await.unwrap();
    let record = stack.record("C-1").await.unwrap();
    let grid = grid_of(&record.recipe).unwrap().unwrap();
    assert_eq!(
        (
            grid.width(),
            grid.depth(),
            grid.origin().x,
            grid.origin().y,
            grid.angle()
        ),
        (Length::from_mm(600), Length::from_mm(1200), 0, 0, 0)
    );
    let boundary = ceiling_boundary(&record.recipe).unwrap();
    let tiles = grid.tiles(&boundary).unwrap();
    assert_eq!((tiles.whole, tiles.cut), (57, 20));

    // Turned and moved: kept as given; only 0 and 90 are counted.
    stack
        .edit(
            "ceiling.grid",
            json!({ "element": "C-1", "grid": {
                "width": "600 mm", "depth": "1200 mm", "origin": ["300 mm", "0"], "angle": 45 } }),
        )
        .await
        .unwrap();
    let turned: Grid = grid_of(&stack.record("C-1").await.unwrap().recipe)
        .unwrap()
        .unwrap();
    assert_eq!(
        (turned.angle(), turned.origin().x),
        (45, Length::from_mm(300).steps())
    );
    assert!(turned.tiles(&boundary).is_err());

    for (args, words) in [
        (
            json!({ "element": "C-1", "grid": { "width": "0", "depth": "600 mm" } }),
            "a tile's width",
        ),
        (
            json!({ "element": "C-1", "grid": { "width": "600 mm", "depth": "600 mm", "angle": 180 } }),
            "whole number of degrees",
        ),
        (json!({ "element": "C-1" }), "This command needs a grid."),
    ] {
        let refused = stack.edit("ceiling.grid", args).await.unwrap_err();
        assert!(refused.contains(words), "{refused}");
    }
    stack
        .edit("ceiling.grid.clear", json!({ "element": "C-1" }))
        .await
        .unwrap();
    assert_eq!(
        grid_of(&stack.record("C-1").await.unwrap().recipe).unwrap(),
        None
    );
    assert_eq!(
        stack
            .edit("ceiling.grid.clear", json!({ "element": "C-1" }))
            .await
            .unwrap_err(),
        "C-1 has no grid to clear."
    );
}

/// Every refusal comes back in words and changes nothing.
#[tokio::test]
async fn a_ceiling_refuses_what_it_cannot_be() {
    let stack = with_defaults(false).await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    stack
        .edit(
            "ceiling.create",
            sketched("C-1", PLASTER, "2700 mm", rect(0, 0, 4000, 3000)),
        )
        .await
        .unwrap();
    let rows = stack.rows("piece").await;
    for (cmd, args, words) in [
        (
            "ceiling.create",
            sketched("C-1", PLASTER, "2700 mm", rect(0, 0, 4000, 3000)),
            "That element already exists.",
        ),
        (
            "ceiling.create",
            sketched(
                "C-9",
                "floor-concrete-200",
                "2700 mm",
                rect(0, 0, 4000, 3000),
            ),
            "category",
        ),
        (
            "ceiling.create",
            sketched("C-9", "nothing", "2700 mm", rect(0, 0, 4000, 3000)),
            "no type has id nothing",
        ),
        (
            "ceiling.create",
            json!({ "element": "C-9", "type": PLASTER, "offset": "2700 mm",
                    "boundary": rect(0, 0, 4000, 3000) }),
            "A ceiling stands over a level: this command needs a level.",
        ),
        (
            "ceiling.create",
            json!({ "element": "C-9", "type": PLASTER, "level": "L-nowhere",
                    "boundary": rect(0, 0, 4000, 3000) }),
            "L-nowhere",
        ),
        (
            "ceiling.create",
            sketched(
                "C-9",
                PLASTER,
                "2700 mm",
                json!({ "outer": [
                { "at": ["0", "0"] }, { "at": ["1 m", "0"] }] }),
            ),
            "C-9's boundary",
        ),
        (
            "ceiling.boundary",
            json!({ "element": "nobody", "boundary": rect(0, 0, 1000, 1000) }),
            "That element no longer exists.",
        ),
        (
            "ceiling.grid",
            json!({ "element": "nobody", "grid": { "width": "600 mm", "depth": "600 mm" } }),
            "That element no longer exists.",
        ),
        (
            "ceiling.type.delete",
            json!({ "type": "floor-concrete-200" }),
            "ceiling type",
        ),
        (
            "floor.boundary",
            json!({ "element": "C-1", "boundary": rect(0, 0, 1000, 1000) }),
            "C-1 is not a floor.",
        ),
    ] {
        let refused = stack.edit(cmd, args).await.unwrap_err();
        assert!(refused.contains(words), "{cmd}: {refused}");
    }
    assert_eq!(stack.rows("piece").await, rows);
}

/// The generic commands refuse a ceiling, naming the command to use; another person who is working
/// on a ceiling turns a change back.
#[tokio::test]
async fn the_generic_commands_refuse_a_ceiling_and_name_the_right_one() {
    let stack = with_defaults(false).await;
    stack
        .edit(
            "ceiling.create",
            sketched("C-1", PLASTER, "2700 mm", rect(0, 0, 4000, 3000)),
        )
        .await
        .unwrap();
    let recipe = stack.record("C-1").await.unwrap().recipe;
    for (cmd, args, words) in [
        (
            "element.create",
            json!({ "element": "C-9", "kind": "ceiling", "level": 0, "recipe": recipe }),
            "A ceiling is made with ceiling.create, which checks it as a ceiling.",
        ),
        (
            "element.set",
            json!({ "element": "C-1", "recipe": recipe }),
            "C-1's outline and grid are changed with ceiling.boundary, ceiling.grid or ceiling.grid.clear, which check it as a ceiling.",
        ),
        (
            "type.create",
            json!({ "type": "t-9", "name": "X", "category": 700 }),
            "A ceiling type is made with ceiling.type.create, which checks it as a ceiling.",
        ),
        (
            "type.rename",
            json!({ "type": PLASTER, "name": "X" }),
            "A ceiling type is renamed with ceiling.type.rename, which checks it as a ceiling.",
        ),
        (
            "type.delete",
            json!({ "type": PLASTER }),
            "A ceiling type is deleted with ceiling.type.delete, which checks it as a ceiling.",
        ),
    ] {
        assert_eq!(stack.edit(cmd, args).await.unwrap_err(), words, "{cmd}");
    }
    let grid = json!({ "element": "C-1", "grid": { "width": "600 mm", "depth": "600 mm" } });
    stack.edit("ceiling.grid", grid.clone()).await.unwrap();
    let refused = stack
        .edit_as("ben", "ceiling.grid.clear", json!({ "element": "C-1" }))
        .await;
    assert!(refused.unwrap_err().ends_with("is working on this."));
    stack.later();
    stack
        .edit_as("ben", "ceiling.grid.clear", json!({ "element": "C-1" }))
        .await
        .unwrap();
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

/// A ceiling bounds the room under it unless its Room Bounding says otherwise: the ceiling tool
/// declares ceilings bound by default, the ceiling's own no lets the room rise to its own limit
/// again, taken back it caps the room, its type's no does the same for every ceiling of the
/// type, and the ceiling's own yes beats its type's no. Each is undone and redone.
#[tokio::test]
async fn a_ceiling_bounds_the_room_under_it_unless_its_room_bounding_says_no() {
    assert_eq!(
        construct_api::cloud::Tools::bounds().default_of(construct_categories::CEILINGS),
        Some(true)
    );
    let stack = with_defaults(true).await;
    stack
        .edit("room.place", place("R-1", 2000, 1500))
        .await
        .unwrap();
    stack
        .edit("ceiling.create", clicked("C-1", "2700 mm", 2000, 1500))
        .await
        .unwrap();
    let area = 3885 * 2885_i64;
    let capped = Volume::from_mm3(area * 2700);
    let whole = Volume::from_mm3(area * 3000);
    assert_eq!(volume_of(&stack, "R-1").await, capped);

    undone_and_redone(
        &stack,
        "element.bounding",
        json!({ "element": "C-1", "bounds": false }),
    )
    .await;
    assert_eq!(volume_of(&stack, "R-1").await, whole);
    assert_eq!(stack.bounds("R-1").await.unwrap().1[2], 3000);
    // Its shape is unchanged: only rooms pass it over.
    assert!(stack.bounds("C-1").await.is_ok());

    undone_and_redone(
        &stack,
        "element.bounding",
        json!({ "element": "C-1", "bounds": null }),
    )
    .await;
    assert_eq!(volume_of(&stack, "R-1").await, capped);
    assert_eq!(stack.bounds("R-1").await.unwrap().1[2], 2700);

    undone_and_redone(
        &stack,
        "type.bounding",
        json!({ "type": PLASTER, "bounds": false }),
    )
    .await;
    assert_eq!(volume_of(&stack, "R-1").await, whole);
    stack
        .edit(
            "element.bounding",
            json!({ "element": "C-1", "bounds": true }),
        )
        .await
        .unwrap();
    assert_eq!(volume_of(&stack, "R-1").await, capped);
}

#[tokio::test]
async fn every_ceiling_command_is_undone_and_redone() {
    let stack = Stack::new().await;
    two_levels(&stack).await;
    let layers =
        json!([{ "function": "finish", "thickness": "16 mm", "material": "plaster-gypsum" }]);
    for (cmd, args) in [
        ("ceiling.defaults", json!({})),
        (
            "ceiling.type.create",
            json!({ "type": "ct-own", "name": "Board", "layers": layers }),
        ),
        (
            "ceiling.type.layers",
            json!({ "type": "ct-own", "layers": [
                { "function": "finish", "thickness": "20 mm", "material": "plaster-gypsum" }] }),
        ),
        (
            "ceiling.type.rename",
            json!({ "type": "ct-own", "name": "Board 20" }),
        ),
        (
            "ceiling.type.duplicate",
            json!({ "type": "ct-own", "new": "ct-copy", "name": "Copy" }),
        ),
        ("ceiling.type.delete", json!({ "type": "ct-copy" })),
        (
            "ceiling.create",
            sketched("C-1", PLASTER, "2700 mm", rect(0, 0, 4000, 3000)),
        ),
        (
            "ceiling.boundary",
            json!({ "element": "C-1", "boundary": rect(0, 0, 2000, 2000) }),
        ),
        (
            "ceiling.grid",
            json!({ "element": "C-1", "grid": { "width": "600 mm", "depth": "1200 mm" } }),
        ),
        ("ceiling.grid.clear", json!({ "element": "C-1" })),
        ("element.delete", json!({ "element": "C-1" })),
    ] {
        undone_and_redone(&stack, cmd, args).await;
    }
}

#[tokio::test]
async fn replaying_the_log_from_empty_gives_the_same_bytes() {
    let stack = with_defaults(true).await;
    for (cmd, args) in [
        ("room.place", place("R-1", 2000, 1500)),
        ("ceiling.create", clicked("C-1", "2700 mm", 2000, 1500)),
        (
            "ceiling.grid",
            json!({ "element": "C-1", "grid": { "width": "600 mm", "depth": "1200 mm" } }),
        ),
        ("ceiling.create", clicked("C-1", "2400 mm", 2000, 1500)),
        (
            "level.tie",
            json!({ "element": "C-1", "level": "L-g", "offset": "2500 mm" }),
        ),
        ("edit.undo", json!({})),
        ("element.delete", json!({ "element": "W-w" })),
        ("ceiling.grid.clear", json!({ "element": "C-1" })),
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
    let incremental = stack.derived().await;
    stack.regen.rebuild(&i("p")).await.unwrap();
    assert_eq!(stack.derived().await, incremental);
}

/// A ceiling the walls enclose is no warning; one sketched where no walls close round it is
/// `ceiling.not_enclosed`; and a wall taken away from the room a ceiling was clicked in makes it
/// one.
#[tokio::test]
async fn a_ceiling_no_walls_enclose_is_a_warning() {
    let stack = with_defaults(true).await;
    let warnings = |stack: &Stack| {
        let store = stack.store.clone();
        async move {
            let mut snapshot = store.snapshot().await.unwrap();
            construct_api::cloud::warnings::read_warnings(&mut snapshot, &i("p"), &i(DOCUMENT))
                .await
                .unwrap()
                .warnings
                .into_iter()
                .filter(|w| w.kind == "ceiling.not_enclosed")
                .map(|w| (w.identity, w.words))
                .collect::<Vec<_>>()
        }
    };
    stack
        .edit("ceiling.create", clicked("C-1", "2700 mm", 2000, 1500))
        .await
        .unwrap();
    assert_eq!(warnings(&stack).await.len(), 0);
    stack
        .edit(
            "ceiling.create",
            sketched("C-2", PLASTER, "2700 mm", rect(10_000, 10_000, 3000, 3000)),
        )
        .await
        .unwrap();
    assert_eq!(
        warnings(&stack).await,
        [(
            "ceiling.not_enclosed|C-2".to_owned(),
            "Ceiling C-2 is not enclosed: the walls of its level do not close round it".to_owned()
        )]
    );
    stack
        .edit("element.delete", json!({ "element": "W-w" }))
        .await
        .unwrap();
    let list = warnings(&stack).await;
    assert_eq!(
        list.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["ceiling.not_enclosed|C-1", "ceiling.not_enclosed|C-2"]
    );
}

/// What a room's build says now: its refusal, when it has one.
async fn refusal_of(stack: &Stack, id: &str) -> Option<construct_model::geometry::GeometryError> {
    let record = stack.record(id).await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    found_at(
        &mut snapshot,
        &i("p"),
        &i(DOCUMENT),
        &record,
        At::Now,
        construct_api::cloud::Tools::bounds(),
    )
    .await
    .unwrap()
    .err()
}

/// A room under a ceiling whose shape is edited (piece A121) is refused by name, in the room's own
/// build and its built row, never capped at the height the ceiling's tie gives it (the ceiling's
/// underside is not one height); the same ceiling reset caps it again, 2700 mm; an edited ceiling
/// that does not hold the room's point changes nothing; and the ceiling not enclosed warning reads
/// an edited ceiling by its outline as it does a plain one.
#[tokio::test]
async fn a_room_under_an_edited_ceiling_is_refused_by_name_and_capped_again_when_reset() {
    let stack = with_defaults(true).await;
    stack
        .edit("room.place", place("R-1", 2000, 1500))
        .await
        .unwrap();
    stack
        .edit("ceiling.create", clicked("C-1", "2700 mm", 2000, 1500))
        .await
        .unwrap();
    let area = 3885 * 2885_i64;
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 2700)
    );
    // An edited ceiling that does not hold the room's point (sketched in the far corner of the
    // room's level, where no wall closes) leaves the room as it was.
    stack
        .edit(
            "ceiling.create",
            sketched("C-2", PLASTER, "2400 mm", rect(10_000, 10_000, 3000, 3000)),
        )
        .await
        .unwrap();
    stack
        .edit(
            "ceiling.shape.point",
            json!({ "element": "C-2", "at": ["11 m", "11 m"], "height": "-50 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 2700)
    );
    // The first ceiling edited: the room is refused, naming the ceiling, and its built row says so.
    stack
        .edit(
            "ceiling.shape.point",
            json!({ "element": "C-1", "at": ["2 m", "1500"], "height": "-100 mm" }),
        )
        .await
        .unwrap();
    let refusal = refusal_of(&stack, "R-1").await.unwrap();
    assert_eq!(refusal.code, "SlopedCeiling");
    let words = "Ceiling C-1 over the room has its shape edited, so its underside is not flat, and a room is not capped by a sloped ceiling yet: reset the ceiling's shape, or set the ceiling not to bound rooms.";
    assert_eq!(refusal.message, words);
    assert_eq!(
        stack.bounds("R-1").await.unwrap_err(),
        format!("SlopedCeiling: {words}")
    );
    // The warnings read the edited ceiling by its outline: enclosed, so no warning for C-1.
    let store = stack.store.clone();
    let mut snapshot = store.snapshot().await.unwrap();
    let listed =
        construct_api::cloud::warnings::read_warnings(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap()
            .warnings
            .into_iter()
            .filter(|w| w.kind == "ceiling.not_enclosed")
            .map(|w| w.identity)
            .collect::<Vec<_>>();
    assert_eq!(listed, ["ceiling.not_enclosed|C-2"]);
    // Reset, the ceiling is flat again and caps the room at 2700 mm; undone, it is refused again.
    stack
        .edit("ceiling.shape.reset", json!({ "element": "C-1" }))
        .await
        .unwrap();
    assert!(refusal_of(&stack, "R-1").await.is_none());
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 2700)
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(
        refusal_of(&stack, "R-1").await.unwrap().code,
        "SlopedCeiling"
    );
}

/// A ceiling whose shape is edited is judged by its underside's exact range against the room's top
/// (3000 mm, First): wholly above it (tied 3500 mm, a 100 mm dome) it caps nothing and the room
/// builds as before; flat at one height below it (all four edges lowered 100 mm, tied 2700 mm) it
/// caps at that height, 2600 mm, exactly; partly below it (a dome 100 mm down at a tie of 2700
/// mm, running from about 2600 to 2700) the room is refused by name. Reset, the room is capped at
/// the tie.
#[tokio::test]
async fn an_edited_ceiling_caps_a_room_by_its_exact_underside() {
    let stack = with_defaults(true).await;
    stack
        .edit("room.place", place("R-1", 2000, 1500))
        .await
        .unwrap();
    let area = 3885 * 2885_i64;
    let at = |id: &str, x: i64, y: i64| json!({ "id": id, "at": [x.to_string(), y.to_string()] });
    let outline = json!({ "outer": [at("c0", 0, 0), at("c1", 4000, 0), at("c2", 4000, 3000), at("c3", 0, 3000)] });
    // Wholly above the room's top: nothing is capped, and nothing refused.
    stack
        .edit(
            "ceiling.create",
            sketched("C-1", PLASTER, "3500 mm", outline.clone()),
        )
        .await
        .unwrap();
    stack
        .edit(
            "ceiling.shape.point",
            json!({ "element": "C-1", "at": ["2 m", "1500"], "height": "100 mm" }),
        )
        .await
        .unwrap();
    assert!(refusal_of(&stack, "R-1").await.is_none());
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 3000)
    );
    // Flat at one height below the top: capped at that height, as a flat ceiling is.
    stack
        .edit(
            "level.tie",
            json!({ "element": "C-1", "level": "L-g", "offset": "2700 mm" }),
        )
        .await
        .unwrap();
    stack
        .edit("ceiling.shape.reset", json!({ "element": "C-1" }))
        .await
        .unwrap();
    for edge in ["c0", "c1", "c2", "c3"] {
        stack
            .edit(
                "ceiling.shape.edge",
                json!({ "element": "C-1", "edge": edge, "height": "-100 mm" }),
            )
            .await
            .unwrap();
    }
    assert!(refusal_of(&stack, "R-1").await.is_none());
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 2600)
    );
    // Partly below the top: a dome 100 mm down makes the underside run about 100 mm: refused.
    stack
        .edit("ceiling.shape.reset", json!({ "element": "C-1" }))
        .await
        .unwrap();
    stack
        .edit(
            "ceiling.shape.point",
            json!({ "element": "C-1", "at": ["2 m", "1500"], "height": "-100 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(
        refusal_of(&stack, "R-1").await.unwrap().code,
        "SlopedCeiling"
    );
}

/// A ceiling's underside as a room reads it: its lowest and highest points, in absolute steps
/// (the tie's exposed face plus the range of its edited top, [`construct_slabs::underside_range`]).
async fn underside_of(stack: &Stack, id: &str) -> (i64, i64) {
    let record = stack.record(id).await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let placed =
        construct_regen::levels::placed(&mut snapshot, &i("p"), &i(DOCUMENT), &record, At::Now)
            .await
            .unwrap()
            .unwrap();
    let layers = construct_regen::levels::ceiling_layers(
        &mut snapshot,
        &i("p"),
        &i(DOCUMENT),
        &record,
        At::Now,
    )
    .await
    .unwrap()
    .unwrap();
    let shape = construct_slabs::ceiling_shape_of(&record.recipe).unwrap();
    let (low, high) = construct_slabs::underside_range(&shape, &layers)
        .unwrap()
        .unwrap();
    let under = placed.underside().unwrap().steps();
    (under + low.steps(), under + high.steps())
}

/// `steps` as a typed length in millimetres, exact to the step (a step is 0.00015625 mm).
fn exact_mm(steps: i64) -> String {
    let sign = if steps < 0 { "-" } else { "" };
    let steps = steps.abs();
    format!("{sign}{}.{:08} mm", steps / 6400, (steps % 6400) * 15625)
}

/// Which end of a ceiling's underside [`tie_with`] puts at a given height.
#[derive(Clone, Copy)]
enum End {
    Lowest,
    Highest,
}

/// Ties `id` so that its underside's `end` is exactly `target` steps above Ground, and checks it
/// from what the rooms read (the other end follows from the shape).
async fn tie_with(stack: &Stack, id: &str, end: End, target: i64) {
    let tie = |offset: String| json!({ "element": id, "level": "L-g", "offset": offset });
    let pick = |(low, high): (i64, i64)| match end {
        End::Lowest => low,
        End::Highest => high,
    };
    stack
        .edit("level.tie", tie("0 mm".to_owned()))
        .await
        .unwrap();
    let at_zero = pick(underside_of(stack, id).await);
    stack
        .edit("level.tie", tie(exact_mm(target - at_zero)))
        .await
        .unwrap();
    assert_eq!(
        pick(underside_of(stack, id).await),
        target,
        "the tie puts the underside where it is asked"
    );
}

/// The room's area and volume, or why it has none.
async fn measures_of(stack: &Stack, id: &str) -> construct_rooms::Measures {
    match outcome(stack, id).await {
        Outcome::Enclosed { measures, .. } => measures,
        other => panic!("{id} is {}", other.word()),
    }
}

/// All four edges of the ceiling `C-1` (`c0` to `c3`) lowered 100 mm: its underside is flat.
async fn all_edges_down(stack: &Stack) {
    for edge in ["c0", "c1", "c2", "c3"] {
        stack
            .edit(
                "ceiling.shape.edge",
                json!({ "element": "C-1", "edge": edge, "height": "-100 mm" }),
            )
            .await
            .unwrap();
    }
}

/// The edited ceiling's underside against a room's top and base, judged exactly, to the step. The
/// room's base is Ground (0) and its top 3000 mm above it (First). A ceiling whose underside is
/// not flat and is
/// - wholly at or above the top (its lowest point on it) caps nothing: the room builds as before;
/// - one step below the top, or straddling it, or with its highest point on it: refused by name;
/// - wholly at or below the base (its highest point on it) not over the room: passed over; one
///   step above the base: refused.
///
/// A flat one caps at its height exactly, and at the base or below it caps nothing. An edited
/// ceiling that does not read (its type gone from the store) is refused by name, never passed over.
#[tokio::test]
async fn an_edited_ceilings_underside_is_judged_to_the_step_at_the_rooms_top_and_base() {
    const TOP: i64 = 3000 * 6400;
    let stack = with_defaults(true).await;
    stack
        .edit("room.place", place("R-1", 2000, 1500))
        .await
        .unwrap();
    let uncapped = Volume::from_mm3(3885 * 2885 * 3000);
    let at = |id: &str, x: i64, y: i64| json!({ "id": id, "at": [x.to_string(), y.to_string()] });
    let outline = json!({ "outer": [at("c0", 0, 0), at("c1", 4000, 0), at("c2", 4000, 3000), at("c3", 0, 3000)] });
    stack
        .edit("ceiling.create", sketched("C-1", PLASTER, "0 mm", outline))
        .await
        .unwrap();
    let dome = json!({ "element": "C-1", "at": ["2 m", "1500"], "height": "100 mm" });
    let reset = json!({ "element": "C-1" });
    let sloped = |refusal: Option<construct_model::geometry::GeometryError>| {
        refusal.map(|refusal| refusal.code)
    };

    // Not flat: a dome 100 mm up.
    stack
        .edit("ceiling.shape.point", dome.clone())
        .await
        .unwrap();
    let (low, high) = underside_of(&stack, "C-1").await;
    assert!(low < high, "the dome's underside is not flat");
    // Its lowest point on the room's top: wholly at or above it, so nothing is capped.
    tie_with(&stack, "C-1", End::Lowest, TOP).await;
    assert_eq!(sloped(refusal_of(&stack, "R-1").await), None);
    assert_eq!(volume_of(&stack, "R-1").await, uncapped);
    // One step below the top: refused by name.
    tie_with(&stack, "C-1", End::Lowest, TOP - 1).await;
    assert_eq!(
        sloped(refusal_of(&stack, "R-1").await).as_deref(),
        Some("SlopedCeiling")
    );
    // Straddling the top: 50 mm under it at the lowest and more than 50 mm over it at the highest.
    tie_with(&stack, "C-1", End::Lowest, TOP - 50 * 6400).await;
    assert!(underside_of(&stack, "C-1").await.1 > TOP);
    assert_eq!(
        sloped(refusal_of(&stack, "R-1").await).as_deref(),
        Some("SlopedCeiling")
    );
    // Its highest point on the top, its lowest below it: refused.
    tie_with(&stack, "C-1", End::Highest, TOP).await;
    assert_eq!(
        sloped(refusal_of(&stack, "R-1").await).as_deref(),
        Some("SlopedCeiling")
    );
    // Its highest point on the room's base: not over the room, passed over, the room as it was.
    tie_with(&stack, "C-1", End::Highest, 0).await;
    assert_eq!(sloped(refusal_of(&stack, "R-1").await), None);
    assert_eq!(volume_of(&stack, "R-1").await, uncapped);
    // One step above the base: over the room, refused.
    tie_with(&stack, "C-1", End::Highest, 1).await;
    assert_eq!(
        sloped(refusal_of(&stack, "R-1").await).as_deref(),
        Some("SlopedCeiling")
    );

    // Flat (all four edges 100 mm down).
    stack
        .edit("ceiling.shape.reset", reset.clone())
        .await
        .unwrap();
    all_edges_down(&stack).await;
    let (low, high) = underside_of(&stack, "C-1").await;
    assert_eq!(low, high, "the underside is flat");
    // On the top: caps nothing.
    tie_with(&stack, "C-1", End::Lowest, TOP).await;
    assert_eq!(sloped(refusal_of(&stack, "R-1").await), None);
    assert_eq!(volume_of(&stack, "R-1").await, uncapped);
    // One step below the top: capped at exactly that height.
    tie_with(&stack, "C-1", End::Lowest, TOP - 1).await;
    assert_eq!(sloped(refusal_of(&stack, "R-1").await), None);
    let measures = measures_of(&stack, "R-1").await;
    assert_eq!(
        measures.area.checked_mul(Length::from_steps(TOP - 1)),
        Some(measures.volume)
    );
    assert!(measures.volume < uncapped);
    // One step above the base: capped at that one step; on the base: caps nothing.
    tie_with(&stack, "C-1", End::Lowest, 1).await;
    let measures = measures_of(&stack, "R-1").await;
    assert_eq!(
        measures.area.checked_mul(Length::from_steps(1)),
        Some(measures.volume)
    );
    tie_with(&stack, "C-1", End::Lowest, 0).await;
    assert_eq!(sloped(refusal_of(&stack, "R-1").await), None);
    assert_eq!(volume_of(&stack, "R-1").await, uncapped);

    // An edited ceiling that does not read is refused by name, never passed over: the dome wholly
    // above the top builds, and with its type gone the room is refused.
    stack.edit("ceiling.shape.reset", reset).await.unwrap();
    stack.edit("ceiling.shape.point", dome).await.unwrap();
    tie_with(&stack, "C-1", End::Lowest, TOP + 6400).await;
    assert_eq!(sloped(refusal_of(&stack, "R-1").await), None);
    assert_eq!(volume_of(&stack, "R-1").await, uncapped);
    damage_type_layers(&stack).await;
    assert_unreadable(&stack, "R-1", "C-1", "its type's layers").await;
}

/// A stored element, rewritten by `change` under the hash it is held by, as a damaged document
/// would hold it: the commands do not let these things be done.
async fn rewrite(stack: &Stack, id: &str, change: impl FnOnce(&mut Element)) {
    let mut txn = stack.store.begin().await.unwrap();
    let (hash, mut stored) = records::read_element(&mut txn, &i("p"), &i(DOCUMENT), &i(id))
        .await
        .unwrap()
        .unwrap();
    change(&mut stored);
    let key = kit_store::Place::Record {
        project: i("p"),
        hash,
    }
    .key();
    txn.put(key, to_row(&stored).unwrap()).await.unwrap();
    txn.commit().await.unwrap();
}

/// The ceiling type `PLASTER` without its layers.
async fn damage_type_layers(stack: &Stack) {
    let mut txn = stack.store.begin().await.unwrap();
    let (_, stored) = records::read_element(&mut txn, &i("p"), &i(DOCUMENT), &i(PLASTER))
        .await
        .unwrap()
        .unwrap();
    let context = records::read_context_at(&mut txn, &i("p"), &i(DOCUMENT), At::Now)
        .await
        .unwrap()
        .unwrap();
    let bare =
        construct_types::ElementType::from_record(&stored, &context.params, &context.categories)
            .unwrap()
            .without_system();
    drop(txn);
    rewrite(stack, PLASTER, |record| {
        *record = bare.to_record(&i(DOCUMENT));
    })
    .await;
    let record = stack.record("C-1").await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let layers = construct_regen::levels::ceiling_layers(
        &mut snapshot,
        &i("p"),
        &i(DOCUMENT),
        &record,
        At::Now,
    )
    .await
    .unwrap();
    assert!(layers.is_none(), "its layers do not read");
}

/// A ceiling tie's offset set to `steps` over Ground, which stands 1 mm up: the offset and the
/// level's height add up to what they add up to, as a damaged document could hold it (a command
/// would not let it be done).
async fn tie_over_ground(stack: &Stack, id: &str, steps: i64) {
    stack
        .edit(
            "level.elevation",
            json!({ "level": "L-g", "elevation": "1 mm" }),
        )
        .await
        .unwrap();
    rewrite(stack, id, |record| {
        record.props.insert(
            construct_levels::LEVEL_OFFSET_KEY.to_owned(),
            construct_params::Value::Length(Length::from_steps(steps)).stored(),
        );
    })
    .await;
}

/// Whether the ceiling can be placed at all.
async fn can_be_placed(stack: &Stack, id: &str) -> bool {
    let record = stack.record(id).await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    construct_regen::levels::placed(&mut snapshot, &i("p"), &i(DOCUMENT), &record, At::Now)
        .await
        .unwrap()
        .is_ok()
}

/// A ceiling tie's offset taken past what the level's height and it add up to: the ceiling cannot
/// be placed, and the room's own place is untouched.
async fn damage_place(stack: &Stack, id: &str) {
    tie_over_ground(stack, id, i64::MAX).await;
    assert!(
        !can_be_placed(stack, id).await,
        "the ceiling cannot be placed"
    );
}

/// What the refusal of a room says when ceiling `ceiling` did not read, `what` having not.
fn unreadable_words(ceiling: &str, what: &str) -> String {
    format!(
        "Ceiling {ceiling} over the room has its shape edited, and {what} could not be read, so how far down it reaches is not known and the room is not built under it: put right what did not read, or set the ceiling not to bound rooms."
    )
}

/// The room is refused by name because ceiling `ceiling` did not read, `what` having not: the code,
/// the whole message, and the room's built row say so.
async fn assert_unreadable(stack: &Stack, room: &str, ceiling: &str, what: &str) {
    let refusal = refusal_of(stack, room).await.unwrap();
    assert_eq!(refusal.code, "UnreadableCeiling");
    let words = unreadable_words(ceiling, what);
    assert_eq!(refusal.message, words);
    assert_eq!(
        stack.bounds(room).await.unwrap_err(),
        format!("UnreadableCeiling: {words}")
    );
}

/// A room with a box of walls, and its plain ceiling `C-1` 2700 mm up, over its point.
async fn a_room_under_a_plain_ceiling() -> Stack {
    let stack = with_defaults(true).await;
    stack
        .edit("room.place", place("R-1", 2000, 1500))
        .await
        .unwrap();
    stack
        .edit("ceiling.create", clicked("C-1", "2700 mm", 2000, 1500))
        .await
        .unwrap();
    stack
}

/// The same, with a dome 100 mm up put into the ceiling.
async fn a_room_under_a_domed_ceiling() -> Stack {
    let stack = a_room_under_a_plain_ceiling().await;
    stack
        .edit(
            "ceiling.shape.point",
            json!({ "element": "C-1", "at": ["2 m", "1500"], "height": "100 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(
        refusal_of(&stack, "R-1").await.unwrap().code,
        "SlopedCeiling"
    );
    stack
}

/// An edited ceiling that does not read is refused by name, and the refusal names the ceiling and
/// says, in whole, what did not read: its type's layers, or its place (a tie past what its level
/// adds up to), or its shape's edits (its recipe not as written, or of another owner), when its
/// outline still reads and holds the room's point. It is never built under uncapped. One whose
/// outline does not read, or does not hold the point, says nothing about the room and is passed
/// over.
#[tokio::test]
async fn a_room_under_an_edited_ceiling_that_does_not_read_is_refused_and_says_why() {
    let area = 3885 * 2885_i64;
    let damaged = |record: &mut Element| {
        record
            .recipe
            .args
            .insert(construct_slabs::TOP_ARG.to_owned(), json!("damaged"));
    };
    // Its type's layers.
    let stack = a_room_under_a_domed_ceiling().await;
    damage_type_layers(&stack).await;
    assert_unreadable(&stack, "R-1", "C-1", "its type's layers").await;
    // Its place.
    let stack = a_room_under_a_domed_ceiling().await;
    damage_place(&stack, "C-1").await;
    assert_unreadable(
        &stack,
        "R-1",
        "C-1",
        "its place (A height from Ground is beyond what a length can hold.)",
    )
    .await;
    // Its shape's edits, a top not as written: its outline reads and holds the room's point.
    let stack = a_room_under_a_domed_ceiling().await;
    rewrite(&stack, "C-1", damaged).await;
    assert_unreadable(&stack, "R-1", "C-1", "its shape edits").await;
    // Put right, by taking the edits off (a command would not read the damaged top): the ceiling
    // is plain again and caps the room at 2700 mm.
    rewrite(&stack, "C-1", |record| {
        record.recipe.args.remove(construct_slabs::TOP_ARG);
        record.recipe.op_version = construct_slabs::OP_VERSION;
    })
    .await;
    assert!(refusal_of(&stack, "R-1").await.is_none());
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 2700)
    );
    // Its shape's edits, of an owner the shape's reader does not take.
    let stack = a_room_under_a_domed_ceiling().await;
    rewrite(&stack, "C-1", |record| {
        "other".clone_into(&mut record.recipe.owner);
    })
    .await;
    assert_unreadable(&stack, "R-1", "C-1", "its shape edits").await;
    // Its outline does not read either: nothing says it is over the room, so it is passed over.
    let stack = a_room_under_a_domed_ceiling().await;
    rewrite(&stack, "C-1", |record| {
        damaged(record);
        record
            .recipe
            .args
            .insert(construct_slabs::BOUNDARY_ARG.to_owned(), json!("damaged"));
    })
    .await;
    assert!(refusal_of(&stack, "R-1").await.is_none());
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 3000)
    );
    // Its outline reads but does not hold the room's point (a ceiling in the far corner): passed
    // over, the room capped by the plain ceiling over it.
    let stack = a_room_under_a_plain_ceiling().await;
    stack
        .edit(
            "ceiling.create",
            sketched("C-2", PLASTER, "2400 mm", rect(10_000, 10_000, 3000, 3000)),
        )
        .await
        .unwrap();
    stack
        .edit(
            "ceiling.shape.point",
            json!({ "element": "C-2", "at": ["11 m", "11 m"], "height": "-50 mm" }),
        )
        .await
        .unwrap();
    rewrite(&stack, "C-2", damaged).await;
    assert!(refusal_of(&stack, "R-1").await.is_none());
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 2700)
    );
}

/// An edited ceiling whose height does not fit a length is refused by name, never built under
/// uncapped: its tie so near the end of what a length holds that the exposed face's upper face
/// does not fit (the 13 mm of its type on top), and one that fits but whose dome's highest point
/// (100 mm up) does not. A sum that saturated would have put it above the room's top, and the room
/// would be built as if it were not there.
#[tokio::test]
async fn a_room_under_an_edited_ceiling_at_the_end_of_what_a_length_holds_is_refused() {
    const GROUND: i64 = 6400;
    const PLASTER_STEPS: i64 = 13 * 6400;
    // Its upper face is one step past the end of a length.
    let stack = a_room_under_a_domed_ceiling().await;
    tie_over_ground(&stack, "C-1", i64::MAX - GROUND).await;
    assert!(can_be_placed(&stack, "C-1").await);
    assert_unreadable(&stack, "R-1", "C-1", "its height").await;
    // Its upper face fits, its highest point does not.
    let stack = a_room_under_a_domed_ceiling().await;
    tie_over_ground(&stack, "C-1", i64::MAX - GROUND - PLASTER_STEPS).await;
    assert!(can_be_placed(&stack, "C-1").await);
    assert_unreadable(&stack, "R-1", "C-1", "its height").await;
}

/// An edited ceiling whose underside does not come out is refused by name: a type 8 m thick under
/// a top that holds a sliver of a face, three points 3000 mm along and one step across (twice the
/// plan area of one step squared) with one 10 m up and the next 10 m down, so the face falls some
/// 1e15 steps to a step and a layer measured square to it is deeper than a length holds.
///
/// No command makes such a top: the builder refuses a face whose layers lie deeper than the grid
/// (about 1e12 steps), as it refuses the first of the points (10 m up, one step from the edge), in
/// the words of its check. So the top is written into the stored record, as a damaged document
/// would hold it.
#[tokio::test]
async fn a_room_under_an_edited_ceiling_with_a_sliver_face_is_refused() {
    let stack = with_defaults(true).await;
    stack
        .edit("room.place", place("R-1", 2000, 1500))
        .await
        .unwrap();
    stack
        .edit(
            "ceiling.type.create",
            json!({ "type": "ct-deep", "name": "Deep", "layers": [
                { "function": "finish", "thickness": "8 m", "material": "plaster-gypsum" }] }),
        )
        .await
        .unwrap();
    let at = |id: &str, x: i64, y: i64| json!({ "id": id, "at": [x.to_string(), y.to_string()] });
    let outline = json!({ "outer": [at("c0", 0, 0), at("c1", 4000, 0), at("c2", 4000, 3000), at("c3", 0, 3000)] });
    stack
        .edit(
            "ceiling.create",
            sketched("C-1", "ct-deep", "3000 mm", outline),
        )
        .await
        .unwrap();
    // The command's refusal, and the ceiling left as it was.
    let before = stack.record("C-1").await.unwrap();
    let refused = stack
        .edit(
            "ceiling.shape.point",
            json!({ "element": "C-1", "at": [exact_mm(3000 * 6400), exact_mm(1)], "height": "10000 mm" }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "C-1: face_depths must be, for each face, for each corner, the depths of the layer faces that follow the top, 0 first"
    );
    assert_eq!(stack.record("C-1").await.unwrap(), before);
    // The sliver is the face of A (0, 0), P (3000 mm, 1 step) and Q (one step short of P): twice its
    // plan area is one step squared. R puts a point on the left edge, one step up, for the faces on
    // A's other side to be as thin, and the lines from A, Q and P keep the faces as they are.
    let (steps, id) = (3000 * 6400, |name: &str| i(name));
    let point = |name: &str, x: i64, y: i64, mm: i32| construct_slabs::TopPoint {
        id: id(name),
        at: construct_slabs::Point { x, y },
        height: Length::from_mm(mm),
    };
    let split = |name: &str, from: &str, to: &str| construct_slabs::SplitLine {
        id: id(name),
        from: id(from),
        to: id(to),
    };
    let edits = construct_slabs::Edits::new(
        vec![
            point("a", 0, 0, 0),
            point("p", steps, 1, 10_000),
            point("q", steps - 1, 1, -10_000),
            point("r", 0, 1, 0),
            point("b", 4000 * 6400, 0, 0),
        ],
        vec![
            split("s0", "a", "p"),
            split("s1", "a", "q"),
            split("s2", "q", "r"),
            split("s3", "p", "b"),
        ],
    )
    .unwrap();
    let sliver = construct_slabs::with_ceiling_top(before, Some(edits)).unwrap();
    rewrite(&stack, "C-1", |record| *record = sliver).await;
    assert_unreadable(&stack, "R-1", "C-1", "its underside").await;
}

/// A ceiling that is not edited and does not read is passed over, as a wall that does not build
/// is: the room is as it was without it (3000 mm). Its type's layers gone, its place (a tie past
/// what its level adds up to), and its recipe (a top on a recipe that has none, though its outline
/// reads), each in turn.
#[tokio::test]
async fn a_room_under_a_plain_ceiling_that_does_not_read_is_built_without_it() {
    let area = 3885 * 2885_i64;
    let stack = a_room_under_a_plain_ceiling().await;
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 2700)
    );
    damage_type_layers(&stack).await;
    assert!(refusal_of(&stack, "R-1").await.is_none());
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 3000)
    );
    let stack = a_room_under_a_plain_ceiling().await;
    damage_place(&stack, "C-1").await;
    assert!(refusal_of(&stack, "R-1").await.is_none());
    let measures = measures_of(&stack, "R-1").await;
    assert_eq!(
        measures.area.checked_mul(Length::from_mm(3000 - 1)),
        Some(measures.volume),
        "the room is as high as it is without the ceiling (Ground is 1 mm up)"
    );
    let stack = a_room_under_a_plain_ceiling().await;
    rewrite(&stack, "C-1", |record| {
        record
            .recipe
            .args
            .insert(construct_slabs::TOP_ARG.to_owned(), json!("damaged"));
    })
    .await;
    assert!(refusal_of(&stack, "R-1").await.is_none());
    assert_eq!(
        volume_of(&stack, "R-1").await,
        Volume::from_mm3(area * 3000)
    );
}

/// A plain ceiling caps a room only where its exposed face is above the room's base and below its
/// own top (3000 mm): at the base, or below it, it is not over the room (a height of nothing caps
/// nothing), one millimetre above the base it caps the room at that millimetre, and at the room's
/// own height or above it caps nothing.
#[tokio::test]
async fn a_plain_ceiling_caps_a_room_only_between_its_base_and_its_top() {
    let area = 3885 * 2885_i64;
    for (offset, height) in [
        ("-100 mm", 3000),
        ("0 mm", 3000),
        ("1 mm", 1),
        ("2999 mm", 2999),
        ("3000 mm", 3000),
        ("3001 mm", 3000),
    ] {
        let stack = with_defaults(true).await;
        stack
            .edit("room.place", place("R-1", 2000, 1500))
            .await
            .unwrap();
        stack
            .edit("ceiling.create", clicked("C-1", offset, 2000, 1500))
            .await
            .unwrap();
        assert_eq!(
            volume_of(&stack, "R-1").await,
            Volume::from_mm3(area * height),
            "a ceiling at {offset}"
        );
    }
}

/// One line of sketch mode as a command takes it, its ends in whole millimetres.
fn sketch_line(id: &str, from: (i64, i64), to: (i64, i64)) -> Value {
    json!({ "id": id, "from": [from.0.to_string(), from.1.to_string()],
            "to": [to.0.to_string(), to.1.to_string()] })
}

/// A ceiling drawn in sketch mode (piece A245; construct-standard 04, "Ceiling"): its loose lines
/// in any order and either way round make its outline as a floor's do, each side face named by
/// its line, and change it; a sketch that makes none is refused in the other program's own words
/// alone; lines with a boundary or a point are refused; nothing refused is written.
#[tokio::test]
async fn a_ceiling_is_made_and_changed_from_sketch_modes_loose_lines() {
    let stack = with_defaults(false).await;
    let square = json!([
        sketch_line("s-top", (0, 3000), (4000, 3000)),
        sketch_line("s-bottom", (0, 0), (4000, 0)),
        sketch_line("s-left", (0, 0), (0, 3000)),
        sketch_line("s-right", (4000, 3000), (4000, 0)),
    ]);
    let args = json!({ "element": "C-1", "type": PLASTER, "level": "L-g", "offset": "2700 mm",
                       "lines": square });
    stack.edit("ceiling.create", args).await.unwrap();
    assert_eq!(
        stack.bounds("C-1").await,
        Ok(([0, 0, -13], [4000, 3000, 0]))
    );
    assert_eq!(stack.built("C-1").await.elevation, Some(length_text(2713)));
    let BuiltResult::Shape { names, .. } = stack.built("C-1").await.result else {
        panic!("C-1 builds");
    };
    let mut sides: Vec<&str> = names
        .iter()
        .map(|n| n.role.as_str())
        .filter(|role| role.starts_with("side."))
        .collect();
    sides.sort_unstable();
    assert_eq!(
        sides,
        ["side.s-bottom", "side.s-left", "side.s-right", "side.s-top"]
    );

    let smaller = json!([
        sketch_line("t-1", (0, 0), (2000, 0)),
        sketch_line("t-2", (2000, 0), (2000, 2000)),
        sketch_line("t-3", (0, 2000), (2000, 2000)),
        sketch_line("t-4", (0, 2000), (0, 0)),
    ]);
    stack
        .edit(
            "ceiling.boundary",
            json!({ "element": "C-1", "lines": smaller }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("C-1").await,
        Ok(([0, 0, -13], [2000, 2000, 0]))
    );

    let before = stack.rows("piece").await;
    let open = json!([
        sketch_line("o-1", (0, 0), (2000, 0)),
        sketch_line("o-2", (2000, 0), (2000, 2000)),
    ]);
    let crossing = json!([
        sketch_line("x-1", (0, 0), (2000, 2000)),
        sketch_line("x-2", (2000, 0), (0, 2000)),
        sketch_line("x-3", (0, 0), (2000, 0)),
        sketch_line("x-4", (0, 2000), (2000, 2000)),
    ]);
    for (cmd, args, words) in [
        (
            "ceiling.create",
            json!({ "element": "C-2", "type": PLASTER, "level": "L-g", "lines": open }),
            "Lines must be in closed loops. The highlighted lines are open on one end.",
        ),
        (
            "ceiling.create",
            json!({ "element": "C-2", "type": PLASTER, "level": "L-g", "lines": [] }),
            "Sketch is empty.",
        ),
        (
            "ceiling.boundary",
            json!({ "element": "C-1", "lines": crossing }),
            "Lines cannot intersect each other. The highlighted lines currently intersect.",
        ),
        (
            "ceiling.create",
            json!({ "element": "C-2", "type": PLASTER, "level": "L-g", "lines": smaller,
                    "at": ["500", "500"] }),
            "A ceiling's outline is one of a boundary, a sketch's lines or a point in a room.",
        ),
        (
            "ceiling.boundary",
            json!({ "element": "C-1", "lines": smaller, "boundary": rect(0, 0, 1000, 1000) }),
            "A ceiling's outline is one of a boundary, a sketch's lines or a point in a room.",
        ),
    ] {
        assert_eq!(stack.edit(cmd, args).await.unwrap_err(), words);
    }
    assert_eq!(stack.rows("piece").await, before);
}

// ---- a ceiling's edges tied to its walls (piece A173) ----

/// A ceiling record's outer loop, each corner in grid steps, with its edge.
fn corners_of(record: &construct_model::element::Element) -> Vec<(String, i64, i64)> {
    let boundary = ceiling_boundary(&record.recipe).unwrap();
    boundary
        .corners(construct_slabs::Ring::Outer)
        .unwrap()
        .into_iter()
        .map(|(edge, p)| (edge.to_string(), p.x, p.y))
        .collect()
}

/// Its outer corners alone, in grid steps, as a sorted list.
fn points_of(record: &construct_model::element::Element) -> Vec<(i64, i64)> {
    let mut points: Vec<(i64, i64)> = corners_of(record)
        .into_iter()
        .map(|(_, x, y)| (x, y))
        .collect();
    points.sort_unstable();
    points
}

/// Tenths of a millimetre in grid steps (640 to the tenth).
const fn tenths(t: i64) -> i64 {
    t * 640
}

/// A length of grid steps that is a whole number of tenths of a millimetre, as typed.
fn typed(steps: i64) -> String {
    let t = steps / 640;
    format!("{}.{} mm", t / 10, t % 10)
}

/// The box's clicked ceiling's corners, its east side at `east` tenths of a millimetre.
fn box_corners(east: i64) -> Vec<(i64, i64)> {
    let (w, s, n) = (tenths(575), tenths(575), tenths(29_425));
    vec![(w, s), (w, n), (tenths(east), s), (tenths(east), n)]
}

/// The walls its edges are tied to, by edge.
fn tied_walls(record: &construct_model::element::Element) -> BTreeMap<String, String> {
    construct_slabs::ties_of(&record.recipe.args)
        .unwrap()
        .into_iter()
        .map(|(edge, tie)| (edge.to_string(), tie.wall.to_string()))
        .collect()
}

/// A ceiling placed by a click in the 4 m by 3 m box (its four 115 mm partitions on its edges) has
/// each of its four edges tied to the wall it runs along, on that wall's finish face toward the
/// room: its corners at 57.5 and 3942.5 across, 57.5 and 2942.5 up.
#[tokio::test]
async fn a_clicked_ceiling_has_each_edge_tied_to_its_wall() {
    let stack = with_defaults(true).await;
    stack
        .edit("ceiling.create", clicked("C-1", "2700 mm", 2000, 1500))
        .await
        .unwrap();
    let record = stack.record("C-1").await.unwrap();
    assert_eq!(points_of(&record), box_corners(39_425));
    let walls: BTreeSet<String> = tied_walls(&record).into_values().collect();
    assert_eq!(
        walls,
        ["W-e", "W-n", "W-s", "W-w"].map(str::to_owned).into()
    );
    // A sketched ceiling is tied to nothing.
    stack
        .edit(
            "ceiling.create",
            sketched("C-2", PLASTER, "2700 mm", rect(10_000, 10_000, 2000, 2000)),
        )
        .await
        .unwrap();
    assert!(tied_walls(&stack.record("C-2").await.unwrap()).is_empty());
}

/// The east wall moved 500 mm east: the clicked ceiling follows it in the same entry, its east edge
/// on the wall's inner face at 4442.5 and its north and south edges run on to meet it; one undo
/// puts both back. The sketched ceiling, tied to nothing, stays.
#[tokio::test]
async fn a_tied_ceiling_follows_its_wall_and_one_undo_takes_both_back() {
    let stack = with_defaults(true).await;
    stack
        .edit("ceiling.create", clicked("C-1", "2700 mm", 2000, 1500))
        .await
        .unwrap();
    stack
        .edit(
            "ceiling.create",
            sketched("C-2", PLASTER, "2700 mm", rect(10_000, 10_000, 2000, 2000)),
        )
        .await
        .unwrap();
    let sketched_before = stack.record("C-2").await.unwrap();
    stack
        .edit(
            "modify.move",
            json!({ "elements": ["W-e"], "by": ["500 mm", "0 mm"] }),
        )
        .await
        .unwrap();
    assert_eq!(
        points_of(&stack.record("C-1").await.unwrap()),
        box_corners(44_425)
    );
    assert_eq!(stack.record("C-2").await.unwrap(), sketched_before);
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(
        points_of(&stack.record("C-1").await.unwrap()),
        box_corners(39_425)
    );
}

/// The same, the ceiling made before the regenerator's cursor (found by the regenerator's list of
/// ceilings, not among the entries after the cursor): it follows its wall all the same.
#[tokio::test]
async fn a_tied_ceiling_the_regenerator_has_listed_follows_its_wall() {
    let stack = with_defaults(true).await;
    stack
        .edit("ceiling.create", clicked("C-1", "2700 mm", 2000, 1500))
        .await
        .unwrap();
    stack.regen.catch_up(&i("p")).await.unwrap();
    stack
        .edit(
            "modify.move",
            json!({ "elements": ["W-e"], "by": ["500 mm", "0 mm"] }),
        )
        .await
        .unwrap();
    assert_eq!(
        points_of(&stack.record("C-1").await.unwrap()),
        box_corners(44_425)
    );
}

/// A wall deleted unties its edge where it is: the ceiling's outline stays as it was, and the other
/// three edges keep their walls.
#[tokio::test]
async fn a_deleted_wall_unties_its_edge_where_it_is() {
    let stack = with_defaults(true).await;
    stack
        .edit("ceiling.create", clicked("C-1", "2700 mm", 2000, 1500))
        .await
        .unwrap();
    let before = stack.record("C-1").await.unwrap();
    stack
        .edit("element.delete", json!({ "element": "W-w" }))
        .await
        .unwrap();
    let after = stack.record("C-1").await.unwrap();
    assert_eq!(points_of(&after), points_of(&before));
    let walls: BTreeSet<String> = tied_walls(&after).into_values().collect();
    assert_eq!(walls, ["W-e", "W-n", "W-s"].map(str::to_owned).into());
}

/// An edge moved off its wall's face by hand (`ceiling.boundary`) is untied; the edges left on
/// their faces keep their ties, and a wall moved afterwards moves only the edge still tied to it.
#[tokio::test]
async fn an_edge_moved_off_its_wall_by_hand_is_untied() {
    let stack = with_defaults(true).await;
    stack
        .edit("ceiling.create", clicked("C-1", "2700 mm", 2000, 1500))
        .await
        .unwrap();
    let record = stack.record("C-1").await.unwrap();
    // The same corners, the east edge's two moved 300 mm in: its edge is off W-e's face.
    let corners: Vec<Value> = corners_of(&record)
        .into_iter()
        .map(|(id, x, y)| {
            let x = if x == tenths(39_425) {
                tenths(36_425)
            } else {
                x
            };
            json!({ "id": id, "at": [typed(x), typed(y)] })
        })
        .collect();
    stack
        .edit(
            "ceiling.boundary",
            json!({ "element": "C-1", "boundary": { "outer": corners } }),
        )
        .await
        .unwrap();
    let edited = stack.record("C-1").await.unwrap();
    let walls: BTreeSet<String> = tied_walls(&edited).into_values().collect();
    assert_eq!(walls, ["W-n", "W-s", "W-w"].map(str::to_owned).into());
    // W-e moved: nothing of the ceiling is tied to it any more.
    stack
        .edit(
            "modify.move",
            json!({ "elements": ["W-e"], "by": ["500 mm", "0 mm"] }),
        )
        .await
        .unwrap();
    assert_eq!(
        points_of(&stack.record("C-1").await.unwrap()),
        points_of(&edited)
    );
}

/// A floor's lines picked from the box's walls (Pick Walls: each on its wall's far side from the
/// floor, the exterior here, on its core's face, Extend into wall, offset 0: the partition's 90 mm
/// core faces 45 mm out, so x -45 and 4045, y -45 and 3045) are tied to their walls as sent; a line
/// sent with a tie but off its wall's face (the north line at 3000) is left untied. The east wall
/// moved 500 mm east takes the floor's east side to 4545 in the same entry.
#[tokio::test]
async fn a_floors_picked_lines_are_tied_while_on_their_faces_and_follow_their_walls() {
    let stack = with_defaults(true).await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    let tied =
        |wall: &str| json!({ "element": wall, "exterior": true, "core": true, "offset": "0 mm" });
    let line = |id: &str, from: [i64; 2], to: [i64; 2], wall: &str| {
        json!({ "id": id, "from": [format!("{} mm", from[0]), format!("{} mm", from[1])],
                "to": [format!("{} mm", to[0]), format!("{} mm", to[1])], "wall": tied(wall) })
    };
    let lines = json!([
        line("e-s", [-45, -45], [4045, -45], "W-s"),
        line("e-e", [4045, -45], [4045, 3000], "W-e"),
        line("e-n", [4045, 3000], [-45, 3000], "W-n"),
        line("e-w", [-45, 3000], [-45, -45], "W-w"),
    ]);
    stack
        .edit("floor.create", json!({ "element": "F-1", "type": "floor-concrete-200", "level": "L-g", "lines": lines }))
        .await
        .unwrap();
    let walls: BTreeSet<String> = tied_walls(&stack.record("F-1").await.unwrap())
        .into_values()
        .collect();
    assert_eq!(walls, ["W-e", "W-s", "W-w"].map(str::to_owned).into());
    assert_eq!(floor_xs(&stack).await, vec![tenths(-450), tenths(40_450)]);
    stack
        .edit(
            "modify.move",
            json!({ "elements": ["W-e"], "by": ["500 mm", "0 mm"] }),
        )
        .await
        .unwrap();
    assert_eq!(floor_xs(&stack).await, vec![tenths(-450), tenths(45_450)]);
}

/// The x of F-1's outer corners, each once, in grid steps.
async fn floor_xs(stack: &Stack) -> Vec<i64> {
    let floor = stack.record("F-1").await.unwrap();
    let mut xs: Vec<i64> = construct_slabs::boundary_of(&floor.recipe)
        .unwrap()
        .corners(construct_slabs::Ring::Outer)
        .unwrap()
        .into_iter()
        .map(|(_, p)| p.x)
        .collect();
    xs.sort_unstable();
    xs.dedup();
    xs
}
