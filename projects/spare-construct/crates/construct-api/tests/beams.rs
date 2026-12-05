//! Beams through the edit log, on the test store (job 18.1): beam types made (and the three of our
//! own offered), a beam placed between two grid crossings and cut back at the columns there, one
//! between two points, many at once along the grid lines in one step; given another type, level,
//! offset and rise, moved (an end on grids is let go of them) and deleted; a type of one of the
//! document's profiles; a type's section changed, a grid moved and a grid deleted under a beam;
//! every refusal in words (two grids that do not cross, a beam cut back to nothing, a profile at
//! an angle) and nothing written by a refusal; the generic commands refused where a beam's own
//! exist; another person's claim; undo and redo of every beam command; the server's read-only
//! view; a schedule of beams, its fields the very rows the view reads; and the log replayed from
//! empty to the same bytes.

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

use construct_api::cloud::beams::{BeamTool, read_beams};
use construct_api::cloud::columns::AtView;
use construct_api::cloud::schedules::read_table;
use construct_api::cloud::undo::{self, State};
use construct_api::cloud::{Access, ProjectCommands, Tool};
use construct_categories::BEAMS;
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Team};
use construct_params::Units;
use construct_regen::parameters::{self as records, At};
use construct_regen::regenerator::Regenerator;
use construct_regen::stand_in::Boxes;
use construct_types::ElementType;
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

    /// A model with levels Ground (0) and First (3 m), the default column and beam types, and a 3
    /// by 2 grid: vertical lines G-1, G-2, G-3 at x = 0, 6 m and 12 m, horizontal lines G-A and
    /// G-B at y = 0 and 5 m.
    async fn new() -> Self {
        let stack = Self::bare().await;
        let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
        stack.edit("model.add", args).await.unwrap();
        for (id, name, elevation) in [("L-g", "Ground", "0"), ("L-1", "First", "3 m")] {
            let args = json!({ "level": id, "name": name, "elevation": elevation });
            stack.edit("level.create", args).await.unwrap();
        }
        for (id, x) in [("G-1", "0"), ("G-2", "6 m"), ("G-3", "12 m")] {
            let args =
                json!({ "grid": id, "name": id, "x0": x, "y0": "-1 m", "x1": x, "y1": "6 m" });
            stack.edit("grid.create", args).await.unwrap();
        }
        for (id, y) in [("G-A", "0"), ("G-B", "5 m")] {
            let args =
                json!({ "grid": id, "name": id, "x0": "-1 m", "y0": y, "x1": "13 m", "y1": y });
            stack.edit("grid.create", args).await.unwrap();
        }
        stack.edit("column.defaults", json!({})).await.unwrap();
        stack.edit("beam.defaults", json!({})).await.unwrap();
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

    async fn record(&self, id: &str) -> Option<Element> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        records::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
            .await
            .unwrap()
            .map(|(_, record)| record)
    }

    /// A type of the document, read as construct-types reads it.
    async fn element_type(&self, id: &str) -> ElementType {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let context = records::read_context(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap()
            .unwrap();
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

/// The default 300 by 600 concrete beam type.
const BEAM: &str = "beam-concrete-300x600";
/// The default 400 by 800 concrete beam type.
const DEEP: &str = "beam-concrete-400x800";

/// Where grid lines `first` and `second` cross, as a beam's end.
fn on(first: &str, second: &str) -> Value {
    json!({ "first": first, "second": second })
}

/// A point `[x, y]` in millimetres, as a beam's end.
fn at(x: i64, y: i64) -> Value {
    json!([format!("{x} mm"), format!("{y} mm")])
}

/// `beam.place`'s arguments: beam `id` of the 300 by 600 type under First, from `start` to `end`.
fn beam(id: &str, start: &Value, end: &Value) -> Value {
    json!({ "element": id, "type": BEAM, "level": "L-1", "start": start, "end": end })
}

/// A 400 by 400 column from Ground to First at every crossing of the 3 by 2 grid (`C-1a` at G-1
/// and G-A, and so on).
async fn columns_on_the_grid(stack: &Stack) {
    let mut columns = Vec::new();
    for (n, v) in ["G-1", "G-2", "G-3"].into_iter().enumerate() {
        for (m, h) in ["G-A", "G-B"].into_iter().enumerate() {
            columns.push(json!({ "element": format!("C-{}{}", n + 1, ["a", "b"][m]),
                                  "first": v, "second": h }));
        }
    }
    let args = json!({ "type": "column-concrete-400x400", "level": "L-g",
                       "top": { "level": "L-1" }, "columns": columns });
    stack.edit("column.place.grids", args).await.unwrap();
}

/// The four bays along G-A and G-B, as `beam.place.grids` takes them, under First.
fn bays() -> Value {
    let mut beams = Vec::new();
    for h in ["G-A", "G-B"] {
        for (from, to) in [("G-1", "G-2"), ("G-2", "G-3")] {
            beams.push(json!({ "element": format!("B-{h}-{from}"),
                               "start": on(from, h), "end": on(to, h) }));
        }
    }
    json!({ "type": BEAM, "level": "L-1", "beams": beams })
}

/// A beam between two grid crossings is a record of kind beam with its type, category and level,
/// and the recipe of construct-beams; built, its 300 by 600 section hangs under First from G-1 to
/// G-2, cut back 200 mm at each end where it meets the 400 by 400 columns there; a beam between
/// two points meets nothing and runs from one to the other; a name defaults to the ID; and the
/// three default types are in the document, once.
#[tokio::test]
async fn a_beam_between_grid_crossings_is_cut_back_at_the_columns_there() {
    let stack = Stack::new().await;
    columns_on_the_grid(&stack).await;
    stack
        .edit(
            "beam.place",
            beam("B-1", &on("G-1", "G-A"), &on("G-2", "G-A")),
        )
        .await
        .unwrap();
    let record = stack.record("B-1").await.unwrap();
    assert_eq!(record.kind, "beam");
    assert_eq!(record.name, "B-1");
    assert_eq!(record.props.get("@category"), Some(&"1200".to_owned()));
    assert_eq!(record.props.get("@type"), Some(&BEAM.to_owned()));
    assert_eq!(record.props.get("@level"), Some(&"L-1".to_owned()));
    assert_eq!(record.recipe.op, "beam");
    assert_eq!(
        stack.bounds("B-1").await.unwrap(),
        ([200, -150, -600], [5800, 150, 0])
    );
    assert_eq!(
        stack.built("B-1").await.elevation,
        Some("length:q0:19200000".to_owned())
    );
    stack
        .edit("beam.place", beam("B-2", &at(1000, 2000), &at(4000, 2000)))
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("B-2").await.unwrap(),
        ([1000, 1850, -600], [4000, 2150, 0])
    );
    // Offered once: the second time there is nothing to add, so no step.
    let before = stack.rows("piece").await;
    stack.edit("beam.defaults", json!({})).await.unwrap();
    assert_eq!(stack.rows("piece").await, before);
}

/// Many beams along the grid lines are placed in one step and checked among each other: two that
/// end at one crossing run to it as drawn, each cut back only at the columns; one undo takes them
/// all back.
#[tokio::test]
async fn many_beams_along_the_grid_lines_are_one_step() {
    let stack = Stack::new().await;
    columns_on_the_grid(&stack).await;
    let before = stack.rows("piece").await;
    stack.edit("beam.place.grids", bays()).await.unwrap();
    assert_eq!(
        stack.bounds("B-G-A-G-1").await.unwrap(),
        ([200, -150, -600], [5800, 150, 0])
    );
    assert_eq!(
        stack.bounds("B-G-B-G-2").await.unwrap(),
        ([6200, 4850, -600], [11800, 5150, 0])
    );
    assert_eq!(
        stack.state("anna").await.undo.map(|step| step.cmd),
        Some("beam.place.grids".to_owned())
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.rows("piece").await, before);
}

/// Every refusal is in words, after the beam's name where it is one beam's, and writes nothing.
#[tokio::test]
async fn refusals_are_in_words_and_change_nothing() {
    let stack = Stack::new().await;
    for (id, x) in [("C-p1", 0), ("C-p2", 400)] {
        let args = json!({ "element": id, "type": "column-concrete-400x400", "level": "L-g",
                           "at": [x.to_string(), "0"], "top": { "level": "L-1" } });
        stack.edit("column.place", args).await.unwrap();
    }
    let tee = json!({ "profile": "tee-60", "name": "Tee", "shape": { "shape": "tee",
                      "width": "60 mm", "depth": "120 mm", "flange": "10 mm", "web": "8 mm" } });
    stack.edit("profile.create", tee).await.unwrap();
    stack
        .edit(
            "beam.type.create",
            json!({ "type": "T-tee", "name": "Tee beam", "material": "concrete-regular",
                    "section": { "kind": "profile", "profile": "tee-60" } }),
        )
        .await
        .unwrap();
    let before = stack.rows("piece").await;
    let mut tee_at_an_angle = beam("B-9", &at(0, 2000), &at(3000, 5000));
    tee_at_an_angle["type"] = json!("T-tee");
    let mut of_a_column_type = beam("B-9", &at(0, 2000), &at(3000, 2000));
    of_a_column_type["type"] = json!("column-concrete-400x400");
    let mut many = beam("B-9", &at(0, 2000), &at(3000, 2000));
    many["elements"] = json!((0..2001).map(|n| format!("B-{n}")).collect::<Vec<_>>());
    let mut no_bays = bays();
    no_bays["beams"] = json!([]);
    // Sent with no type, so a command that let the number past would refuse them at once for that,
    // rather than build 2001 beams.
    let too_many_bays = json!({ "level": "L-1", "beams": (0..2001)
        .map(|n| json!({ "element": format!("B-{n}"), "start": on("G-1", "G-A"),
                         "end": on("G-2", "G-A") }))
        .collect::<Vec<_>>() });
    for (cmd, args, words) in [
        (
            "beam.place",
            beam("B-9", &on("G-1", "G-2"), &on("G-2", "G-A")),
            "B-9: grids G-1 and G-2 do not cross, so a beam cannot end where they do",
        ),
        (
            "beam.place",
            beam("B-9", &on("G-1", "G-9"), &on("G-2", "G-A")),
            "B-9: the beam ends on grid G-9, which is not in this model",
        ),
        (
            "beam.place",
            beam("B-9", &at(0, 0), &at(400, 0)),
            "B-9: the beam is cut back where its start meets C-p1 and where its end meets C-p2 \
             until nothing is left of it",
        ),
        (
            "beam.place",
            beam("B-9", &at(1000, 1000), &at(1000, 1000)),
            "B-9: the beam's ends are at one point in plan: a beam runs across, and an upright \
             member is a column",
        ),
        (
            "beam.place",
            of_a_column_type,
            "an instance of category 1200 cannot take a type of category 1100",
        ),
        (
            "beam.type.create",
            json!({ "type": "T-none", "name": "None", "material": "concrete-regular",
                    "section": { "kind": "profile", "profile": "no-such-profile" } }),
            "The document has no profile no-such-profile.",
        ),
        (
            "beam.levels",
            many,
            "This command takes at most 2000 beams, and 2001 were sent.",
        ),
        (
            "beam.delete",
            json!({ "elements": ["G-1"] }),
            "G-1 is not a beam.",
        ),
        (
            "beam.place.grids",
            no_bays,
            "This command needs at least one beam.",
        ),
        (
            "beam.place.grids",
            too_many_bays,
            "This command takes at most 2000 beams, and 2001 were sent.",
        ),
    ] {
        assert_eq!(stack.edit(cmd, args).await.unwrap_err(), words, "{cmd}");
    }
    for (cmd, args, words) in [
        (
            "beam.place",
            tee_at_an_angle,
            "runs along the grid's x or y axis in plan for now",
        ),
        (
            "beam.place",
            beam("B-9", &at(0, 2000), &at(101_000, 2000)),
            "and a beam is at most",
        ),
        (
            "beam.place",
            json!({ "element": "B-9", "type": BEAM, "level": "L-9",
                    "start": at(0, 0), "end": at(1000, 0) }),
            "L-9",
        ),
        (
            "beam.type.section",
            json!({ "type": BEAM, "section": { "kind": "rect", "width": "0", "depth": "600" } }),
            "it must be at least",
        ),
    ] {
        let refusal = stack.edit(cmd, args).await.unwrap_err();
        assert!(refusal.contains(words), "{cmd}: {refusal}");
    }
    // As many beams as a command takes are not refused for their number, only for what is missing.
    let most = json!({ "elements": (0..2000).map(|n| format!("B-{n}")).collect::<Vec<_>>() });
    assert_eq!(
        stack.edit("beam.levels", most).await.unwrap_err(),
        "This command needs a base (`level`, `offset`) or a `rise`."
    );
    let most_bays = json!({ "level": "L-1", "beams": (0..2000)
        .map(|n| json!({ "element": format!("B-{n}"), "start": on("G-1", "G-A"),
                         "end": on("G-2", "G-A") }))
        .collect::<Vec<_>>() });
    assert_eq!(
        stack.edit("beam.place.grids", most_bays).await.unwrap_err(),
        "This command needs a beam type."
    );
    assert_eq!(stack.rows("piece").await, before);
}

/// The default beam types are made only where the document lacks them: the one whose name a beam
/// type of the document already has is not made again under its own ID; the other two are.
#[tokio::test]
async fn a_default_beam_type_whose_name_is_taken_is_not_made_again() {
    let stack = Stack::bare().await;
    let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
    stack.edit("model.add", args).await.unwrap();
    let mine = json!({ "type": "T-mine", "name": "Concrete 300 x 600", "material": "concrete-regular",
                       "section": { "kind": "rect", "width": "300 mm", "depth": "600 mm" } });
    stack.edit("beam.type.create", mine).await.unwrap();
    stack.edit("beam.defaults", json!({})).await.unwrap();
    assert!(stack.record(BEAM).await.is_none());
    assert!(stack.record(DEEP).await.is_some());
    assert!(stack.record("beam-timber-90x290").await.is_some());
}

/// A beam type made by the beams' own commands lists every parameter bound to beams, as
/// `type.create` makes one: a note bound to the beams category before them is in each default type
/// and in a type of its own.
#[tokio::test]
async fn a_beam_type_lists_the_parameters_bound_to_beams() {
    let stack = Stack::bare().await;
    let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
    stack.edit("model.add", args).await.unwrap();
    let note = json!({ "definition": { "id": "P-note", "name": "Note", "kind": "text",
                                       "holder": "type", "choices": [] } });
    stack.edit("parameter.define", note).await.unwrap();
    let bind = json!({ "parameter": "P-note", "categories": [BEAMS.0], "default": "none" });
    stack.edit("parameter.bind", bind).await.unwrap();
    stack.edit("beam.defaults", json!({})).await.unwrap();
    let own = json!({ "type": "T-own", "name": "Own", "material": "concrete-regular",
                      "section": { "kind": "rect", "width": "200 mm", "depth": "400 mm" } });
    stack.edit("beam.type.create", own).await.unwrap();
    for id in [BEAM, DEEP, "T-own"] {
        assert!(
            stack.element_type(id).await.has(&i("P-note")),
            "{id} lists the beams' parameters"
        );
    }
}

/// Beams are retyped, set to another level, offset and rise, moved (an end on grid lines let go
/// of them where it was moved to) and deleted, each change built as it says.
#[tokio::test]
async fn beams_are_retyped_retied_moved_and_deleted() {
    let stack = Stack::new().await;
    stack
        .edit(
            "beam.place",
            beam("B-1", &on("G-1", "G-A"), &on("G-2", "G-A")),
        )
        .await
        .unwrap();
    stack
        .edit("beam.type", json!({ "elements": ["B-1"], "type": DEEP }))
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("B-1").await.unwrap(),
        ([0, -200, -800], [6000, 200, 0])
    );
    stack
        .edit(
            "beam.levels",
            json!({ "elements": ["B-1"], "offset": "-100 mm", "rise": "300 mm" }),
        )
        .await
        .unwrap();
    // Risen 300 mm over 6 m, its 800 mm depth straight down is stretched by the slope:
    // 800 x sqrt(1 + 0.05^2) = 801.0 mm, rounded once.
    assert_eq!(
        stack.bounds("B-1").await.unwrap(),
        ([0, -200, -801], [6000, 200, 300])
    );
    assert_eq!(
        stack.built("B-1").await.elevation,
        Some("length:q0:18560000".to_owned())
    );
    stack
        .edit(
            "beam.levels",
            json!({ "elements": ["B-1"], "level": "L-g" }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.built("B-1").await.elevation,
        Some("length:q0:0".to_owned())
    );
    // A level and an offset together: 250 mm above First, 3250 mm in steps of 1/6400 mm.
    stack
        .edit(
            "beam.levels",
            json!({ "elements": ["B-1"], "level": "L-1", "offset": "250 mm" }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.built("B-1").await.elevation,
        Some("length:q0:20800000".to_owned())
    );
    stack
        .edit(
            "beam.move",
            json!({ "elements": ["B-1"], "dx": "1 m", "dy": "500 mm" }),
        )
        .await
        .unwrap();
    let record = stack.record("B-1").await.unwrap();
    assert!(record.recipe.args["start"]["point"].is_array());
    assert!(record.recipe.args["end"]["point"].is_array());
    assert_eq!(
        stack.bounds("B-1").await.unwrap(),
        ([1000, 300, -801], [7000, 700, 300])
    );
    stack
        .edit("beam.delete", json!({ "elements": ["B-1"] }))
        .await
        .unwrap();
    assert!(stack.record("B-1").await.is_none());
}

/// A beam type of one of the document's profiles: its beams are that profile swept, 60 mm across
/// and 120 mm deep under the line; a type's section changed builds its beams again.
#[tokio::test]
async fn a_beam_of_a_profile_and_a_changed_section() {
    let stack = Stack::new().await;
    let tee = json!({ "profile": "tee-60", "name": "Tee", "shape": { "shape": "tee",
                      "width": "60 mm", "depth": "120 mm", "flange": "10 mm", "web": "8 mm" } });
    stack.edit("profile.create", tee).await.unwrap();
    stack
        .edit(
            "beam.type.create",
            json!({ "type": "T-tee", "name": "Tee beam", "material": "concrete-regular",
                    "section": { "kind": "profile", "profile": "tee-60" } }),
        )
        .await
        .unwrap();
    let mut on_tee = beam("B-t", &at(0, 2000), &at(3000, 2000));
    on_tee["type"] = json!("T-tee");
    stack.edit("beam.place", on_tee).await.unwrap();
    let (lo, hi) = stack.bounds("B-t").await.unwrap();
    assert_eq!((lo[0], hi[0], hi[1] - lo[1]), (0, 3000, 60));
    assert_eq!((lo[2], hi[2]), (-120, 0));
    stack
        .edit("beam.place", beam("B-1", &at(0, 0), &at(3000, 0)))
        .await
        .unwrap();
    stack
        .edit(
            "beam.type.section",
            json!({ "type": BEAM, "section": { "kind": "rect", "width": "250 mm",
                    "depth": "500 mm" } }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("B-1").await.unwrap(),
        ([0, -125, -500], [3000, 125, 0])
    );
}

/// A beam between grid crossings follows its grids; deleting a grid it ends on never fails its
/// build: that end keeps the place it stands at as a plain point, with a note the view reads, its
/// other end on its grids still; the delete is one step and undo puts the grid and the beam back;
/// a beam moved by a person is no longer noted.
#[tokio::test]
async fn a_grid_moved_or_deleted_under_a_beam() {
    let stack = Stack::new().await;
    stack
        .edit(
            "beam.place",
            beam("B-1", &on("G-1", "G-A"), &on("G-2", "G-A")),
        )
        .await
        .unwrap();
    stack
        .edit(
            "beam.place",
            beam("B-2", &on("G-1", "G-B"), &on("G-3", "G-B")),
        )
        .await
        .unwrap();
    stack
        .edit(
            "grid.move",
            json!({ "grid": "G-A", "dx": "0", "dy": "1 m" }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("B-1").await.unwrap(),
        ([0, 850, -600], [6000, 1150, 0])
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    let before = stack.rows("piece").await;
    stack
        .edit("grid.delete", json!({ "grid": "G-2" }))
        .await
        .unwrap();
    let record = stack.record("B-1").await.unwrap();
    assert_eq!(record.recipe.args["start"]["grids"], json!(["G-1", "G-A"]));
    assert!(record.recipe.args["end"]["point"].is_array());
    assert_eq!(
        record.props.get("released_from"),
        Some(&"grid G-2".to_owned())
    );
    assert_eq!(
        stack.bounds("B-1").await.unwrap(),
        ([0, -150, -600], [6000, 150, 0])
    );
    let untouched = stack.record("B-2").await.unwrap();
    assert!(!untouched.props.contains_key("released_from"));
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let view = read_beams(&mut snapshot, &i("p"), &i(DOCUMENT))
        .await
        .unwrap()
        .unwrap();
    let first = view.beams.iter().find(|b| b.id == "B-1").unwrap();
    assert_eq!(first.released.as_deref(), Some("grid G-2"));
    assert_eq!(
        first.end,
        AtView::Point {
            x: "6000 mm".to_owned(),
            y: "0 mm".to_owned()
        }
    );
    stack
        .edit(
            "grid.move",
            json!({ "grid": "G-1", "dx": "-1 m", "dy": "0" }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("B-1").await.unwrap(),
        ([-1000, -150, -600], [6000, 150, 0])
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.rows("piece").await, before);
    stack
        .edit("grid.delete", json!({ "grid": "G-2" }))
        .await
        .unwrap();
    stack
        .edit(
            "beam.move",
            json!({ "elements": ["B-1"], "dx": "0", "dy": "0" }),
        )
        .await
        .unwrap();
    let moved = stack.record("B-1").await.unwrap();
    assert!(!moved.props.contains_key("released_from"));
}

/// The generic commands do not go behind the beam commands, nor make a beam of another element by
/// its recipe; a beam's name is still set by `element.set`.
#[tokio::test]
async fn the_generic_commands_are_refused_where_a_beams_own_exist() {
    let stack = Stack::new().await;
    stack
        .edit("beam.place", beam("B-1", &at(0, 0), &at(3000, 0)))
        .await
        .unwrap();
    let record = stack.record("B-1").await.unwrap();
    for (cmd, args, words) in [
        (
            "element.create",
            json!({ "element": "B-9", "kind": "beam", "name": "x", "recipe": record.recipe }),
            "A beam is made with beam.place, which checks it as a beam.",
        ),
        (
            "element.set",
            json!({ "element": "B-1", "recipe": record.recipe }),
            "B-1 is changed with the beam commands, which checks it as a beam.",
        ),
        (
            "element.set",
            json!({ "element": "G-1", "recipe": record.recipe }),
            "A beam is made with beam.place, which checks it as a beam.",
        ),
        (
            "element.move",
            json!({ "element": "B-1", "x": 10, "y": 10 }),
            "B-1 is moved with beam.move, which checks it as a beam.",
        ),
        (
            "type.create",
            json!({ "type": "T-b", "name": "Plain beam", "category": 1200 }),
            "A beam type is made with beam.type.create, which checks it as a beam.",
        ),
        (
            "type.rename",
            json!({ "type": BEAM, "name": "Q" }),
            "A beam type is renamed with beam.type.rename, which checks it as a beam.",
        ),
        (
            "type.duplicate",
            json!({ "type": BEAM, "new": "T-copy", "name": "Q" }),
            "A beam type is copied with beam.type.duplicate, which checks it as a beam.",
        ),
        (
            "type.delete",
            json!({ "type": BEAM }),
            "A beam type is deleted with beam.type.delete, which checks it as a beam.",
        ),
    ] {
        assert_eq!(stack.edit(cmd, args).await.unwrap_err(), words, "{cmd}");
    }
    // A beam's name is set as any element's is: element.set with no recipe is not the beam commands'.
    stack
        .edit(
            "element.set",
            json!({ "element": "B-1", "name": "Ridge beam" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.record("B-1").await.unwrap().name, "Ridge beam");
    // A type that is not a beam type is renamed, copied and deleted by the type commands as before.
    stack
        .edit(
            "type.create",
            json!({ "type": "T-door", "name": "Door", "category": 300 }),
        )
        .await
        .unwrap();
    for (cmd, args) in [
        (
            "type.rename",
            json!({ "type": "T-door", "name": "Front door" }),
        ),
        (
            "type.duplicate",
            json!({ "type": "T-door", "new": "T-door2", "name": "Back door" }),
        ),
        ("type.delete", json!({ "type": "T-door2" })),
    ] {
        stack
            .edit(cmd, args)
            .await
            .unwrap_or_else(|why| panic!("{cmd}: {why}"));
    }
    // The beam type commands are the type commands, once it is known to be a beam type: a type in
    // use is not deleted, one that is not a beam type is not theirs.
    assert!(
        stack
            .edit("beam.type.delete", json!({ "type": BEAM }))
            .await
            .is_err()
    );
    stack
        .edit(
            "beam.type.duplicate",
            json!({ "type": BEAM, "new": "T-copy", "name": "Beam copy" }),
        )
        .await
        .unwrap();
    stack
        .edit("beam.type.delete", json!({ "type": "T-copy" }))
        .await
        .unwrap();
    assert!(
        stack
            .edit(
                "beam.type.rename",
                json!({ "type": "column-concrete-400x400", "name": "x" })
            )
            .await
            .is_err()
    );
    // Deleting a beam goes by the generic command too, and by its own.
    stack
        .edit("element.delete", json!({ "element": "B-1" }))
        .await
        .unwrap();
    assert!(stack.record("B-1").await.is_none());
}

/// A change claims the beam for the person who sent it, for as long as a claim lasts, and the
/// log's entry says so; another person's claim turns a change back; once it has run out the
/// change goes through; a delete's entry names the beam it lets go of.
#[tokio::test]
async fn another_persons_claim_turns_a_change_back() {
    let stack = Stack::new().await;
    stack
        .edit("beam.place", beam("B-1", &at(0, 0), &at(3000, 0)))
        .await
        .unwrap();
    let rise = |r: &str| json!({ "elements": ["B-1"], "rise": r });
    let changed = stack.edit("beam.levels", rise("100 mm")).await.unwrap();
    let entry = stack.entry(changed).await;
    assert_eq!(entry.claims.len(), 1);
    assert_eq!(entry.claims[0].piece, i("B-1"));
    let claim = entry.claims[0].claim.clone().unwrap();
    assert_eq!(claim.person, i("anna"));
    assert_eq!(claim.until_ms, entry.orderer_ms + CLAIM_MS);
    let refused = stack
        .edit_as("ben", "beam.levels", rise("200 mm"))
        .await
        .unwrap_err();
    assert_eq!(refused, "anna is working on this.");
    stack.later();
    stack
        .edit_as("ben", "beam.levels", rise("200 mm"))
        .await
        .unwrap();
    let gone = stack
        .edit_as("ben", "beam.delete", json!({ "elements": ["B-1"] }))
        .await
        .unwrap();
    let entry = stack.entry(gone).await;
    assert_eq!(entry.claims.len(), 1);
    assert_eq!(entry.claims[0].piece, i("B-1"));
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
async fn every_beam_command_is_undone_and_redone() {
    let stack = Stack::bare().await;
    let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
    stack.edit("model.add", args).await.unwrap();
    stack
        .edit(
            "level.create",
            json!({ "level": "L-1", "name": "First", "elevation": "3 m" }),
        )
        .await
        .unwrap();
    for (id, x) in [("G-1", "0"), ("G-2", "6 m"), ("G-3", "12 m")] {
        let args = json!({ "grid": id, "name": id, "x0": x, "y0": "-1 m", "x1": x, "y1": "6 m" });
        stack.edit("grid.create", args).await.unwrap();
    }
    for (id, y) in [("G-A", "0"), ("G-B", "5 m")] {
        let args = json!({ "grid": id, "name": id, "x0": "-1 m", "y0": y, "x1": "13 m", "y1": y });
        stack.edit("grid.create", args).await.unwrap();
    }
    for (cmd, args) in [
        ("beam.defaults", json!({})),
        (
            "beam.type.create",
            json!({ "type": "T-new", "name": "New", "material": "concrete-regular",
                    "section": { "kind": "rect", "width": "200 mm", "depth": "400 mm" } }),
        ),
        (
            "beam.type.section",
            json!({ "type": "T-new", "section": { "kind": "rect", "width": "250 mm",
                    "depth": "400 mm" } }),
        ),
        ("beam.place", beam("B-1", &at(0, 2000), &at(3000, 2000))),
        ("beam.place.grids", bays()),
        ("beam.type", json!({ "elements": ["B-1"], "type": "T-new" })),
        (
            "beam.levels",
            json!({ "elements": ["B-1", "B-G-A-G-1"], "offset": "-200 mm", "rise": "100 mm" }),
        ),
        (
            "beam.move",
            json!({ "elements": ["B-1", "B-G-A-G-1"], "dx": "1 m", "dy": "1 m" }),
        ),
        ("beam.delete", json!({ "elements": ["B-1", "B-G-B-G-2"] })),
        (
            "beam.type.rename",
            json!({ "type": "T-new", "name": "Newer" }),
        ),
        (
            "beam.type.duplicate",
            json!({ "type": "T-new", "new": "T-two", "name": "Two" }),
        ),
        ("beam.type.delete", json!({ "type": "T-two" })),
        ("grid.delete", json!({ "grid": "G-3" })),
    ] {
        undone_and_redone(&stack, cmd, args).await;
    }
}

/// The server's read-only view: each type with its section and material, each beam with its ends,
/// its tie, its rise, its state and what it reads back in the document's units: a 300 by 600
/// concrete beam cut back to 5600 mm between two columns is 180,000 mm2 of section, 1.008 m3
/// (shown to two places, 1.01 m3) and 2318.4 kg (2300 kg/m3); the grid's crossings and the document's profiles are listed.
#[tokio::test]
async fn the_read_only_view_lists_types_and_beams() {
    let stack = Stack::new().await;
    columns_on_the_grid(&stack).await;
    let tee = json!({ "profile": "tee-60", "name": "Tee", "shape": { "shape": "tee",
                      "width": "60 mm", "depth": "120 mm", "flange": "10 mm", "web": "8 mm" } });
    stack.edit("profile.create", tee).await.unwrap();
    stack
        .edit(
            "beam.place",
            beam("B-1", &on("G-1", "G-A"), &on("G-2", "G-A")),
        )
        .await
        .unwrap();
    stack.regen.catch_up(&i("p")).await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let view = read_beams(&mut snapshot, &i("p"), &i(DOCUMENT))
        .await
        .unwrap()
        .unwrap();
    let names: Vec<&str> = view.types.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Concrete 300 x 600",
            "Concrete 400 x 800",
            "Timber 90 x 290"
        ]
    );
    assert_eq!(view.types[0].section, "rect");
    assert_eq!(view.types[0].width.as_deref(), Some("300 mm"));
    assert_eq!(view.types[0].depth.as_deref(), Some("600 mm"));
    assert_eq!(view.types[0].material, "concrete-regular");
    assert_eq!(view.beams.len(), 1);
    let first = &view.beams[0];
    assert_eq!(first.state, "built");
    assert_eq!(first.words, "");
    assert_eq!(first.base.as_ref().unwrap().level, "L-1");
    assert_eq!(first.rise, "0 mm");
    assert_eq!(
        first.start,
        AtView::Grids {
            first: "G-1".to_owned(),
            second: "G-A".to_owned(),
            cross: 0
        }
    );
    let shown: Vec<(&str, Option<&str>)> = first
        .quantities
        .iter()
        .map(|q| (q.id.as_str(), q.shown.as_deref()))
        .collect();
    assert_eq!(shown[0], ("beam.length", Some("5600 mm")));
    let volume = first
        .quantities
        .iter()
        .find(|q| q.id == "beam.volume")
        .unwrap();
    assert_eq!(volume.shown.as_deref(), Some("1.01 m³"));
    let mass = first
        .quantities
        .iter()
        .find(|q| q.id == "beam.mass")
        .unwrap();
    assert_eq!(mass.shown.as_deref(), Some("2318.4"));
    assert_eq!(
        first.top.as_ref().map(|top| top.shown.as_str()),
        Some("3000 mm")
    );
    assert_eq!(view.crossings.len(), 6);
    assert_eq!(view.profiles.len(), 1);
    assert_eq!(view.profiles[0].id, "tee-60");
}

/// A schedule of beams lists the beam tool's four fields, and they are the very rows a beam's
/// view reads: the same IDs, names and kinds, the same values and the same words.
#[tokio::test]
async fn a_schedule_of_beams_reads_the_rows_of_the_cut_beams() {
    let stack = Stack::new().await;
    columns_on_the_grid(&stack).await;
    stack
        .edit(
            "beam.place",
            beam("B-1", &on("G-1", "G-A"), &on("G-2", "G-A")),
        )
        .await
        .unwrap();
    stack.regen.catch_up(&i("p")).await.unwrap();
    let record = stack.record("B-1").await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let rows = construct_regen::beams::view_rows_at(
        &mut snapshot,
        &i("p"),
        &i(DOCUMENT),
        &record,
        &Units::default(),
        At::Now,
    )
    .await
    .unwrap();
    assert_eq!(rows.len(), BeamTool::FIELDS.len());
    for (row, field) in rows.iter().zip(BeamTool::FIELDS) {
        assert_eq!(
            (row.id.as_str(), row.name.as_str(), row.kind.as_str()),
            (field.id, field.name, field.kind.to_string().as_str())
        );
        assert_eq!(row.from, "read-only");
    }
    let keys: Vec<String> = BeamTool::FIELDS
        .iter()
        .map(|q| format!("quantity:{}", q.name))
        .collect();
    let args = json!({ "schedule": "S-b", "name": "Beams", "category": 1200, "fields": keys });
    stack.edit("schedule.create", args).await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let table = read_table(&mut snapshot, &i("p"), &i(DOCUMENT), &i("S-b"))
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(table.rows.len(), 1);
    assert_eq!(table.rows[0].element, "B-1");
    for (at, row) in rows.iter().enumerate() {
        let cell = &table.rows[0].cells[at];
        assert!(cell.value.is_some(), "{}", row.name);
        assert_eq!(cell.value, row.value, "{}", row.name);
        assert_eq!(cell.shown, row.shown, "{}", row.name);
    }
}

#[tokio::test]
async fn replaying_the_log_from_empty_gives_the_same_bytes() {
    let stack = Stack::new().await;
    columns_on_the_grid(&stack).await;
    for (cmd, args) in [
        ("beam.place.grids", bays()),
        ("beam.place", beam("B-p", &at(1500, 2500), &at(4500, 2500))),
        (
            "beam.levels",
            json!({ "elements": ["B-p"], "rise": "250 mm" }),
        ),
        (
            "grid.move",
            json!({ "grid": "G-2", "dx": "500 mm", "dy": "0" }),
        ),
        (
            "column.move",
            json!({ "elements": ["C-3a"], "dx": "100 mm", "dy": "0" }),
        ),
        (
            "level.elevation",
            json!({ "level": "L-1", "elevation": "3300 mm" }),
        ),
        ("edit.undo", json!({})),
        ("grid.delete", json!({ "grid": "G-3" })),
        ("beam.delete", json!({ "elements": ["B-G-A-G-1"] })),
        ("beam.delete", json!({ "elements": ["B-none"] })),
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
