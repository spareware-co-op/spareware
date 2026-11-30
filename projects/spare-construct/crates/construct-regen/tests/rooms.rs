//! A room through the log and the regenerator, on the test store: found from the layered walls of
//! its level by their inner faces, up to the level above; built again when a wall moves, is made
//! or is deleted, its record never written; kept and reported not enclosed when its loop is
//! broken; a door in a wall of its loop leaves it enclosed; a second room in one loop is
//! redundant, naming the first, and takes the loop over when the first is deleted. The records go
//! in as they are, through commands of this file's own that only store or delete them: the
//! commands that place rooms are a later job's (construct-api).
//!
//! The builder is the stand-in, which builds a room as the box around its outer loop; the
//! kernel's own room is the kernel suite's (`tests/kernel_suite`).

#![cfg(feature = "server")]
// The crate denies these outside tests (Cargo.toml); clippy.toml's allow-*-in-tests settings don't
// reach helpers outside `#[test]` functions, and a broken helper must stop the test loudly.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_categories::{CategoryTable, WALLS};
use construct_levels::{Level, Tie, write_base};
use construct_model::element::{Element, Placement};
use construct_model::geometry::{Geometry, Recipe};
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Model, Reads};
use construct_params::{Area, Choice, Definition, Holder, Kind, Length, ProjectParams, Value};
use construct_regen::parameters::{self, At, Context, TYPE_KEY};
use construct_regen::regenerator::{Pass, Regenerator};
use construct_regen::stand_in::Boxes;
use construct_regen::wall_plan::Layered;
use construct_regen::walls::{self, type_arg};
use construct_regen::{hosting, joins, rooms};
use construct_rooms::{Bound, Bounding, Bounds, Limit, Outcome as Room, Outline, room_record};
use construct_walls::{
    FLIPPED, LOCATION_LINE, LocationLine, default_wall_types, location_line_value,
};
use kit_core::Id;
use kit_ops::{Change, Edit};
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Scope, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Clock, Commands, Context as Moment, Orderers, Outcome, Reply};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const PROJECT: &str = "p";
const DOCUMENT: &str = "doc";
const CONCRETE: &str = "wall-concrete-200";
/// The defaults' 250 mm outer wall: 110 mm brick, a 40 mm cavity, a 0 mm wrap, a 90 mm timber
/// frame and a 10 mm lining, from the exterior.
const VENEER: &str = "wall-brick-veneer-90";
/// The defaults' 115 mm partition: 12.5 mm linings either side of a 90 mm timber stud.
const STUD: &str = "wall-partition-stud-90";
const MM: i64 = 6400;

/// The room bounding a server's tools declare for walls (construct-api's, job 6.3b): this crate
/// knows no tool, so its tests declare the one they build with.
const WALLS_BOUND: &[Bounding] = &[Bounding {
    category: WALLS,
    default: true,
}];
const DECLARED: &[(&str, &[Bounding])] = &[("wall", WALLS_BOUND)];

fn bounds() -> Bounds {
    Bounds::new(DECLARED)
}

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

/// The only commands here: `put` stores a record as it is (`{"record": ...}`), `delete` takes
/// one away (`{"id": ...}`), and `model` makes the document on the stand-in's edition.
struct Puts;

impl Commands<Memory> for Puts {
    fn version(&self) -> u32 {
        1
    }

    fn permit(
        &self,
        _: &Scope,
        _: &Edit,
    ) -> impl Future<Output = Result<Result<(), String>, StoreError>> + Send {
        std::future::ready(Ok(Ok(())))
    }

    async fn apply(
        &self,
        txn: &mut <Memory as Kv>::Txn,
        _: &Moment<'_>,
        edit: &Edit,
    ) -> Result<Outcome, StoreError> {
        if edit.cmd == "model" {
            let place = Place::Model {
                project: i(PROJECT),
                model: edit.target.clone(),
            };
            let model = Model {
                id: edit.target.clone(),
                name: "Doc".to_owned(),
                team: i("t"),
                package: "Doc package".to_owned(),
                edition: Boxes.edition(),
            };
            txn.put(place.key(), to_row(&model)?).await?;
            return Ok(Ok(Applied::default()));
        }
        if edit.cmd == "delete" {
            let piece = i(edit.args["id"].as_str().unwrap());
            let pointer = kit_store::Place::Piece {
                project: i(PROJECT),
                document: edit.target.clone(),
                piece: piece.clone(),
            };
            let before: Option<String> = read_row(txn, &pointer.key()).await?;
            txn.delete(pointer.key()).await?;
            return Ok(Ok(Applied {
                changes: vec![Change {
                    piece,
                    before: before.map(|h| i(&h)),
                    after: None,
                }],
                ..Applied::default()
            }));
        }
        let record: Element = serde_json::from_value(edit.args["record"].clone()).unwrap();
        let bytes = to_row(&record)?;
        let hash = i(&kit_ops::sha256_hex(&bytes));
        let place = kit_store::Place::Record {
            project: i(PROJECT),
            hash: hash.clone(),
        };
        txn.put(place.key(), bytes).await?;
        let pointer = kit_store::Place::Piece {
            project: i(PROJECT),
            document: edit.target.clone(),
            piece: record.id.clone(),
        };
        let before: Option<String> = read_row(txn, &pointer.key()).await?;
        txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
        Ok(Ok(Applied {
            changes: vec![Change {
                piece: record.id,
                before: before.map(|h| i(&h)),
                after: Some(hash),
            }],
            ..Applied::default()
        }))
    }
}

/// The orderer's time, fixed.
struct Fixed;

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        1_000_000
    }
}

struct Stack {
    store: Memory,
    orderers: Orderers<Memory, Puts>,
    regen: Regenerator<Memory, MemoryFiles>,
    next: AtomicU64,
}

impl Stack {
    /// A document with the wall parameters, the concrete wall type, level L-0 at 0 and level L-1
    /// at 3000 mm.
    async fn new() -> Self {
        let store = Memory::new();
        let orderers = Orderers::new(store.clone(), Arc::new(Puts), Arc::new(Fixed), 50);
        let regen = Regenerator::new(store.clone(), MemoryFiles::default(), Arc::new(Boxes))
            .with_bounds(bounds());
        let stack = Self {
            store,
            orderers,
            regen,
            next: AtomicU64::new(0),
        };
        stack.run("model", json!({})).await;
        stack
            .put(&parameters::table_record(&i(DOCUMENT), &table()).unwrap())
            .await;
        let context = Context::new(table()).unwrap();
        let ty = default_wall_types(&context.params, &context.categories)
            .unwrap()
            .into_iter()
            .find(|ty| ty.id().as_str() == CONCRETE)
            .unwrap();
        stack.put(&ty.to_record(&i(DOCUMENT))).await;
        for (id, mm) in [("L-0", 0), ("L-1", 3000)] {
            let level = Level::new(i(id), id, Length::from_mm(mm), true).unwrap();
            stack.put(&level.to_record(&i(DOCUMENT))).await;
        }
        stack
    }

    async fn run(&self, cmd: &str, args: Json) {
        let n = self.next.fetch_add(1, Ordering::SeqCst);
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
        let reply = self
            .orderers
            .run(&Scope::Project(i(PROJECT)), edit)
            .await
            .unwrap();
        assert!(matches!(reply, Reply::Ack { .. }), "{reply:?}");
    }

    async fn put(&self, record: &Element) {
        self.run("put", json!({ "record": record })).await;
    }

    /// Stores the default wall type `id` too.
    async fn put_type(&self, id: &str) {
        let context = Context::new(table()).unwrap();
        let ty = default_wall_types(&context.params, &context.categories)
            .unwrap()
            .into_iter()
            .find(|ty| ty.id().as_str() == id)
            .unwrap();
        self.put(&ty.to_record(&i(DOCUMENT))).await;
    }

    async fn delete(&self, id: &str) {
        self.run("delete", json!({ "id": id })).await;
    }

    async fn built(&self, id: &str) -> BuiltElement {
        self.regen.catch_up(&i(PROJECT)).await.unwrap();
        let place = Place::Built {
            project: i(PROJECT),
            document: i(DOCUMENT),
            element: i(id),
        };
        let mut snapshot = self.store.snapshot().await.unwrap();
        read_row(&mut snapshot, &place.key())
            .await
            .unwrap()
            .unwrap()
    }

    /// An element's built bounds, or its failure's code and words.
    async fn bounds(&self, id: &str) -> Result<([i64; 3], [i64; 3]), String> {
        match self.built(id).await.result {
            BuiltResult::Shape { bounds, .. } => Ok((bounds.min, bounds.max)),
            BuiltResult::Failed { code, message } => Err(format!("{code}: {message}")),
        }
    }

    /// What a room's `reads` row lists.
    async fn reads(&self, id: &str) -> Vec<String> {
        self.regen.catch_up(&i(PROJECT)).await.unwrap();
        let place = Place::Reads {
            project: i(PROJECT),
            document: i(DOCUMENT),
            element: i(id),
        };
        let mut snapshot = self.store.snapshot().await.unwrap();
        let row: Option<Reads> = read_row(&mut snapshot, &place.key()).await.unwrap();
        row.unwrap_or_default().records.into_iter().collect()
    }

    /// A wall's outline as it is built now, in grid steps of the model's plan (every wall here is
    /// placed at the origin): its recipe with its joints made, as `/filled` gives it, and the
    /// outline they shape; `None` when no joint changes it.
    async fn joined(&self, wall: &Element) -> Option<Vec<[i64; 2]>> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let recipe = joins::recipe_at(&mut snapshot, &i(PROJECT), &i(DOCUMENT), wall, At::Now)
            .await
            .unwrap()
            .unwrap();
        Layered::of(&recipe)
            .unwrap()
            .joined
            .map(|joints| joints.outline)
    }

    /// The walls of level L-0 as a room reads them now.
    async fn bounds_on(&self) -> Vec<Bound> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        rooms::bounds_on(
            &mut snapshot,
            &i(PROJECT),
            &i(DOCUMENT),
            &i("L-0"),
            At::Now,
            bounds(),
        )
        .await
        .unwrap()
    }

    /// What becomes of a room as the document stands now.
    async fn room(&self, record: &Element) -> Room {
        let mut snapshot = self.store.snapshot().await.unwrap();
        rooms::found_at(
            &mut snapshot,
            &i(PROJECT),
            &i(DOCUMENT),
            record,
            At::Now,
            bounds(),
        )
        .await
        .unwrap()
        .unwrap()
    }
}

/// A document's parameters with the two wall instance parameters bound to walls.
fn table() -> ProjectParams {
    let categories = CategoryTable::new();
    let choices = LocationLine::ALL
        .iter()
        .map(|line| Choice::new(line.key(), line.label()))
        .collect();
    let line =
        Definition::choice(i(LOCATION_LINE), "Location line", Holder::Instance, choices).unwrap();
    let flipped = Definition::new(i(FLIPPED), "Flipped", Kind::YesNo, Holder::Instance).unwrap();
    ProjectParams::new()
        .add_project_parameter(line)
        .unwrap()
        .add_project_parameter(flipped)
        .unwrap()
        .bind(
            &categories,
            &i(LOCATION_LINE),
            &[WALLS],
            Holder::Instance,
            Some(location_line_value(LocationLine::WallCentre)),
        )
        .unwrap()
        .bind(
            &categories,
            &i(FLIPPED),
            &[WALLS],
            Holder::Instance,
            Some(Value::YesNo(false)),
        )
        .unwrap()
}

fn q0(steps: i64) -> String {
    Value::Length(Length::from_steps(steps)).stored()
}

fn on(level: &str) -> Tie {
    Tie {
        level: i(level),
        offset: Length::from_mm(0),
    }
}

/// A 200 mm concrete wall on level L-0, its centre line from `start` to `end` in millimetres,
/// 2700 mm high, its layers read from its type.
fn wall(id: &str, start: [i64; 2], end: [i64; 2]) -> Element {
    typed_wall(CONCRETE, id, start, end, 2700)
}

/// A wall of the default type `ty` on level L-0, its centre line from `start` to `end` and its
/// height in millimetres, its layers read from its type.
fn typed_wall(ty: &str, id: &str, start: [i64; 2], end: [i64; 2], height: i64) -> Element {
    let mm = |v: i64| q0(v * MM);
    let mut args = BTreeMap::new();
    args.insert("start".to_owned(), json!([mm(start[0]), mm(start[1])]));
    args.insert("end".to_owned(), json!([mm(end[0]), mm(end[1])]));
    args.insert("height".to_owned(), json!(mm(height)));
    args.insert("layers".to_owned(), type_arg());
    let mut props = BTreeMap::new();
    props.insert(
        parameters::CATEGORY_KEY.to_owned(),
        parameters::write_category(WALLS),
    );
    props.insert(TYPE_KEY.to_owned(), ty.to_owned());
    write_base(&mut props, Some(&on("L-0")));
    Element {
        id: i(id),
        document: i(DOCUMENT),
        kind: "wall".to_owned(),
        name: id.to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: Recipe::construct("wall.layered", args),
        props,
        references: Vec::new(),
    }
}

/// Four walls drawn centre line to centre line round a 4000 by 3000 mm box, the west one at `west`.
fn box_walls(west: i64) -> Vec<Element> {
    vec![
        wall("W-S", [0, 0], [4000, 0]),
        wall("W-E", [4000, 0], [4000, 3000]),
        wall("W-N", [4000, 3000], [0, 3000]),
        wall("W-W", [west, 3000], [west, 0]),
    ]
}

/// Room `id` on level L-0 at `at` (millimetres), up to `limit`.
fn room(id: &str, number: &str, at: [i64; 2], limit: &Limit) -> Element {
    let at = at.map(|v| Length::checked_from_mm(v).unwrap());
    room_record(
        &i(id),
        &i(DOCUMENT),
        "Kitchen",
        number,
        at,
        &on("L-0"),
        limit,
    )
    .unwrap()
}

fn mm2(v: i64) -> Area {
    Area::from_mm2(v)
}

/// The room's area, or the word of what became of it.
fn area(outcome: &Room) -> Result<Area, &'static str> {
    match outcome {
        Room::Enclosed { measures, .. } => Ok(measures.area),
        other => Err(other.word()),
    }
}

/// Through the log: a room is found from the walls of its level by their inner faces, up to the
/// level above; its `reads` row lists its levels and its walls; when a wall moves, is deleted or
/// is made, the room is built again and its record is never written.
#[tokio::test]
async fn a_room_follows_the_walls_round_it() {
    let stack = Stack::new().await;
    for wall in box_walls(0) {
        stack.put(&wall).await;
    }
    let up = Limit::Level(on("L-1"));
    let kitchen = room("R-1", "101", [2000, 1000], &up);
    stack.put(&kitchen).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([100, 100, 0], [3900, 2900, 3000]))
    );
    let input = stack.built("R-1").await.input;
    assert_eq!(
        stack.reads("R-1").await,
        ["L-0", "L-1", "W-E", "W-N", "W-S", "W-W"]
    );
    let Room::Enclosed { measures, found } = stack.room(&kitchen).await else {
        panic!("not enclosed")
    };
    assert_eq!(measures.area, mm2(10_640_000));
    assert_eq!(measures.perimeter, Length::from_mm(13_200));
    assert_eq!(
        measures.volume,
        mm2(10_640_000).checked_mul(Length::from_mm(3000)).unwrap()
    );
    assert_eq!(found.outer[0].at, [100 * MM, 100 * MM]);

    // The west wall moves 500 mm in.
    stack.put(&wall("W-W", [500, 3000], [500, 0])).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([600, 100, 0], [3900, 2900, 3000]))
    );
    assert_eq!(area(&stack.room(&kitchen).await), Ok(mm2(9_240_000)));

    // The north wall is deleted: the room stays, not enclosed, with no area.
    stack.delete("W-N").await;
    let failed = stack.bounds("R-1").await.unwrap_err();
    assert!(
        failed.starts_with("NotEnclosed: room 101 Kitchen"),
        "{failed}"
    );
    assert_eq!(stack.built("R-1").await.input, input, "its record is kept");
    assert_eq!(area(&stack.room(&kitchen).await), Err("not enclosed"));

    // Drawn again, it closes the loop; a partition made across the room halves it.
    stack.put(&wall("W-N", [4000, 3000], [0, 3000])).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([600, 100, 0], [3900, 2900, 3000]))
    );
    stack.put(&wall("W-P", [3000, 0], [3000, 3000])).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([600, 100, 0], [2900, 2900, 3000]))
    );
    assert!(stack.reads("R-1").await.contains(&"W-P".to_owned()));
    assert_eq!(area(&stack.room(&kitchen).await), Ok(mm2(2300 * 2800)));
    assert_eq!(stack.built("R-1").await.input, input, "never written");
}

/// A door in a wall of the loop does not break it; a second room in the same loop is redundant,
/// naming the first, and takes the loop over when the first is deleted; a room in the other half
/// of a T-meeting is a room of its own.
#[tokio::test]
async fn a_door_leaves_a_room_enclosed_and_a_second_room_is_redundant() {
    let stack = Stack::new().await;
    for wall in box_walls(0) {
        stack.put(&wall).await;
    }
    let host = wall("W-S", [0, 0], [4000, 0]);
    let context = Context::new(table()).unwrap();
    let ty = default_wall_types(&context.params, &context.categories)
        .unwrap()
        .into_iter()
        .find(|ty| ty.id().as_str() == CONCRETE)
        .unwrap();
    let filled = walls::filled(&host.recipe, &context, &host, Some(&ty)).unwrap();
    let face = construct_regen::stand_in::names(&filled)
        .unwrap()
        .into_iter()
        .find(|n| n.role == "interior")
        .unwrap();
    let mut door = Element {
        id: i("D-1"),
        document: i(DOCUMENT),
        kind: "door".to_owned(),
        name: "D-1".to_owned(),
        level: 0,
        placement: Placement { x: 0, y: 0, z: 0 },
        recipe: Recipe::construct(
            "door.single",
            serde_json::from_value(json!({ "width": 900, "thickness": 200, "height": 2100 }))
                .unwrap(),
        ),
        props: BTreeMap::new(),
        references: Vec::new(),
    };
    hosting::write(
        &mut door,
        &i("W-S"),
        &face,
        Length::from_mm(1000),
        Length::from_mm(0),
    );
    stack.put(&door).await;
    let height = Limit::Height(Length::from_mm(2700));
    let first = room("R-1", "101", [2000, 1000], &height);
    stack.put(&first).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([100, 100, 0], [3900, 2900, 2700])),
        "the doorway does not open the loop"
    );

    let second = room("R-2", "102", [3000, 2000], &height);
    stack.put(&second).await;
    let failed = stack.bounds("R-2").await.unwrap_err();
    assert!(
        failed.starts_with("Redundant: room 102 Kitchen"),
        "{failed}"
    );
    assert!(failed.contains("R-1"), "{failed}");
    assert_eq!(
        stack.room(&second).await,
        Room::Redundant { first: i("R-1") }
    );
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([100, 100, 0], [3900, 2900, 2700])),
        "the first keeps it"
    );

    stack.delete("R-1").await;
    assert_eq!(
        stack.bounds("R-2").await,
        Ok(([100, 100, 0], [3900, 2900, 2700])),
        "the second takes the loop over"
    );

    // A partition in two T's: the room on its other side is its own.
    stack.put(&wall("W-P", [1500, 0], [1500, 3000])).await;
    let west = room("R-3", "103", [500, 1500], &height);
    stack.put(&west).await;
    assert_eq!(
        stack.bounds("R-3").await,
        Ok(([100, 100, 0], [1400, 2900, 2700]))
    );
    assert_eq!(
        stack.bounds("R-2").await,
        Ok(([1600, 100, 0], [3900, 2900, 2700]))
    );
    assert_eq!(area(&stack.room(&west).await), Ok(mm2(1300 * 2800)));

    // A point in a wall is refused in words, and the record stays.
    let lost = room("R-4", "104", [1500, 1500], &height);
    stack.put(&lost).await;
    let failed = stack.bounds("R-4").await.unwrap_err();
    assert!(failed.starts_with("PointInWall"), "{failed}");
}

/// A room's loop in millimetres, corner by corner.
fn loop_mm(outcome: &Room) -> Vec<[i64; 2]> {
    let Room::Enclosed { found, .. } = outcome else {
        panic!("not enclosed: {outcome:?}")
    };
    found.outer.iter().map(|c| c.at.map(|v| v / MM)).collect()
}

/// An L-shaped room meets its walls where their joint puts their faces, worked by hand (issue
/// 1329). Six 250 mm brick veneer walls 3000 mm high, drawn on their centre lines from (0,0) to
/// (8000,0), (8000,3000), (4000,3000), (4000,6000), (0,6000) and back, exterior out; a room at
/// (2000,2000) up to level L-1 at 3000 mm. Each inner face is 125 mm in from its line, so the
/// room's outline is (125,125) (7875,125) (7875,2875) (3875,2875) (3875,5875) (125,5875): at
/// (4000,3000), the corner that points into the room, the two inner faces meet at the one point
/// (3875,2875).
/// - Area: 7750 x 2750 + 3750 x 3000 = 21,312,500 + 11,250,000 = 32,562,500 mm2. Check: the
///   centre lines enclose 8000 x 3000 + 4000 x 3000 = 36,000,000; less the perimeter 28,000 x 125
///   = 3,500,000; plus 5 outward corners x 125 x 125 = 78,125; less 1 inward corner x 15,625:
///   32,562,500.
/// - Perimeter: 7750 + 2750 + 4000 + 3000 + 3750 + 5750 = 27,000 mm.
/// - Volume to 3000 mm: 32,562,500 x 3000 = 97,687,500,000 mm3.
///
/// Read from each wall's plain rectangle instead of its joined outline, the inward corner keeps a
/// 125 by 125 mm notch, (4000,2875) (4000,3000) (3875,3000): 32,578,125 mm2 and
/// 97,734,375,000 mm3, one 15,625 mm2 square too much.
#[tokio::test]
async fn an_l_shaped_room_meets_its_inward_corner_where_the_walls_join() {
    let stack = Stack::new().await;
    stack.put_type(VENEER).await;
    let line = [
        [0, 0],
        [8000, 0],
        [8000, 3000],
        [4000, 3000],
        [4000, 6000],
        [0, 6000],
    ];
    let walls: Vec<Element> = (0..6)
        .map(|k| {
            typed_wall(
                VENEER,
                &format!("W-{}", k + 1),
                line[k],
                line[(k + 1) % 6],
                3000,
            )
        })
        .collect();
    for wall in &walls {
        stack.put(wall).await;
    }
    let up = Limit::Level(on("L-1"));
    let l_room = room("R-1", "101", [2000, 2000], &up);
    stack.put(&l_room).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([125, 125, 0], [7875, 5875, 3000]))
    );
    let outcome = stack.room(&l_room).await;
    assert_eq!(
        loop_mm(&outcome),
        [
            [125, 125],
            [7875, 125],
            [7875, 2875],
            [3875, 2875],
            [3875, 5875],
            [125, 5875],
        ]
    );
    let Room::Enclosed { measures, found } = outcome else {
        panic!("not enclosed")
    };
    assert_eq!(measures.area, mm2(32_562_500));
    assert_eq!(measures.perimeter, Length::from_mm(27_000));
    assert_eq!(
        measures.volume,
        mm2(32_562_500).checked_mul(Length::from_mm(3000)).unwrap()
    );
    assert_eq!(found.walls.len(), 6);

    // The room reads each wall by its outline as it is built, every corner joined.
    let bounds = stack.bounds_on().await;
    assert_eq!(bounds.len(), 6);
    for (bound, wall) in bounds.iter().zip(&walls) {
        assert_eq!(bound.wall, wall.id);
        let built = stack.joined(wall).await.unwrap();
        assert_eq!(bound.outline, Outline::Polygon(built));
    }
}

/// Rooms either side of a partition that meets the outer walls in two T's, by layer priority,
/// worked by hand: a 6000 by 4000 mm box of 250 mm brick veneer walls drawn on their centre lines,
/// 3000 mm high, a 115 mm stud partition on x = 3000 from wall to wall. At each T the partition's
/// 90 mm stud runs through the outer wall's 10 mm lining to its frame, and its 12.5 mm linings stop
/// at the outer lining's face, so the outer wall's joined outline has a 10 mm notch where the stud
/// goes in; the rooms still meet the faces at one point. Each room is 2942.5 - 125 = 2817.5 by
/// 3875 - 125 = 3750 mm: 10,565,625 mm2, perimeter 2 x (2817.5 + 3750) = 13,135 mm, volume to
/// 3000 mm 31,696,875,000 mm3.
#[tokio::test]
async fn rooms_either_side_of_a_t_meet_the_faces_as_the_layers_join() {
    let stack = Stack::new().await;
    stack.put_type(VENEER).await;
    stack.put_type(STUD).await;
    for (id, start, end) in [
        ("W-S", [0, 0], [6000, 0]),
        ("W-E", [6000, 0], [6000, 4000]),
        ("W-N", [6000, 4000], [0, 4000]),
        ("W-W", [0, 4000], [0, 0]),
    ] {
        stack.put(&typed_wall(VENEER, id, start, end, 3000)).await;
    }
    let partition = typed_wall(STUD, "W-P", [3000, 0], [3000, 4000], 3000);
    stack.put(&partition).await;
    // The stud's 90 mm, x = 2955 to 3045, goes 10 mm into the south wall, to its frame's face.
    let south = stack
        .joined(&typed_wall(VENEER, "W-S", [0, 0], [6000, 0], 3000))
        .await
        .unwrap();
    for corner in [[2955, 125], [2955, 115], [3045, 115], [3045, 125]] {
        assert!(south.contains(&corner.map(|v| v * MM)), "{south:?}");
    }
    let up = Limit::Level(on("L-1"));
    let west = room("R-1", "101", [1500, 2000], &up);
    let east = room("R-2", "102", [4500, 2000], &up);
    stack.put(&west).await;
    stack.put(&east).await;
    let corners = |x0: i64, x1: i64| {
        vec![
            [x0, 125 * MM],
            [x1, 125 * MM],
            [x1, 3875 * MM],
            [x0, 3875 * MM],
        ]
    };
    // 2942.5 and 3057.5 mm, the partition's faces, in steps.
    let (face_w, face_e) = (2942 * MM + MM / 2, 3057 * MM + MM / 2);
    for (record, x0, x1) in [(&west, 125 * MM, face_w), (&east, face_e, 5875 * MM)] {
        let Room::Enclosed { measures, found } = stack.room(record).await else {
            panic!("not enclosed")
        };
        let at: Vec<[i64; 2]> = found.outer.iter().map(|c| c.at).collect();
        assert_eq!(at, corners(x0, x1));
        assert_eq!(measures.area, mm2(10_565_625));
        assert_eq!(measures.perimeter, Length::from_mm(13_135));
        assert_eq!(
            measures.volume,
            mm2(10_565_625).checked_mul(Length::from_mm(3000)).unwrap()
        );
    }
}

/// Four rooms round two partitions that cross (job 6.1), worked by hand: the 6000 by 4000 mm box
/// of 250 mm brick veneer walls, 3000 mm high, a 115 mm stud partition on x = 3000 and another on
/// y = 2000, each from wall to wall. Where they cross, the partition of the lower ID runs through
/// and the other is cut in two; each keeps its whole outline, so every room meets the partitions'
/// faces at one point: the south-west room runs from (125, 125) to (2942.5, 1942.5), 2817.5 by
/// 1817.5 mm, 5,120,806.25 mm2 (5,120,806.25 is 2817.5 x 1817.5), and so on round the crossing.
#[tokio::test]
async fn rooms_meet_two_partitions_that_cross() {
    let stack = Stack::new().await;
    stack.put_type(VENEER).await;
    stack.put_type(STUD).await;
    for (id, start, end) in [
        ("W-S", [0, 0], [6000, 0]),
        ("W-E", [6000, 0], [6000, 4000]),
        ("W-N", [6000, 4000], [0, 4000]),
        ("W-W", [0, 4000], [0, 0]),
    ] {
        stack.put(&typed_wall(VENEER, id, start, end, 3000)).await;
    }
    let across = typed_wall(STUD, "W-P1", [3000, 0], [3000, 4000], 3000);
    let along = typed_wall(STUD, "W-P2", [0, 2000], [6000, 2000], 3000);
    stack.put(&across).await;
    stack.put(&along).await;
    // The crossing is joined: the partition along y runs through, the other is cut in two.
    let mut snapshot = stack.store.snapshot().await.unwrap();
    for (wall, other) in [(&across, "W-P2"), (&along, "W-P1")] {
        let recipe = joins::recipe_at(&mut snapshot, &i(PROJECT), &i(DOCUMENT), wall, At::Now)
            .await
            .unwrap()
            .unwrap();
        let with = &recipe.args["joins"]["with"];
        assert!(
            with.as_array().unwrap().iter().any(|w| w == other),
            "{}: {with}",
            wall.id
        );
    }
    let (w, e) = (2942 * MM + MM / 2, 3057 * MM + MM / 2);
    let (s, n) = (1942 * MM + MM / 2, 2057 * MM + MM / 2);
    let up = Limit::Level(on("L-1"));
    for (id, at, x0, x1, y0, y1) in [
        ("R-1", [1500, 1000], 125 * MM, w, 125 * MM, s),
        ("R-2", [4500, 1000], e, 5875 * MM, 125 * MM, s),
        ("R-3", [4500, 3000], e, 5875 * MM, n, 3875 * MM),
        ("R-4", [1500, 3000], 125 * MM, w, n, 3875 * MM),
    ] {
        let record = room(id, id, at, &up);
        stack.put(&record).await;
        let Room::Enclosed { measures, found } = stack.room(&record).await else {
            panic!("{id}: not enclosed")
        };
        let corners: Vec<[i64; 2]> = found.outer.iter().map(|c| c.at).collect();
        assert_eq!(corners, [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], "{id}");
        let area = i128::from(x1 - x0) * i128::from(y1 - y0);
        assert_eq!(
            measures.area.whole_square_steps(),
            Some(area),
            "{id}: the rectangle's area, exactly"
        );
    }
}

/// A room in a box whose corners are butted, and one whose corners are squared off, as a person
/// chose them (job 6.1): inside, a butt or a square-off at a right angle meets the room's faces
/// where a mitre does, so the room is the same 5750 by 3750 mm rectangle, 21,562,500 mm2; the
/// walls' outlines differ only outside it.
#[tokio::test]
async fn a_room_in_a_box_of_butted_or_squared_corners_meets_the_same_faces() {
    for kind in ["butt", "square-off"] {
        let stack = Stack::new().await;
        stack.put_type(VENEER).await;
        // Each corner's choice is kept by the wall of the lower ID: south and east by the east,
        // east and north by the east, north and west by the north, west and south by the south;
        // the south and the north run through.
        let walls = [
            ("W-S", [0, 0], [6000, 0], vec![("W-W", "W-S")]),
            (
                "W-E",
                [6000, 0],
                [6000, 4000],
                vec![("W-N", "W-N"), ("W-S", "W-S")],
            ),
            ("W-N", [6000, 4000], [0, 4000], vec![("W-W", "W-N")]),
            ("W-W", [0, 4000], [0, 0], vec![]),
        ];
        for (id, start, end, choices) in walls {
            let mut wall = typed_wall(VENEER, id, start, end, 3000);
            if !choices.is_empty() {
                let with: serde_json::Map<String, Json> = choices
                    .into_iter()
                    .map(|(other, first)| {
                        (other.to_owned(), json!({ "first": first, "kind": kind }))
                    })
                    .collect();
                wall.recipe
                    .args
                    .insert("joining".to_owned(), json!({ "with": with }));
            }
            stack.put(&wall).await;
        }
        let south = stack
            .joined(&typed_wall(VENEER, "W-S", [0, 0], [6000, 0], 3000))
            .await
            .unwrap();
        // The south wall runs through to the east and west walls' outer faces.
        assert!(south.contains(&[6125 * MM, -125 * MM]), "{kind}: {south:?}");
        let record = room("R-1", "101", [3000, 2000], &Limit::Level(on("L-1")));
        stack.put(&record).await;
        let outcome = stack.room(&record).await;
        assert_eq!(
            loop_mm(&outcome),
            [[125, 125], [5875, 125], [5875, 3875], [125, 3875]],
            "{kind}"
        );
        let Room::Enclosed { measures, .. } = outcome else {
            panic!("not enclosed")
        };
        assert_eq!(measures.area, mm2(21_562_500), "{kind}");
    }
}

/// A room separation line on level L-0 from `from` to `to`, in millimetres.
fn separation(id: &str, from: [i64; 2], to: [i64; 2]) -> Element {
    let point = |p: [i64; 2]| p.map(|v| Length::checked_from_mm(v).unwrap());
    construct_rooms::room_line_record(&i(id), &i(DOCUMENT), &on("L-0"), point(from), point(to))
        .unwrap()
}

/// A separation line splits an open plan into two rooms through the log: before it the later room
/// is redundant, after it each room is its own loop and their `reads` rows list the line; moved,
/// both rooms are built again; deleted, the later room is redundant again. The line's own display
/// is its two ends, flat.
#[tokio::test]
async fn a_separation_line_splits_the_rooms_it_crosses_and_follows_its_moves() {
    let stack = Stack::new().await;
    for wall in box_walls(0) {
        stack.put(&wall).await;
    }
    let up = Limit::Level(on("L-1"));
    let kitchen = room("R-1", "101", [700, 1500], &up);
    let living = room("R-2", "102", [3000, 1500], &up);
    stack.stack_rooms(&kitchen, &living).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([100, 100, 0], [3900, 2900, 3000]))
    );
    assert!(
        stack
            .bounds("R-2")
            .await
            .unwrap_err()
            .starts_with("Redundant: room 102 Kitchen")
    );

    stack
        .put(&separation("RL-1", [1500, 0], [1500, 3000]))
        .await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([100, 100, 0], [1500, 2900, 3000]))
    );
    assert_eq!(
        stack.bounds("R-2").await,
        Ok(([1500, 100, 0], [3900, 2900, 3000]))
    );
    assert_eq!(area(&stack.room(&kitchen).await), Ok(mm2(1400 * 2800)));
    assert_eq!(area(&stack.room(&living).await), Ok(mm2(2400 * 2800)));
    assert!(stack.reads("R-1").await.contains(&"RL-1".to_owned()));
    assert!(stack.reads("R-2").await.contains(&"RL-1".to_owned()));
    // The line is built as its two ends.
    assert_eq!(
        stack.bounds("RL-1").await,
        Ok(([1500, 0, 0], [1500, 3000, 0]))
    );

    // Moved 1000 mm east: both rooms are built again.
    stack
        .put(&separation("RL-1", [2500, 0], [2500, 3000]))
        .await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([100, 100, 0], [2500, 2900, 3000]))
    );
    assert_eq!(area(&stack.room(&living).await), Ok(mm2(1400 * 2800)));

    // Deleted: one loop, so the later room is redundant again.
    stack.delete("RL-1").await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([100, 100, 0], [3900, 2900, 3000]))
    );
    assert!(
        stack
            .bounds("R-2")
            .await
            .unwrap_err()
            .starts_with("Redundant: room 102 Kitchen")
    );

    // A line that crosses nothing is kept and changes nothing.
    stack
        .put(&separation("RL-2", [9000, 0], [9000, 3000]))
        .await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([100, 100, 0], [3900, 2900, 3000]))
    );
    assert_eq!(
        stack.bounds("RL-2").await,
        Ok(([9000, 0, 0], [9000, 3000, 0]))
    );
}

impl Stack {
    /// Stores two rooms.
    async fn stack_rooms(&self, a: &Element, b: &Element) {
        self.put(a).await;
        self.put(b).await;
    }

    /// What becomes of an area as the document stands now.
    async fn area(&self, record: &Element) -> construct_regen::rooms::AreaWorked {
        let mut snapshot = self.store.snapshot().await.unwrap();
        rooms::area_worked_at(&mut snapshot, &i(PROJECT), &i(DOCUMENT), record, At::Now)
            .await
            .unwrap()
            .unwrap()
    }
}

/// An area boundary line of scheme `S-1` on level L-0, in millimetres.
fn boundary(id: &str, from: [i64; 2], to: [i64; 2]) -> Element {
    let point = |p: [i64; 2]| p.map(|v| Length::checked_from_mm(v).unwrap());
    construct_rooms::area_line_record(
        &i(id),
        &i(DOCUMENT),
        &i("S-1"),
        &on("L-0"),
        point(from),
        point(to),
    )
    .unwrap()
}

/// An area is found from the area boundary lines of its scheme and level alone, through the log:
/// the gross area of an L, built flat; walls bound no area; a gap in the lines leaves it not
/// enclosed and closing it takes it back; a line of another scheme is not read; a changed line builds
/// the area again.
#[tokio::test]
async fn an_area_is_found_from_the_boundary_lines_of_its_scheme_alone() {
    let stack = Stack::new().await;
    for wall in box_walls(0) {
        stack.put(&wall).await;
    }
    stack
        .put(
            &construct_rooms::scheme_record(
                &i("S-1"),
                &i(DOCUMENT),
                "Gross",
                construct_rooms::Measure::Gross,
            )
            .unwrap(),
        )
        .await;
    let corners = [
        [0, 0],
        [10_000, 0],
        [10_000, 4000],
        [4000, 4000],
        [4000, 8000],
        [0, 8000],
    ];
    for k in 0..corners.len() {
        stack
            .put(&boundary(
                &format!("AL-{k}"),
                corners[k],
                corners[(k + 1) % corners.len()],
            ))
            .await;
    }
    let at = |p: [i64; 2]| p.map(|v| Length::checked_from_mm(v).unwrap());
    let gross = construct_rooms::area_record(
        &i("A-1"),
        &i(DOCUMENT),
        &i("S-1"),
        "Level 0",
        "G1",
        at([2000, 2000]),
        &on("L-0"),
    );
    stack.put(&gross).await;
    assert_eq!(
        stack.bounds("A-1").await,
        Ok(([0, 0, 0], [10_000, 8000, 0]))
    );
    let (filled, measures) = stack.area(&gross).await;
    assert!(filled.is_ok());
    let measures = measures.unwrap();
    // 10000 x 4000 + 4000 x 4000 = 56 square metres, 36 metres round.
    assert_eq!(measures.area, mm2(56_000_000));
    assert_eq!(measures.perimeter, Length::from_mm(36_000));
    assert!(stack.reads("A-1").await.contains(&"AL-3".to_owned()));

    // A line removed: the area stays, not enclosed; put back, it is found again.
    stack.delete("AL-3").await;
    let failed = stack.bounds("A-1").await.unwrap_err();
    assert!(
        failed.starts_with("NotEnclosed: area G1 Level 0"),
        "{failed}"
    );
    stack
        .put(&boundary("AL-3", [4000, 4000], [4000, 8000]))
        .await;
    assert_eq!(
        stack.bounds("A-1").await,
        Ok(([0, 0, 0], [10_000, 8000, 0]))
    );

    // Walls do not bound an area, and a line of another scheme is not read.
    let other = construct_rooms::area_line_record(
        &i("AL-x"),
        &i(DOCUMENT),
        &i("S-2"),
        &on("L-0"),
        at([2000, 0]),
        at([2000, 8000]),
    )
    .unwrap();
    stack.put(&other).await;
    let (_, measures) = stack.area(&gross).await;
    assert_eq!(measures.unwrap().area, mm2(56_000_000));
    assert_eq!(
        stack.bounds("A-1").await,
        Ok(([0, 0, 0], [10_000, 8000, 0]))
    );
}

/// A 200 mm concrete wall on `level`, its base `offset` millimetres from it, its centre line from
/// `start` to `end` and its height in millimetres.
fn wall_on(
    level: &str,
    offset: i32,
    id: &str,
    start: [i64; 2],
    end: [i64; 2],
    height: i64,
) -> Element {
    let mut wall = typed_wall(CONCRETE, id, start, end, height);
    let tie = Tie {
        level: i(level),
        offset: Length::from_mm(offset),
    };
    write_base(&mut wall.props, Some(&tie));
    wall
}

/// Room `id` on `level` at `at` (millimetres), 2700 mm high.
fn room_on(level: &str, id: &str, at: [i64; 2]) -> Element {
    let at = at.map(|v| Length::checked_from_mm(v).unwrap());
    let limit = Limit::Height(Length::from_mm(2700));
    room_record(
        &i(id),
        &i(DOCUMENT),
        "Kitchen",
        "201",
        at,
        &on(level),
        &limit,
    )
    .unwrap()
}

impl Stack {
    /// Sets how far above level `id` (at `elevation` millimetres) its rooms are found.
    async fn found_at_height(&self, id: &str, elevation: i32, height: Option<i32>) {
        let level = Level::new(i(id), id, Length::from_mm(elevation), true)
            .unwrap()
            .with_computation_height(height.map(Length::from_mm))
            .unwrap();
        self.put(&level.to_record(&i(DOCUMENT))).await;
    }
}

/// The plan extent of a room as built, in millimetres, or its failure's code and words.
fn in_plan(built: Result<([i64; 3], [i64; 3]), String>) -> Result<([i64; 2], [i64; 2]), String> {
    built.map(|(low, high)| ([low[0], low[1]], [high[0], high[1]]))
}

/// Job 6.3c: a room on L-1 (3000 mm, found 1200 mm up) is enclosed by three walls of its own level
/// and a west wall based one level down that rises 6000 mm, through the room's height: its loop
/// runs along that wall and its `reads` row lists it. Cut to 3000 mm, the wall ends at L-1 and
/// never reaches the room's height, and the regenerator finds the room again on its own: not
/// enclosed. Raised again, enclosed again.
#[tokio::test]
async fn a_wall_based_one_level_down_reaching_up_through_the_rooms_height_bounds_it() {
    let mut stack = Stack::new().await;
    for wall in [
        wall_on("L-1", 0, "W-S", [0, 0], [4000, 0], 2700),
        wall_on("L-1", 0, "W-E", [4000, 0], [4000, 3000], 2700),
        wall_on("L-1", 0, "W-N", [4000, 3000], [0, 3000], 2700),
        wall_on("L-0", 0, "W-W", [0, 3000], [0, 0], 6000),
    ] {
        stack.put(&wall).await;
    }
    let upstairs = room_on("L-1", "R-1", [2000, 1000]);
    stack.put(&upstairs).await;
    assert_eq!(
        in_plan(stack.bounds("R-1").await),
        Ok(([100, 100], [3900, 2900]))
    );
    assert_eq!(area(&stack.room(&upstairs).await), Ok(mm2(3800 * 2800)));
    assert!(stack.reads("R-1").await.contains(&"W-W".to_owned()));

    // A regenerator that holds nothing of the document (a server just started) finds the room
    // again all the same: how high the wall stood is read from its built row.
    stack.regen = Regenerator::new(stack.store.clone(), MemoryFiles::default(), Arc::new(Boxes))
        .with_bounds(bounds());

    // Cut to 3000 mm it ends at L-1: below the room's height, it bounds nothing there.
    stack
        .put(&wall_on("L-0", 0, "W-W", [0, 3000], [0, 0], 3000))
        .await;
    let failed = stack.bounds("R-1").await.unwrap_err();
    assert!(
        failed.starts_with("NotEnclosed: room 201 Kitchen"),
        "{failed}"
    );
    assert_eq!(area(&stack.room(&upstairs).await), Err("not enclosed"));

    // Raised to 4500 mm it reaches 1500 mm above L-1, past the room's 1200: enclosed again.
    stack
        .put(&wall_on("L-0", 0, "W-W", [0, 3000], [0, 0], 4500))
        .await;
    assert_eq!(
        in_plan(stack.bounds("R-1").await),
        Ok(([100, 100], [3900, 2900]))
    );
}

/// Job 6.3c: a 600 mm upstand across a room of L-0 stops below the room's height (1200 mm): the
/// room is one, the upstand's length of floor and all. Found 300 mm up instead (L-0's own
/// computation height), the upstand stands there and splits the room; the room is found again
/// because it reads its level.
#[tokio::test]
async fn a_600_mm_upstand_does_not_bound_a_room() {
    let stack = Stack::new().await;
    for wall in box_walls(0) {
        stack.put(&wall).await;
    }
    stack
        .put(&wall_on("L-0", 0, "W-U", [3000, 0], [3000, 3000], 600))
        .await;
    let up = Limit::Level(on("L-1"));
    let kitchen = room("R-1", "101", [2000, 1000], &up);
    stack.put(&kitchen).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([100, 100, 0], [3900, 2900, 3000]))
    );
    assert_eq!(area(&stack.room(&kitchen).await), Ok(mm2(3800 * 2800)));
    assert!(!stack.reads("R-1").await.contains(&"W-U".to_owned()));

    stack.found_at_height("L-0", 0, Some(300)).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([100, 100, 0], [2900, 2900, 3000]))
    );
    assert_eq!(area(&stack.room(&kitchen).await), Ok(mm2(2800 * 2800)));

    // Back to the default: one room again.
    stack.found_at_height("L-0", 0, None).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([100, 100, 0], [3900, 2900, 3000]))
    );
}

/// Job 6.3c: a bulkhead hanging from L-1 (3000 mm) 600 mm down across a room of L-0, from 2400 to
/// 3000 mm, starts above the room's height (1200 mm) and bounds nothing; nor does one on L-0 with
/// its base 2400 mm up. Found 2500 mm up instead, the bulkhead from above stands there and splits
/// the room.
#[tokio::test]
async fn a_bulkhead_hanging_from_above_does_not_bound_a_room() {
    let stack = Stack::new().await;
    for wall in box_walls(0) {
        stack.put(&wall).await;
    }
    stack
        .put(&wall_on("L-1", -600, "W-B", [3000, 0], [3000, 3000], 600))
        .await;
    stack
        .put(&wall_on("L-0", 2400, "W-C", [1000, 0], [1000, 3000], 300))
        .await;
    let up = Limit::Level(on("L-1"));
    let kitchen = room("R-1", "101", [2000, 1000], &up);
    stack.put(&kitchen).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([100, 100, 0], [3900, 2900, 3000]))
    );
    assert_eq!(area(&stack.room(&kitchen).await), Ok(mm2(3800 * 2800)));

    stack.found_at_height("L-0", 0, Some(2500)).await;
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([1100, 100, 0], [2900, 2900, 3000]))
    );
    assert_eq!(area(&stack.room(&kitchen).await), Ok(mm2(1800 * 2800)));
    assert!(stack.reads("R-1").await.contains(&"W-B".to_owned()));
}

/// The body a pass built room `id` to, if it built it again.
fn built_again(pass: &Pass, id: &str) -> Option<Id> {
    pass.bodies
        .get(&i(DOCUMENT))
        .and_then(|bodies| bodies.get(&i(id)))
        .cloned()
}

/// Job 6.3c (piece A108): how high a wall stood, read from its built row, is widened by a
/// millimetre each way, so a room may be found again that the wall never reached; what it is
/// found to be does not change. A wall on L-0 4200 mm high stops at the height L-1's rooms are
/// found at (3000 + 1200 mm), so it does not stand there. Moved by a regenerator that holds its
/// outline (its span 0 to 4200 mm), the room on L-1 is not built again; moved by one that holds
/// nothing (a server just started), its built row's span reaches 4201 mm, past L-1's height, and
/// the room is built again for that alone: to the same body, its built and `reads` rows as they
/// were. The control: a wall 4199 mm high, whose built row's span reaches only 4200 mm and so
/// does not stand at L-1's height even widened, moved by a regenerator that holds nothing, leaves
/// the room alone.
#[tokio::test]
async fn a_room_found_again_only_for_a_built_rows_widened_span_is_unchanged() {
    let mut stack = Stack::new().await;
    for wall in [
        wall_on("L-1", 0, "W-S", [0, 0], [4000, 0], 2700),
        wall_on("L-1", 0, "W-E", [4000, 0], [4000, 3000], 2700),
        wall_on("L-1", 0, "W-N", [4000, 3000], [0, 3000], 2700),
        wall_on("L-1", 0, "W-W", [0, 3000], [0, 0], 2700),
        wall_on("L-0", 0, "W-X", [1000, 500], [1000, 2500], 4200),
        wall_on("L-0", 0, "W-Y", [3000, 500], [3000, 2500], 4199),
    ] {
        stack.put(&wall).await;
    }
    stack.put(&room_on("L-1", "R-1", [2000, 1000])).await;
    let before = stack.built("R-1").await;
    let reads = stack.reads("R-1").await;
    let BuiltResult::Shape { body, .. } = &before.result else {
        panic!("R-1 builds: {:?}", before.result);
    };
    assert!(!reads.contains(&"W-X".to_owned()));

    // Moved by the regenerator that holds its outline: the wall is built again, the room is not.
    stack
        .put(&wall_on("L-0", 0, "W-X", [1200, 500], [1200, 2500], 4200))
        .await;
    let held = stack.regen.catch_up(&i(PROJECT)).await.unwrap();
    assert!(built_again(&held, "W-X").is_some());
    assert_eq!(built_again(&held, "R-1"), None);

    // Moved by a regenerator that holds nothing: the room is built again, to what it was.
    stack.regen = Regenerator::new(stack.store.clone(), MemoryFiles::default(), Arc::new(Boxes))
        .with_bounds(bounds());
    stack
        .put(&wall_on("L-0", 0, "W-X", [1400, 500], [1400, 2500], 4200))
        .await;
    let fresh = stack.regen.catch_up(&i(PROJECT)).await.unwrap();
    assert!(built_again(&fresh, "W-X").is_some());
    assert_eq!(built_again(&fresh, "R-1").as_ref(), Some(body));
    assert_eq!(stack.built("R-1").await, before);
    assert_eq!(stack.reads("R-1").await, reads);

    // The control: a wall that does not reach L-1's height even widened, moved by a regenerator
    // that holds nothing, is built again and leaves the room alone.
    stack.regen = Regenerator::new(stack.store.clone(), MemoryFiles::default(), Arc::new(Boxes))
        .with_bounds(bounds());
    stack
        .put(&wall_on("L-0", 0, "W-Y", [3200, 500], [3200, 2500], 4199))
        .await;
    let control = stack.regen.catch_up(&i(PROJECT)).await.unwrap();
    assert!(built_again(&control, "W-Y").is_some());
    assert_eq!(built_again(&control, "R-1"), None);
    assert_eq!(stack.built("R-1").await, before);
}
