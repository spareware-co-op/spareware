//! A family at a point on a floor, through the edit log on the test store (piece A146's review): a
//! floor opening, a shaft or a move that would meet a family's void is refused in words where it is
//! made, never as a floor that fails to build; a floor turned under a family, or the family moved
//! past the floor's edge, is checked before it is kept; the generic commands name the command that
//! moves one; and a floor's quantities in a schedule are net of the voids of the families on it,
//! each layer less what the voids take from it.
//!
//! Putting a family at a point is the next piece's command (`family.place` on floors and ceilings),
//! so the family and its copy are written here as that command will write them. The builder is the
//! stand-in; the fit each command asks is the kernel builder's own rules, asked without an engine.

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::schedules::{ScheduleTable, read_table};
use construct_api::cloud::{Access, ProjectCommands};
use construct_categories::FLOORS;
use construct_families::Key;
use construct_model::element::{Element, Placement};
use construct_model::geometry::{FaceName, Geometry, Recipe};
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Team};
use construct_params::{Area, Length, Value as Quantity, Volume};
use construct_regen::families;
use construct_regen::hosting;
use construct_regen::parameters::{self as records, At};
use construct_regen::regenerator::Regenerator;
use construct_regen::stand_in::Boxes;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Txn, read_row, to_row};
use kit_sync::{Clock, Orderers, Reply};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const DOCUMENT: &str = "doc";
const CLAIM_MS: u64 = 30_000;
const CONCRETE: &str = "floor-concrete-200";
const SCREED: &str = "floor-concrete-150-screed-50";
/// The example floor waste's recipe (construct-families' `recipes`).
const WASTE: &str = include_str!("../../construct-families/recipes/floor-waste.json");
/// Its ID.
const WASTE_ID: &str = "01KAXF3M1Y0F100RWASTE00004";

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn mm(v: i64) -> Length {
    Length::checked_from_mm(v).unwrap()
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
    regen: Regenerator<Memory, MemoryFiles>,
    clock: Arc<Fixed>,
    next: AtomicU64,
}

impl Stack {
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
        stack
    }

    async fn edit(&self, cmd: &str, args: Value) -> Result<u64, String> {
        let n = self.next.fetch_add(1, Ordering::SeqCst);
        self.clock.0.fetch_add(CLAIM_MS + 10, Ordering::SeqCst);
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
            .run(&kit_store::Scope::Project(i("p")), edit)
            .await
            .unwrap()
        {
            Reply::Ack { seq, .. } => Ok(seq),
            Reply::Rejected { reason, .. } => Err(reason),
            Reply::Retry { .. } => Err("retry".to_owned()),
        }
    }

    async fn record(&self, id: &str) -> Option<Element> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        records::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
            .await
            .unwrap()
            .map(|(_, record)| record)
    }

    /// Writes `record` into the document as it is, by no command.
    async fn put(&self, record: &Element) {
        let bytes = to_row(record).unwrap();
        let hash = kit_ops::sha256_hex(&bytes);
        let mut txn = self.store.begin().await.unwrap();
        let place = kit_store::Place::Record {
            project: i("p"),
            hash: i(&hash),
        };
        txn.put(place.key(), bytes).await.unwrap();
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
            .unwrap_or_else(|| panic!("{id} is not built"))
    }

    /// Whether an element builds, or its failure in words.
    async fn builds(&self, id: &str) -> Result<(), String> {
        match self.built(id).await.result {
            BuiltResult::Shape { .. } => Ok(()),
            BuiltResult::Failed { code, message } => Err(format!("{code}: {message}")),
        }
    }

    async fn table(&self, id: &str) -> ScheduleTable {
        let mut snapshot = self.store.snapshot().await.unwrap();
        read_table(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
            .await
            .unwrap()
            .unwrap()
            .unwrap()
    }
}

fn at(id: &str, x: i64, y: i64) -> Value {
    json!({ "id": id, "at": [x.to_string(), y.to_string()] })
}

/// An outline as the commands take it: the rectangle from `(x0, y0)` to `(x1, y1)` millimetres.
fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Value {
    json!([
        [x0.to_string(), y0.to_string()],
        [x1.to_string(), y0.to_string()],
        [x1.to_string(), y1.to_string()],
        [x0.to_string(), y1.to_string()]
    ])
}

/// Ground at 0, First at 3 m, Second at 6 m; a floor F-1 of type `ty` on First, 8 m by 6 m; the
/// floor waste loaded, and a 100 mm one, P-1, at (2000, 3000) on F-1's top face, cut `depth`
/// millimetres into it, written by no command (`family.place` on a floor is the next piece).
async fn a_waste_in_a_floor(ty: &str, depth: i64) -> Stack {
    let stack = Stack::new().await;
    for (id, name, elevation) in [
        ("L-g", "Ground", "0"),
        ("L-1", "First", "3 m"),
        ("L-2", "Second", "6 m"),
    ] {
        let args = json!({ "level": id, "name": name, "elevation": elevation });
        stack.edit("level.create", args).await.unwrap();
    }
    stack.edit("floor.defaults", json!({})).await.unwrap();
    let boundary = json!({ "outer": [at("r0", 0, 0), at("r1", 8000, 0), at("r2", 8000, 6000),
                                     at("r3", 0, 6000)] });
    let floor = json!({ "element": "F-1", "type": ty, "level": "L-1", "boundary": boundary });
    stack.edit("floor.create", floor).await.unwrap();

    stack
        .edit("family.load", json!({ "recipe": WASTE }))
        .await
        .unwrap();
    let waste = families::read_record(&stack.record(WASTE_ID).await.unwrap()).unwrap();
    let floor = stack.record("F-1").await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let filled = records::recipe_at(&mut snapshot, &i("p"), &i(DOCUMENT), &floor, At::Now)
        .await
        .unwrap()
        .unwrap();
    let top = construct_regen::face_names(&Boxes.edition(), &filled)
        .unwrap()
        .into_iter()
        .find(|n| n.role == "top")
        .unwrap();
    let ty_key = Key::parse("w100").unwrap();
    let recipe = families::with_value(
        &families::of_family(&families::recipe(&waste.content, &ty_key), &waste),
        &Key::parse("cut_depth").unwrap(),
        &format!("length:q0:{}", depth * 6400),
    );
    let mut family = Element {
        id: i("P-1"),
        document: i(DOCUMENT),
        kind: "family".to_owned(),
        name: "P-1".to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe,
        props: BTreeMap::new(),
        references: Vec::new(),
    };
    hosting::write_at_point(&mut family, &i("F-1"), &top, mm(2000), mm(3000));
    stack.put(&family).await;
    stack
}

/// An opening drawn or a shaft made over a family's void, or the family moved over an opening or
/// a shaft, is refused in construct-openings' words naming both, and nothing is written; clear of
/// the void, each is kept.
#[tokio::test]
async fn what_would_meet_a_familys_void_is_refused_where_it_is_made() {
    let stack = a_waste_in_a_floor(CONCRETE, 500).await;
    let over = json!({ "element": "O-1", "host": "F-1", "outline": rect(1900, 2900, 2100, 3100) });
    assert_eq!(
        stack.edit("opening.draw", over).await.unwrap_err(),
        "opening O-1 and family P-1 overlap or touch; move one clear of the other"
    );
    assert!(stack.record("O-1").await.is_none());
    let shaft = json!({ "element": "S-1", "outline": rect(1980, 2980, 2020, 3020),
                        "level": "L-g", "top": "L-2" });
    assert_eq!(
        stack.edit("shaft.create", shaft).await.unwrap_err(),
        "family P-1 and shaft S-1 overlap or touch; move one clear of the other"
    );
    assert!(stack.record("S-1").await.is_none());

    let clear = json!({ "element": "O-2", "host": "F-1", "outline": rect(5000, 1000, 6000, 2000) });
    stack.edit("opening.draw", clear).await.unwrap();
    let shaft = json!({ "element": "S-2", "outline": rect(6500, 4000, 7000, 4500),
                        "level": "L-g", "top": "L-2" });
    stack.edit("shaft.create", shaft).await.unwrap();
    let before = stack.record("P-1").await.unwrap();
    for (by, other) in [
        (["3500 mm", "-1500 mm"], "opening O-2"),
        (["4750 mm", "1250 mm"], "shaft S-2"),
    ] {
        let refused = stack
            .edit("modify.move", json!({ "elements": ["P-1"], "by": by }))
            .await
            .unwrap_err();
        assert!(
            refused.contains(other) && refused.contains("family P-1"),
            "{refused}"
        );
        assert_eq!(stack.record("P-1").await.unwrap(), before);
    }
}

/// A family moved within its floor is kept; moved past its floor's edge, it is refused in the
/// builder's words before it is kept, and nothing is written; a floor turned 30 degrees with a
/// family on it is kept, and both build.
#[tokio::test]
async fn a_floor_or_a_family_on_it_is_checked_before_it_moves() {
    let stack = a_waste_in_a_floor(CONCRETE, 500).await;
    let start = stack.record("P-1").await.unwrap();
    let within = json!({ "elements": ["P-1"], "by": ["500 mm", "0"] });
    stack.edit("modify.move", within).await.unwrap();
    let before = stack.record("P-1").await.unwrap();
    assert_ne!(before, start);
    let refused = stack
        .edit(
            "modify.move",
            json!({ "elements": ["P-1"], "by": ["6100 mm", "0"] }),
        )
        .await
        .unwrap_err();
    assert!(refused.contains("family P-1"), "{refused}");
    assert_eq!(stack.record("P-1").await.unwrap(), before);

    let turn = json!({ "elements": ["F-1"], "about": ["0", "0"], "angle": "30°" });
    stack.edit("modify.rotate", turn).await.unwrap();
    stack.builds("F-1").await.unwrap();
    stack.builds("P-1").await.unwrap();
}

/// The generic commands that move an element turn a family at a point away, naming the command
/// that moves it.
#[tokio::test]
async fn the_generic_commands_name_the_one_that_moves_a_family_at_a_point() {
    let stack = a_waste_in_a_floor(CONCRETE, 500).await;
    for (cmd, args) in [
        (
            "element.move",
            json!({ "element": "P-1", "placement": { "x": 1, "y": 0, "z": 0 } }),
        ),
        ("hosted.move", json!({ "element": "P-1", "along": "1 m" })),
    ] {
        assert_eq!(
            stack.edit(cmd, args).await.unwrap_err(),
            "P-1 is a placed family at a point on its host: move it with modify.move.",
            "{cmd}"
        );
    }
}

/// `hosted.move` turns away anything at a point on its host, naming the command that moves it,
/// though it is no placed family (whose own refusal is asked before): a door written at a point on
/// the floor's top face.
#[tokio::test]
async fn hosted_move_turns_away_what_stands_at_a_point() {
    let stack = a_waste_in_a_floor(CONCRETE, 500).await;
    let top = FaceName {
        name: "box.top".to_owned(),
        role: "top".to_owned(),
    };
    let mut door = Element {
        id: i("D-9"),
        document: i(DOCUMENT),
        kind: "door".to_owned(),
        name: "D-9".to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: Recipe::construct("door.single", BTreeMap::new()),
        props: BTreeMap::new(),
        references: Vec::new(),
    };
    hosting::write_at_point(&mut door, &i("F-1"), &top, mm(1000), mm(1000));
    stack.put(&door).await;
    assert_eq!(
        stack
            .edit("hosted.move", json!({ "element": "D-9", "along": "1 m" }))
            .await
            .unwrap_err(),
        "D-9 stands at a point on its host: move it with modify.move."
    );
}

/// A family whose record names a face its floor does not have is refused when its floor is asked
/// to seat it, naming the face as lost (not as the wrong side of its floor): moved, P-1 written on
/// a face `box.lost` of F-1.
#[tokio::test]
async fn a_family_on_a_face_its_floor_lacks_is_refused_naming_the_face() {
    let stack = a_waste_in_a_floor(CONCRETE, 500).await;
    let mut family = stack.record("P-1").await.unwrap();
    let lost = FaceName {
        name: "box.lost".to_owned(),
        role: "top".to_owned(),
    };
    hosting::write_at_point(&mut family, &i("F-1"), &lost, mm(2000), mm(3000));
    stack.put(&family).await;
    let refused = stack
        .edit(
            "modify.move",
            json!({ "elements": ["P-1"], "by": ["100 mm", "0"] }),
        )
        .await
        .unwrap_err();
    assert!(
        refused.ends_with("has no face box.lost: what stood on it has lost its place."),
        "{refused}"
    );
    assert_eq!(stack.record("P-1").await.unwrap(), family);
}

/// A family put at a point on a host that is in the model but is not a floor or a ceiling (a
/// wall) is refused as the seat refuses such a host, naming what it is, not as a host that is not
/// in the model; the family's record stays as it was.
#[tokio::test]
async fn a_family_at_a_point_on_a_wall_is_refused_as_no_floor_or_ceiling() {
    let stack = a_waste_in_a_floor(CONCRETE, 500).await;
    stack
        .edit(
            "wall.type.create",
            json!({ "type": "wt", "name": "Partition", "assembly": { "core": { "exterior": 1, "interior": 2 },
                "layers": [
                    { "function": "finish", "thickness": "12.5 mm", "material": "plasterboard-gypsum", "wraps": true },
                    { "function": "structure", "thickness": "90 mm", "material": "concrete-regular", "wraps": false },
                    { "function": "finish", "thickness": "12.5 mm", "material": "plasterboard-gypsum", "wraps": true }] } }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "wall.draw",
            json!({ "element": "W-1", "type": "wt", "start": ["0", "0"], "end": ["4 m", "0"], "level": "L-1", "top": "L-2" }),
        )
        .await
        .unwrap();
    let mut family = stack.record("P-1").await.unwrap();
    let top = FaceName {
        name: "box.top".to_owned(),
        role: "top".to_owned(),
    };
    hosting::write_at_point(&mut family, &i("W-1"), &top, mm(2000), mm(0));
    stack.put(&family).await;
    let refused = stack
        .edit(
            "modify.move",
            json!({ "elements": ["P-1"], "by": ["100 mm", "0"] }),
        )
        .await
        .unwrap_err();
    assert!(
        refused.contains("W-1 is a wall.layered, not a floor, or a ceiling"),
        "{refused}"
    );
    assert!(!refused.contains("not in this model"), "{refused}");
    assert_eq!(stack.record("P-1").await.unwrap(), family);
}

/// A floor schedule lists a floor's quantities net of the voids of the families on it: a waste 100
/// mm square cut 100 mm into a 50 mm screed on 150 mm of concrete takes 50 mm of each layer's
/// volume and mass under it, and its square from the area; the perimeter and the thickness stay.
#[tokio::test]
async fn a_floor_schedule_is_net_of_a_familys_voids() {
    let stack = a_waste_in_a_floor(SCREED, 100).await;
    let fields = ["Area", "Perimeter", "Thickness", "Volume"];
    let args = json!({ "schedule": "S-1", "name": "Floors", "category": FLOORS.0,
                       "fields": fields.iter().map(|f| format!("quantity:{f}")).collect::<Vec<_>>() });
    stack.edit("schedule.create", args).await.unwrap();
    let table = stack.table("S-1").await;
    let cells: Vec<Option<String>> = table.rows[0]
        .cells
        .iter()
        .map(|cell| cell.value.clone())
        .collect();
    let want = [
        Quantity::Area(Area::from_mm2(48_000_000 - 10_000)),
        Quantity::Length(mm(28_000)),
        Quantity::Length(mm(200)),
        Quantity::Volume(Volume::from_mm3(9_600_000_000 - 1_000_000)),
    ];
    assert_eq!(
        cells,
        want.iter().map(|q| Some(q.stored())).collect::<Vec<_>>()
    );

    // Each layer the same way, on the floor's page.
    let floor = stack.record("F-1").await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let context = records::read_context(&mut snapshot, &i("p"), &i(DOCUMENT))
        .await
        .unwrap()
        .unwrap();
    let ty = records::type_of(&floor).unwrap();
    let ty = records::read_type(&mut snapshot, &i("p"), &i(DOCUMENT), &ty, &context)
        .await
        .unwrap()
        .unwrap();
    let (cuts, recesses) =
        construct_api::cloud::openings::floor_takes(&mut snapshot, &i("p"), &i(DOCUMENT), &floor)
            .await
            .unwrap();
    assert_eq!(cuts, Vec::<Vec<[i64; 2]>>::new());
    assert_eq!(recesses.len(), 1);
    let rows =
        |view: construct_regen::parameters::ElementView| -> BTreeMap<String, Option<String>> {
            view.parameters
                .into_iter()
                .map(|p| (p.id, p.value))
                .collect()
        };
    let net = rows(
        context
            .view_recessed(&floor, Some(&ty), &cuts, &recesses)
            .unwrap(),
    );
    let whole = rows(context.view_cut(&floor, Some(&ty), &cuts).unwrap());
    for (layer, volume) in [(1, 2_400_000_000_i64), (2, 7_200_000_000)] {
        let left = Quantity::Volume(Volume::from_mm3(volume - 500_000)).stored();
        let key = format!("floor.layer-{layer}.volume");
        assert_eq!(net[&key].as_deref(), Some(left.as_str()), "{key}");
    }
    assert_ne!(net["floor.layer-2.mass"], whole["floor.layer-2.mass"]);
    assert!(net["floor.layer-2.mass"].is_some());
}
