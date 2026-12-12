//! Families at a point on floors and ceilings, through the edit log on the test store (pieces A146
//! and A148, job 14.17). A floor waste is put at any point of the model on a floor's top
//! (`family.place`), moved on it and onto another floor (`family.move`), turned to any angle
//! (`family.turn`), retyped and given its own values, each undone and redone; a recessed light
//! hangs from the underside of a floor and of a ceiling; every refusal is in words. A floor
//! opening, a shaft or a move that would meet a family's void is refused in words where it is
//! made, never as a floor that fails to build; a floor turned under a family, or the family moved
//! past the floor's edge, is checked before it is kept; the generic commands name the command that
//! moves one; and a floor's quantities in a schedule are net of the voids of the families on it,
//! each layer less what the voids take from it.
//!
//! The builder is the stand-in, which cuts nothing; what the kernel's builder cuts on the same
//! records is measured in construct-regen's kernel suite and the server's `tests/kernel.rs`. The
//! fit each command asks is the builder's own rules, asked without an engine, so what is refused
//! here is refused on both.

// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::schedules::{ScheduleTable, read_table};
use construct_api::cloud::{Access, ProjectCommands, openings, walls};
use construct_categories::FLOORS;
use construct_model::element::{Element, Placement};
use construct_model::geometry::{FaceName, Geometry, Recipe};
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Team};
use construct_params::{Area, Length, Value as Quantity, Volume};
use construct_regen::hosting;
use construct_regen::parameters as records;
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
const PLASTER: &str = "ceiling-plaster-13";
/// The example floor waste's recipe (construct-families' `recipes`).
const WASTE: &str = include_str!("../../construct-families/recipes/floor-waste.json");
/// Its ID.
const WASTE_ID: &str = "01KAXF3M1Y0F100RWASTE00004";
/// The floor waste made a recessed light ([`light_text`]).
const LIGHT: &str = "office.downlight";
/// FW-1's void over its floor's edge, refused in the words its floor's openings and shafts are
/// fitted in (construct-openings).
const OVER_THE_EDGE: &str = "family FW-1 crosses or touches the edge of its floor: it must lie \
                             wholly inside the floor, clear of its edge";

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
            .unwrap_or_else(|| panic!("{id} is not built"))
    }

    /// Whether an element builds, or its failure in words.
    async fn builds(&self, id: &str) -> Result<(), String> {
        match self.built(id).await.result {
            BuiltResult::Shape { .. } => Ok(()),
            BuiltResult::Failed { code, message } => Err(format!("{code}: {message}")),
        }
    }

    /// `cmd` refused in `words`, and FW-1 as it was.
    async fn refuses(&self, cmd: &str, args: Value, words: &str) {
        let before = self.record("FW-1").await;
        let refused = self.edit(cmd, args.clone()).await.unwrap_err();
        assert_eq!(refused, words, "{cmd} {args}");
        assert_eq!(self.record("FW-1").await, before, "{cmd} {args} wrote");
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

/// Ground at 0, First at 3 m, Second at 6 m; a floor F-1 of type `ty` on First, 8 m by 6 m; and a
/// 100 mm floor waste, P-1, put at (2000, 3000) on F-1's top face, cut `depth` millimetres into it.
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
    let mut args = place("P-1", "F-1", "2000 mm", "3000 mm");
    args["values"] = json!({ "cut_depth": format!("{depth} mm") });
    stack.edit("family.place", args).await.unwrap();
    stack
}

/// `family.place`'s arguments for a 100 mm floor waste `id` on `host` at (`x`, `y`).
fn place(id: &str, host: &str, x: &str, y: &str) -> Value {
    json!({ "element": id, "family": WASTE_ID, "type": "w100", "host": host, "x": x, "y": y })
}

/// The floor waste's recipe made a recessed light: hosted on a ceiling, its void the same square
/// from the underside it hangs from up `cut_depth` into its host.
fn light_text() -> String {
    let mut recipe: Value = serde_json::from_str(WASTE).unwrap();
    recipe["id"] = json!(LIGHT);
    recipe["name"] = json!("Downlight");
    recipe["hosting"] = json!({ "host": "ceiling" });
    recipe["voids"][0]["start"] = json!("0 mm");
    recipe["voids"][0]["end"] = json!("cut_depth");
    for parameter in recipe["parameters"].as_array_mut().unwrap() {
        let id = parameter["definition"]["id"]
            .as_str()
            .unwrap()
            .replace(WASTE_ID, LIGHT);
        parameter["definition"]["id"] = json!(id);
    }
    recipe.to_string()
}

/// Ground at 0, First at 3 m, Second at 6 m; concrete floors (200 mm) F-1 on First and F-2 on
/// Second, each 8 m by 6 m; a wall W-1 on First; a plasterboard ceiling C-1 (13 mm) 2.7 m over
/// Ground, 8 m by 6 m; the floor waste and the downlight loaded.
async fn a_storey() -> Stack {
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
    for (id, level) in [("F-1", "L-1"), ("F-2", "L-2")] {
        let boundary = json!({ "outer": [at("r0", 0, 0), at("r1", 8000, 0), at("r2", 8000, 6000),
                                         at("r3", 0, 6000)] });
        let floor = json!({ "element": id, "type": CONCRETE, "level": level,
                            "boundary": boundary });
        stack.edit("floor.create", floor).await.unwrap();
    }
    let partition = walls::default_type_args().unwrap().remove(0);
    let ty = partition["type"].clone();
    stack.edit("wall.type.create", partition).await.unwrap();
    let draw = json!({ "element": "W-1", "type": ty, "start": ["1000 mm", "2000 mm"],
                       "end": ["5000 mm", "2000 mm"], "level": "L-1", "height": "2700 mm" });
    stack.edit("wall.draw", draw).await.unwrap();
    stack.edit("ceiling.defaults", json!({})).await.unwrap();
    let corner = |x: i64, y: i64| json!({ "at": [format!("{x} mm"), format!("{y} mm")] });
    let outline = json!({ "outer": [corner(0, 0), corner(8000, 0), corner(8000, 6000),
                                    corner(0, 6000)] });
    let ceiling = json!({ "element": "C-1", "type": PLASTER, "level": "L-g",
                          "offset": "2700 mm", "boundary": outline });
    stack.edit("ceiling.create", ceiling).await.unwrap();
    for recipe in [WASTE.to_owned(), light_text()] {
        stack
            .edit("family.load", json!({ "recipe": recipe }))
            .await
            .unwrap();
    }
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

/// A family turned on its floor is fitted again before it is kept (`family.turn`): a floor waste
/// 100 mm square, 10 mm clear of the floor's edge or of an opening, turned 45 degrees reaches 70.7
/// mm from its point and is refused in the words its floor's openings and shafts are fitted in,
/// naming what it meets, and nothing is written; turned 90 degrees it is still clear, and kept.
#[tokio::test]
async fn a_family_turned_into_its_floors_edge_or_an_opening_is_refused() {
    let stack = a_storey().await;
    stack
        .edit("family.place", place("FW-1", "F-1", "60 mm", "3 m"))
        .await
        .unwrap();
    let before = stack.record("FW-1").await.unwrap();
    stack
        .refuses(
            "family.turn",
            json!({ "element": "FW-1", "turn": "45" }),
            OVER_THE_EDGE,
        )
        .await;
    assert_eq!(stack.record("FW-1").await.unwrap(), before);
    stack
        .edit("family.turn", json!({ "element": "FW-1", "turn": "90" }))
        .await
        .unwrap();

    let opening =
        json!({ "element": "O-1", "host": "F-1", "outline": rect(2060, 2900, 2300, 3100) });
    stack.edit("opening.draw", opening).await.unwrap();
    stack
        .edit("family.place", place("FW-2", "F-1", "2 m", "3 m"))
        .await
        .unwrap();
    let before = stack.record("FW-2").await.unwrap();
    let refused = stack
        .edit("family.turn", json!({ "element": "FW-2", "turn": "45" }))
        .await
        .unwrap_err();
    assert!(
        refused.contains("opening O-1") && refused.contains("family FW-2"),
        "{refused}"
    );
    assert_eq!(stack.record("FW-2").await.unwrap(), before);
    stack
        .edit("family.turn", json!({ "element": "FW-2", "turn": "90" }))
        .await
        .unwrap();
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
            "P-1 is a placed family: move it to another point, or onto another floor or \
             ceiling, with family.move.",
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

/// A floor waste is put at a point on a floor's top: its record names the floor's top face, holds
/// its point in the floor's frame and its turn, has its family's category and its floor's level,
/// and sits at that point of the model. A point need not be whole millimetres, nor a turn a
/// quarter turn. It is moved on its floor (a coordinate alone keeps the other) and onto the floor
/// above at the same point of the model (in that floor's frame, on its level), turned, retyped and
/// given its own depth, each undone and redone to the same record; deleted and put back.
#[tokio::test]
async fn a_floor_waste_is_put_on_a_floor_moved_turned_and_deleted_with_undo() {
    let stack = a_storey().await;
    let mut args = place("FW-1", "F-1", "2 m", "3 m");
    args["turn"] = json!("30");
    stack.edit("family.place", args).await.unwrap();
    let placed = stack.record("FW-1").await.unwrap();
    assert_eq!(placed.kind, "family");
    assert_eq!(placed.props["@host.x"], "length:q0:12800000");
    assert_eq!(placed.props["@host.y"], "length:q0:19200000");
    assert_eq!(placed.props["@place.turn"], "angle:270000000");
    assert_eq!(placed.references.len(), 1);
    assert_eq!(placed.references[0].element.as_str(), "F-1");
    assert_eq!(placed.references[0].signature.as_deref(), Some("top"));
    assert_eq!(
        [placed.placement.x, placed.placement.y, placed.placement.z],
        [2000, 3000, 0]
    );
    let tie = construct_levels::base_of(&placed).unwrap().unwrap();
    assert_eq!(tie.level, i("L-1"));
    stack.builds("F-1").await.unwrap();
    stack.builds("FW-1").await.unwrap();

    // Moved on its floor, a quarter of a millimetre past 2.5 m: x alone keeps y; where it already
    // is, refused.
    stack
        .edit(
            "family.move",
            json!({ "element": "FW-1", "x": "2500.25 mm" }),
        )
        .await
        .unwrap();
    let moved = stack.record("FW-1").await.unwrap();
    assert_eq!(moved.props["@host.x"], "length:q0:16001600");
    assert_eq!(moved.props["@host.y"], "length:q0:19200000");
    assert_eq!([moved.placement.x, moved.placement.y], [2500, 3000]);
    stack
        .refuses(
            "family.move",
            json!({ "element": "FW-1", "x": "2500.25 mm" }),
            "FW-1 is already there.",
        )
        .await;
    stack
        .edit("family.move", json!({ "element": "FW-1", "y": "3500 mm" }))
        .await
        .unwrap();
    let moved = stack.record("FW-1").await.unwrap();
    assert_eq!(moved.props["@host.x"], "length:q0:16001600");
    assert_eq!(moved.props["@host.y"], "length:q0:22400000");

    // Onto the floor above, moved a metre out of line, at the same point of the model, on its
    // level. A floor keeps its placement at the origin (a move moves its boundary), so its frame
    // is the plan's.
    let shift = json!({ "elements": ["F-2"], "by": ["-1000 mm", "0"] });
    stack.edit("modify.move", shift).await.unwrap();
    assert_eq!(stack.record("F-2").await.unwrap().placement.x, 0);
    stack
        .edit("family.move", json!({ "element": "FW-1", "host": "F-2" }))
        .await
        .unwrap();
    let above = stack.record("FW-1").await.unwrap();
    assert_eq!(above.references.len(), 1);
    assert_eq!(above.references[0].element.as_str(), "F-2");
    assert_eq!(above.references[0].signature.as_deref(), Some("top"));
    assert_eq!(above.props["@host.x"], "length:q0:16001600");
    assert_eq!(above.props["@host.y"], "length:q0:22400000");
    assert_eq!([above.placement.x, above.placement.y], [2500, 3500]);
    let tie = construct_levels::base_of(&above).unwrap().unwrap();
    assert_eq!(tie.level, i("L-2"));
    stack.builds("F-2").await.unwrap();
    // And back, the point given in the model.
    stack
        .edit(
            "family.move",
            json!({ "element": "FW-1", "host": "F-1", "x": "3 m" }),
        )
        .await
        .unwrap();
    let back = stack.record("FW-1").await.unwrap();
    assert_eq!(back.references[0].element.as_str(), "F-1");
    assert_eq!(back.props["@host.x"], "length:q0:19200000");
    assert_eq!(back.props["@host.y"], "length:q0:22400000");
    stack
        .edit("family.move", json!({ "element": "FW-1", "host": "F-2" }))
        .await
        .unwrap();

    // Turned to any angle; a turn it has, or the same less a whole turn, is refused.
    stack
        .edit("family.turn", json!({ "element": "FW-1", "turn": "200" }))
        .await
        .unwrap();
    assert_eq!(
        stack.record("FW-1").await.unwrap().props["@place.turn"],
        "angle:1800000000"
    );
    stack.builds("FW-1").await.unwrap();
    for turn in ["200", "-160"] {
        stack
            .refuses(
                "family.turn",
                json!({ "element": "FW-1", "turn": turn }),
                "FW-1 already faces that way.",
            )
            .await;
    }

    // Retyped, and given its own depth.
    stack
        .edit(
            "family.retype",
            json!({ "element": "FW-1", "type": "w150" }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "family.set",
            json!({ "element": "FW-1", "values": { "cut_depth": "50 mm" } }),
        )
        .await
        .unwrap();
    let last = stack.record("FW-1").await.unwrap();
    assert_eq!(last.recipe.args["type"], "w150");

    // Undo steps back through every change to the placing, and redo forward again.
    for _ in 0..9 {
        stack.edit("edit.undo", json!({})).await.unwrap();
    }
    assert_eq!(stack.record("FW-1").await.unwrap(), placed);
    for _ in 0..9 {
        stack.edit("edit.redo", json!({})).await.unwrap();
    }
    assert_eq!(stack.record("FW-1").await.unwrap(), last);

    // Deleted, and put back.
    stack
        .edit("family.delete", json!({ "element": "FW-1" }))
        .await
        .unwrap();
    assert!(stack.record("FW-1").await.is_none());
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.record("FW-1").await.unwrap(), last);
}

/// A recessed light hangs from the underside of a floor (the floor's whole thickness under its
/// top) and of a ceiling, naming that face; it moves from the one to the other at the same point.
#[tokio::test]
async fn a_recessed_light_hangs_from_the_underside_of_a_floor_or_a_ceiling() {
    let stack = a_storey().await;
    let args = json!({ "element": "DL-1", "family": LIGHT, "type": "w100", "host": "F-1",
                       "x": "1 m", "y": "1 m" });
    stack.edit("family.place", args).await.unwrap();
    let light = stack.record("DL-1").await.unwrap();
    assert_eq!(light.references[0].element.as_str(), "F-1");
    assert_eq!(light.references[0].signature.as_deref(), Some("bottom"));
    assert_eq!(
        [light.placement.x, light.placement.y, light.placement.z],
        [1000, 1000, -200]
    );
    stack
        .edit("family.move", json!({ "element": "DL-1", "host": "C-1" }))
        .await
        .unwrap();
    let light = stack.record("DL-1").await.unwrap();
    assert_eq!(light.references[0].element.as_str(), "C-1");
    assert_eq!(light.references[0].signature.as_deref(), Some("bottom"));
    assert_eq!(
        [light.placement.x, light.placement.y, light.placement.z],
        [1000, 1000, -13]
    );
    let tie = construct_levels::base_of(&light).unwrap().unwrap();
    assert_eq!(tie.level, i("L-g"));
    stack.builds("C-1").await.unwrap();
    stack.builds("DL-1").await.unwrap();
}

/// Every refusal of putting a family on a floor or a ceiling, and of changing one there, in words;
/// nothing is written by one.
#[tokio::test]
async fn a_family_on_a_floor_is_refused_in_words() {
    let stack = a_storey().await;
    let mut cases: Vec<(Value, String)> = Vec::new();
    let mut no_host = place("FW-1", "F-1", "1 m", "1 m");
    no_host.as_object_mut().unwrap().remove("host");
    cases.push((
        no_host,
        "Floor waste sits on a floor: which one? Name it as its host.".to_owned(),
    ));
    let mut no_point = place("FW-1", "F-1", "1 m", "1 m");
    no_point.as_object_mut().unwrap().remove("y");
    cases.push((
        no_point,
        "Floor waste needs the point it is put at: x and y.".to_owned(),
    ));
    for (key, value) in [
        ("side", "exterior"),
        ("along", "1 m"),
        ("up", "1 m"),
        ("level", "L-1"),
    ] {
        let mut wrong = place("FW-1", "F-1", "1 m", "1 m");
        wrong[key] = json!(value);
        cases.push((
            wrong,
            "Floor waste sits on a floor: it takes the one it is on (host), a point (x and y) \
             and a turn, not a side, a position along a wall, a height or a level."
                .to_owned(),
        ));
    }
    cases.push((
        place("FW-1", "F-9", "1 m", "1 m"),
        "There is no element F-9 in this model: Floor waste sits on a floor.".to_owned(),
    ));
    cases.push((
        place("FW-1", "W-1", "1 m", "1 m"),
        "W-1 is not a floor or a ceiling: Floor waste sits on a floor.".to_owned(),
    ));
    cases.push((
        place("FW-1", "C-1", "1 m", "1 m"),
        "C-1 is a ceiling: a family hosted on a floor sits on the top of a floor.".to_owned(),
    ));
    let mut odd = place("FW-1", "F-1", "1 m", "1 m");
    odd["turn"] = json!("north");
    let words = stack.edit("family.place", odd.clone()).await.unwrap_err();
    cases.push((odd, words));
    // Its void would cross the floor's edge: the words the floor's openings and shafts are fitted
    // in, naming it.
    stack
        .refuses(
            "family.place",
            place("FW-1", "F-1", "0", "1 m"),
            OVER_THE_EDGE,
        )
        .await;
    for (args, words) in cases {
        stack.refuses("family.place", args, &words).await;
    }

    // Placed, then each change it is refused.
    stack
        .edit("family.place", place("FW-1", "F-1", "1 m", "1 m"))
        .await
        .unwrap();
    stack
        .refuses(
            "family.move",
            json!({ "element": "FW-1" }),
            "A move needs a point (x and y) or another floor or ceiling (host).",
        )
        .await;
    // Each of a wall's or a level's own moves alone is refused, a point given with it or not.
    for (key, value) in [
        ("side", "exterior"),
        ("along", "1 m"),
        ("up", "1 m"),
        ("level", "L-1"),
    ] {
        for with_point in [false, true] {
            let mut args = json!({ "element": "FW-1" });
            args[key] = json!(value);
            if with_point {
                args["x"] = json!("2 m");
                args["y"] = json!("2 m");
            }
            stack
                .refuses(
                    "family.move",
                    args,
                    "FW-1 is on a floor or a ceiling: move it to another point (x and y) or onto \
                     another (host), not along a wall, up it or to a level.",
                )
                .await;
        }
    }
    stack
        .refuses(
            "family.move",
            json!({ "element": "FW-1", "host": "W-1" }),
            "W-1 is not a floor or a ceiling: Floor waste sits on a floor.",
        )
        .await;
    stack
        .refuses(
            "family.move",
            json!({ "element": "FW-1", "host": "C-1" }),
            "C-1 is a ceiling: a family hosted on a floor sits on the top of a floor.",
        )
        .await;
    stack
        .refuses(
            "family.move",
            json!({ "element": "FW-1", "x": "8000 mm" }),
            OVER_THE_EDGE,
        )
        .await;
    stack
        .refuses(
            "family.flip",
            json!({ "element": "FW-1" }),
            "FW-1 is on a floor or a ceiling, which has no other side for it: turn it with \
             family.turn.",
        )
        .await;
    // The floor it sits on is not deleted under it.
    let refused = stack
        .edit("element.delete", json!({ "element": "F-1" }))
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "F-1 still hosts 1 element: delete them, or host them elsewhere, first."
    );
}

/// A family's void is fitted with the floor's openings and the shafts through it: a family put or
/// moved where its void would meet an opening or a shaft is refused in the floor builder's words
/// naming the family and the other, and nothing is written; so is an opening or a shaft redrawn
/// over its void.
#[tokio::test]
async fn a_familys_void_and_an_opening_or_a_shaft_keep_apart() {
    let stack = a_storey().await;
    let draw = json!({ "element": "O-1", "host": "F-1", "outline": rect(1000, 1000, 2000, 2000) });
    stack.edit("opening.draw", draw).await.unwrap();
    let make = json!({ "element": "S-1", "outline": rect(5000, 1000, 6000, 2000),
                       "level": "L-g", "top": "L-2" });
    stack.edit("shaft.create", make).await.unwrap();
    for (x, y, what) in [
        ("1950 mm", "1500 mm", "opening O-1"),
        ("5000 mm", "1500 mm", "shaft S-1"),
    ] {
        let refused = stack
            .edit("family.place", place("FW-1", "F-1", x, y))
            .await
            .unwrap_err();
        assert!(refused.contains("family FW-1"), "{refused}");
        assert!(refused.contains(what), "{refused}");
        assert!(stack.record("FW-1").await.is_none());
    }
    stack
        .edit("family.place", place("FW-1", "F-1", "3 m", "3 m"))
        .await
        .unwrap();
    for (x, y, what) in [
        ("1950 mm", "1500 mm", "opening O-1"),
        ("5000 mm", "1500 mm", "shaft S-1"),
    ] {
        let before = stack.record("FW-1").await;
        let refused = stack
            .edit("family.move", json!({ "element": "FW-1", "x": x, "y": y }))
            .await
            .unwrap_err();
        assert!(refused.contains("family FW-1"), "{refused}");
        assert!(refused.contains(what), "{refused}");
        assert_eq!(stack.record("FW-1").await, before);
    }
    let outline = json!({ "element": "O-1", "outline": rect(2500, 2500, 3200, 3200) });
    let refused = stack.edit("opening.outline", outline).await.unwrap_err();
    assert!(refused.contains("family FW-1"), "{refused}");
    let outline = json!({ "element": "S-1", "outline": rect(2800, 2800, 3200, 3200) });
    let refused = stack.edit("shaft.outline", outline).await.unwrap_err();
    assert!(refused.contains("shaft S-1"), "{refused}");
    // Beside it, an opening is drawn as before: both openings and the shaft through it cut the
    // floor, and the family's void is taken from its layers.
    let beside =
        json!({ "element": "O-2", "host": "F-1", "outline": rect(4000, 4000, 4500, 4500) });
    stack.edit("opening.draw", beside).await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let floor = stack.record("F-1").await.unwrap();
    let (cuts, recesses) = openings::floor_takes(&mut snapshot, &i("p"), &i(DOCUMENT), &floor)
        .await
        .unwrap();
    assert_eq!((cuts.len(), recesses.len()), (3, 1));
}

/// A family is not put on a sloped floor, in the builder's words (`ShapedFloorCut`), as an opening
/// through one is not made.
#[tokio::test]
async fn a_family_is_not_put_on_a_sloped_floor() {
    let stack = a_storey().await;
    let fall = json!({ "element": "F-1", "slope": { "tail": ["0", "0"], "head": ["8000", "0"],
                       "at_tail": "0", "at_head": "-40 mm" } });
    stack.edit("floor.slope", fall).await.unwrap();
    let refused = stack
        .edit("family.place", place("FW-1", "F-1", "2 m", "2 m"))
        .await
        .unwrap_err();
    assert!(
        refused.contains(
            "is sloped or its shape is edited, and a family is not put on such a floor yet"
        ),
        "{refused}"
    );
    assert!(stack.record("FW-1").await.is_none());
}
