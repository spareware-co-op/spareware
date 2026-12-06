//! Spot elevations and spot coordinates through the edit log, on the test store (CON-A9-F1-P2, job
//! 14.12): a spot on a sloped roof, a shape-edited roof, sloped glazing, a flat, sloped and
//! shape-edited floor, a floor's openings and shafts, and a stair's treads and landing, read from
//! the project datum and from a level; a spot coordinate read from the survey point as it moves
//! and turns, and the survey point's ID kept for it; a spot put in a section where the view looks;
//! every command and its refusals by name; what a spot reads worked out each time it is asked, its
//! record never written by a change of what it reads; the generic commands refused; a view that
//! holds spots kept, able to hold them and seeing them; spots with no shape; undo and redo of every
//! command; and the log replayed from empty.
//! Every expected value is worked by hand in the comment beside it.

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::indexing_slicing,
    clippy::needless_pass_by_value,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::spots::{self, SpotListing, SpotView};
use construct_api::cloud::survey::survey_point;
use construct_api::cloud::undo::{self, CANNOT, State};
use construct_api::cloud::{Access, ProjectCommands};
use construct_dimensions::SurveyPoint;
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{Project, Team};
use construct_params::{Length, Value as Param};
use construct_regen::regenerator::Regenerator;
use construct_regen::stand_in::Boxes;
use kit_core::Id;
use kit_ops::{Decider, Edit, Entry, Question};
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
        let regen = Regenerator::new(store.clone(), MemoryFiles::default(), geometry);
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

    /// A document with Ground at 0, Mezzanine at 1000 mm and First at 2700 mm; the plans `V-g` on
    /// Ground and `V-1` on First; the section `V-s` along `y = -1 m` from `x = 0` to `8 m` looking
    /// left, to `+y`; the section `V-n` along `y = 3 m` from `x = 0` to `8 m` looking right, to
    /// `-y`; the elevation `V-e` along `x = -1 m` from `y = 2 m` back to `0` looking left, to `+x`;
    /// and the drafting view `V-d`.
    async fn new() -> Self {
        let stack = Self::bare().await;
        let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
        stack.edit("model.add", args).await.unwrap();
        for (id, name, elevation) in [
            ("L-g", "Ground", "0"),
            ("L-m", "Mezzanine", "1000 mm"),
            ("L-1", "First", "2700 mm"),
        ] {
            let args = json!({ "level": id, "name": name, "elevation": elevation });
            stack.edit("level.create", args).await.unwrap();
        }
        for (id, level) in [("V-g", "L-g"), ("V-1", "L-1")] {
            let args = json!({ "view": id, "kind": "floor_plan", "name": id, "level": level });
            stack.edit("view.create", args).await.unwrap();
        }
        let cuts = [
            ("V-s", "section", "left", ["0", "-1 m"], ["8 m", "-1 m"]),
            ("V-n", "section", "right", ["0", "3 m"], ["8 m", "3 m"]),
            ("V-e", "elevation", "left", ["-1 m", "2 m"], ["-1 m", "0"]),
        ];
        for (id, kind, look, from, to) in cuts {
            let args = json!({ "view": id, "kind": kind, "name": id, "look": look,
                "depth": "10 m", "from": { "x": from[0], "y": from[1] },
                "to": { "x": to[0], "y": to[1] } });
            stack.edit("view.create", args).await.unwrap();
        }
        let args = json!({ "view": "V-d", "kind": "drafting", "name": "V-d" });
        stack.edit("view.create", args).await.unwrap();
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

    /// The log's entry `seq`.
    async fn entry(&self, seq: u64) -> Entry {
        let mut snapshot = self.store.snapshot().await.unwrap();
        read_log(&mut snapshot, &Scope::Project(i("p")), 0, seq)
            .await
            .unwrap()
            .into_iter()
            .find(|entry| entry.seq == seq)
            .unwrap()
    }

    /// Lets every claim run out.
    fn later(&self) {
        self.clock.0.fetch_add(CLAIM_MS + 1, Ordering::SeqCst);
    }

    async fn record(&self, id: &str) -> Element {
        let mut snapshot = self.store.snapshot().await.unwrap();
        construct_regen::parameters::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
            .await
            .unwrap()
            .unwrap()
            .1
    }

    /// Writes `record` over its piece behind the commands' back, as an older writer might have
    /// left it: its row under its own hash, and the piece's pointer to it.
    async fn put_record(&self, record: &Element) {
        let bytes = to_row(record).unwrap();
        let hash = i(&kit_ops::sha256_hex(&bytes));
        let mut txn = self.store.begin().await.unwrap();
        let row = kit_store::Place::Record {
            project: i("p"),
            hash: hash.clone(),
        };
        txn.put(row.key(), bytes).await.unwrap();
        let pointer = kit_store::Place::Piece {
            project: i("p"),
            document: i(DOCUMENT),
            piece: record.id.clone(),
        };
        txn.put(pointer.key(), to_row(&hash.as_str()).unwrap())
            .await
            .unwrap();
        txn.commit().await.unwrap();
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

    async fn listing(&self, view: &str) -> SpotListing {
        let mut snapshot = self.store.snapshot().await.unwrap();
        spots::listing(&mut snapshot, &i("p"), &i(DOCUMENT), &i(view))
            .await
            .unwrap()
            .unwrap()
            .unwrap()
    }

    async fn spot(&self, view: &str, id: &str) -> SpotView {
        self.listing(view)
            .await
            .spots
            .into_iter()
            .find(|s| s.id == id)
            .unwrap_or_else(|| panic!("no spot {id} in {view}"))
    }

    /// What the spot `id` of `view` shows.
    async fn text(&self, view: &str, id: &str) -> Vec<String> {
        self.spot(view, id).await.text
    }
}

fn mm(mm: i32) -> Length {
    Length::from_mm(mm)
}

fn stored(length: Length) -> String {
    Param::Length(length).stored()
}

fn p(x: &str, y: &str) -> Value {
    json!({ "x": x, "y": y })
}

fn corner(id: &str, x: i64, y: i64) -> Value {
    json!({ "id": id, "at": [x.to_string(), y.to_string()] })
}

fn rectangle(x: i64, y: i64) -> Value {
    json!({ "outer": [corner("r0", 0, 0), corner("r1", x, 0), corner("r2", x, y), corner("r3", 0, y)] })
}

/// An outline from `(x0, y0)` to `(x1, y1)` in whole millimetres, as `opening.draw` and
/// `shaft.create` take one.
fn outline(x0: i64, y0: i64, x1: i64, y1: i64) -> Value {
    let (x0, y0, x1, y1) = (
        x0.to_string(),
        y0.to_string(),
        x1.to_string(),
        y1.to_string(),
    );
    json!([[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

fn one(text: &str) -> Vec<String> {
    vec![text.to_owned()]
}

fn two(north: &str, east: &str) -> Vec<String> {
    vec![north.to_owned(), east.to_owned()]
}

/// A spot elevation `id` in `view` on `host` at `(x, y)`, read from `level` (none: the datum).
fn elevation(id: &str, view: &str, host: &str, x: &str, y: &str, level: Option<&str>) -> Value {
    let mut args =
        json!({ "spot": id, "kind": "elevation", "view": view, "host": host, "at": p(x, y) });
    if let Some(level) = level {
        args["level"] = json!(level);
    }
    args
}

/// A spot of `kind` in the section or elevation `view` on `host`, `across` its drawing.
fn across(id: &str, kind: &str, view: &str, host: &str, across: &str) -> Value {
    json!({ "spot": id, "kind": kind, "view": view, "host": host, "across": across })
}

const CONCRETE: &str = "roof-concrete-200-insulated";
const SCREED: &str = "floor-concrete-150-screed-50";

/// The stair `S-1` from Ground to First (2700 mm), from (0, 0) along `+x`, 1000 mm wide: 15 risers
/// of 180 mm and goings of 280 mm, a first run of 8 risers (7 treads, 1960 mm), a landing 1000 mm
/// long, and a second run of 7 (6 treads, 1680 mm). Tread `k` of the first run is `180 k` mm high,
/// from `x = 280 (k - 1)` to `280 k`; the landing is 1440 mm high from `x = 1960` to `2960`; tread
/// `k` of the second run is `1440 + 180 k` mm high from `x = 2960 + 280 (k - 1)`.
async fn with_stair(stack: &Stack) {
    let args = json!({ "element": "S-1", "level": "L-g", "top": "L-1", "start": ["0", "0"],
        "runs": [{}, {}], "landings": [{ "length": "1000 mm", "turn": "straight" }] });
    stack.edit("stair.create", args).await.unwrap();
}

// ---------------------------------------------------------------------------------------------
// What a spot elevation reads

/// A mono-pitch roof rising 3 in 4 from its edge along `y = 0`, of 300 mm of layers (100 mm of
/// insulation on 200 mm of concrete), on First (2700 mm): its top face is the layers' thickness
/// measured square to the slope above its eaves, 300 x 5/4 = 375 mm upright, and rises 3/4 of the
/// way along `y`. At (4 m, 2 m) that is 2700 + 375 + 1500 = 4575 mm above the datum and 1875 mm
/// above First. First raised to 3 m lifts the roof and the datum's reading with it; First's own
/// stays. Neither spot's record is written by any of it.
#[tokio::test]
async fn a_spot_elevation_reads_a_sloped_roof_from_the_datum_and_from_a_level() {
    let stack = Stack::new().await;
    stack.edit("roof.defaults", json!({})).await.unwrap();
    let roof = json!({ "element": "R-1", "type": CONCRETE, "level": "L-1",
        "footprint": rectangle(8000, 6000), "form": "mono", "pitch": "3:4" });
    stack.edit("roof.create", roof).await.unwrap();
    stack
        .edit(
            "spot.create",
            elevation("SE-1", "V-1", "R-1", "4 m", "2 m", None),
        )
        .await
        .unwrap();
    stack
        .edit(
            "spot.create",
            elevation("SE-2", "V-1", "R-1", "4 m", "2 m", Some("L-1")),
        )
        .await
        .unwrap();
    let datum = stack.spot("V-1", "SE-1").await;
    assert_eq!(datum.text, one("+4575 mm"));
    assert!(datum.exact);
    assert_eq!(datum.height, Some(stored(mm(4575))));
    assert_eq!(datum.level, None);
    assert_eq!(datum.kind, "elevation");
    assert_eq!(datum.host, "R-1");
    assert_eq!(datum.at.x, stored(mm(4000)));
    assert_eq!(datum.at.y, stored(mm(2000)));
    // In a plan it is drawn at its point, and has no place across a drawing.
    assert_eq!(datum.place, Some(datum.at.clone()));
    assert_eq!(datum.across, None);
    assert_eq!(datum.warnings, Vec::new());
    let level = stack.spot("V-1", "SE-2").await;
    assert_eq!(level.text, one("+1875 mm"));
    assert_eq!(level.level.as_deref(), Some("L-1"));
    // The roof's low eaves: its layers alone, 375 mm over First.
    stack
        .edit(
            "spot.create",
            elevation("SE-3", "V-1", "R-1", "8 m", "0", None),
        )
        .await
        .unwrap();
    assert_eq!(stack.text("V-1", "SE-3").await, one("+3075 mm"));

    let record = stack.record("SE-1").await;
    stack
        .edit(
            "level.elevation",
            json!({ "level": "L-1", "elevation": "3 m" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.text("V-1", "SE-1").await, one("+4875 mm"));
    assert_eq!(stack.text("V-1", "SE-2").await, one("+1875 mm"));
    // Steeper: 4 in 3 (5/3 the layers' thickness upright: 500 mm), rising 2667 mm in 2 m: the
    // height is a third of a step off the grid, so the nearest step, said to be so.
    stack
        .edit("roof.pitch", json!({ "element": "R-1", "pitch": "4:3" }))
        .await
        .unwrap();
    let steep = stack.spot("V-1", "SE-1").await;
    assert!(!steep.exact);
    // 3000 + 500 + 2000 x 4/3 = 6166.67 mm: 39,466,666.67 steps, the nearest 39,466,667.
    assert_eq!(steep.height, Some(stored(Length::from_steps(39_466_667))));
    // The spot's record was not written by any of it.
    assert_eq!(stack.record("SE-1").await, record);
}

/// A flat roof of 300 mm of layers on First (2700 mm), 4 m by 3 m, lowered 30 mm at an outlet in
/// its middle: its top is four triangles, 300 mm over its base at the corners and 270 mm at the
/// outlet. Halfway from the left edge to the outlet, (1 m, 1.5 m), it is 285 mm: 2985 mm.
#[tokio::test]
async fn a_spot_elevation_reads_a_shape_edited_roof() {
    let stack = Stack::new().await;
    stack.edit("roof.defaults", json!({})).await.unwrap();
    let roof = json!({ "element": "R-2", "type": CONCRETE, "level": "L-1",
        "footprint": rectangle(4000, 3000), "form": "flat" });
    stack.edit("roof.create", roof).await.unwrap();
    stack
        .edit(
            "spot.create",
            elevation("SE-1", "V-1", "R-2", "1 m", "1500", None),
        )
        .await
        .unwrap();
    assert_eq!(stack.text("V-1", "SE-1").await, one("+3000 mm"));
    let outlet =
        json!({ "element": "R-2", "point": "w", "at": ["2 m", "1500"], "height": "-30 mm" });
    stack.edit("roof.shape.point", outlet).await.unwrap();
    assert_eq!(stack.text("V-1", "SE-1").await, one("+2985 mm"));
    stack
        .edit(
            "spot.create",
            elevation("SE-2", "V-1", "R-2", "2 m", "1500", None),
        )
        .await
        .unwrap();
    assert_eq!(stack.text("V-1", "SE-2").await, one("+2970 mm"));
}

/// Sloped glazing, a roof of a sloped glazing type (which has no layers), is read on the face its
/// grid is laid on: the lean-to on First (2700 mm), 6 m by 4 m, rising 3 in 4 from its eaves along
/// `y = 0`. At (3 m, 2 m) that face has risen 1500 mm: +4200 mm from the datum, +1500 mm from
/// First.
#[tokio::test]
async fn a_spot_elevation_reads_sloped_glazing_on_the_face_it_is_laid_on() {
    let stack = Stack::new().await;
    stack
        .edit("curtain.defaults", json!({ "sloped": true }))
        .await
        .unwrap();
    let roof = json!({ "element": "R-g", "type": "glazing-1200", "level": "L-1",
        "footprint": rectangle(6000, 4000), "form": "mono", "pitch": "3:4", "eaves": ["r0"] });
    stack.edit("roof.create", roof).await.unwrap();
    for (id, level) in [("SE-1", None), ("SE-2", Some("L-1"))] {
        stack
            .edit(
                "spot.create",
                elevation(id, "V-1", "R-g", "3 m", "2 m", level),
            )
            .await
            .unwrap();
    }
    assert_eq!(stack.text("V-1", "SE-1").await, one("+4200 mm"));
    assert_eq!(stack.text("V-1", "SE-2").await, one("+1500 mm"));
}

/// A floor of First (2700 mm), 4 m by 3 m: flat, its top at First; sloped by an arrow falling 40 mm
/// along `x` over 4 m, 30 mm lower at `x = 3 m`; then flat again with a waste 20 mm down at its
/// middle, 10 mm down halfway to it from the left edge.
#[tokio::test]
async fn a_spot_elevation_reads_a_flat_a_sloped_and_a_shape_edited_floor() {
    let stack = Stack::new().await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    let floor = json!({ "element": "F-1", "type": SCREED, "level": "L-1",
        "boundary": rectangle(4000, 3000) });
    stack.edit("floor.create", floor).await.unwrap();
    stack
        .edit(
            "spot.create",
            elevation("SE-1", "V-1", "F-1", "3 m", "1 m", None),
        )
        .await
        .unwrap();
    stack
        .edit(
            "spot.create",
            elevation("SE-2", "V-1", "F-1", "1 m", "1500", None),
        )
        .await
        .unwrap();
    assert_eq!(stack.text("V-1", "SE-1").await, one("+2700 mm"));
    let fall = json!({ "element": "F-1", "slope": { "tail": ["0", "0"], "head": ["4000", "0"],
                                                     "at_tail": "0", "at_head": "-40 mm" } });
    stack.edit("floor.slope", fall).await.unwrap();
    assert_eq!(stack.text("V-1", "SE-1").await, one("+2670 mm"));
    assert_eq!(stack.text("V-1", "SE-2").await, one("+2690 mm"));
    stack
        .edit("floor.slope.clear", json!({ "element": "F-1" }))
        .await
        .unwrap();
    let waste =
        json!({ "element": "F-1", "point": "w", "at": ["2 m", "1500"], "height": "-20 mm" });
    stack.edit("floor.shape.point", waste).await.unwrap();
    assert_eq!(stack.text("V-1", "SE-2").await, one("+2690 mm"));
    // Three quarters of the way from the right edge's middle to the waste: 15 mm down.
    stack
        .edit(
            "spot.move",
            json!({ "spot": "SE-2", "at": p("2500", "1500") }),
        )
        .await
        .unwrap();
    assert_eq!(stack.text("V-1", "SE-2").await, one("+2685 mm"));
}

/// A floor's openings and the shafts through it are holes in its top, as in its area and its
/// drawing: the flat floor on First (2700 mm), 4 m by 3 m. A spot at (3 m, 2 m) reads +2700 mm
/// until an opening is drawn under it, from (2500, 1500) to (3500, 2500): then it shows nothing
/// and says it is over no part of the floor. A new spot there is refused; one on the opening's
/// edge stands. A shaft from Ground to 500 mm over First, from (500, 500) to (1500, 1500), cuts it
/// the same way until it is deleted. The floor moved 1 m along `x` takes its opening with it, to
/// (3500, 1500) .. (4500, 2500): the first spot reads again, and the opening's new place is
/// refused.
#[tokio::test]
async fn a_floor_s_openings_and_the_shafts_through_it_are_holes_in_its_top() {
    let stack = Stack::new().await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    let floor = json!({ "element": "F-1", "type": SCREED, "level": "L-1",
        "boundary": rectangle(4000, 3000) });
    stack.edit("floor.create", floor).await.unwrap();
    let on_floor = |id: &str, x: &str, y: &str| elevation(id, "V-1", "F-1", x, y, None);
    let over_none = "The point is over no part of F-1.";
    stack
        .edit("spot.create", on_floor("SE-1", "3 m", "2 m"))
        .await
        .unwrap();
    assert_eq!(stack.text("V-1", "SE-1").await, one("+2700 mm"));
    let opening = json!({ "element": "H-1", "host": "F-1",
        "outline": outline(2500, 1500, 3500, 2500) });
    stack.edit("opening.draw", opening).await.unwrap();
    let cut = stack.spot("V-1", "SE-1").await;
    assert_eq!(cut.text, Vec::<String>::new());
    assert_eq!(cut.height, None);
    assert_eq!(cut.warnings.len(), 1);
    assert_eq!(cut.warnings[0].kind, "spot.off_host");
    assert_eq!(
        stack
            .edit("spot.create", on_floor("SE-2", "3 m", "2 m"))
            .await
            .unwrap_err(),
        over_none
    );
    stack
        .edit("spot.create", on_floor("SE-2", "2500", "2 m"))
        .await
        .unwrap();
    assert_eq!(stack.text("V-1", "SE-2").await, one("+2700 mm"));

    let shaft = json!({ "element": "K-1", "outline": outline(500, 500, 1500, 1500),
        "level": "L-g", "top": "L-1", "top_offset": "500 mm" });
    stack.edit("shaft.create", shaft).await.unwrap();
    assert_eq!(
        stack
            .edit("spot.create", on_floor("SE-3", "1 m", "1 m"))
            .await
            .unwrap_err(),
        over_none
    );
    stack
        .edit("shaft.delete", json!({ "element": "K-1" }))
        .await
        .unwrap();
    stack
        .edit("spot.create", on_floor("SE-3", "1 m", "1 m"))
        .await
        .unwrap();

    let at = stack.record("F-1").await.placement;
    let moved = json!({ "element": "F-1",
        "placement": { "x": at.x + 1000, "y": at.y, "z": at.z } });
    stack.edit("element.move", moved).await.unwrap();
    assert_eq!(stack.text("V-1", "SE-1").await, one("+2700 mm"));
    assert_eq!(
        stack
            .edit("spot.create", on_floor("SE-4", "4 m", "2 m"))
            .await
            .unwrap_err(),
        over_none
    );
}

/// A floor lifted by its placement (`element.move` with a z) is drawn that much higher (its body
/// stands at its placement's z and its base), and its spots read it there: the flat floor on First
/// (2700 mm) lifted 300 mm reads +3000 mm, in the plan and where a section stands its spot; let
/// down again, +2700 mm.
#[tokio::test]
async fn a_spot_reads_its_host_where_its_placement_lifts_it() {
    let stack = Stack::new().await;
    stack.edit("floor.defaults", json!({})).await.unwrap();
    let floor = json!({ "element": "F-1", "type": SCREED, "level": "L-1",
        "boundary": rectangle(4000, 3000) });
    stack.edit("floor.create", floor).await.unwrap();
    stack
        .edit(
            "spot.create",
            elevation("SE-1", "V-1", "F-1", "3 m", "1 m", None),
        )
        .await
        .unwrap();
    assert_eq!(stack.text("V-1", "SE-1").await, one("+2700 mm"));
    let at = stack.record("F-1").await.placement;
    let lifted = json!({ "element": "F-1",
        "placement": { "x": at.x, "y": at.y, "z": at.z + 300 } });
    stack.edit("element.move", lifted).await.unwrap();
    assert_eq!(stack.text("V-1", "SE-1").await, one("+3000 mm"));
    // The section along y = -1 m looks along +y: 1 m across it, the floor's edge is at (1 m, 0).
    stack
        .edit(
            "spot.create",
            across("SE-s", "elevation", "V-s", "F-1", "1 m"),
        )
        .await
        .unwrap();
    let cut = stack.spot("V-s", "SE-s").await;
    assert_eq!(cut.place.unwrap().y, stored(mm(3000)));
    assert_eq!(cut.text, one("+3000 mm"));
    let down = json!({ "element": "F-1", "placement": { "x": at.x, "y": at.y, "z": at.z } });
    stack.edit("element.move", down).await.unwrap();
    assert_eq!(stack.text("V-1", "SE-1").await, one("+2700 mm"));
}

/// The stair's treads and landing, read from the datum, from First and from the mezzanine; the
/// riser between two treads reads the higher. The mezzanine moved: its reading follows; a spot
/// set to read the datum again, and then First.
#[tokio::test]
async fn a_spot_elevation_reads_a_stair_landing_and_treads_against_a_level_and_the_datum() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    let spots = [
        // Tread 1 of the first run.
        ("SE-1", "140", None, "+180 mm"),
        // The riser between treads 1 and 2: the higher tread.
        ("SE-2", "280", None, "+360 mm"),
        // Tread 6 of the first run.
        ("SE-3", "1500", None, "+1080 mm"),
        // The landing.
        ("SE-4", "2500", None, "+1440 mm"),
        ("SE-5", "2500", Some("L-1"), "-1260 mm"),
        ("SE-6", "2500", Some("L-m"), "+440 mm"),
        // The landing's near edge, over the first run's last tread too: the landing.
        ("SE-7", "1960", None, "+1440 mm"),
        // Tread 1 of the second run.
        ("SE-8", "3100", None, "+1620 mm"),
        // The second run's last tread, under First: a minus sign.
        ("SE-9", "4640", Some("L-1"), "-180 mm"),
    ];
    for (id, x, level, _) in spots {
        stack
            .edit("spot.create", elevation(id, "V-g", "S-1", x, "500", level))
            .await
            .unwrap_or_else(|why| panic!("{id}: {why}"));
    }
    for (id, _, _, shown) in spots {
        assert_eq!(stack.text("V-g", id).await, one(shown), "{id}");
    }
    // The second run's last tread is at 1440 + 6 x 180 = 2520 mm.
    stack
        .edit("spot.level", json!({ "spot": "SE-9", "level": null }))
        .await
        .unwrap();
    assert_eq!(stack.text("V-g", "SE-9").await, one("+2520 mm"));
    let record = stack.record("SE-6").await;
    stack
        .edit(
            "level.elevation",
            json!({ "level": "L-m", "elevation": "1200 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.text("V-g", "SE-6").await, one("+240 mm"));
    assert_eq!(stack.record("SE-6").await, record);
    stack
        .edit("spot.level", json!({ "spot": "SE-6", "level": null }))
        .await
        .unwrap();
    assert_eq!(stack.text("V-g", "SE-6").await, one("+1440 mm"));
    assert_eq!(stack.spot("V-g", "SE-6").await.level, None);
    stack
        .edit("spot.level", json!({ "spot": "SE-6", "level": "L-1" }))
        .await
        .unwrap();
    assert_eq!(stack.text("V-g", "SE-6").await, one("-1260 mm"));
    // Read from a level at the landing's own height: zero.
    stack
        .edit(
            "level.elevation",
            json!({ "level": "L-m", "elevation": "1440 mm" }),
        )
        .await
        .unwrap();
    stack
        .edit("spot.level", json!({ "spot": "SE-6", "level": "L-m" }))
        .await
        .unwrap();
    assert_eq!(stack.text("V-g", "SE-6").await, one("0 mm"));
}

// ---------------------------------------------------------------------------------------------
// What a spot coordinate reads

/// A spot coordinate on the stair's first tread at (140 mm, 500 mm). With no survey point set it
/// reads the plan's own `y` and `x`. The survey point at the origin, 5000 km north and 2000 km
/// east (typed in metres: a length has no kilometres): those added. Moved 1 m along `x`: 1 m less east. True north turned a quarter
/// anticlockwise (along the plan's `-x`): the point, 860 mm along `-x` and 500 mm along `+y` from
/// the survey point, is 860 mm north and 500 mm east of it. The spot's record is never written.
#[tokio::test]
async fn a_spot_coordinate_reads_from_the_survey_point_and_follows_it() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    let args = json!({ "spot": "SC-1", "kind": "coordinate", "view": "V-g", "host": "S-1",
                       "at": p("140", "500") });
    stack.edit("spot.create", args).await.unwrap();
    let record = stack.record("SC-1").await;
    let first = stack.spot("V-g", "SC-1").await;
    assert_eq!(first.text, two("N 500 mm", "E 140 mm"));
    assert!(first.exact);
    assert_eq!(first.kind, "coordinate");
    // Its height is still known: where a section shows it.
    assert_eq!(first.height, Some(stored(mm(180))));
    let unset = stack.listing("V-g").await.survey;
    assert!(!unset.set);
    assert_eq!(unset.north, stored(mm(0)));

    let survey = |x: &str, angle: &str| json!({ "at": p(x, "0"), "north": "5000000 m", "east": "2000000 m", "angle": angle });
    stack.edit("spot.survey", survey("0", "0")).await.unwrap();
    assert_eq!(
        stack.text("V-g", "SC-1").await,
        two("N 5000000500 mm", "E 2000000140 mm")
    );
    let set = stack.listing("V-g").await.survey;
    assert!(set.set);
    assert_eq!(
        set.north,
        stored(Length::checked_from_mm(5_000_000_000).unwrap())
    );
    assert_eq!(set.east, stored(Length::from_mm(2_000_000_000)));
    stack.edit("spot.survey", survey("1 m", "0")).await.unwrap();
    assert_eq!(
        stack.text("V-g", "SC-1").await,
        two("N 5000000500 mm", "E 1999999140 mm")
    );
    stack
        .edit("spot.survey", survey("1 m", "90°"))
        .await
        .unwrap();
    assert_eq!(
        stack.text("V-g", "SC-1").await,
        two("N 5000000860 mm", "E 2000000500 mm")
    );
    let turned = stack.listing("V-g").await.survey;
    assert_eq!(turned.at.x, stored(mm(1000)));
    assert_eq!(turned.angle, "angle:810000000");
    // The same survey point again writes nothing.
    let before = stack.rows("piece").await;
    stack
        .edit("spot.survey", survey("1 m", "90°"))
        .await
        .unwrap();
    assert_eq!(stack.rows("piece").await, before);
    assert_eq!(stack.record("SC-1").await, record);
    assert_eq!(stack.record("survey-point").await.kind, "spot.survey");
}

/// The survey point's ID is its own. A level made with it first is not written over by
/// `spot.survey`, which says what holds the ID, and is read as no survey point; with the level
/// gone, neither `spot.create` nor `element.create` may take it, and the survey point is set and
/// read back.
#[tokio::test]
async fn the_survey_point_s_id_is_kept_for_it() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    let odd = json!({ "level": "survey-point", "name": "Odd", "elevation": "5 m" });
    stack.edit("level.create", odd).await.unwrap();
    let level = stack.record("survey-point").await;
    let survey = json!({ "at": p("0", "0"), "north": "0", "east": "0", "angle": "0" });
    assert_eq!(
        stack.edit("spot.survey", survey.clone()).await.unwrap_err(),
        format!(
            "The ID survey-point is the survey point's, but a {} holds it: delete that first.",
            level.kind
        )
    );
    assert_eq!(stack.record("survey-point").await, level);
    let mut snapshot = stack.store.snapshot().await.unwrap();
    assert_eq!(
        survey_point(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap(),
        Ok(None)
    );
    stack
        .edit("level.delete", json!({ "level": "survey-point" }))
        .await
        .unwrap();
    let kept = "The ID survey-point is kept for the survey point (spot.survey).";
    let spot = elevation("survey-point", "V-g", "S-1", "140", "500", None);
    assert_eq!(stack.edit("spot.create", spot).await.unwrap_err(), kept);
    let block = json!({ "element": "survey-point", "kind": "block", "level": 0,
                        "placement": { "x": 0, "y": 0, "z": 0 },
                        "recipe": { "owner": "construct", "schema": 1, "op": "block",
                                    "op_version": 1,
                                    "args": { "width": 900, "depth": 900, "height": 900 } } });
    assert_eq!(stack.edit("element.create", block).await.unwrap_err(), kept);
    assert!(!stack.exists("survey-point").await);
    stack.edit("spot.survey", survey).await.unwrap();
    assert_eq!(stack.record("survey-point").await.kind, "spot.survey");
    let set = SurveyPoint::from_record(&stack.record("survey-point").await).unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    assert_eq!(
        survey_point(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap(),
        Ok(Some(set))
    );
}

// ---------------------------------------------------------------------------------------------
// A spot in a section or an elevation

/// The section `V-s` runs along `y = -1 m` looking to `+y`: its drawing's x is the model's `x`. A
/// spot put 140 mm across stands on the first point of the stair behind it, (140 mm, 0), the
/// first tread's front edge, and is drawn at x = 140 mm, 180 mm up. The section `V-n` runs along
/// `y = 3 m` looking to `-y`, its drawing's right the model's `-x`: its x is the model's `-x`, so a
/// place of -2500 mm is `x = 2500`, and the first point of the stair from `y = 3 m` down is
/// (2500 mm, 1000 mm), the landing's far side, 1440 mm up. The elevation `V-e` runs along
/// `x = -1 m` from `y = 2 m` to 0 looking to `+x`: its drawing's x is the model's `-y`, so a place
/// of -500 mm is `y = 500`, and the stair's first point from `x = -1 m` on is its first riser,
/// (0, 500 mm), at the first tread's height.
#[tokio::test]
async fn a_spot_in_a_section_stands_on_the_first_point_behind_its_place() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    stack
        .edit(
            "spot.create",
            across("SE-s", "elevation", "V-s", "S-1", "140 mm"),
        )
        .await
        .unwrap();
    let cut = stack.spot("V-s", "SE-s").await;
    assert_eq!(cut.at.x, stored(mm(140)));
    assert_eq!(cut.at.y, stored(mm(0)));
    let place = cut.place.unwrap();
    assert_eq!(place.x, stored(mm(140)));
    assert_eq!(place.y, stored(mm(180)));
    assert_eq!(cut.text, one("+180 mm"));
    stack
        .edit(
            "spot.create",
            across("SE-n", "elevation", "V-n", "S-1", "-2500 mm"),
        )
        .await
        .unwrap();
    let back = stack.spot("V-n", "SE-n").await;
    assert_eq!(back.at.x, stored(mm(2500)));
    assert_eq!(back.at.y, stored(mm(1000)));
    let place = back.place.unwrap();
    assert_eq!(place.x, stored(mm(-2500)));
    assert_eq!(place.y, stored(mm(1440)));
    assert_eq!(back.across, Some(place.x));
    stack
        .edit(
            "spot.create",
            across("SC-e", "coordinate", "V-e", "S-1", "-500 mm"),
        )
        .await
        .unwrap();
    let side = stack.spot("V-e", "SC-e").await;
    assert_eq!(side.at.x, stored(mm(0)));
    assert_eq!(side.at.y, stored(mm(500)));
    assert_eq!(side.text, two("N 500 mm", "E 0 mm"));
    let place = side.place.unwrap();
    assert_eq!(place.x, stored(mm(-500)));
    assert_eq!(place.y, stored(mm(180)));
    // A section lists its own spots only; a plan does not list them.
    assert_eq!(stack.listing("V-s").await.spots.len(), 1);
    assert_eq!(stack.listing("V-g").await.spots, Vec::new());
    assert_eq!(stack.listing("V-s").await.view_kind, "section");
    assert_eq!(stack.listing("V-s").await.refusal, None);

    // At either end of the line: allowed. At 0 the first point is the first riser's foot, which
    // reads the first tread; at 8 m nothing of the stair is behind.
    stack
        .edit("spot.move", json!({ "spot": "SE-s", "across": "0" }))
        .await
        .unwrap();
    assert_eq!(stack.spot("V-s", "SE-s").await.at.x, stored(mm(0)));
    assert_eq!(
        stack
            .edit("spot.move", json!({ "spot": "SE-s", "across": "8 m" }))
            .await
            .unwrap_err(),
        "No part of S-1 is behind that place, as far as the section sees."
    );
    for beyond in ["-1 mm", "8001 mm"] {
        assert_eq!(
            stack
                .edit("spot.move", json!({ "spot": "SE-s", "across": beyond }))
                .await
                .unwrap_err(),
            "The place is beyond the ends of the section's line.",
            "{beyond}"
        );
    }
    // The second run's top end.
    stack
        .edit("spot.move", json!({ "spot": "SE-s", "across": "4640 mm" }))
        .await
        .unwrap();
    assert_eq!(stack.text("V-s", "SE-s").await, one("+2520 mm"));
    // A section that would see only 1900 mm from y = 3 m would no longer see SE-n, 2000 mm from
    // it: refused, naming it. With SE-n deleted it may, and then does not reach the stair.
    let near = json!({ "view": "V-n", "depth": "1900 mm" });
    assert_eq!(
        stack.edit("view.set", near.clone()).await.unwrap_err(),
        "The view V-n holds the spots SE-n, which it would not see after this: they would stand \
         behind its line, past an end of it or beyond its depth. Delete them with spot.delete \
         first."
    );
    stack
        .edit("spot.delete", json!({ "spot": "SE-n" }))
        .await
        .unwrap();
    stack.edit("view.set", near).await.unwrap();
    assert_eq!(
        stack
            .edit(
                "spot.create",
                across("SE-x", "elevation", "V-n", "S-1", "-2500 mm")
            )
            .await
            .unwrap_err(),
        "No part of S-1 is behind that place, as far as the section sees."
    );
    let near = json!({ "view": "V-n", "depth": "2 m" });
    stack.edit("view.set", near).await.unwrap();
    stack
        .edit(
            "spot.create",
            across("SE-x", "elevation", "V-n", "S-1", "-2500 mm"),
        )
        .await
        .unwrap();
}

// ---------------------------------------------------------------------------------------------
// Refusals

#[tokio::test]
async fn every_spot_command_refuses_what_it_cannot_do_by_name() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    stack
        .edit(
            "spot.create",
            elevation("SE-1", "V-g", "S-1", "140", "500", None),
        )
        .await
        .unwrap();
    let coordinate = json!({ "spot": "SC-1", "kind": "coordinate", "view": "V-g", "host": "S-1",
                             "at": p("140", "500") });
    stack.edit("spot.create", coordinate).await.unwrap();
    let refused = [
        (
            "spot.create",
            elevation("SE-2", "V-x", "S-1", "140", "500", None),
            "There is no view V-x in this model.",
        ),
        (
            "spot.create",
            elevation("SE-2", "V-d", "S-1", "140", "500", None),
            "The view V-d is a drafting: a spot is placed in a plan, a section or an elevation.",
        ),
        (
            "spot.create",
            elevation("SE-2", "V-g", "L-1", "140", "500", None),
            "L-1 is a level: a spot stands on a floor, a roof or a stair.",
        ),
        (
            "spot.create",
            elevation("SE-2", "V-g", "NOPE", "140", "500", None),
            "There is no floor, roof or stair NOPE in this model.",
        ),
        (
            "spot.create",
            elevation("SE-1", "V-g", "S-1", "140", "500", None),
            "That element already exists.",
        ),
        (
            "spot.create",
            elevation("SE-2", "V-g", "S-1", "6 m", "500", None),
            "The point is over no part of S-1.",
        ),
        (
            "spot.create",
            elevation("SE-2", "V-g", "S-1", "140", "500", Some("L-9")),
            "There is no level L-9 in this model.",
        ),
        (
            "spot.create",
            json!({ "spot": "SE-2", "kind": "slope", "view": "V-g", "host": "S-1",
                    "at": p("0", "0") }),
            "\"slope\" is not a kind of spot: elevation or coordinate.",
        ),
        (
            "spot.create",
            json!({ "spot": "SC-2", "kind": "coordinate", "view": "V-g", "host": "S-1",
                    "at": p("140", "500"), "level": "L-1" }),
            "A spot coordinate reads north and east, not a height from a level.",
        ),
        (
            "spot.create",
            json!({ "spot": "SE-2", "kind": "elevation", "view": "V-g", "host": "S-1",
                    "across": "1 m" }),
            "A spot in a plan is placed at a point, `at`, not `across` a drawing.",
        ),
        (
            "spot.create",
            json!({ "spot": "SE-2", "kind": "elevation", "view": "V-s", "host": "S-1",
                    "at": p("140", "500") }),
            "A spot in a section is placed `across` its drawing, not at a point in plan.",
        ),
        (
            "spot.create",
            json!({ "spot": "SE-2", "kind": "elevation", "view": "V-g", "host": "S-1" }),
            "This command needs a point, `at`.",
        ),
        (
            "spot.create",
            json!({ "spot": "SE-2", "kind": "elevation", "view": "V-s", "host": "S-1" }),
            "This command needs a place `across` the drawing.",
        ),
        (
            "spot.create",
            json!({ "spot": "SE-2", "view": "V-g", "host": "S-1", "at": p("0", "0") }),
            "This command needs a kind (elevation or coordinate).",
        ),
        (
            "spot.create",
            json!({ "spot": "SE-2", "kind": "elevation", "view": "V-g", "at": p("0", "0") }),
            "This command needs a host (a floor, a roof or a stair).",
        ),
        (
            "spot.create",
            json!({ "spot": "SE-2", "kind": "elevation", "host": "S-1", "at": p("0", "0") }),
            "This command needs a view.",
        ),
        (
            "spot.create",
            json!({ "kind": "elevation", "view": "V-g", "host": "S-1", "at": p("0", "0") }),
            "This command needs a spot (the new ID).",
        ),
        (
            "spot.create",
            elevation("SE-2", "V-g", "S-1", "140", "500", Some("level one")),
            "\"level one\" is not a level's ID.",
        ),
        (
            "spot.create",
            json!({ "spot": "SE-2", "kind": "elevation", "view": "V-g", "host": "S-1",
                    "at": p("140", "500"), "level": 3 }),
            "A level is named by its ID, or null for the project datum.",
        ),
        (
            "spot.move",
            json!({ "spot": "SE-1", "at": p("6 m", "500") }),
            "The point is over no part of S-1.",
        ),
        (
            "spot.move",
            json!({ "spot": "NOPE", "at": p("0", "0") }),
            "There is no spot NOPE in this model.",
        ),
        (
            "spot.move",
            json!({ "at": p("0", "0") }),
            "This command needs a spot.",
        ),
        (
            "spot.level",
            json!({ "spot": "SC-1", "level": "L-1" }),
            "A spot coordinate reads north and east, not a height from a level.",
        ),
        (
            "spot.level",
            json!({ "spot": "SE-1" }),
            "This command needs a level (its ID, or null for the project datum).",
        ),
        (
            "spot.level",
            json!({ "spot": "SE-1", "level": "L-9" }),
            "There is no level L-9 in this model.",
        ),
        (
            "spot.level",
            json!({ "spot": "NOPE", "level": null }),
            "There is no spot NOPE in this model.",
        ),
        (
            "spot.delete",
            json!({ "spot": "NOPE" }),
            "There is no spot NOPE in this model.",
        ),
        (
            "spot.survey",
            json!({ "at": p("0", "0"), "north": "0", "east": "0" }),
            "This command needs an angle to true north.",
        ),
        (
            "spot.survey",
            json!({ "at": p("0", "0"), "north": "0", "angle": "0" }),
            "This command needs an east coordinate.",
        ),
        (
            "spot.survey",
            json!({ "at": p("0", "0"), "east": "0", "angle": "0" }),
            "This command needs a north coordinate.",
        ),
        (
            "spot.survey",
            json!({ "north": "0", "east": "0", "angle": "0" }),
            "This command needs a point, `at`.",
        ),
        (
            "spot.survey",
            json!({ "at": p("0", "0"), "north": "0", "east": "0", "angle": "1 m" }),
            "Survey angle takes an angle, and \"m\" is a unit of a length",
        ),
        // An argument a command does not read is refused by name, never dropped.
        (
            "spot.create",
            json!({ "spot": "SC-2", "kind": "coordinate", "view": "V-g", "host": "S-1",
                    "at": p("140", "500"), "north": "0" }),
            "spot.create takes no north.",
        ),
        (
            "spot.move",
            json!({ "spot": "SE-1", "at": p("400", "500"), "level": "L-1" }),
            "spot.move takes no level.",
        ),
        (
            "spot.move",
            json!({ "spot": "SE-1", "at": p("400", "500"), "host": "S-1" }),
            "spot.move takes no host.",
        ),
        (
            "spot.level",
            json!({ "spot": "SE-1", "level": "L-1", "at": p("400", "500") }),
            "spot.level takes no at.",
        ),
        (
            "spot.delete",
            json!({ "spot": "SE-1", "view": "V-g" }),
            "spot.delete takes no view.",
        ),
        (
            "spot.survey",
            json!({ "at": p("0", "0"), "north": "0", "east": "0", "angle": "0", "kind": "elevation" }),
            "spot.survey takes no kind.",
        ),
    ];
    let before = stack.rows("piece").await;
    for (cmd, args, words) in refused {
        let got = stack.edit(cmd, args.clone()).await.unwrap_err();
        assert_eq!(got, words, "{cmd} {args}");
    }
    assert_eq!(stack.rows("piece").await, before, "nothing was written");
    // An argument it does not know.
    assert!(
        stack
            .edit("spot.delete", json!({ "spot": "SE-1", "colour": "red" }))
            .await
            .unwrap_err()
            .starts_with("That edit isn't valid:")
    );
    // Moved to where it already is: nothing written.
    stack
        .edit(
            "spot.move",
            json!({ "spot": "SE-1", "at": p("140", "500") }),
        )
        .await
        .unwrap();
    assert_eq!(stack.rows("piece").await, before);
    stack
        .edit("spot.level", json!({ "spot": "SE-1", "level": null }))
        .await
        .unwrap();
    assert_eq!(stack.rows("piece").await, before);
    // A view that holds spots is kept.
    assert_eq!(
        stack
            .edit("view.delete", json!({ "view": "V-g" }))
            .await
            .unwrap_err(),
        "The view holds 2 spot(s), such as SC-1; delete them with spot.delete first."
    );
    stack
        .edit("spot.delete", json!({ "spot": "SE-1" }))
        .await
        .unwrap();
    assert!(!stack.exists("SE-1").await);
    stack
        .edit("spot.delete", json!({ "spot": "SC-1" }))
        .await
        .unwrap();
    stack
        .edit("view.delete", json!({ "view": "V-g" }))
        .await
        .unwrap();
}

/// A view that cannot hold a spot lists none and says why; a host or a level that is gone, or a
/// host moved from under its point, is a warning naming the spot and what is missing, and the spot
/// shows nothing.
#[tokio::test]
async fn what_a_spot_cannot_read_is_listed_as_a_warning_by_name() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    let drafting = stack.listing("V-d").await;
    assert_eq!(
        drafting.refusal.as_deref(),
        Some("The view V-d is a drafting: a spot is placed in a plan, a section or an elevation.")
    );
    assert_eq!(drafting.spots, Vec::new());
    assert_eq!(drafting.view_name, "V-d");
    stack
        .edit(
            "spot.create",
            elevation("SE-1", "V-g", "S-1", "2500", "500", Some("L-m")),
        )
        .await
        .unwrap();
    stack
        .edit(
            "spot.create",
            across("SE-s", "elevation", "V-s", "S-1", "2500 mm"),
        )
        .await
        .unwrap();
    // The stair turned to run along +y from the same start: (2500, 500) is over none of it.
    stack
        .edit(
            "stair.direction",
            json!({ "element": "S-1", "direction": "+y" }),
        )
        .await
        .unwrap();
    let off = stack.spot("V-g", "SE-1").await;
    assert_eq!(off.text, Vec::<String>::new());
    assert!(!off.exact);
    assert_eq!(off.height, None);
    assert_eq!(off.warnings.len(), 1);
    assert_eq!(off.warnings[0].kind, "spot.off_host");
    assert_eq!(off.warnings[0].severity, "warning");
    assert_eq!(off.warnings[0].elements, vec!["SE-1", "S-1"]);
    assert_eq!(off.warnings[0].identity, "spot.off_host|SE-1|S-1");
    assert_eq!(
        off.warnings[0].words,
        "Spot elevation SE-1: its point is over no part of S-1."
    );
    // In a section, a spot with no height has no place either, but its place across the drawing
    // is still given, for a page to draw it by and a person to pick and delete it.
    let section = stack.spot("V-s", "SE-s").await;
    assert_eq!(section.place, None);
    assert_eq!(section.across, Some(stored(mm(2500))));
    stack
        .edit("level.delete", json!({ "level": "L-m" }))
        .await
        .unwrap();
    let both = stack.spot("V-g", "SE-1").await;
    let kinds: Vec<&str> = both.warnings.iter().map(|w| w.kind.as_str()).collect();
    assert_eq!(kinds, vec!["spot.off_host", "spot.level_missing"]);
    assert_eq!(
        both.warnings[1].words,
        "Spot elevation SE-1: There is no level L-m in this model."
    );
    stack
        .edit("stair.delete", json!({ "element": "S-1" }))
        .await
        .unwrap();
    let gone = stack.spot("V-g", "SE-1").await;
    assert_eq!(gone.warnings[0].kind, "spot.host_missing");
    assert_eq!(
        gone.warnings[0].words,
        "Spot elevation SE-1: There is no floor, roof or stair S-1 in this model."
    );
}

/// The spot dimensions category, as a view's categories show it.
const SPOT_DIMENSIONS: u32 = 5400;

/// A view that hides the spot dimensions category draws none of its spot elevations or spot
/// coordinates, as it draws none of its spot slopes; another view's are its own; shown again, they
/// are listed again.
#[tokio::test]
async fn a_view_that_hides_spot_dimensions_lists_no_spots() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    stack
        .edit(
            "spot.create",
            elevation("SE-1", "V-g", "S-1", "140", "500", None),
        )
        .await
        .unwrap();
    let coordinate = json!({ "spot": "SC-1", "kind": "coordinate", "view": "V-g", "host": "S-1",
        "at": p("400", "500") });
    stack.edit("spot.create", coordinate).await.unwrap();
    stack
        .edit(
            "spot.create",
            across("SE-s", "elevation", "V-s", "S-1", "140 mm"),
        )
        .await
        .unwrap();
    let all = stack.listing("V-g").await;
    assert!(all.shown);
    assert_eq!(all.spots.len(), 2);
    let hide = json!({ "view": "V-g", "category": SPOT_DIMENSIONS, "shown": false });
    stack.edit("view.categories.set", hide).await.unwrap();
    let hidden = stack.listing("V-g").await;
    assert!(!hidden.shown);
    assert_eq!(hidden.spots, Vec::new());
    assert_eq!(hidden.refusal, None);
    let section = stack.listing("V-s").await;
    assert!(section.shown);
    assert_eq!(section.spots.len(), 1);
    let show = json!({ "view": "V-g", "category": SPOT_DIMENSIONS, "shown": true });
    stack.edit("view.categories.set", show).await.unwrap();
    let again = stack.listing("V-g").await;
    assert!(again.shown);
    assert_eq!(again, all);
}

/// The generic element commands do not go behind the spot commands, nor do the modify commands
/// move a spot as if it were a part of the building.
#[tokio::test]
async fn the_generic_commands_do_not_go_behind_a_spot() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    stack
        .edit(
            "spot.create",
            elevation("SE-1", "V-g", "S-1", "140", "500", None),
        )
        .await
        .unwrap();
    let survey = json!({ "at": p("0", "0"), "north": "0", "east": "0", "angle": "0" });
    stack.edit("spot.survey", survey).await.unwrap();
    for id in ["SE-1", "survey-point"] {
        assert_eq!(
            stack
                .edit("element.delete", json!({ "element": id }))
                .await
                .unwrap_err(),
            "A spot is deleted: use spot.delete.",
            "{id}"
        );
        assert_eq!(
            stack
                .edit(
                    "element.move",
                    json!({ "element": id, "placement": { "x": 1, "y": 0, "z": 0 } })
                )
                .await
                .unwrap_err(),
            "A spot is changed by the spot commands (spot.move, spot.level, spot.survey).",
            "{id}"
        );
    }
    let record = stack.record("SE-1").await;
    for kind in ["spot.elevation", "spot.coordinate", "spot.survey"] {
        let made = json!({ "element": "SE-9", "kind": kind, "level": 0,
                           "placement": { "x": 0, "y": 0, "z": 0 }, "recipe": record.recipe });
        assert_eq!(
            stack.edit("element.create", made).await.unwrap_err(),
            "A spot is made: use spot.create or spot.survey. Spots and the survey point are made and changed by the spot commands.",
            "{kind}"
        );
    }
    let by_recipe = json!({ "element": "SE-9", "kind": "block", "level": 0,
                            "placement": { "x": 0, "y": 0, "z": 0 }, "recipe": record.recipe });
    assert!(
        stack
            .edit("element.create", by_recipe)
            .await
            .unwrap_err()
            .starts_with("A spot is made")
    );
    // Anything else is the generic commands' own: a block is made, renamed and deleted as ever, but
    // not turned into a spot by its recipe.
    let block = json!({ "element": "B-1", "kind": "block", "level": 0,
                        "placement": { "x": 0, "y": 0, "z": 0 },
                        "recipe": { "owner": "construct", "schema": 1, "op": "block",
                                    "op_version": 1,
                                    "args": { "width": 900, "depth": 900, "height": 900 } } });
    stack.edit("element.create", block).await.unwrap();
    let renamed = json!({ "element": "B-1", "name": "Block" });
    stack.edit("element.set", renamed).await.unwrap();
    let turned = json!({ "element": "B-1", "recipe": record.recipe });
    assert_eq!(
        stack.edit("element.set", turned).await.unwrap_err(),
        "A spot is made: use spot.create or spot.survey. Spots and the survey point are made and changed by the spot commands."
    );
    stack
        .edit("element.delete", json!({ "element": "B-1" }))
        .await
        .unwrap();
    let moved = json!({ "elements": ["SE-1"], "by": ["1 m", "0"] });
    assert!(stack.edit("modify.move", moved).await.is_err());
    assert_eq!(stack.record("SE-1").await, record);
}

// ---------------------------------------------------------------------------------------------
// Undo, shape and the log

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

/// Every command, in an order that gives each something to work on.
fn every_command() -> Vec<(&'static str, Value)> {
    vec![
        (
            "spot.create",
            elevation("SE-1", "V-g", "S-1", "140", "500", None),
        ),
        (
            "spot.create",
            json!({ "spot": "SC-1", "kind": "coordinate", "view": "V-s", "host": "S-1",
                    "across": "1 m" }),
        ),
        (
            "spot.move",
            json!({ "spot": "SE-1", "at": p("2500", "500") }),
        ),
        ("spot.level", json!({ "spot": "SE-1", "level": "L-1" })),
        (
            "spot.survey",
            json!({ "at": p("1 m", "2 m"), "north": "800 m", "east": "300 m", "angle": "12.5°" }),
        ),
        (
            "spot.survey",
            json!({ "at": p("1 m", "2 m"), "north": "800 m", "east": "300 m", "angle": "0" }),
        ),
        ("spot.delete", json!({ "spot": "SC-1" })),
    ]
}

#[tokio::test]
async fn every_spot_command_is_undone_and_redone() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    let all = every_command();
    let names: Vec<&str> = all.iter().map(|(cmd, _)| *cmd).collect();
    for cmd in spots::COMMANDS {
        assert!(names.contains(&cmd), "{cmd} is exercised here");
    }
    for (cmd, args) in all {
        undone_and_redone(&stack, cmd, args).await;
    }
}

#[tokio::test]
async fn an_undo_may_not_leave_a_spot_in_a_view_that_is_not_there() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    let plan = json!({ "view": "V-2", "kind": "floor_plan", "name": "V-2", "level": "L-g" });
    stack.edit("view.create", plan).await.unwrap();
    stack.later();
    // Ben puts a spot in Anna's new plan; her undo of making it would leave it on nothing.
    stack
        .edit_as(
            "ben",
            "spot.create",
            elevation("SE-1", "V-2", "S-1", "140", "500", None),
        )
        .await
        .unwrap();
    let refused = stack.edit("edit.undo", json!({})).await.unwrap_err();
    assert!(refused.starts_with(CANNOT), "{refused}");
    assert!(
        refused.contains(
            "the spot SE-1 would be left in a view that cannot hold it: There is no view V-2 in this model."
        ),
        "{refused}"
    );
    assert!(stack.exists("V-2").await);
}

/// An undo that writes a view back as it was may not leave a spot in it that the view, as it was,
/// cannot hold: Anna's section first runs at an angle to the grid, then along x; Ben puts a spot
/// in it; her undo would turn it back to the angle, where no spot stands.
#[tokio::test]
async fn an_undo_may_not_turn_a_view_back_to_one_that_cannot_hold_its_spot() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    let made = json!({ "view": "V-x", "kind": "section", "name": "V-x", "look": "left",
        "depth": "10 m", "from": { "x": "0", "y": "-1 m" }, "to": { "x": "8 m", "y": "1 m" } });
    stack.edit("view.create", made).await.unwrap();
    let along = json!({ "view": "V-x", "look": "left", "depth": "10 m",
        "from": { "x": "0", "y": "-1 m" }, "to": { "x": "8 m", "y": "-1 m" } });
    stack.edit("view.set", along).await.unwrap();
    stack.later();
    stack
        .edit_as(
            "ben",
            "spot.create",
            across("SE-x", "elevation", "V-x", "S-1", "140 mm"),
        )
        .await
        .unwrap();
    let refused = stack.edit("edit.undo", json!({})).await.unwrap_err();
    assert!(refused.starts_with(CANNOT), "{refused}");
    assert!(
        refused.contains("the spot SE-x would be left in a view that cannot hold it"),
        "{refused}"
    );
    assert!(stack.exists("SE-x").await);
}

/// A `view.set` that would turn a section holding spots off the grid's axes, where it could not
/// hold them, is refused naming them, and the section keeps its line; one that keeps it along an
/// axis is made, and so is any turn of a section with no spots.
#[tokio::test]
async fn a_view_set_may_not_leave_a_view_unable_to_hold_its_spots() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    stack
        .edit(
            "spot.create",
            across("SE-s", "elevation", "V-s", "S-1", "140 mm"),
        )
        .await
        .unwrap();
    stack
        .edit(
            "spot.create",
            across("SC-s", "coordinate", "V-s", "S-1", "1 m"),
        )
        .await
        .unwrap();
    let line = stack.record("V-s").await;
    let slanted = json!({ "view": "V-s", "to": { "x": "8 m", "y": "1 m" } });
    assert_eq!(
        stack.edit("view.set", slanted).await.unwrap_err(),
        "The view V-s holds the spots SC-s, SE-s, which it could not hold after this: This \
         section's line does not run along a grid axis, and only a view along one is drawn yet: \
         it takes no spot. Delete them with spot.delete first."
    );
    assert_eq!(stack.record("V-s").await, line);
    assert_eq!(stack.listing("V-s").await.spots.len(), 2);
    // Longer along x: still along an axis, so made.
    let longer = json!({ "view": "V-s", "to": { "x": "9 m", "y": "-1 m" } });
    stack.edit("view.set", longer).await.unwrap();
    assert_eq!(stack.listing("V-s").await.spots.len(), 2);
    // V-n holds no spot: it may turn.
    let turned = json!({ "view": "V-n", "to": { "x": "8 m", "y": "4 m" } });
    stack.edit("view.set", turned).await.unwrap();
}

/// A section keeps the spots it holds in its sight. `V-s` runs along `y = -1 m` from `x = 0`,
/// looking to `+y` 10 m deep, and holds a spot at (140 mm, 0), 1 m in front of its line. Flipped,
/// it would look away from it; moved 1.5 m on, its line would pass it; moved 200 mm along `x`, its
/// first end would; seeing only 900 mm, it would not reach it: each is refused naming it, and the
/// section stays as it was. Moved 500 mm on, or seeing exactly as far as the spot, it still sees
/// it: made.
#[tokio::test]
async fn a_section_keeps_the_spots_it_holds_in_its_sight() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    stack
        .edit(
            "spot.create",
            across("SE-s", "elevation", "V-s", "S-1", "140 mm"),
        )
        .await
        .unwrap();
    let unseen = "The view V-s holds the spots SE-s, which it would not see after this: they \
                  would stand behind its line, past an end of it or beyond its depth. Delete \
                  them with spot.delete first.";
    let by = |x: &str, y: &str| json!({ "view": "V-s", "by": { "x": x, "y": y } });
    let refused = [
        ("view.line.flip", json!({ "view": "V-s" })),
        ("view.line.move", by("0", "1500 mm")),
        ("view.line.move", by("200 mm", "0")),
        ("view.set", json!({ "view": "V-s", "depth": "900 mm" })),
    ];
    let line = stack.record("V-s").await;
    for (cmd, args) in refused {
        assert_eq!(
            stack.edit(cmd, args.clone()).await.unwrap_err(),
            unseen,
            "{cmd} {args}"
        );
        assert_eq!(stack.record("V-s").await, line, "{cmd} {args}");
    }
    stack
        .edit("view.line.move", by("0", "500 mm"))
        .await
        .unwrap();
    let edge = json!({ "view": "V-s", "depth": "500 mm" });
    stack.edit("view.set", edge).await.unwrap();
    assert_eq!(stack.text("V-s", "SE-s").await, one("+180 mm"));
}

/// An undo may not turn a section away from a spot in it: Anna's section looks to `-y`, then she
/// flips it to look to `+y`; Ben puts a spot in front of it; her undo of the flip would leave the
/// spot behind its line, so it is turned back.
#[tokio::test]
async fn an_undo_may_not_turn_a_view_away_from_its_spot() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    let made = json!({ "view": "V-f", "kind": "section", "name": "V-f", "look": "right",
        "depth": "10 m", "from": { "x": "0", "y": "-1 m" }, "to": { "x": "8 m", "y": "-1 m" } });
    stack.edit("view.create", made).await.unwrap();
    stack
        .edit("view.line.flip", json!({ "view": "V-f" }))
        .await
        .unwrap();
    stack.later();
    stack
        .edit_as(
            "ben",
            "spot.create",
            across("SE-f", "elevation", "V-f", "S-1", "140 mm"),
        )
        .await
        .unwrap();
    let flipped = stack.record("V-f").await;
    let refused = stack.edit("edit.undo", json!({})).await.unwrap_err();
    assert!(refused.starts_with(CANNOT), "{refused}");
    assert!(
        refused.contains(
            "the spot SE-f would be left where its view does not see it: behind its line, past \
             an end of it or beyond its depth"
        ),
        "{refused}"
    );
    assert_eq!(stack.record("V-f").await, flipped);
}

/// An undo answers for the spots it touches only. A spot left in a view that cannot hold it (its
/// view's record written off the grid's axes behind the commands' back, as an older writer might
/// have left it) does not turn back an undo of anything else; an undo that writes that spot back
/// is still turned back.
#[tokio::test]
async fn an_undo_answers_for_the_spots_it_touches_only() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    stack
        .edit(
            "spot.create",
            across("SE-s", "elevation", "V-s", "S-1", "140 mm"),
        )
        .await
        .unwrap();
    let mut slanted = stack.record("V-s").await;
    slanted
        .props
        .insert("@view.line.y1".to_owned(), stored(mm(1000)));
    stack.put_record(&slanted).await;
    assert!(stack.listing("V-s").await.refusal.is_some());
    // Anna's level, made and undone: the undo takes away a piece that is no spot's.
    let level = json!({ "level": "L-z", "name": "Roof", "elevation": "6 m" });
    stack.edit("level.create", level).await.unwrap();
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert!(!stack.exists("L-z").await);
    // Her spot deleted and undone: the undo would write it back into the slanted section.
    stack
        .edit("spot.delete", json!({ "spot": "SE-s" }))
        .await
        .unwrap();
    let refused = stack.edit("edit.undo", json!({})).await.unwrap_err();
    assert!(refused.starts_with(CANNOT), "{refused}");
    assert!(
        refused.contains("the spot SE-s would be left in a view that cannot hold it"),
        "{refused}"
    );
    assert!(!stack.exists("SE-s").await);
}

#[tokio::test]
async fn another_persons_claim_turns_a_change_back() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    stack
        .edit(
            "spot.create",
            elevation("SE-1", "V-g", "S-1", "140", "500", None),
        )
        .await
        .unwrap();
    let change = json!({ "spot": "SE-1", "level": "L-1" });
    assert_eq!(
        stack
            .edit_as("ben", "spot.level", change.clone())
            .await
            .unwrap_err(),
        "anna is working on this."
    );
    stack.later();
    stack.edit_as("ben", "spot.level", change).await.unwrap();
}

/// A spot command holds the spot it writes for the person who sent it, for as long as a claim
/// lasts, and a delete lets it go: the log's entry says so, for every page to show who is at work
/// on what.
#[tokio::test]
async fn a_spot_command_claims_what_it_writes_and_a_delete_lets_it_go() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    let made = stack
        .edit(
            "spot.create",
            elevation("SE-1", "V-g", "S-1", "140", "500", None),
        )
        .await
        .unwrap();
    let entry = stack.entry(made).await;
    assert_eq!(entry.claims.len(), 1);
    assert_eq!(entry.claims[0].piece, i("SE-1"));
    let claim = entry.claims[0].claim.clone().unwrap();
    assert_eq!(claim.person, i("anna"));
    assert_eq!(claim.until_ms, entry.orderer_ms + CLAIM_MS);
    let gone = stack
        .edit("spot.delete", json!({ "spot": "SE-1" }))
        .await
        .unwrap();
    let entry = stack.entry(gone).await;
    assert_eq!(entry.claims.len(), 1);
    assert_eq!(entry.claims[0].piece, i("SE-1"));
    assert_eq!(entry.claims[0].claim, None);
}

#[tokio::test]
async fn spots_have_no_shape_and_add_no_derived_row() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    stack.regen.catch_up(&i("p")).await.unwrap();
    let before = stack.derived().await;
    let checked = stack.regen.verify(&i("p")).await;
    for (cmd, args) in every_command() {
        stack.edit(cmd, args).await.unwrap();
    }
    stack.regen.catch_up(&i("p")).await.unwrap();
    let after = stack.derived().await;
    // The only derived row a spot adds is its kind row, which every record has.
    let added: Vec<&String> = after
        .keys()
        .filter(|key| !before.contains_key(*key))
        .collect();
    assert_ne!(added, Vec::<&String>::new());
    assert!(added.iter().all(|key| key.contains("kind")), "{added:?}");
    assert_eq!(stack.regen.verify(&i("p")).await, checked);
    for id in ["SE-1", "survey-point"] {
        let record = stack.record(id).await;
        assert!(!construct_regen::parameters::has_shape(&record), "{id}");
        assert_eq!(
            construct_categories::category_of_kind(&record.kind),
            Ok(construct_categories::SPOT_DIMENSIONS),
            "{id}"
        );
    }
}

#[tokio::test]
async fn replaying_the_log_from_empty_gives_the_same_bytes() {
    let stack = Stack::new().await;
    with_stair(&stack).await;
    let mut all = every_command();
    all.extend([
        ("edit.undo", json!({})),
        ("edit.undo", json!({})),
        ("edit.redo", json!({})),
        ("view.delete", json!({ "view": "V-g" })),
        ("spot.delete", json!({ "spot": "NOPE" })),
    ]);
    for (cmd, args) in all {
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
    assert!(entries.iter().any(|entry| entry.cmd == "spot.survey"));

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
}

/// `modify.delete` deletes a spot by `spot.delete`, which `element.delete` refuses, as one
/// step: one undo brings each record back as it was.
#[tokio::test]
async fn a_spot_is_deleted_with_a_selection_by_its_own_command() {
    let stack = Stack::new().await;
    stack.edit("roof.defaults", json!({})).await.unwrap();
    let roof = json!({ "element": "R-1", "type": CONCRETE, "level": "L-1",
        "footprint": rectangle(8000, 6000), "form": "mono", "pitch": "3:4" });
    stack.edit("roof.create", roof).await.unwrap();
    stack
        .edit(
            "spot.create",
            elevation("SE-1", "V-1", "R-1", "4 m", "2 m", None),
        )
        .await
        .unwrap();
    let all = ["SE-1"];
    let mut records = Vec::new();
    for id in all {
        records.push(stack.record(id).await);
    }
    stack
        .edit("modify.delete", json!({ "elements": all }))
        .await
        .unwrap();
    for id in all {
        assert!(!is_in(&stack, id).await, "{id}");
    }
    stack.edit("edit.undo", json!({})).await.unwrap();
    for (id, record) in all.iter().zip(&records) {
        assert_eq!(&stack.record(id).await, record, "{id}");
    }
}

/// Whether `id` is in the model.
async fn is_in(stack: &Stack, id: &str) -> bool {
    let mut snapshot = stack.store.snapshot().await.unwrap();
    construct_regen::parameters::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
        .await
        .unwrap()
        .is_some()
}
