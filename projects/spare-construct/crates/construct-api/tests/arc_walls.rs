//! Curved walls through the edit log (piece A102), on the test store with the stand-in: drawn by
//! `wall.draw` round a centre and through three points, refused in words where they make no
//! wall, a door placed along the arc and moved along it, the wall's length, face area and volume
//! along its arc with the door taken out (read-only parameters and a schedule's fields), joined
//! with the straight walls it meets, a room found inside it, and its top tied to another level and
//! then to none. A quarter circle of 5 m about the origin, of the default 200 mm concrete type on
//! its centreline (faces at 5100 and 4900 mm), 3000 mm high: every number is worked out by hand in
//! the comments.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_api::cloud::schedules::read_table;
use construct_api::cloud::{Access, ProjectCommands};
use construct_categories::WALLS;
use construct_model::element::Element;
use construct_model::geometry::{Geometry, Recipe};
use construct_model::keys::Place;
use construct_model::rows::{Project, Team};
use construct_params::{Area, Length, Value, Volume};
use construct_regen::parameters::{self as records, At, ParameterView};
use construct_regen::rooms::found_at;
use construct_regen::stand_in::Boxes;
use construct_regen::wall_measure::read_only_view;
use construct_rooms::Outcome;
use construct_walls::default_walls;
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
const CONCRETE: &str = "wall-concrete-200";
const MM: i64 = 6_400;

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
        for (id, name, elevation) in [("L-g", "Ground", "0"), ("L-1", "First", "3 m")] {
            let args = json!({ "level": id, "name": name, "elevation": elevation });
            stack.edit("level.create", args).await.unwrap();
        }
        stack
            .edit("wall.type.create", concrete_type())
            .await
            .unwrap();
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

    /// What becomes of the room `id` as the document stands, every tool's Room Bounding read.
    async fn outcome(&self, id: &str) -> Outcome {
        let record = self.record(id).await;
        let mut snapshot = self.store.snapshot().await.unwrap();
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

    /// A wall's recipe as built: its layers and joints filled.
    async fn filled(&self, wall: &str) -> Recipe {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let record = self.record(wall).await;
        construct_regen::joins::recipe_at(&mut snapshot, &i("p"), &i(DOCUMENT), &record, At::Now)
            .await
            .unwrap()
            .unwrap()
    }
}

/// The default 200 mm concrete wall type, as `wall.type.create` takes it.
fn concrete_type() -> Json {
    let walls = default_walls().unwrap();
    let wall = walls.iter().find(|wall| wall.id == CONCRETE).unwrap();
    let layers: Vec<Json> = wall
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
    json!({ "type": CONCRETE, "name": wall.name, "assembly": assembly })
}

/// `wall.draw`'s arguments for the quarter circle round the origin, with `extra`.
fn quarter(id: &str, extra: &Json) -> Json {
    let mut args = json!({ "element": id, "type": CONCRETE, "start": ["5 m", "0"],
                           "end": ["0", "5 m"], "centre": ["0", "0"], "turn": "left",
                           "level": "L-g", "top": "L-1" });
    for (k, v) in extra.as_object().unwrap() {
        args[k] = v.clone();
    }
    args
}

fn stored<'a>(rows: &'a [ParameterView], id: &str) -> Option<&'a str> {
    rows.iter()
        .find(|row| row.id == id)
        .and_then(|row| row.value.as_deref())
}

fn steps_of(text: &str) -> i128 {
    text.rsplit(':').next().unwrap().parse().unwrap()
}

fn door(width: i64) -> Json {
    serde_json::to_value(Recipe::construct(
        "door.single",
        serde_json::from_value(
            json!({ "width": width, "thickness": 200, "height": 2100, "axis": "x" }),
        )
        .unwrap(),
    ))
    .unwrap()
}

#[tokio::test]
async fn a_curved_wall_is_drawn_round_a_centre_or_through_three_points() {
    let stack = Stack::new().await;
    stack
        .edit("wall.draw", quarter("W-a", &json!({})))
        .await
        .unwrap();
    let record = stack.record("W-a").await;
    assert_eq!(record.kind, "wall");
    assert_eq!(record.recipe.op, "wall.arc");
    let args = &record.recipe.args;
    assert_eq!(
        args["radius"],
        json!(Value::Length(Length::from_mm(5_000)).stored())
    );
    assert_eq!(args["turn"], "left");
    assert_eq!(args["layers"], json!({ "wall": "type" }));
    // Through three points: from (5000, 0) through (3000, 4000) to (0, 5000) mm is the same
    // circle (3-4-5): its centre the origin exactly, the radius the start's distance.
    let through = json!({ "element": "W-b", "type": CONCRETE, "start": ["5 m", "0"],
                          "through": ["3 m", "4 m"], "end": ["0", "5 m"],
                          "level": "L-g", "top": "L-1" });
    stack.edit("wall.draw", through).await.unwrap();
    let b = stack.record("W-b").await;
    assert_eq!(b.recipe.op, "wall.arc");
    assert_eq!(b.recipe.args["turn"], "left");
    let centre: Vec<i128> = b.recipe.args["centre"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| steps_of(c.as_str().unwrap()))
        .collect();
    assert_eq!(centre, [0, 0]);
    assert_eq!(
        b.recipe.args["radius"],
        json!(Value::Length(Length::from_mm(5_000)).stored())
    );
    // Refused, in words: three points in a line, a centre and a third point both, a turn that is
    // neither way, and a face that would reach the centre (a 100 mm radius, faces 100 mm out).
    let inline = json!({ "element": "W-c", "type": CONCRETE, "start": ["0", "0"],
                         "through": ["1 m", "1 m"], "end": ["2 m", "2 m"], "level": "L-g", "top": "L-1" });
    let words = stack.edit("wall.draw", inline).await.unwrap_err();
    assert!(words.contains("three points in a line"), "{words}");
    let both = quarter("W-c", &json!({ "through": ["1 m", "1 m"] }));
    let words = stack.edit("wall.draw", both).await.unwrap_err();
    assert!(words.contains("not both"), "{words}");
    let turn = quarter("W-c", &json!({ "turn": "up" }));
    let words = stack.edit("wall.draw", turn).await.unwrap_err();
    assert!(words.contains("left or right"), "{words}");
    let tight = quarter(
        "W-c",
        &json!({ "start": ["100 mm", "0"], "end": ["0", "100 mm"] }),
    );
    let words = stack.edit("wall.draw", tight).await.unwrap_err();
    assert!(words.contains("would reach its centre"), "{words}");
}

#[tokio::test]
async fn its_quantities_run_along_its_arc_and_its_door_moves_along_it() {
    let stack = Stack::new().await;
    stack
        .edit("wall.draw", quarter("W-a", &json!({})))
        .await
        .unwrap();
    let rows = stack.rows("W-a").await;
    // Length: a quarter of 2 pi 5000 mm, 7853.98 mm: 50,265,482 steps.
    assert_eq!(steps_of(stored(&rows, "wall.length").unwrap()), 50_265_482);
    // Face area: 50,265,482 x 19,200,000 square steps (7853.98 x 3000 mm = 23,561,945 mm2).
    let face = 50_265_482_i128 * 19_200_000;
    assert_eq!(
        stored(&rows, "wall.area"),
        Some(
            Value::Area(Area::checked_from_square_steps(face).unwrap())
                .stored()
                .as_str()
        )
    );
    // Volume: 40 facets (5100 (pi/2)^2 / 8 = 1573, so 40^2 = 1600 is enough) of the annulus
    // between 5100 and 4900 mm: 20 sin(pi/80) (5100^2 - 4900^2) x 3000 = 4,711,177,837 mm3.
    let mm3 = |text: &str| steps_of(text) as f64 / (MM as f64).powi(3);
    let whole = mm3(stored(&rows, "wall.volume").unwrap());
    assert!((whole - 4_711_177_837.0).abs() < 50_000.0, "{whole}");
    assert!(rows.iter().all(|row| row.from == "read-only"));

    // A door 900 mm wide, 3477 mm along (its middle at 45 degrees), on the exterior.
    let place = json!({ "element": "D-1", "kind": "door", "host": "W-a", "face": "box.exterior",
                        "along": "3477 mm", "up": "0 mm", "recipe": door(900) });
    stack.edit("hosted.place", place).await.unwrap();
    let rows = stack.rows("W-a").await;
    // The face loses 900 x 2100 mm.
    let less = face - i128::from(900 * MM) * i128::from(2_100 * MM);
    assert_eq!(
        stored(&rows, "wall.area"),
        Some(
            Value::Area(Area::checked_from_square_steps(less).unwrap())
                .stored()
                .as_str()
        )
    );
    // The volume loses the opening between the jambs, 900 mm apart square to the arc, through the
    // wall (200 mm at the middle, 200.8 mm at the jambs: 200.27 mm on average) and 2100 mm up:
    // about 900 x 200.27 x 2100 = 378,510,000 mm3.
    let cut = whole - mm3(stored(&rows, "wall.volume").unwrap());
    assert!((cut - 378_510_000.0).abs() < 1_500_000.0, "{cut}");

    // A schedule of walls lists it.
    let mut args = json!({ "schedule": "S-w", "name": "Walls", "category": WALLS.0 });
    args["fields"] = json!([
        "name",
        "quantity:Length",
        "quantity:Area",
        "quantity:Volume"
    ]);
    stack.edit("schedule.create", args).await.unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let table = read_table(&mut snapshot, &i("p"), &i(DOCUMENT), &i("S-w"))
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let cells = &table.rows[0].cells;
    assert_eq!(steps_of(cells[1].value.as_deref().unwrap()), 50_265_482);
    assert_eq!(steps_of(cells[2].value.as_deref().unwrap()), less);

    // Moved along to 1000 mm, the door stays square to the arc where it now is: the face and the
    // volume lose the same.
    stack.later();
    let moved = json!({ "element": "D-1", "along": "1000 mm", "up": "0 mm" });
    stack.edit("hosted.move", moved).await.unwrap();
    let rows = stack.rows("W-a").await;
    assert_eq!(
        stored(&rows, "wall.area"),
        Some(
            Value::Area(Area::checked_from_square_steps(less).unwrap())
                .stored()
                .as_str()
        )
    );
    let again = whole - mm3(stored(&rows, "wall.volume").unwrap());
    assert!((again - cut).abs() < 50_000.0, "{again} {cut}");
    // Past the wall's end it is refused, in words.
    stack.later();
    let past = json!({ "element": "D-1", "along": "7 m", "up": "0 mm" });
    let words = stack.edit("hosted.move", past).await.unwrap_err();
    assert!(words.contains("past an end of its curved wall"), "{words}");
    // Deleted, the wall's face is whole again.
    stack.later();
    stack
        .edit("element.delete", json!({ "element": "D-1" }))
        .await
        .unwrap();
    let rows = stack.rows("W-a").await;
    assert_eq!(
        stored(&rows, "wall.area"),
        Some(
            Value::Area(Area::checked_from_square_steps(face).unwrap())
                .stored()
                .as_str()
        )
    );
    let Some(Value::Volume(volume)) = Value::from_stored(stored(&rows, "wall.volume").unwrap())
    else {
        panic!("the wall's volume does not read");
    };
    assert!(volume > Volume::ZERO);
}

/// A room bounded by the quarter circle and two straight walls on the axes, (0, 0) to (5000, 0)
/// and (0, 5000) to (0, 0) mm: the walls join at the arc's ends and at the origin, and a room
/// placed at (1000, 1000) mm is found inside their faces. Inside, it is the quarter disc of the
/// arc's inner face, 4900 mm, less the 100 mm along each straight wall:
/// the integral from 100 to 4899 mm of (sqrt(4900^2 - x^2) - 100) dx, 18,377,690 mm2, a little
/// less for the facets.
#[tokio::test]
async fn a_room_is_found_inside_a_curved_wall_and_the_walls_it_meets() {
    let stack = Stack::new().await;
    for (id, start, end) in [
        ("W-1", ["0", "0"], ["5 m", "0"]),
        ("W-3", ["0", "5 m"], ["0", "0"]),
    ] {
        let args = json!({ "element": id, "type": CONCRETE, "start": start, "end": end,
                           "level": "L-g", "top": "L-1" });
        stack.edit("wall.draw", args).await.unwrap();
    }
    stack
        .edit("wall.draw", quarter("W-a", &json!({})))
        .await
        .unwrap();
    // The arc is joined with both straight walls, and they with it.
    let filled = stack.filled("W-a").await;
    assert_eq!(filled.args["joins"]["with"], json!(["W-1", "W-3"]));
    for wall in ["W-1", "W-3"] {
        let filled = stack.filled(wall).await;
        let with = filled.args["joins"]["with"].as_array().unwrap().clone();
        assert!(with.contains(&json!("W-a")), "{wall}: {with:?}");
    }
    let room = json!({ "element": "R-1", "name": "Bay", "level": "L-g",
                       "at": ["1000", "1000"], "top": "L-1" });
    stack.edit("room.place", room).await.unwrap();
    let outcome = stack.outcome("R-1").await;
    let Outcome::Enclosed { measures, .. } = outcome else {
        panic!("the room is not enclosed: {}", outcome.word());
    };
    // An area holds half square steps (piece A103).
    let mm2 = measures.area.half_square_steps() as f64 / 2.0 / (MM as f64).powi(2);
    let r = 4_900.0_f64;
    let (lo, hi) = (100.0_f64, (r * r - 100.0 * 100.0).sqrt());
    // The integral of sqrt(r^2 - x^2) is (x sqrt(r^2 - x^2) + r^2 asin(x / r)) / 2.
    let f = |x: f64| f64::midpoint(x * (r * r - x * x).sqrt(), r * r * (x / r).asin());
    let exact = f(hi) - f(lo) - 100.0 * (hi - lo);
    assert!(mm2 < exact && exact - mm2 < exact * 3e-4, "{mm2} {exact}");

    // A curved wall bounds rooms by the walls category's default, as the wall tool declares it
    // for every wall it draws: set not to, the room is no longer enclosed; read its default again,
    // and it is.
    stack.later();
    stack
        .edit(
            "element.bounding",
            json!({ "element": "W-a", "bounds": false }),
        )
        .await
        .unwrap();
    assert_eq!(stack.outcome("R-1").await, Outcome::NotEnclosed);
    stack.later();
    stack
        .edit(
            "element.bounding",
            json!({ "element": "W-a", "bounds": null }),
        )
        .await
        .unwrap();
    assert!(matches!(
        stack.outcome("R-1").await,
        Outcome::Enclosed { .. }
    ));
}

/// A curved wall's top is tied to a level as any wall's is, its kind being of the walls category:
/// drawn up to the first level it stands 3000 mm tall; tied to a level 6 m up, 6000 mm; with the
/// tie taken away it keeps that height, written as a stored length, and no tie. (Its kind once
/// named no category, so `level.top` refused every curved wall as not a wall.)
#[tokio::test]
async fn a_curved_walls_top_tie_is_changed_and_taken_away() {
    let stack = Stack::new().await;
    stack
        .edit("wall.draw", quarter("W-a", &json!({})))
        .await
        .unwrap();
    let height = |mm: i32| json!(Value::Length(Length::from_mm(mm)).stored());
    assert_eq!(stack.filled("W-a").await.args["height"], height(3_000));
    let second = json!({ "level": "L-2", "name": "Second", "elevation": "6 m" });
    stack.edit("level.create", second).await.unwrap();
    stack.later();
    stack
        .edit("level.top", json!({ "element": "W-a", "level": "L-2" }))
        .await
        .unwrap();
    assert_eq!(stack.filled("W-a").await.args["height"], height(6_000));
    stack.later();
    stack
        .edit("level.top", json!({ "element": "W-a", "level": null }))
        .await
        .unwrap();
    let record = stack.record("W-a").await;
    assert_eq!(record.recipe.args["height"], height(6_000));
    assert!(!record.props.contains_key(construct_levels::TOP_KEY));
    assert_eq!(stack.filled("W-a").await.args["height"], height(6_000));
}
