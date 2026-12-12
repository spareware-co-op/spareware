//! Doors and windows at the edges of their walls through the edit log, on the test store (piece
//! A106): an opening may reach or pass its wall's top, touch or pass its ends, or start below its
//! base, and the wall is cut clean through there; a door stands at a height above its wall's base
//! as a window does. Each wall's one-face area, as a page and a schedule read it, is worked by hand
//! as the wall less the part of each opening inside it.
//!
//! The walls are the house script's (`tests/house/house.json`): the south wall `W-s`, 8000 mm long
//! and 3000 mm high (Ground to First), 250 mm thick in layers of 110, 40, 0, 90 and 10 mm, so its
//! whole face is 24,000,000 mm2; and walls of its type drawn here.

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

use construct_api::cloud::schedules::{ScheduleTable, read_table};
use construct_api::cloud::warnings::read_warnings;
use construct_api::cloud::{Access, ProjectCommands};
use construct_categories::WALLS;
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{Project, Team};
use construct_params::{Area, Length, Value, Volume};
use construct_regen::parameters::{self as records, ParameterView};
use construct_regen::stand_in::Boxes;
use construct_regen::wall_measure::read_only_view;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::Memory;
use kit_store::{Kv, Scope, Txn, to_row};
use kit_sync::{Clock, Orderers, Reply};
use serde_json::{Value as Json, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const DOCUMENT: &str = "doc";
const CLAIM_MS: u64 = 30_000;
const SCRIPT: &str = include_str!("house/house.json");
const DOOR: &str = "library.doors-windows.single-swing-door";
const WINDOW: &str = "library.doors-windows.fixed-window";
const BRICK: &str = "wall-brick-veneer-90";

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

struct Stack {
    store: Memory,
    orderers: Orderers<Memory, ProjectCommands<Memory, Yes>>,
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
        stack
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

    /// Lets every claim run out.
    fn later(&self) {
        self.clock.0.fetch_add(CLAIM_MS + 1, Ordering::SeqCst);
    }

    /// Runs the house script's steps `wanted` says yes to, in the script's order.
    async fn build(&self, wanted: impl Fn(&str, &str) -> bool) {
        let script: Json = serde_json::from_str(SCRIPT).unwrap();
        for step in script["steps"].as_array().unwrap() {
            let cmd = step["cmd"].as_str().unwrap();
            let args = step["args"].clone();
            let element = args["element"].as_str().unwrap_or_default().to_owned();
            if wanted(cmd, &element) {
                self.edit(cmd, args).await.unwrap_or_else(|why| {
                    panic!("{cmd} {element}: {why}");
                });
            }
        }
    }

    async fn record(&self, id: &str) -> Element {
        let mut snapshot = self.store.snapshot().await.unwrap();
        records::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
            .await
            .unwrap()
            .map(|(_, record)| record)
            .unwrap()
    }

    /// A wall's read-only parameters, as a page is shown them.
    async fn rows(&self, wall: &str) -> Vec<ParameterView> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let record = self.record(wall).await;
        let context = records::read_context(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap()
            .unwrap();
        read_only_view(
            &mut snapshot,
            &i("p"),
            &i(DOCUMENT),
            &record,
            &context.units,
        )
        .await
        .unwrap()
    }

    /// A wall's one-face area as it reads now, in stored text.
    async fn area_of(&self, wall: &str) -> String {
        stored(&self.rows(wall).await, "wall.area")
            .unwrap()
            .to_owned()
    }

    async fn table(&self, id: &str) -> ScheduleTable {
        let mut snapshot = self.store.snapshot().await.unwrap();
        read_table(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
            .await
            .unwrap()
            .unwrap()
            .unwrap()
    }

    /// The warnings naming `id`, by identity and words.
    async fn warnings_of(&self, id: &str) -> Vec<(String, String)> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        read_warnings(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap()
            .warnings
            .into_iter()
            .filter(|w| w.elements.iter().any(|e| e == id))
            .map(|w| (w.identity, w.words))
            .collect()
    }

    /// A family of the library placed on the exterior of `host`, `along` it and `up` from its base.
    async fn place(
        &self,
        id: &str,
        (family, ty): (&str, &str),
        host: &str,
        along: &str,
        up: &str,
    ) -> Result<u64, String> {
        let args = json!({ "element": id, "family": family, "type": ty, "host": host,
                           "side": "exterior", "along": along, "up": up });
        self.edit("family.place", args).await
    }

    /// A wall of the house's brick type on Ground, from `start` to `end` and `height` high.
    async fn draw(&self, id: &str, start: [&str; 2], end: [&str; 2], height: &str) {
        let args = json!({ "element": id, "type": BRICK, "start": start, "end": end,
                           "level": "L-g", "height": height });
        self.edit("wall.draw", args).await.unwrap();
    }
}

/// The stored text of the row `id`, if it has a value.
fn stored<'a>(rows: &'a [ParameterView], id: &str) -> Option<&'a str> {
    rows.iter()
        .find(|row| row.id == id)
        .and_then(|row| row.value.as_deref())
}

fn area(mm2: i64) -> String {
    Value::Area(Area::from_mm2(mm2)).stored()
}

fn volume(mm3: i64) -> String {
    Value::Volume(Volume::from_mm3(mm3)).stored()
}

/// The levels and the wall types of the house, and `walls` of its walls.
async fn the_house_with(walls: &[&str]) -> Stack {
    let stack = Stack::new().await;
    stack
        .build(|cmd, element| {
            cmd == "level.create" || cmd == "wall.type.create" || walls.contains(&element)
        })
        .await;
    stack
}

/// Rule 2: a door may touch or pass its wall's end; the wall is cut to its end there, and its
/// area is what the door leaves of it.
#[tokio::test]
async fn a_door_over_a_walls_end_cuts_it_to_its_end() {
    let stack = the_house_with(&["W-s"]).await;
    // A 900 mm door with its middle 7800 mm along: from 7350 to 8250 mm, 650 mm of it inside.
    // 24,000,000 - 650 x 2100 = 24,000,000 - 1,365,000 = 22,635,000 mm2.
    stack
        .place("D-9", (DOOR, "d900x2100"), "W-s", "7800 mm", "0 mm")
        .await
        .unwrap();
    let rows = stack.rows("W-s").await;
    assert_eq!(stored(&rows, "wall.area"), Some(area(22_635_000).as_str()));
    // The wall stands alone, so each layer is its face by its thickness: 22,635,000 x 250 =
    // 5,658,750,000 mm3.
    assert_eq!(
        stored(&rows, "wall.volume"),
        Some(volume(5_658_750_000).as_str())
    );
    // Another touching its start: from 0 to 900 mm, all of it inside, 1,890,000 mm2 more out.
    stack.later();
    stack
        .place("D-8", (DOOR, "d900x2100"), "W-s", "450 mm", "0 mm")
        .await
        .unwrap();
    assert_eq!(stack.area_of("W-s").await, area(20_745_000));
}

/// Rule 1: a door may reach or pass its wall's top; a 2100 mm door through a wall strip 150 mm
/// high leaves nothing over it, and undo puts the strip back whole.
#[tokio::test]
async fn a_door_through_a_low_wall_strip_leaves_nothing_over_it() {
    let stack = the_house_with(&[]).await;
    stack
        .draw("W-x", ["0", "10000"], ["4000", "10000"], "150 mm")
        .await;
    // 4000 x 150 = 600,000 mm2.
    assert_eq!(stack.area_of("W-x").await, area(600_000));
    stack
        .place("D-9", (DOOR, "d900x2100"), "W-x", "2 m", "0 mm")
        .await
        .unwrap();
    // 600,000 - 900 x 150 = 465,000 mm2; by 250 mm, 116,250,000 mm3.
    let rows = stack.rows("W-x").await;
    assert_eq!(stored(&rows, "wall.area"), Some(area(465_000).as_str()));
    assert_eq!(
        stored(&rows, "wall.volume"),
        Some(volume(116_250_000).as_str())
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.area_of("W-x").await, area(600_000));
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(stack.area_of("W-x").await, area(465_000));
}

/// Rule 3: a window may start below its wall's base, its sill height under its floor line; the
/// part below is outside the wall. (Before piece A106 the family's sketch refused a sill below
/// zero: a point-to-line distance below zero, which the sketch solver does not take.)
#[tokio::test]
async fn a_window_may_start_below_its_walls_base() {
    let stack = the_house_with(&["W-s"]).await;
    let args = json!({ "element": "N-9", "family": WINDOW, "type": "w1200x1200",
                       "host": "W-s", "side": "exterior", "along": "2 m",
                       "values": { "sill_height": "-50 mm" } });
    stack.edit("family.place", args).await.unwrap();
    // 1200 wide, from 50 mm under the base to 1150 mm over it: 1200 x 1150 = 1,380,000 mm2 out.
    assert_eq!(stack.area_of("W-s").await, area(22_620_000));
}

/// Rule 4: a door stands at a height above its wall's base, as a window does: `up` on placing it
/// and on moving it, default 0, one undo step each. Raised 1500 mm, a 2100 mm door passes the
/// 3000 mm wall's top: 900 x 1500 = 1,350,000 mm2 of it is inside.
#[tokio::test]
async fn a_door_stands_at_a_height_above_its_walls_base() {
    let stack = the_house_with(&["W-s"]).await;
    stack
        .place("D-9", (DOOR, "d900x2100"), "W-s", "4 m", "1500 mm")
        .await
        .unwrap();
    let door = stack.record("D-9").await;
    assert_eq!(
        door.props["@host.up"],
        Value::Length(Length::from_mm(1500)).stored()
    );
    assert_eq!(stack.area_of("W-s").await, area(22_650_000));
    stack.later();
    stack
        .edit("family.move", json!({ "element": "D-9", "up": "0 mm" }))
        .await
        .unwrap();
    // To the floor: 900 x 2100 = 1,890,000 mm2 out.
    assert_eq!(stack.area_of("W-s").await, area(22_110_000));
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.area_of("W-s").await, area(22_650_000));
    // Left out, it is 0: on the base.
    stack.later();
    let args = json!({ "element": "D-8", "family": DOOR, "type": "d900x2100", "host": "W-s",
                       "side": "exterior", "along": "1 m" });
    stack.edit("family.place", args).await.unwrap();
    assert_eq!(
        stack.record("D-8").await.props["@host.up"],
        Value::Length(Length::from_mm(0)).stored()
    );
}

/// A wall its opening takes whole is still a wall: its length stands, its area and volume are 0,
/// and a schedule of walls lists it so.
#[tokio::test]
async fn a_wall_its_opening_takes_whole_schedules_with_no_area() {
    let stack = the_house_with(&[]).await;
    stack
        .draw("W-x", ["0", "10000"], ["600", "10000"], "150 mm")
        .await;
    // A 900 mm door with its middle 300 mm along: from -150 to 750 mm, over both ends and the top.
    stack
        .place("D-9", (DOOR, "d900x2100"), "W-x", "300 mm", "0 mm")
        .await
        .unwrap();
    let rows = stack.rows("W-x").await;
    assert_eq!(
        stored(&rows, "wall.length"),
        Some(Value::Length(Length::from_mm(600)).stored().as_str())
    );
    assert_eq!(stored(&rows, "wall.area"), Some(area(0).as_str()));
    assert_eq!(stored(&rows, "wall.volume"), Some(volume(0).as_str()));
    let mut args = json!({ "schedule": "S-w", "name": "Walls", "category": WALLS.0 });
    args["fields"] = json!(["name", "quantity:Area"]);
    stack.edit("schedule.create", args).await.unwrap();
    let table = stack.table("S-w").await;
    assert_eq!(table.rows.len(), 1);
    assert_eq!(table.rows[0].cells[1].value, Some(area(0)));
}

/// What the original program refuses stays refused, in words: a door whose point is past its
/// wall's end is not on its wall.
#[tokio::test]
async fn a_door_whose_point_is_off_its_wall_is_refused() {
    let stack = the_house_with(&["W-s"]).await;
    let refused = stack
        .place("D-9", (DOOR, "d900x2100"), "W-s", "8100 mm", "0 mm")
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "family D-9: its point is past the wall's end, off the wall that hosts it"
    );
    assert_eq!(stack.area_of("W-s").await, area(24_000_000));
}

/// At a joined end, a door cuts what the join leaves; the wall's area is its larger face as built
/// (piece A259: W-s runs through at both its corners, 125 mm past each end of its 8000 mm line, so
/// 8250 x 3000) less the hole the door cuts in that face: from 7350 mm to the face's end at 8125
/// mm, 775 x 2100. A room the walls bound stays bound with a door raised through the wall's top
/// beside it.
#[tokio::test]
async fn a_door_at_a_joined_end_and_the_room_the_walls_bound() {
    let stack = Stack::new().await;
    stack
        .build(|cmd, element| {
            matches!(cmd, "level.create" | "wall.type.create" | "room.place")
                || element.starts_with("W-")
        })
        .await;
    let room_before = stack.warnings_of("Rm-1").await;
    stack
        .place("D-9", (DOOR, "d900x2100"), "W-s", "7800 mm", "0 mm")
        .await
        .unwrap();
    assert_eq!(stack.area_of("W-s").await, area(23_122_500));
    stack.later();
    stack
        .place("D-8", (DOOR, "d900x2100"), "W-s", "2 m", "1500 mm")
        .await
        .unwrap();
    // Its foot at 1500 and through the top: 900 x 1500 more.
    assert_eq!(stack.area_of("W-s").await, area(21_772_500));
    assert_eq!(stack.warnings_of("Rm-1").await, room_before);
}
