//! The site commands through the edit log, on the test store (CON-A17-F1-P1, job 14.16): a site
//! made from its points, with its defaults and with its settings; a point added, moved and taken
//! away; its settings changed, each kept where a change leaves it out; every command and its
//! refusals by name, each changing nothing; the generic commands refused where they would go
//! behind a site, and a level's move leaving the ground where it stands; another person's claim
//! and the claim each command takes; undo and redo of every command; what the regenerator makes of
//! a site on the stand-in; and the log replayed from empty.
//! Every expected value is worked by hand in the comment beside it.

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

use construct_api::cloud::site;
use construct_api::cloud::undo::{self, State};
use construct_api::cloud::{Access, ProjectCommands};
use construct_levels::parse_length;
use construct_materials::MaterialId;
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Team};
use construct_params::{Length, Units};
use construct_regen::regenerator::Regenerator;
use construct_regen::stand_in::Boxes;
use construct_site::{
    ContourRule, ELEVATION_LIMIT, LEAST_INTERVAL, MOST, MOST_CONTOURS, MOST_INTERVAL, MOST_MAJOR,
    MOST_THICKNESS, Point, Points, Site, SitePoint, site_of_record, site_record,
};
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

    /// A document with Ground at 0 and First at 3 m.
    async fn new() -> Self {
        let stack = Self::bare().await;
        let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
        stack.edit("model.add", args).await.unwrap();
        for (id, name, elevation) in [("L-g", "Ground", "0"), ("L-1", "First", "3 m")] {
            let args = json!({ "level": id, "name": name, "elevation": elevation });
            stack.edit("level.create", args).await.unwrap();
        }
        stack
    }

    /// A document with the hill made as the site `S-1`, named Site.
    async fn with_hill() -> Self {
        let stack = Self::new().await;
        let made = json!({ "element": "S-1", "name": "Site", "points": hill() });
        stack.edit("site.create", made).await.unwrap();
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

    /// The site `id` as its record holds it.
    async fn site(&self, id: &str) -> Site {
        site_of_record(&self.record(id).await).unwrap()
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

    /// The built row of an element, once the regenerator has caught up.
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
}

/// A point as a command sends it, each length typed.
fn pt(id: &str, x: &str, y: &str, elevation: &str) -> Value {
    json!({ "id": id, "x": x, "y": y, "elevation": elevation })
}

/// A 6 m square at 0 with a 3 m hill at its middle, as typed, in whole millimetres.
fn hill() -> Value {
    json!([
        pt("p1", "0", "0", "0"),
        pt("p2", "6000", "0", "0"),
        pt("p3", "6 m", "6 m", "0"),
        pt("p4", "0", "6000", "0"),
        pt("p5", "3000", "3000", "3000"),
    ])
}

/// A point as construct-site holds it, at whole millimetres.
fn held(id: &str, x: i32, y: i32, elevation: i32) -> SitePoint {
    SitePoint {
        id: i(id),
        at: Point {
            x: Length::from_mm(x).steps(),
            y: Length::from_mm(y).steps(),
        },
        elevation: Length::from_mm(elevation),
    }
}

/// The hill's points as construct-site holds them.
fn hill_points() -> Vec<SitePoint> {
    vec![
        held("p1", 0, 0, 0),
        held("p2", 6000, 0, 0),
        held("p3", 6000, 6000, 0),
        held("p4", 0, 6000, 0),
        held("p5", 3000, 3000, 3000),
    ]
}

/// The site of `points` with its thickness, material, contour interval and major count.
fn expected(
    points: Vec<SitePoint>,
    thickness: i32,
    material: &str,
    interval: i32,
    major: u32,
) -> Site {
    Site::new(
        Points::new(points).unwrap(),
        Length::from_mm(thickness),
        MaterialId::parse(material).unwrap(),
        ContourRule::new(Length::from_mm(interval), major).unwrap(),
    )
    .unwrap()
}

// ---------------------------------------------------------------------------------------------
// Making and changing a site

/// `site.create` writes the record construct-site writes for the site: kind `site`, tied to no
/// level, of the topography category, its recipe the points as sent. Left out, the name is the
/// ID, the thickness 1 m, the material average earth and the contours every 1 m, every fifth
/// major.
#[tokio::test]
async fn a_site_is_made_from_its_points_with_its_defaults() {
    let stack = Stack::new().await;
    stack
        .edit("site.create", json!({ "element": "S-1", "points": hill() }))
        .await
        .unwrap();
    let record = stack.record("S-1").await;
    let site = expected(hill_points(), 1000, "earth-average", 1000, 5);
    assert_eq!(record, site_record(&i("S-1"), &i(DOCUMENT), "S-1", &site));
    assert_eq!(record.kind, "site");
    assert_eq!(
        construct_categories::category_of_kind(&record.kind),
        Ok(construct_categories::TOPOGRAPHY)
    );
    assert!(construct_regen::parameters::has_shape(&record));
}

/// Each setting sent is the site's: named Ground, 2 m thick, of regular concrete, contours every
/// 500 mm and every second one major.
#[tokio::test]
async fn a_site_is_made_with_the_settings_sent() {
    let stack = Stack::new().await;
    let made = json!({ "element": "S-1", "name": "Ground", "points": hill(),
        "thickness": "2 m", "material": "concrete-regular", "interval": "500 mm", "major": 2 });
    stack.edit("site.create", made).await.unwrap();
    let site = expected(hill_points(), 2000, "concrete-regular", 500, 2);
    assert_eq!(
        stack.record("S-1").await,
        site_record(&i("S-1"), &i(DOCUMENT), "Ground", &site)
    );
}

/// `site.point` adds a point the site lacks after the others, and moves one it has in its place
/// in the order; `site.point.delete` takes one away. The rest stay as they were.
#[tokio::test]
async fn a_point_is_added_moved_and_taken_away() {
    let stack = Stack::with_hill().await;
    let add =
        json!({ "element": "S-1", "point": "p6", "x": "6 m", "y": "3 m", "elevation": "500" });
    stack.edit("site.point", add).await.unwrap();
    let mut points = hill_points();
    points.push(held("p6", 6000, 3000, 500));
    assert_eq!(stack.site("S-1").await.points().points(), points.as_slice());
    let moved =
        json!({ "element": "S-1", "point": "p1", "x": "-1000", "y": "0", "elevation": "-200" });
    stack.edit("site.point", moved).await.unwrap();
    points[0] = held("p1", -1000, 0, -200);
    assert_eq!(stack.site("S-1").await.points().points(), points.as_slice());
    let gone = json!({ "element": "S-1", "point": "p6" });
    stack.edit("site.point.delete", gone).await.unwrap();
    points.pop();
    assert_eq!(stack.site("S-1").await.points().points(), points.as_slice());
    // Its settings and name are untouched throughout.
    let site = expected(points, 1000, "earth-average", 1000, 5);
    assert_eq!(
        stack.record("S-1").await,
        site_record(&i("S-1"), &i(DOCUMENT), "Site", &site)
    );
}

/// `site.set` changes the settings it is sent and keeps the rest: the thickness alone, then the
/// material, then the interval (the major count kept), then the major count (the interval kept).
#[tokio::test]
async fn site_set_changes_what_it_is_sent_and_keeps_the_rest() {
    let stack = Stack::with_hill().await;
    let steps = [
        (
            json!({ "thickness": "1500 mm" }),
            (1500, "earth-average", 1000, 5),
        ),
        (
            json!({ "material": "concrete-regular" }),
            (1500, "concrete-regular", 1000, 5),
        ),
        (
            json!({ "interval": "250 mm" }),
            (1500, "concrete-regular", 250, 5),
        ),
        (json!({ "major": 10 }), (1500, "concrete-regular", 250, 10)),
    ];
    for (sent, (thickness, material, interval, major)) in steps {
        let mut args = sent.clone();
        args["element"] = json!("S-1");
        stack.edit("site.set", args).await.unwrap();
        assert_eq!(
            stack.site("S-1").await,
            expected(hill_points(), thickness, material, interval, major),
            "{sent}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Refusals

/// Every refusal of every command, by name, each leaving every piece as it was. The hill `S-1`
/// (named Site) and a three-point site `S-3` (named Tri) stand in the model.
#[tokio::test]
async fn every_site_command_refuses_what_it_cannot_do_by_name() {
    let stack = Stack::with_hill().await;
    let tri = json!([
        pt("p1", "0", "0", "0"),
        pt("p2", "1 m", "0", "0"),
        pt("p3", "0", "1 m", "0")
    ]);
    let made = json!({ "element": "S-3", "name": "Tri", "points": tri });
    stack.edit("site.create", made).await.unwrap();
    let lot = |points: Value| json!({ "element": "S-2", "name": "Lot", "points": points });
    let with = |key: &str, value: Value| {
        let mut args = lot(hill());
        args[key] = value;
        args
    };
    let typed = |text: &str| parse_length(text, &Units::metric()).unwrap_err();
    // 2,001 points on a 1 m grid, 50 a row.
    let crowd: Vec<Value> = (0..=MOST)
        .map(|n| {
            let (x, y) = (n % 50 * 1000, n / 50 * 1000);
            pt(&format!("q{n}"), &x.to_string(), &y.to_string(), "0")
        })
        .collect();
    let refused: Vec<(&str, Value, String)> = vec![
        // site.create
        (
            "site.create",
            json!({}),
            "This command needs a site.".to_owned(),
        ),
        (
            "site.create",
            json!({ "element": "S-2" }),
            "This command needs the site's points.".to_owned(),
        ),
        (
            "site.create",
            lot(json!([{ "x": "0", "y": "0", "elevation": "0" }])),
            "This command needs a point's ID.".to_owned(),
        ),
        (
            "site.create",
            lot(json!([{ "id": "p1", "y": "0", "elevation": "0" }])),
            "This command needs point p1's x.".to_owned(),
        ),
        (
            "site.create",
            lot(json!([{ "id": "p1", "x": "0", "elevation": "0" }])),
            "This command needs point p1's y.".to_owned(),
        ),
        (
            "site.create",
            lot(json!([{ "id": "p1", "x": "0", "y": "0" }])),
            "This command needs point p1's elevation.".to_owned(),
        ),
        (
            "site.create",
            lot(json!([pt("p1", "abc", "0", "0")])),
            format!("Its point p1's x: {}.", typed("abc")),
        ),
        (
            "site.create",
            lot(json!([pt("p1", "0", "0", "0"), pt("p1", "1 m", "0", "0")])),
            "Lot: two points share the ID p1".to_owned(),
        ),
        (
            "site.create",
            lot(json!([pt("p1", "0", "0", "0"), pt("p2", "0", "0", "1 m")])),
            "Lot: points p1 and p2 stand at one place".to_owned(),
        ),
        // 200 km is 1.28e12 steps, beyond 2^40 - 1 (about 1.1e12).
        (
            "site.create",
            lot(json!([pt("p1", "200000000", "0", "0")])),
            "Lot: point p1 is too far from the origin".to_owned(),
        ),
        (
            "site.create",
            lot(json!([pt("p1", "0", "0", "21000000")])),
            format!(
                "Lot: point p1 is more than {ELEVATION_LIMIT} above or below the project's zero"
            ),
        ),
        (
            "site.create",
            lot(Value::Array(crowd)),
            format!(
                "Lot: a site holds at most {MOST} points, and this one has {}",
                MOST + 1
            ),
        ),
        (
            "site.create",
            lot(json!([pt("p1", "0", "0", "0"), pt("p2", "1 m", "0", "0")])),
            "Lot: a site needs at least three points, and this one has 2".to_owned(),
        ),
        (
            "site.create",
            lot(json!([
                pt("p1", "0", "0", "0"),
                pt("p2", "1 m", "0", "0"),
                pt("p3", "2 m", "0", "5")
            ])),
            "Lot: the points all lie on one line, so they enclose no ground: add a point off it"
                .to_owned(),
        ),
        (
            "site.create",
            with("thickness", json!("0")),
            format!("Lot: a site's thickness is above zero and at most {MOST_THICKNESS}"),
        ),
        (
            "site.create",
            with("thickness", json!("thick")),
            format!("Its thickness: {}.", typed("thick")),
        ),
        (
            "site.create",
            with("interval", json!("0")),
            format!("Lot: a contour interval is from {LEAST_INTERVAL} to {MOST_INTERVAL}"),
        ),
        (
            "site.create",
            with("interval", json!("often")),
            format!("Its contour interval: {}.", typed("often")),
        ),
        (
            "site.create",
            with("major", json!(0)),
            format!("Lot: every major contour is one of 1 to {MOST_MAJOR} contours"),
        ),
        // The hill rises from 0 to 3,000 mm: at every millimetre, 3,001 contours.
        (
            "site.create",
            with("interval", json!("1")),
            format!(
                "Lot: that interval draws 3001 contours over the site's rise, and the most is \
                 {MOST_CONTOURS}: choose a wider interval"
            ),
        ),
        // The lowest point 19.5 km down, 1 km thick: the bottom 20.5 km down.
        (
            "site.create",
            json!({ "element": "S-2", "name": "Lot", "thickness": "1000000", "points": [
                pt("p1", "0", "0", "-19500000"), pt("p2", "1 m", "0", "0"), pt("p3", "0", "1 m", "0")] }),
            format!(
                "Lot: the site's bottom, its thickness under its lowest point, is more than \
                 {ELEVATION_LIMIT} below the project's zero"
            ),
        ),
        (
            "site.create",
            with("material", json!("granite")),
            "There is no material granite.".to_owned(),
        ),
        (
            "site.create",
            json!({ "element": "S-1", "points": hill() }),
            "That element already exists.".to_owned(),
        ),
        (
            "site.create",
            json!({ "element": "L-g", "points": hill() }),
            "That element already exists.".to_owned(),
        ),
        // site.point
        (
            "site.point",
            json!({ "point": "p6", "x": "0", "y": "0", "elevation": "0" }),
            "This command needs a site.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "NOPE", "point": "p6", "x": "0", "y": "0", "elevation": "0" }),
            "There is no element NOPE.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "L-g", "point": "p6", "x": "0", "y": "0", "elevation": "0" }),
            "Ground is not a site.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "x": "0", "y": "0", "elevation": "0" }),
            "This command needs a point's ID.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "point": "p6", "y": "0", "elevation": "0" }),
            "This command needs point p6's x.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "point": "p6", "x": "0", "y": "0", "elevation": "1 m" }),
            "Site: points p1 and p6 stand at one place".to_owned(),
        ),
        // Tri's corner p3 moved onto the line through the other two.
        (
            "site.point",
            json!({ "element": "S-3", "point": "p3", "x": "2 m", "y": "0", "elevation": "0" }),
            "Tri: the points all lie on one line, so they enclose no ground: add a point off it"
                .to_owned(),
        ),
        // site.point.delete
        (
            "site.point.delete",
            json!({ "element": "S-1" }),
            "This command needs a point.".to_owned(),
        ),
        (
            "site.point.delete",
            json!({ "element": "S-1", "point": "p9" }),
            "Site has no point p9.".to_owned(),
        ),
        (
            "site.point.delete",
            json!({ "element": "S-3", "point": "p1" }),
            "Tri: a site needs at least three points, and this one has 2".to_owned(),
        ),
        // site.set
        (
            "site.set",
            json!({ "element": "S-1" }),
            "This command needs a thickness, a material, an interval or a major count.".to_owned(),
        ),
        (
            "site.set",
            json!({ "element": "S-1", "thickness": "1000001" }),
            format!("Site: a site's thickness is above zero and at most {MOST_THICKNESS}"),
        ),
        (
            "site.set",
            json!({ "element": "S-1", "major": 101 }),
            format!("Site: every major contour is one of 1 to {MOST_MAJOR} contours"),
        ),
        (
            "site.set",
            json!({ "element": "S-1", "interval": "1" }),
            format!(
                "Site: that interval draws 3001 contours over the site's rise, and the most is \
                 {MOST_CONTOURS}: choose a wider interval"
            ),
        ),
        (
            "site.set",
            json!({ "element": "S-1", "material": "granite" }),
            "There is no material granite.".to_owned(),
        ),
        (
            "site.set",
            json!({ "element": "L-g", "major": 2 }),
            "Ground is not a site.".to_owned(),
        ),
    ];
    for (cmd, args, words) in refused {
        let before = stack.rows("piece").await;
        assert_eq!(
            stack.edit(cmd, args.clone()).await.unwrap_err(),
            words,
            "{cmd} {args}"
        );
        assert_eq!(stack.rows("piece").await, before, "{cmd} {args}");
    }
    for cmd in site::COMMANDS {
        let unread = stack.edit(cmd, json!({ "element": 5 })).await.unwrap_err();
        assert!(
            unread.starts_with("That edit isn't valid: "),
            "{cmd}: {unread}"
        );
    }
}

/// The generic commands do not go behind a site: it is made by `site.create` alone, whatever the
/// kind or recipe `element.create` or `element.set` is sent, its recipe is changed by the site
/// commands alone, and it is tied to no level. It is renamed and deleted as any element, and a
/// level's move leaves it where it stands.
#[tokio::test]
async fn the_generic_commands_do_not_go_behind_a_site() {
    let stack = Stack::with_hill().await;
    let record = stack.record("S-1").await;
    let block = json!({ "owner": "construct", "schema": 1, "op": "block", "op_version": 1,
                        "args": { "width": 900, "depth": 900, "height": 900 } });
    let made = |kind: &str, recipe: &Value| {
        json!({ "element": "S-9", "kind": kind, "level": 0,
                "placement": { "x": 0, "y": 0, "z": 0 }, "recipe": recipe })
    };
    let by_site_create = "A site is made with site.create, which checks it as a site.";
    let site_recipe = serde_json::to_value(&record.recipe).unwrap();
    for args in [made("site", &block), made("block", &site_recipe)] {
        assert_eq!(
            stack
                .edit("element.create", args.clone())
                .await
                .unwrap_err(),
            by_site_create,
            "{args}"
        );
    }
    assert!(!stack.exists("S-9").await);
    let reset = json!({ "element": "S-1", "recipe": site_recipe });
    assert_eq!(
        stack.edit("element.set", reset).await.unwrap_err(),
        "Site's points are changed with site.point and site.point.delete, and its thickness, \
         material and contours with site.set, which check it as a site."
    );
    // A block is made and changed as ever, but not turned into a site by its recipe.
    stack
        .edit("element.create", made("block", &block))
        .await
        .unwrap();
    let turned = json!({ "element": "S-9", "recipe": site_recipe });
    assert_eq!(
        stack.edit("element.set", turned).await.unwrap_err(),
        by_site_create
    );
    let tied = "Site stands at its points' elevations from the project's zero, so it is tied to \
                no level.";
    for cmd in ["level.tie", "level.top"] {
        let args = json!({ "element": "S-1", "level": "L-1" });
        assert_eq!(stack.edit(cmd, args).await.unwrap_err(), tied, "{cmd}");
    }
    assert_eq!(stack.record("S-1").await, record);
    // Ground moved up 1 m: the site is not written, and its ground stays where its points are.
    let up = json!({ "level": "L-g", "elevation": "1 m" });
    stack.edit("level.elevation", up).await.unwrap();
    assert_eq!(stack.record("S-1").await, record);
    let renamed = json!({ "element": "S-1", "name": "Lot" });
    stack.edit("element.set", renamed).await.unwrap();
    assert_eq!(stack.record("S-1").await.name, "Lot");
    stack
        .edit("element.delete", json!({ "element": "S-1" }))
        .await
        .unwrap();
    assert!(!stack.exists("S-1").await);
}

// ---------------------------------------------------------------------------------------------
// Claims, undo, shape and the log

#[tokio::test]
async fn another_persons_claim_turns_a_change_back() {
    let stack = Stack::with_hill().await;
    let change = json!({ "element": "S-1", "major": 2 });
    assert_eq!(
        stack
            .edit_as("ben", "site.set", change.clone())
            .await
            .unwrap_err(),
        "anna is working on this."
    );
    stack.later();
    stack.edit_as("ben", "site.set", change).await.unwrap();
    assert_eq!(stack.site("S-1").await.contour_rule().major_every(), 2);
}

/// Each site command holds the site it writes for the person who sent it, for as long as a claim
/// lasts: the log's entry says so, for every page to show who is at work on what.
#[tokio::test]
async fn a_site_command_claims_the_site_it_writes() {
    let stack = Stack::new().await;
    for (cmd, args) in every_command() {
        let seq = stack.edit(cmd, args).await.unwrap();
        let entry = stack.entry(seq).await;
        assert_eq!(entry.claims.len(), 1, "{cmd}");
        assert_eq!(entry.claims[0].piece, i("S-1"), "{cmd}");
        let claim = entry.claims[0].claim.clone().unwrap();
        assert_eq!(claim.person, i("anna"), "{cmd}");
        assert_eq!(claim.until_ms, entry.orderer_ms + CLAIM_MS, "{cmd}");
    }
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

/// Every command, in an order that gives each something to work on.
fn every_command() -> Vec<(&'static str, Value)> {
    vec![
        (
            "site.create",
            json!({ "element": "S-1", "name": "Site", "points": hill() }),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "point": "p6", "x": "6 m", "y": "3 m", "elevation": "500" }),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "point": "p6", "x": "5 m", "y": "1 m", "elevation": "750" }),
        ),
        (
            "site.point.delete",
            json!({ "element": "S-1", "point": "p6" }),
        ),
        (
            "site.set",
            json!({ "element": "S-1", "thickness": "2 m", "material": "concrete-regular",
                    "interval": "500 mm", "major": 2 }),
        ),
    ]
}

#[tokio::test]
async fn every_site_command_is_undone_and_redone() {
    let stack = Stack::new().await;
    let all = every_command();
    let names: Vec<&str> = all.iter().map(|(cmd, _)| *cmd).collect();
    for cmd in site::COMMANDS {
        assert!(names.contains(&cmd), "{cmd} is exercised here");
    }
    for (cmd, args) in all {
        undone_and_redone(&stack, cmd, args).await;
    }
}

/// The regenerator builds a site with the builder it has: the stand-in builds none, and says so
/// as it does for any operation it does not know; the kernel's site is the kernel suite's
/// (construct-regen's `tests/kernel_suite`), run on the server's engine.
#[tokio::test]
async fn the_stand_in_builds_no_site_and_says_so() {
    let stack = Stack::with_hill().await;
    match stack.built("S-1").await.result {
        BuiltResult::Failed { code, .. } => assert_eq!(code, "UnknownOperation"),
        BuiltResult::Shape { .. } => panic!("the stand-in built a site"),
    }
    assert!(stack.regen.verify(&i("p")).await.is_ok());
}

#[tokio::test]
async fn replaying_the_log_from_empty_gives_the_same_bytes() {
    let stack = Stack::new().await;
    let mut all = every_command();
    all.extend([
        ("edit.undo", json!({})),
        ("edit.undo", json!({})),
        ("edit.redo", json!({})),
        (
            "site.point.delete",
            json!({ "element": "S-1", "point": "NOPE" }),
        ),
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
    assert!(entries.iter().any(|entry| entry.cmd == "site.set"));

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
