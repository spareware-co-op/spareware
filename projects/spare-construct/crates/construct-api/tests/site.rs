//! The site commands through the edit log, on the test store (CON-A17-F1-P1, job 14.16): a site
//! made from its points, with its defaults and with its settings, in its own record, its outline,
//! its summary, its blocks' marks, its cells' points and its tiles, kept a cell at a time; a point
//! added, given another elevation, moved and taken away, each writing only what it changes; its
//! settings, name and cell size changed; the site taken away; every command and its refusals by
//! name, each changing nothing; the generic commands refused where they would go behind a site,
//! and a level's move leaving the ground where it stands; another person's claim and the claim
//! each command takes; undo and redo of every command; every tile filled by the regenerator; the
//! log replayed from empty; and a site's sub-divisions, listed in the blocks they reach, refused
//! where they overlap, listed again when the site's cells or name change, and not gone behind. Every expected value is worked by hand in the comment beside it.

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

use construct_api::cloud::site::{self, MOST_SENT};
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
    Block, Cell, ContourRule, DEFAULT_CELL, ELEVATION_LIMIT, LEAST_INTERVAL, MOST_CONTOURS,
    MOST_INTERVAL, MOST_MAJOR, MOST_THICKNESS, Point, Points, Settings, Site, SitePoint,
    Subdivision, block_record, index_id, index_of, listing_of, outline_record, points_record,
    site_of_records, site_record, subdivision_of, summary_record, tile_record,
};
use kit_core::Id;
use kit_ops::{Decider, Edit, Entry, Question};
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

    /// A document with the big grid made as the site `S-1`, named Site.
    async fn with_big() -> Self {
        let stack = Self::new().await;
        let made = json!({ "element": "S-1", "name": "Site", "points": big() });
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

    /// The pieces the command of entry `seq` wrote or took away, in its order.
    async fn changed(&self, seq: u64) -> Vec<String> {
        self.entry(seq)
            .await
            .changes
            .iter()
            .map(|change| change.piece.to_string())
            .collect()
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

    /// The site `id` as its own record, its outline and its summary hold it.
    async fn site(&self, id: &str) -> Site {
        let record = self.record(id).await;
        let outline = self.record(&format!("{id}.o")).await;
        let summary = self.record(&format!("{id}.s")).await;
        site_of_records(&record, &outline, &summary).unwrap().0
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

    /// The IDs of the document's pieces that begin with `start`.
    async fn pieces(&self, start: &str) -> BTreeSet<String> {
        self.rows("piece")
            .await
            .keys()
            .filter_map(|key| key.rsplit('/').next())
            .filter(|id| id.starts_with(start))
            .map(str::to_owned)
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
fn pt(x: &str, y: &str, elevation: &str) -> Value {
    json!({ "x": x, "y": y, "elevation": elevation })
}

/// A point at `x`, `y` millimetres, `elevation` millimetres up, as a command sends it.
fn at(x: i64, y: i64, elevation: i64) -> Value {
    pt(&x.to_string(), &y.to_string(), &elevation.to_string())
}

/// A 6 m square at 0 with a 3 m hill at its middle, as typed, in whole millimetres.
fn hill() -> Value {
    json!([
        pt("0", "0", "0"),
        pt("6000", "0", "0"),
        pt("6 m", "6 m", "0"),
        pt("0", "6000", "0"),
        pt("3000", "3000", "3000"),
    ])
}

/// A point as construct-site holds it, at whole millimetres.
fn held(x: i64, y: i64, elevation: i64) -> SitePoint {
    SitePoint {
        at: Point {
            x: Length::checked_from_mm(x).unwrap().steps(),
            y: Length::checked_from_mm(y).unwrap().steps(),
        },
        elevation: Length::checked_from_mm(elevation).unwrap(),
    }
}

/// The hill's points as construct-site holds them.
fn hill_points() -> Vec<SitePoint> {
    vec![
        held(0, 0, 0),
        held(6000, 0, 0),
        held(6000, 6000, 0),
        held(0, 6000, 0),
        held(3000, 3000, 3000),
    ]
}

/// The big grid's elevation at column `a`, row `b`: from 0 to 1 m.
fn rise(a: i64, b: i64) -> i64 {
    (a * 7 + b * 3) % 11 * 100
}

/// 20 by 20 points 10 m apart from 5 m, so 4 by 4 cells of 50 m with 25 points well inside each.
fn big_points() -> Vec<SitePoint> {
    let mut out = Vec::new();
    for a in 0..20 {
        for b in 0..20 {
            out.push(held(5000 + a * 10_000, 5000 + b * 10_000, rise(a, b)));
        }
    }
    out
}

/// The big grid as typed.
fn big() -> Value {
    let mut out = Vec::new();
    for a in 0..20 {
        for b in 0..20 {
            out.push(at(5000 + a * 10_000, 5000 + b * 10_000, rise(a, b)));
        }
    }
    Value::Array(out)
}

/// The settings `site.create` takes when it is sent none.
fn defaults() -> Settings {
    Settings {
        cell: DEFAULT_CELL,
        thickness: Length::from_mm(1000),
        material: MaterialId::parse("earth-average").unwrap(),
        contours: ContourRule::DEFAULT,
        longest: None,
    }
}

/// Every record construct-site writes for the site `S-1` named `name` of `points`: its own, its
/// outline, its summary (its highest point and the blocks of the cells holding points), the marks
/// of each of those blocks, its cells' points, its tiles.
fn expected(name: &str, settings: Settings, points: Vec<SitePoint>) -> Vec<Element> {
    let points = Points::new(points).unwrap();
    let site = Site::of_points(settings, &points).unwrap();
    let (s, d) = (i("S-1"), i(DOCUMENT));
    let width = site.cell().steps();
    let mut by_cell: BTreeMap<Cell, Vec<SitePoint>> = BTreeMap::new();
    for p in points.points() {
        by_cell.entry(site.cell_of(p.at)).or_default().push(*p);
    }
    let cells: BTreeSet<Cell> = by_cell.keys().copied().collect();
    let blocks: BTreeSet<Block> = cells.iter().map(|cell| Block::of(*cell)).collect();
    let mut out = vec![
        site_record(&s, &d, name, &site).unwrap(),
        outline_record(&s, &d, name, &site).unwrap(),
        summary_record(&s, &d, name, site.range().1, &blocks).unwrap(),
    ];
    for marks in site.marks(&cells).values() {
        out.extend(block_record(&s, &d, name, marks).unwrap());
    }
    for (cell, list) in by_cell {
        let list = Points::new(list).unwrap();
        out.push(points_record(&s, &d, name, width, cell, &list).unwrap());
    }
    for cell in site.tiles().unwrap() {
        out.push(tile_record(&s, &d, name, cell).unwrap());
    }
    out
}

/// Every record of `S-1` as the store holds it, by ID.
async fn stored(stack: &Stack) -> BTreeMap<String, Element> {
    let mut out = BTreeMap::new();
    for id in stack.pieces("S-1").await {
        out.insert(id.clone(), stack.record(&id).await);
    }
    out
}

/// Records by ID.
fn by_id(records: Vec<Element>) -> BTreeMap<String, Element> {
    records
        .into_iter()
        .map(|record| (record.id.to_string(), record))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Making and changing a site

/// `site.create` writes the records construct-site writes for the site: its own (kind `site`,
/// tied to no level, no shape), its outline, its summary, the marks of four blocks (its outline
/// runs on the lines between cells at x 0 and y 0, so it meets the cells round the origin, one in
/// each block there), its one cell's points (none of these with a shape) and its one tile (of the
/// topography category), in one entry that lists them in that order. Left out, the name is the ID, the cells
/// 50 m, the thickness 1 m, the material average earth and the contours every 1 m, every fifth
/// major.
#[tokio::test]
async fn a_site_is_made_from_its_points_with_its_defaults() {
    let stack = Stack::new().await;
    let seq = stack
        .edit("site.create", json!({ "element": "S-1", "points": hill() }))
        .await
        .unwrap();
    assert_eq!(
        stored(&stack).await,
        by_id(expected("S-1", defaults(), hill_points()))
    );
    assert_eq!(
        stack.changed(seq).await,
        [
            "S-1",
            "S-1.o",
            "S-1.s",
            "S-1.b.-1_-1",
            "S-1.b.-1_0",
            "S-1.b.0_-1",
            "S-1.b.0_0",
            "S-1.p.0_0",
            "S-1.t.0_0"
        ]
    );
    let site = stack.record("S-1").await;
    assert_eq!(site.kind, "site");
    for id in ["S-1", "S-1.o", "S-1.s", "S-1.b.0_0", "S-1.p.0_0"] {
        let record = stack.record(id).await;
        assert!(!construct_regen::parameters::has_shape(&record), "{id}");
    }
    let tile = stack.record("S-1.t.0_0").await;
    assert!(construct_regen::parameters::has_shape(&tile));
    assert_eq!(
        construct_categories::category_of_kind(&tile.kind),
        Ok(construct_categories::TOPOGRAPHY)
    );
}

/// Each setting sent is the site's: named Ground, cells 20 m, 2 m thick, of regular concrete,
/// contours every 500 mm and every second one major.
#[tokio::test]
async fn a_site_is_made_with_the_settings_sent() {
    let stack = Stack::new().await;
    let made = json!({ "element": "S-1", "name": "Ground", "points": hill(), "cell": "20 m",
        "thickness": "2 m", "material": "concrete-regular", "interval": "500 mm", "major": 2 });
    stack.edit("site.create", made).await.unwrap();
    let settings = Settings {
        cell: Length::from_mm(20_000),
        thickness: Length::from_mm(2000),
        material: MaterialId::parse("concrete-regular").unwrap(),
        contours: ContourRule::new(Length::from_mm(500), 2).unwrap(),
        longest: None,
    };
    assert_eq!(
        stored(&stack).await,
        by_id(expected("Ground", settings, hill_points()))
    );
}

/// A site over many cells is kept a cell at a time: the big grid's 400 points in 16 records of 25,
/// one block's marks (its 4 by 4 cells are one block) and 16 tiles, with its own record, its
/// outline and its summary.
#[tokio::test]
async fn a_big_site_is_kept_a_cell_at_a_time() {
    let stack = Stack::with_big().await;
    let wanted = expected("Site", defaults(), big_points());
    assert_eq!(wanted.len(), 3 + 1 + 16 + 16);
    assert_eq!(stored(&stack).await, by_id(wanted));
    let width = DEFAULT_CELL.steps();
    let one = construct_site::points_of(
        &stack.record("S-1.p.1_2").await,
        &i("S-1"),
        width,
        Cell { i: 1, j: 2 },
    )
    .unwrap();
    assert_eq!(one.len(), 25);
}

/// A point command writes only what it changes. On the big grid: a point added inside the cell
/// from 50 m, 50 m (neither on the outline nor the lowest or highest) writes that cell's record
/// alone; given another elevation, the same; moved into the cell from 150 m, 150 m, the two cells';
/// taken away, its cell's. A point added beyond the outline, at 250 m, 100 m, writes the site's
/// outline, its summary (a new block holds points), its new cell's points, the marks of the block
/// from the origin (the cells from 150 m, 50 m and 150 m, 100 m, which the outline crossed, now
/// inside it) and of the new block from 200 m, and the four tiles of the column of cells from
/// 200 m that the outline comes to reach; the site's own record keeps its bytes, its settings and
/// lowest point as they were. Taken away again, every record is as it was.
#[tokio::test]
async fn a_point_command_writes_only_what_it_changes() {
    let stack = Stack::with_big().await;
    let made = stack.rows("piece").await;
    let original = stored(&stack).await;
    let add = json!({ "element": "S-1", "x": "60 m", "y": "60 m", "elevation": "500" });
    let seq = stack.edit("site.point", add).await.unwrap();
    assert_eq!(stack.changed(seq).await, ["S-1.p.1_1"]);
    let mut points = big_points();
    points.push(held(60_000, 60_000, 500));
    assert_eq!(
        stored(&stack).await,
        by_id(expected("Site", defaults(), points.clone()))
    );
    let higher = json!({ "element": "S-1", "x": "60 m", "y": "60 m", "elevation": "700" });
    let seq = stack.edit("site.point", higher).await.unwrap();
    assert_eq!(stack.changed(seq).await, ["S-1.p.1_1"]);
    let moved = json!({ "element": "S-1", "x": "160 m", "y": "160 m", "elevation": "800",
                        "from_x": "60 m", "from_y": "60 m" });
    let seq = stack.edit("site.point", moved).await.unwrap();
    assert_eq!(stack.changed(seq).await, ["S-1.p.1_1", "S-1.p.3_3"]);
    points.pop();
    points.push(held(160_000, 160_000, 800));
    assert_eq!(
        stored(&stack).await,
        by_id(expected("Site", defaults(), points))
    );
    let gone = json!({ "element": "S-1", "x": "160 m", "y": "160 m" });
    let seq = stack.edit("site.point.delete", gone).await.unwrap();
    assert_eq!(stack.changed(seq).await, ["S-1.p.3_3"]);
    assert_eq!(stack.rows("piece").await, made);
    // Beyond the outline.
    let reach = [
        "S-1.o",
        "S-1.s",
        "S-1.p.5_2",
        "S-1.b.0_0",
        "S-1.b.1_0",
        "S-1.t.4_0",
        "S-1.t.4_1",
        "S-1.t.4_2",
        "S-1.t.4_3",
    ];
    let out = json!({ "element": "S-1", "x": "250 m", "y": "100 m", "elevation": "300" });
    let seq = stack.edit("site.point", out).await.unwrap();
    assert_eq!(stack.changed(seq).await, reach);
    let mut points = big_points();
    points.push(held(250_000, 100_000, 300));
    assert_eq!(
        stored(&stack).await,
        by_id(expected("Site", defaults(), points))
    );
    let back = json!({ "element": "S-1", "x": "250 m", "y": "100 m" });
    let seq = stack.edit("site.point.delete", back).await.unwrap();
    assert_eq!(stack.changed(seq).await, reach);
    assert_eq!(stored(&stack).await, original);
}

/// `site.points` puts every point it sends as `site.point` puts one, in one entry writing each
/// record once. On the big grid: a point inside the cell from 50 m, 50 m, one given another
/// elevation in the cell from 150 m, 150 m, and one beyond the outline at 250 m, 100 m write the
/// two cells' points and what the point beyond writes alone; the records are those of the site
/// of every point, and the same as three `site.point` commands leave.
#[tokio::test]
async fn site_points_puts_each_point_and_writes_each_record_once() {
    let stack = Stack::with_big().await;
    let sent = json!({ "element": "S-1", "points": [
        pt("60 m", "60 m", "500"), pt("155 m", "155 m", "900"), pt("250 m", "100 m", "300")] });
    let seq = stack.edit("site.points", sent).await.unwrap();
    assert_eq!(
        stack.changed(seq).await,
        [
            "S-1.o",
            "S-1.s",
            "S-1.p.1_1",
            "S-1.p.3_3",
            "S-1.p.5_2",
            "S-1.b.0_0",
            "S-1.b.1_0",
            "S-1.t.4_0",
            "S-1.t.4_1",
            "S-1.t.4_2",
            "S-1.t.4_3",
        ]
    );
    let mut points: Vec<SitePoint> = big_points()
        .into_iter()
        .filter(|p| p.at != held(155_000, 155_000, 0).at)
        .collect();
    points.extend([
        held(60_000, 60_000, 500),
        held(155_000, 155_000, 900),
        held(250_000, 100_000, 300),
    ]);
    let all = stored(&stack).await;
    assert_eq!(all, by_id(expected("Site", defaults(), points)));
    let one_at_a_time = Stack::with_big().await;
    for (x, y, elevation) in [
        ("60 m", "60 m", "500"),
        ("155 m", "155 m", "900"),
        ("250 m", "100 m", "300"),
    ] {
        let one = json!({ "element": "S-1", "x": x, "y": y, "elevation": elevation });
        one_at_a_time.edit("site.point", one).await.unwrap();
    }
    assert_eq!(stored(&one_at_a_time).await, all);
}

/// A corner taken away from the cell it shares with the points that take its place on the
/// outline: the cell's points as the command has them, not as they were stored, are read for the
/// outline's new corners. A 40 m square in the cell at the origin with a point at 30 m, 30 m: its
/// corner at 40 m, 40 m taken away, the outline runs through that point.
#[tokio::test]
async fn a_corner_taken_away_reads_its_own_cells_points() {
    let stack = Stack::new().await;
    let made = json!({ "element": "S-1", "name": "Corner", "points": [
        at(0, 0, 0), at(40_000, 0, 0), at(40_000, 40_000, 0), at(0, 40_000, 0), at(30_000, 30_000, 0),
    ] });
    stack.edit("site.create", made).await.unwrap();
    let gone = json!({ "element": "S-1", "x": "40 m", "y": "40 m" });
    stack.edit("site.point.delete", gone).await.unwrap();
    let left = vec![
        held(0, 0, 0),
        held(40_000, 0, 0),
        held(0, 40_000, 0),
        held(30_000, 30_000, 0),
    ];
    assert_eq!(
        stored(&stack).await,
        by_id(expected("Corner", defaults(), left))
    );
}

/// Taking away or lowering the highest point, or the lowest, finds the new one from every cell: a
/// 10 m square at 0 (one corner 100 mm up) with a point 500 mm down and one 2 m up inside it.
#[tokio::test]
async fn the_lowest_and_highest_follow_the_points() {
    let stack = Stack::new().await;
    let points = json!([
        at(0, 0, 0),
        at(10_000, 0, 0),
        at(10_000, 10_000, 100),
        at(0, 10_000, 0),
        at(2000, 2000, -500),
        at(7000, 7000, 2000)
    ]);
    let made = json!({ "element": "S-1", "points": points });
    stack.edit("site.create", made).await.unwrap();
    let mm = Length::from_mm;
    assert_eq!(stack.site("S-1").await.range(), (mm(-500), mm(2000)));
    let gone = json!({ "element": "S-1", "x": "2000", "y": "2000" });
    stack.edit("site.point.delete", gone).await.unwrap();
    assert_eq!(stack.site("S-1").await.range(), (mm(0), mm(2000)));
    let lower = json!({ "element": "S-1", "x": "7000", "y": "7000", "elevation": "50" });
    stack.edit("site.point", lower).await.unwrap();
    assert_eq!(stack.site("S-1").await.range(), (mm(0), mm(100)));
    let deeper = json!({ "element": "S-1", "x": "0", "y": "0", "elevation": "-80" });
    stack.edit("site.point", deeper).await.unwrap();
    assert_eq!(stack.site("S-1").await.range(), (mm(-80), mm(100)));
    // The highest taken away, not the lowest: the next highest is found.
    let top = json!({ "element": "S-1", "x": "10000", "y": "10000" });
    stack.edit("site.point.delete", top).await.unwrap();
    assert_eq!(stack.site("S-1").await.range(), (mm(-80), mm(50)));
    // The lowest raised: the next lowest is found.
    let raised = json!({ "element": "S-1", "x": "0", "y": "0", "elevation": "30" });
    stack.edit("site.point", raised).await.unwrap();
    assert_eq!(stack.site("S-1").await.range(), (mm(0), mm(50)));
}

/// Raising a point that is not the lowest, lowering one that is not the highest, or giving the
/// lowest or the highest its own elevation again keeps the lowest and highest without reading
/// another cell, so a point command on a big site reads only the cells near its point. On the
/// first site the highest point stands in the cell east of the one changed, on the second (the
/// first upside down, 200 m east) the lowest; that cell's record is taken away behind the
/// commands' backs, and the range still holds its point after each.
#[tokio::test]
async fn a_point_between_the_lowest_and_highest_reads_no_other_cell() {
    let stack = Stack::new().await;
    let mm = Length::from_mm;
    for (site, east, up, cell) in [
        ("S-1", 0, 1, "S-1.p.1_0"),
        ("S-2", 200_000, -1, "S-2.p.5_0"),
    ] {
        let points = json!([
            at(east, 0, 0),
            at(east + 60_000, 0, 0),
            at(east + 60_000, 40_000, 500 * up),
            at(east, 40_000, 0),
            at(east + 20_000, 20_000, 10 * up)
        ]);
        let made = json!({ "element": site, "points": points });
        stack.edit("site.create", made).await.unwrap();
        assert!(stack.exists(cell).await);
        let pointer = kit_store::Place::Piece {
            project: i("p"),
            document: i(DOCUMENT),
            piece: i(cell),
        };
        let mut txn = stack.store.begin().await.unwrap();
        txn.delete(pointer.key()).await.unwrap();
        txn.commit().await.unwrap();
        let range = if up > 0 {
            (mm(0), mm(500))
        } else {
            (mm(-500), mm(0))
        };
        let x = (east + 20_000).to_string();
        for elevation in [20 * up, 5 * up] {
            let moved = json!({ "element": site, "x": x, "y": "20000", "elevation": elevation.to_string() });
            stack.edit("site.point", moved).await.unwrap();
            assert_eq!(
                stack.site(site).await.range(),
                range,
                "{site} at {elevation} mm"
            );
        }
        // The lowest (or on the second, the highest) given its own elevation again: there is no
        // new one to find.
        let same = json!({ "element": site, "x": east.to_string(), "y": "0", "elevation": "0" });
        stack.edit("site.point", same).await.unwrap();
        assert_eq!(stack.site(site).await.range(), range, "{site} as it was");
    }
}

/// The lowest and highest are found across every cell holding points, a later cell's below or
/// above an earlier one's: a 90 m by 40 m rectangle at 0 over the cells at 0, 0 and 1, 0 (50 m),
/// with a point 500 mm down and one 2 m up in the first, and one 300 mm down and one 1.5 m up in
/// the second. The lowest taken away, the first cell's lowest is 0 and the second's -300 mm; the
/// highest then lowered to 10 mm, the first cell's highest is 10 mm and the second's 1.5 m.
#[tokio::test]
async fn the_lowest_and_highest_are_found_across_cells() {
    let stack = Stack::new().await;
    let points = json!([
        at(0, 0, 0),
        at(90_000, 0, 0),
        at(90_000, 40_000, 0),
        at(0, 40_000, 0),
        at(10_000, 10_000, -500),
        at(20_000, 20_000, 2000),
        at(60_000, 10_000, -300),
        at(70_000, 20_000, 1500)
    ]);
    let made = json!({ "element": "S-1", "points": points });
    stack.edit("site.create", made).await.unwrap();
    let mm = Length::from_mm;
    assert_eq!(stack.site("S-1").await.range(), (mm(-500), mm(2000)));
    let gone = json!({ "element": "S-1", "x": "10000", "y": "10000" });
    stack.edit("site.point.delete", gone).await.unwrap();
    assert_eq!(stack.site("S-1").await.range(), (mm(-300), mm(2000)));
    let lower = json!({ "element": "S-1", "x": "20000", "y": "20000", "elevation": "10" });
    stack.edit("site.point", lower).await.unwrap();
    assert_eq!(stack.site("S-1").await.range(), (mm(-300), mm(1500)));
}

/// `site.set` changes what it is sent and keeps the rest: the thickness, the material, the
/// interval and the major count each write the site's record alone. A new name writes every
/// record of the site under it, the site's other records before its tiles; a new cell size makes every record again in cells of that size,
/// the site's other records before its tiles: the big grid in 100 m cells is 4 records of 100
/// points, one block's marks and 4 tiles, the other 24 taken away.
#[tokio::test]
async fn site_set_changes_what_it_is_sent_and_keeps_the_rest() {
    let stack = Stack::with_big().await;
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
    let mut settings = defaults();
    for (sent, (thickness, material, interval, major)) in steps {
        let mut args = sent.clone();
        args["element"] = json!("S-1");
        let seq = stack.edit("site.set", args).await.unwrap();
        assert_eq!(stack.changed(seq).await, ["S-1"], "{sent}");
        settings = Settings {
            cell: DEFAULT_CELL,
            thickness: Length::from_mm(thickness),
            material: MaterialId::parse(material).unwrap(),
            contours: ContourRule::new(Length::from_mm(interval), major).unwrap(),
            longest: None,
        };
        assert_eq!(
            stored(&stack).await,
            by_id(expected("Site", settings.clone(), big_points())),
            "{sent}"
        );
    }
    let renamed = json!({ "element": "S-1", "name": "Lot" });
    let seq = stack.edit("site.set", renamed).await.unwrap();
    let changed = stack.changed(seq).await;
    assert_eq!(changed.len(), 36, "{changed:?}");
    let tiles = changed.iter().filter(|id| id.contains(".t.")).count();
    assert!(tiles > 0, "{changed:?}");
    assert!(
        changed[changed.len() - tiles..]
            .iter()
            .all(|id| id.contains(".t.")),
        "{changed:?}"
    );
    assert_eq!(
        stored(&stack).await,
        by_id(expected("Lot", settings.clone(), big_points()))
    );
    let wider = json!({ "element": "S-1", "cell": "100 m" });
    let seq = stack.edit("site.set", wider).await.unwrap();
    // The site's record, its block's marks (2 by 2 cells now), the four cells' points written
    // again and the other 12 taken away, the other 12 tiles taken away. The outline and the
    // summary keep their bytes (the same ring, highest point and one block), and so do the four
    // tiles kept (a tile's record names only its site and its cell), built again as their site's
    // record changed.
    let changed = stack.changed(seq).await;
    assert_eq!(changed.len(), 1 + 1 + 4 + 12 + 12, "{changed:?}");
    assert!(!changed.contains(&"S-1.o".to_owned()), "{changed:?}");
    assert!(!changed.contains(&"S-1.s".to_owned()), "{changed:?}");
    assert!(
        changed[..18].iter().all(|id| !id.contains(".t.")),
        "{changed:?}"
    );
    settings.cell = Length::from_mm(100_000);
    let wanted = expected("Lot", settings, big_points());
    assert_eq!(wanted.len(), 3 + 1 + 4 + 4);
    assert_eq!(stored(&stack).await, by_id(wanted));
}

/// `site.create` keeps the longest side kept it is sent (note CON-A17-F1-P4), and `site.set`
/// changes it and, sent `""`, clears it, every side kept again: each a change to the site's record
/// alone.
#[tokio::test]
async fn a_sites_longest_side_kept_is_set_changed_and_cleared() {
    let stack = Stack::new().await;
    let made = json!({ "element": "S-1", "name": "Site", "points": hill(), "longest": "8 m" });
    stack.edit("site.create", made).await.unwrap();
    let mut settings = defaults();
    settings.longest = Some(Length::from_mm(8000));
    assert_eq!(
        stored(&stack).await,
        by_id(expected("Site", settings.clone(), hill_points()))
    );
    for (sent, longest) in [("5 m", Some(5000)), ("", None)] {
        let args = json!({ "element": "S-1", "longest": sent });
        let seq = stack.edit("site.set", args).await.unwrap();
        assert_eq!(stack.changed(seq).await, ["S-1"], "{sent}");
        settings.longest = longest.map(Length::from_mm);
        assert_eq!(
            stored(&stack).await,
            by_id(expected("Site", settings.clone(), hill_points())),
            "{sent}"
        );
    }
}

/// `site.delete` takes every record of the site away, in one entry, and lets its claim go.
#[tokio::test]
async fn site_delete_takes_every_record_away() {
    let stack = Stack::with_big().await;
    let seq = stack
        .edit("site.delete", json!({ "element": "S-1" }))
        .await
        .unwrap();
    assert_eq!(stack.changed(seq).await.len(), 36);
    assert_eq!(stack.pieces("S-1").await, BTreeSet::new());
    let entry = stack.entry(seq).await;
    assert_eq!(entry.claims.len(), 1);
    assert_eq!(entry.claims[0].piece, i("S-1"));
    assert_eq!(entry.claims[0].claim, None);
}

// ---------------------------------------------------------------------------------------------
// Refusals

/// Every refusal of every command, by name, each leaving every piece as it was. The hill `S-1`
/// (named Site), a three-point site `S-3` (named Tri) and a site `S-4` (named Full) with 10,000
/// points in one cell stand in the model, with a block under the ID of `S-2`'s first tile.
#[tokio::test]
async fn every_site_command_refuses_what_it_cannot_do_by_name() {
    let stack = Stack::with_hill().await;
    let tri = json!([pt("0", "0", "0"), pt("1 m", "0", "0"), pt("0", "1 m", "0")]);
    let made = json!({ "element": "S-3", "name": "Tri", "points": tri });
    stack.edit("site.create", made).await.unwrap();
    // 100 by 100 points 400 mm apart: a 39.6 m square in the cell at the origin.
    let crowd = |n: i64| -> Vec<Value> {
        (0..n)
            .map(|k| at(k % 100 * 400, k / 100 * 400, 0))
            .collect()
    };
    let full = json!({ "element": "S-4", "name": "Full", "points": crowd(10_000) });
    stack.edit("site.create", full).await.unwrap();
    let lot = |points: Value| json!({ "element": "S-2", "name": "Lot", "points": points });
    let with = |key: &str, value: Value| {
        let mut args = lot(hill());
        args[key] = value;
        args
    };
    let typed = |text: &str| parse_length(text, &Units::metric()).unwrap_err();
    let too_many: Vec<Value> = (0..=MOST_SENT).map(|_| pt("0", "0", "0")).collect();
    let most: Vec<Value> = (0..MOST_SENT).map(|_| pt("0", "0", "0")).collect();
    let block = json!({ "element": "S-2.t.0_0", "kind": "block", "level": 0,
        "placement": { "x": 0, "y": 0, "z": 0 },
        "recipe": { "owner": "construct", "schema": 1, "op": "block", "op_version": 1,
                    "args": { "width": 900, "depth": 900, "height": 900 } } });
    stack.edit("element.create", block).await.unwrap();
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
            lot(json!([{ "y": "0", "elevation": "0" }])),
            "This command needs point 1's x.".to_owned(),
        ),
        (
            "site.create",
            lot(json!([pt("0", "0", "0"), { "x": "0", "elevation": "0" }])),
            "This command needs point 2's y.".to_owned(),
        ),
        (
            "site.create",
            lot(json!([{ "x": "0", "y": "0" }])),
            "This command needs point 1's elevation.".to_owned(),
        ),
        (
            "site.create",
            lot(json!([pt("abc", "0", "0")])),
            format!("Its point 1's x: {}.", typed("abc")),
        ),
        (
            "site.create",
            lot(json!([pt("0", "0", "0"), pt("0", "0", "1 m")])),
            "Lot: two points stand at x 0 mm, y 0 mm".to_owned(),
        ),
        // 200 km is 1.28e12 steps, beyond 2^40 - 1 (about 1.1e12).
        (
            "site.create",
            lot(json!([pt("200000000", "0", "0")])),
            "Lot: the point at x 200000000 mm, y 0 mm is too far from the origin".to_owned(),
        ),
        (
            "site.create",
            lot(json!([pt("0", "0", "21000000")])),
            format!(
                "Lot: the point at x 0 mm, y 0 mm is more than {ELEVATION_LIMIT} above or below \
                 the project's zero"
            ),
        ),
        (
            "site.create",
            lot(Value::Array(too_many.clone())),
            format!(
                "Lot: one site.create sends at most {MOST_SENT} points, and this one sends {}",
                MOST_SENT + 1
            ),
        ),
        // As many as one may send are read: these are refused for standing at one place.
        (
            "site.create",
            lot(Value::Array(most)),
            "Lot: two points stand at x 0 mm, y 0 mm".to_owned(),
        ),
        (
            "site.create",
            lot(json!([pt("0", "0", "0"), pt("1 m", "0", "0")])),
            "Lot: a site needs at least three points, and this one has 2".to_owned(),
        ),
        (
            "site.create",
            lot(json!([
                pt("0", "0", "0"),
                pt("1 m", "0", "0"),
                pt("2 m", "0", "5")
            ])),
            "Lot: the points all lie on one line, so they enclose no ground: add a point off it"
                .to_owned(),
        ),
        (
            "site.create",
            with("cell", json!("1 m")),
            "Lot: a site's cells are from 10000 mm to 300000 mm across".to_owned(),
        ),
        (
            "site.create",
            with("cell", json!("big")),
            format!("Its cell size: {}.", typed("big")),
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
                pt("0", "0", "-19500000"), pt("1 m", "0", "0"), pt("0", "1 m", "0")] }),
            format!(
                "Lot: the site's bottom, its thickness under its lowest point, is more than \
                 {ELEVATION_LIMIT} below the project's zero"
            ),
        ),
        // 10,001 points in the cell at the origin.
        (
            "site.create",
            lot(Value::Array(crowd(10_001))),
            "Lot: the cell from x 0 mm, y 0 mm would hold more than 10000 points: make the site \
             with smaller cells"
                .to_owned(),
        ),
        // A field 2,560 m by 5,130 m in 10 m cells: 513 rows of 256, 131,328 cells, counted to the
        // first past the most, 131,073.
        (
            "site.create",
            json!({ "element": "S-2", "name": "Lot", "cell": "10 m", "points": [
                at(0, 0, 0), at(2_560_000, 0, 0), at(2_560_000, 5_130_000, 0),
                at(0, 5_130_000, 0)] }),
            "Lot: the site's outline reaches 131073 cells, and the most is 131072: make the site \
             with larger cells"
                .to_owned(),
        ),
        (
            "site.create",
            json!({ "element": "s".repeat(47), "name": "Lot", "points": hill() }),
            "Lot: a site's ID is at most 46 characters".to_owned(),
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
        // A block stands under the ID S-2's tile would take.
        (
            "site.create",
            lot(hill()),
            "That element already exists.".to_owned(),
        ),
        // site.point
        (
            "site.point",
            json!({ "x": "0", "y": "0", "elevation": "0" }),
            "This command needs a site.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "NOPE", "x": "0", "y": "0", "elevation": "0" }),
            "There is no element NOPE.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "L-g", "x": "0", "y": "0", "elevation": "0" }),
            "Ground is not a site.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "S-1.t.0_0", "x": "0", "y": "0", "elevation": "0" }),
            "S-1.t.0_0 is part of the site S-1: send the site's own ID.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "S-1.o", "x": "0", "y": "0", "elevation": "0" }),
            "S-1.o is part of the site S-1: send the site's own ID.".to_owned(),
        ),
        (
            "site.set",
            json!({ "element": "S-1.s", "major": 2 }),
            "S-1.s is part of the site S-1: send the site's own ID.".to_owned(),
        ),
        (
            "site.delete",
            json!({ "element": "S-1.b.0_0" }),
            "S-1.b.0_0 is part of the site S-1: send the site's own ID.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "y": "0", "elevation": "0" }),
            "This command needs x.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "x": "0", "y": "0" }),
            "This command needs elevation.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "x": "0", "y": "0", "elevation": "high" }),
            format!("Its elevation: {}.", typed("high")),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "x": "200000000", "y": "0", "elevation": "0" }),
            "Site: the point at x 200000000 mm, y 0 mm is too far from the origin".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "x": "1", "y": "1", "elevation": "0", "from_x": "2" }),
            "This command needs from_y.".to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "x": "1", "y": "1", "elevation": "0",
                    "from_x": "2", "from_y": "2" }),
            "Site: the site has no point at x 2 mm, y 2 mm".to_owned(),
        ),
        // The hill's corner at 0, 0 moved onto its corner at 6 m, 0.
        (
            "site.point",
            json!({ "element": "S-1", "x": "6 m", "y": "0", "elevation": "0",
                    "from_x": "0", "from_y": "0" }),
            "Site: two points stand at x 6000 mm, y 0 mm".to_owned(),
        ),
        // A point 1,100 m up over a site from 0: 1,101 contours at every metre.
        (
            "site.point",
            json!({ "element": "S-1", "x": "1 m", "y": "1 m", "elevation": "1100 m" }),
            format!(
                "Site: that interval draws 1101 contours over the site's rise, and the most is \
                 {MOST_CONTOURS}: choose a wider interval"
            ),
        ),
        // Tri's corner at 0, 1 m moved onto the line through the other two.
        (
            "site.point",
            json!({ "element": "S-3", "x": "2 m", "y": "0", "elevation": "0",
                    "from_x": "0", "from_y": "1 m" }),
            "Tri: the points all lie on one line, so they enclose no ground: add a point off it"
                .to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "S-4", "x": "1", "y": "1", "elevation": "0" }),
            "Full: the cell from x 0 mm, y 0 mm would hold more than 10000 points: make the site \
             with smaller cells"
                .to_owned(),
        ),
        // site.points
        (
            "site.points",
            json!({ "points": hill() }),
            "This command needs a site.".to_owned(),
        ),
        (
            "site.points",
            json!({ "element": "NOPE", "points": hill() }),
            "There is no element NOPE.".to_owned(),
        ),
        (
            "site.points",
            json!({ "element": "L-g", "points": hill() }),
            "Ground is not a site.".to_owned(),
        ),
        (
            "site.points",
            json!({ "element": "S-1.p.0_0", "points": hill() }),
            "S-1.p.0_0 is part of the site S-1: send the site's own ID.".to_owned(),
        ),
        (
            "site.points",
            json!({ "element": "S-1" }),
            "This command needs the site's points.".to_owned(),
        ),
        (
            "site.points",
            json!({ "element": "S-1", "points": [] }),
            "Site: site.points sends no point".to_owned(),
        ),
        (
            "site.points",
            json!({ "element": "S-1", "points": [pt("1 m", "1 m", "0"), { "x": "2 m", "y": "1 m" }] }),
            "This command needs point 2's elevation.".to_owned(),
        ),
        (
            "site.points",
            json!({ "element": "S-1", "points": [pt("1 m", "1 m", "deep")] }),
            format!("Its point 1's elevation: {}.", typed("deep")),
        ),
        (
            "site.points",
            json!({ "element": "S-1", "points": [pt("1 m", "1 m", "0"), pt("1000", "1000", "5")] }),
            "Site: two points stand at x 1000 mm, y 1000 mm".to_owned(),
        ),
        (
            "site.points",
            json!({ "element": "S-1", "points": too_many }),
            format!(
                "Site: one site.points sends at most {MOST_SENT} points, and this one sends {}",
                MOST_SENT + 1
            ),
        ),
        // The second point refused, so the first is not kept either.
        (
            "site.points",
            json!({ "element": "S-1", "points": [pt("1 m", "1 m", "0"), pt("200000000", "0", "0")] }),
            "Site: the point at x 200000000 mm, y 0 mm is too far from the origin".to_owned(),
        ),
        (
            "site.points",
            json!({ "element": "S-1", "points": [pt("1 m", "1 m", "0"), pt("2 m", "1 m", "1100 m")] }),
            format!(
                "Site: that interval draws 1101 contours over the site's rise, and the most is \
                 {MOST_CONTOURS}: choose a wider interval"
            ),
        ),
        (
            "site.points",
            json!({ "element": "S-4", "points": [pt("1", "1", "0")] }),
            "Full: the cell from x 0 mm, y 0 mm would hold more than 10000 points: make the site \
             with smaller cells"
                .to_owned(),
        ),
        // site.point.delete
        (
            "site.point.delete",
            json!({ "element": "S-1", "y": "0" }),
            "This command needs x.".to_owned(),
        ),
        (
            "site.point.delete",
            json!({ "element": "S-1", "x": "1", "y": "1" }),
            "Site: the site has no point at x 1 mm, y 1 mm".to_owned(),
        ),
        (
            "site.point.delete",
            json!({ "element": "S-3", "x": "0", "y": "0" }),
            "Tri: a site needs at least three points, and this one has 2".to_owned(),
        ),
        (
            "site.point.delete",
            json!({ "element": "L-g", "x": "0", "y": "0" }),
            "Ground is not a site.".to_owned(),
        ),
        // site.set
        (
            "site.set",
            json!({ "element": "S-1" }),
            "This command needs a name, a cell size, a thickness, a material, an interval, a \
             major count or a longest side kept."
                .to_owned(),
        ),
        (
            "site.set",
            json!({ "element": "S-1", "longest": "5 mm" }),
            "Site: a site's longest side kept is from 10 mm to 100000000 mm".to_owned(),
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
            json!({ "element": "S-1", "cell": "1 m" }),
            "Site: a site's cells are from 10000 mm to 300000 mm across".to_owned(),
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
        // site.delete
        (
            "site.delete",
            json!({}),
            "This command needs a site.".to_owned(),
        ),
        (
            "site.delete",
            json!({ "element": "NOPE" }),
            "There is no element NOPE.".to_owned(),
        ),
        (
            "site.delete",
            json!({ "element": "L-g" }),
            "Ground is not a site.".to_owned(),
        ),
    ];
    for (cmd, args, words) in refused {
        let before = stack.rows("piece").await;
        let text = args.to_string();
        let shown = &text[..text.len().min(200)];
        assert_eq!(
            stack.edit(cmd, args).await.unwrap_err(),
            words,
            "{cmd} {shown}"
        );
        assert_eq!(stack.rows("piece").await, before, "{cmd} {shown}");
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
/// kind or recipe `element.create` or `element.set` is sent; none of its records is moved,
/// changed or deleted by `element.*` or `modify.*`; and it is tied to no level. A level's move
/// leaves it where it stands. Other elements are changed as ever, and an element not there is the
/// element command's to answer unless it is sent a site's recipe.
#[tokio::test]
async fn the_generic_commands_do_not_go_behind_a_site() {
    let stack = Stack::with_hill().await;
    let records = stored(&stack).await;
    let block = json!({ "owner": "construct", "schema": 1, "op": "block", "op_version": 1,
                        "args": { "width": 900, "depth": 900, "height": 900 } });
    let made = |kind: &str, recipe: &Value| {
        json!({ "element": "S-9", "kind": kind, "level": 0,
                "placement": { "x": 0, "y": 0, "z": 0 }, "recipe": recipe })
    };
    let by_site_create = "A site is made with site.create, which checks it as a site.";
    let recipe_of = |id: &str| serde_json::to_value(&records[id].recipe).unwrap();
    for args in [
        made("site", &block),
        made("site.outline", &block),
        made("site.summary", &block),
        made("site.block", &block),
        made("site.points", &block),
        made("site.tile", &block),
        made("block", &recipe_of("S-1")),
        made("block", &recipe_of("S-1.o")),
        made("block", &recipe_of("S-1.s")),
        made("block", &recipe_of("S-1.b.0_0")),
        made("block", &recipe_of("S-1.p.0_0")),
        made("block", &recipe_of("S-1.t.0_0")),
    ] {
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
    let site_words = "Site is a site: its points are changed with site.point and \
                      site.point.delete, its name and settings with site.set, and it is deleted \
                      with site.delete, which keep its ground in step.";
    let part_words = "Site is part of a site, changed and deleted only with the site's own \
                      commands, which keep its ground in step.";
    let moved = |id: &str| json!({ "element": id, "placement": { "x": 1000, "y": 0, "z": 0 } });
    for (cmd, args, words) in [
        (
            "element.set",
            json!({ "element": "S-1", "name": "Lot" }),
            site_words,
        ),
        (
            "element.set",
            json!({ "element": "S-1.t.0_0", "name": "Lot" }),
            part_words,
        ),
        (
            "element.set",
            json!({ "element": "S-1.o", "name": "Lot" }),
            part_words,
        ),
        ("element.move", moved("S-1"), site_words),
        ("element.move", moved("S-1.p.0_0"), part_words),
        ("element.move", moved("S-1.s"), part_words),
        ("element.delete", json!({ "element": "S-1" }), site_words),
        (
            "element.delete",
            json!({ "element": "S-1.t.0_0" }),
            part_words,
        ),
        (
            "element.delete",
            json!({ "element": "S-1.p.0_0" }),
            part_words,
        ),
        (
            "element.delete",
            json!({ "element": "S-1.b.0_0" }),
            part_words,
        ),
        (
            "modify.move",
            json!({ "elements": ["S-1.t.0_0"], "by": ["1000", "0"] }),
            part_words,
        ),
        (
            "modify.copy",
            json!({ "elements": ["S-1"], "by": ["1000", "0"] }),
            site_words,
        ),
    ] {
        assert_eq!(
            stack.edit(cmd, args.clone()).await.unwrap_err(),
            words,
            "{cmd} {args}"
        );
    }
    // A block is made and changed as ever, but not turned into a site by its recipe.
    stack
        .edit("element.create", made("block", &block))
        .await
        .unwrap();
    let turned = json!({ "element": "S-9", "recipe": recipe_of("S-1") });
    assert_eq!(
        stack.edit("element.set", turned).await.unwrap_err(),
        by_site_create
    );
    let renamed = json!({ "element": "S-9", "name": "Box" });
    stack.edit("element.set", renamed).await.unwrap();
    let absent = json!({ "element": "S-8", "recipe": recipe_of("S-1") });
    assert_eq!(
        stack.edit("element.set", absent).await.unwrap_err(),
        by_site_create
    );
    let absent = json!({ "element": "S-8", "name": "Box" });
    let answer = stack.edit("element.set", absent).await.unwrap_err();
    assert_ne!(answer, by_site_create);
    let tied = "Site stands at its points' elevations from the project's zero, so it is tied to \
                no level.";
    for cmd in ["level.tie", "level.top"] {
        for id in ["S-1", "S-1.t.0_0"] {
            let args = json!({ "element": id, "level": "L-1" });
            assert_eq!(stack.edit(cmd, args).await.unwrap_err(), tied, "{cmd} {id}");
        }
    }
    assert_eq!(stored(&stack).await, records);
    // Ground moved up 1 m: no record of the site is written, and its ground stays where its
    // points are.
    let up = json!({ "level": "L-g", "elevation": "1 m" });
    stack.edit("level.elevation", up).await.unwrap();
    assert_eq!(stored(&stack).await, records);
}

// ---------------------------------------------------------------------------------------------
// Claims, undo, shape and the log

#[tokio::test]
async fn another_persons_claim_turns_a_change_back() {
    let stack = Stack::with_hill().await;
    let change = json!({ "element": "S-1", "major": 2 });
    let point = json!({ "element": "S-1", "x": "1 m", "y": "1 m", "elevation": "0" });
    for (cmd, args) in [
        ("site.set", change.clone()),
        ("site.point", point),
        ("site.delete", json!({ "element": "S-1" })),
    ] {
        assert_eq!(
            stack.edit_as("ben", cmd, args).await.unwrap_err(),
            "anna is working on this.",
            "{cmd}"
        );
    }
    stack.later();
    stack.edit_as("ben", "site.set", change).await.unwrap();
    assert_eq!(stack.site("S-1").await.contour_rule().major_every(), 2);
}

/// Each site command holds the site it writes for the person who sent it, for as long as a claim
/// lasts, and `site.delete` lets it go: the log's entry says so, for every page to show who is at
/// work on what.
#[tokio::test]
async fn a_site_command_claims_the_site_it_writes() {
    let stack = Stack::new().await;
    for (cmd, args) in every_command() {
        let seq = stack.edit(cmd, args).await.unwrap();
        let entry = stack.entry(seq).await;
        assert_eq!(entry.claims.len(), 1, "{cmd}");
        assert_eq!(entry.claims[0].piece, i("S-1"), "{cmd}");
        if cmd == "site.delete" {
            assert_eq!(entry.claims[0].claim, None);
            continue;
        }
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

/// Every command, in an order that gives each something to work on: the hill made, a point added
/// on its edge, moved inside it and taken away, three points sent together (one new inside it, one
/// lowering its top, one beyond its edge), a breakline from its corner to its top, a path drawn
/// on it, its settings and name changed, a point 120 m off adding tiles, its cells made 20 m (every
/// record made again, the breakline and the path's lists with them), its longest side kept set and
/// cleared, the path given another material, a bed beside it, the path taken away, the breakline
/// taken away, and the site taken away with the bed.
fn every_command() -> Vec<(&'static str, Value)> {
    vec![
        (
            "site.create",
            json!({ "element": "S-1", "name": "Site", "points": hill() }),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "x": "6 m", "y": "3 m", "elevation": "500" }),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "x": "5 m", "y": "1 m", "elevation": "750",
                    "from_x": "6 m", "from_y": "3 m" }),
        ),
        (
            "site.point.delete",
            json!({ "element": "S-1", "x": "5 m", "y": "1 m" }),
        ),
        (
            "site.points",
            json!({ "element": "S-1", "points": [at(1000, 1000, 250), at(3000, 3000, 2500),
                    at(9000, 3000, 100)] }),
        ),
        (
            "site.breaklines",
            json!({ "element": "S-1", "lines": [[corner(6000, 0), corner(3000, 3000)]] }),
        ),
        (
            "site.subdivision",
            json!({ "element": "S-1", "subdivision": "D-1", "name": "Path",
                    "material": "concrete-regular", "rings": rectangle(1000, 1000, 4000, 4000) }),
        ),
        (
            "site.set",
            json!({ "element": "S-1", "thickness": "2 m", "material": "concrete-regular",
                    "interval": "500 mm", "major": 2 }),
        ),
        ("site.set", json!({ "element": "S-1", "name": "Ground" })),
        (
            "site.point",
            json!({ "element": "S-1", "x": "120 m", "y": "3 m", "elevation": "0" }),
        ),
        ("site.set", json!({ "element": "S-1", "cell": "20 m" })),
        ("site.set", json!({ "element": "S-1", "longest": "8 m" })),
        ("site.set", json!({ "element": "S-1", "longest": "" })),
        (
            "site.subdivision",
            json!({ "element": "S-1", "subdivision": "D-1", "material": "earth-average" }),
        ),
        (
            "site.subdivision",
            json!({ "element": "S-1", "subdivision": "D-2", "name": "Bed",
                    "material": "concrete-regular", "rings": rectangle(4000, 1000, 5000, 4000) }),
        ),
        (
            "site.subdivision.delete",
            json!({ "element": "S-1", "subdivision": "D-1" }),
        ),
        (
            "site.breaklines.delete",
            json!({ "element": "S-1", "lines": [[corner(3000, 3000), corner(6000, 0)]] }),
        ),
        ("site.delete", json!({ "element": "S-1" })),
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

/// The regenerator fills every tile of a site the commands make and change: the stand-in then
/// refuses the operation, as it does any it does not know, and never with `BadSite`, which a tile
/// it could not fill would give. The kernel's tile is the kernel suite's (construct-regen's
/// `tests/kernel_suite`), run on the server's engine.
#[tokio::test]
async fn every_tile_is_filled_and_the_stand_in_builds_none() {
    let stack = Stack::with_big().await;
    let out = json!({ "element": "S-1", "x": "250 m", "y": "100 m", "elevation": "300" });
    stack.edit("site.point", out).await.unwrap();
    let tiles = stack.pieces("S-1.t.").await;
    assert_eq!(tiles.len(), 20);
    for id in tiles {
        match stack.built(&id).await.result {
            BuiltResult::Failed { code, message } => {
                assert_eq!(code, "UnknownOperation", "{id}: {message}");
            }
            BuiltResult::Shape { .. } => panic!("the stand-in built a site"),
        }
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
            json!({ "element": "S-1", "x": "1", "y": "1" }),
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

// ---------------------------------------------------------------------------------------------
// Breaklines

/// A breakline's corner as `site.breaklines` sends it, at `x`, `y` millimetres.
fn corner(x: i64, y: i64) -> Value {
    json!({ "x": x.to_string(), "y": y.to_string() })
}

/// `[x, y, z]` millimetres as grid steps.
fn steps(x: i64, y: i64, z: i64) -> [i64; 3] {
    [x * 6_400, y * 6_400, z * 6_400]
}

/// `site.breaklines` keeps each segment in the record of every cell its line meets, writing those
/// alone: on the big grid, a kerb from the point at 5 m, 5 m (elevation 0) to the one at 195 m,
/// 15 m (rise 19, 1 is 400 mm), 19 columns over and one row up so it passes over no point, meets
/// the four cells of the first row. `site.breaklines.delete` takes it away, every record as it
/// was. Every tile is filled by the regenerator with it there.
#[tokio::test]
async fn a_breakline_is_kept_in_every_cell_it_meets() {
    let stack = Stack::with_big().await;
    let original = stored(&stack).await;
    let kerb = json!([[corner(5000, 5000), corner(195_000, 15_000)]]);
    let seq = stack
        .edit(
            "site.breaklines",
            json!({ "element": "S-1", "lines": kerb }),
        )
        .await
        .unwrap();
    let row = ["S-1.p.0_0", "S-1.p.1_0", "S-1.p.2_0", "S-1.p.3_0"];
    assert_eq!(stack.changed(seq).await, row);
    let segment = json!([[steps(5000, 5000, 0), steps(195_000, 15_000, 400)]]);
    for id in row {
        assert_eq!(
            stack.record(id).await.recipe.args["breaks"],
            segment,
            "{id}"
        );
    }
    assert!(
        !stack
            .record("S-1.p.0_1")
            .await
            .recipe
            .args
            .contains_key("breaks")
    );
    for id in stack.pieces("S-1.t.").await {
        match stack.built(&id).await.result {
            BuiltResult::Failed { code, message } => {
                assert_eq!(code, "UnknownOperation", "{id}: {message}");
            }
            BuiltResult::Shape { .. } => panic!("the stand-in built a site"),
        }
    }
    assert!(stack.regen.verify(&i("p")).await.is_ok());
    let seq = stack
        .edit(
            "site.breaklines.delete",
            json!({ "element": "S-1", "lines": kerb }),
        )
        .await
        .unwrap();
    assert_eq!(stack.changed(seq).await, row);
    assert_eq!(stored(&stack).await, original);
}

/// A breakline over cells holding no point gives each of them a record with no points and its
/// segment, and marks them as holding in their block: a 190 m square with a point inside each
/// side, 10 m in, at 110 m up, joined by a breakline that meets the four cells of the third row,
/// the middle two empty. Taken away, those records go and the block is as it was.
#[tokio::test]
async fn a_breakline_over_empty_cells_gives_them_records() {
    let stack = Stack::new().await;
    let points = json!([
        at(5000, 5000, 0),
        at(195_000, 5000, 0),
        at(195_000, 195_000, 0),
        at(5000, 195_000, 0),
        at(10_000, 110_000, 100),
        at(190_000, 110_000, 200),
    ]);
    stack
        .edit(
            "site.create",
            json!({ "element": "S-1", "name": "Site", "points": points }),
        )
        .await
        .unwrap();
    let original = stored(&stack).await;
    let line = json!([[corner(10_000, 110_000), corner(190_000, 110_000)]]);
    let seq = stack
        .edit(
            "site.breaklines",
            json!({ "element": "S-1", "lines": line }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.changed(seq).await,
        [
            "S-1.p.0_2",
            "S-1.p.1_2",
            "S-1.p.2_2",
            "S-1.p.3_2",
            "S-1.b.0_0"
        ]
    );
    let empty = stack.record("S-1.p.1_2").await;
    assert_eq!(empty.recipe.args["points"], json!([]));
    assert_eq!(
        empty.recipe.args["breaks"],
        json!([[steps(10_000, 110_000, 100), steps(190_000, 110_000, 200)]])
    );
    for id in stack.pieces("S-1.t.").await {
        match stack.built(&id).await.result {
            BuiltResult::Failed { code, message } => {
                assert_eq!(code, "UnknownOperation", "{id}: {message}");
            }
            BuiltResult::Shape { .. } => panic!("the stand-in built a site"),
        }
    }
    let seq = stack
        .edit(
            "site.breaklines.delete",
            json!({ "element": "S-1", "lines": line }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.changed(seq).await,
        [
            "S-1.p.0_2",
            "S-1.p.1_2",
            "S-1.p.2_2",
            "S-1.p.3_2",
            "S-1.b.0_0"
        ]
    );
    assert_eq!(stored(&stack).await, original);
}

/// The breakline commands refuse, by name and in construct-site's words, each changing nothing:
/// no lines; a line of one corner; a corner that does not read; a corner where the site has no
/// point; two corners in a row at one place; a segment passing over a point; one crossing a
/// breakline there; one there already; too many segments; and taking away a segment that is not
/// there, among them one from a point to itself sent as many times as one command may. A point
/// added on a breakline's middle is refused too.
#[tokio::test]
async fn the_breakline_commands_refuse_by_name() {
    let stack = Stack::with_big().await;
    let first = json!([[corner(5000, 5000), corner(25_000, 15_000)]]);
    stack
        .edit(
            "site.breaklines",
            json!({ "element": "S-1", "lines": first }),
        )
        .await
        .unwrap();
    let before = stack.rows("piece").await;
    let many: Vec<Value> = (0..=MOST_SENT + 1).map(|_| corner(5000, 5000)).collect();
    let most: Vec<Value> = (0..=MOST_SENT).map(|_| corner(5000, 5000)).collect();
    let cases = [
        (
            "site.breaklines",
            json!({ "element": "S-1" }),
            "This command needs the breaklines.".to_owned(),
        ),
        (
            "site.breaklines",
            json!({ "element": "S-1", "lines": [[corner(5000, 5000)]] }),
            "Site: breakline 1 has 1 corner, and a breakline has two or more".to_owned(),
        ),
        (
            "site.breaklines",
            json!({ "element": "S-1", "lines": [[corner(5000, 5000), corner(15_000, 5000)], []] }),
            "Site: breakline 2 has 0 corners, and a breakline has two or more".to_owned(),
        ),
        (
            "site.breaklines",
            json!({ "element": "S-1", "lines": [[corner(5000, 5000), { "x": "far", "y": "0" }]] }),
            format!(
                "Its breakline 1's corner 2's x: {}.",
                parse_length("far", &Units::metric()).unwrap_err()
            ),
        ),
        (
            "site.breaklines",
            json!({ "element": "S-1", "lines": [[corner(5000, 5000), corner(6000, 5000)]] }),
            "Site: the site has no point at x 6000 mm, y 5000 mm".to_owned(),
        ),
        (
            "site.breaklines",
            json!({ "element": "S-1", "lines": [[corner(5000, 5000), corner(5000, 5000)]] }),
            "Site: a breakline's segment goes nowhere: both its ends stand at x 5000 mm, y 5000 mm"
                .to_owned(),
        ),
        (
            "site.breaklines",
            json!({ "element": "S-1", "lines": [[corner(5000, 5000), corner(25_000, 5000)]] }),
            "Site: the breakline from x 5000 mm, y 5000 mm to x 25000 mm, y 5000 mm passes over \
             the point at x 15000 mm, y 5000 mm: make that point one of its corners"
                .to_owned(),
        ),
        (
            "site.breaklines",
            json!({ "element": "S-1", "lines": [[corner(15_000, 5000), corner(5000, 15_000)]] }),
            "Site: the breakline from x 5000 mm, y 15000 mm to x 15000 mm, y 5000 mm crosses the \
             breakline from x 5000 mm, y 5000 mm to x 25000 mm, y 15000 mm: breaklines meet only \
             at their corners"
                .to_owned(),
        ),
        (
            "site.breaklines",
            json!({ "element": "S-1", "lines": [[corner(25_000, 15_000), corner(5000, 5000)]] }),
            "Site: the site has the breakline from x 5000 mm, y 5000 mm to x 25000 mm, y 15000 mm \
             already"
                .to_owned(),
        ),
        (
            "site.breaklines",
            json!({ "element": "S-1", "lines": [many] }),
            format!(
                "Site: one site.breaklines sends at most {MOST_SENT} segments, and this one sends {}",
                MOST_SENT + 1
            ),
        ),
        (
            "site.breaklines.delete",
            json!({ "element": "S-1", "lines": [most] }),
            "Site: the site has no breakline from x 5000 mm, y 5000 mm to x 5000 mm, y 5000 mm"
                .to_owned(),
        ),
        (
            "site.breaklines.delete",
            json!({ "element": "S-1", "lines": [[corner(5000, 5000), corner(15_000, 5000)]] }),
            "Site: the site has no breakline from x 5000 mm, y 5000 mm to x 15000 mm, y 5000 mm"
                .to_owned(),
        ),
        (
            "site.point",
            json!({ "element": "S-1", "x": "15 m", "y": "10 m", "elevation": "0" }),
            "Site: the breakline from x 5000 mm, y 5000 mm to x 25000 mm, y 15000 mm passes over \
             the point at x 15000 mm, y 10000 mm: make that point one of its corners"
                .to_owned(),
        ),
    ];
    for (cmd, args, words) in cases {
        assert_eq!(stack.edit(cmd, args).await, Err(words.clone()), "{cmd}");
        assert_eq!(stack.rows("piece").await, before, "{cmd}: {words}");
    }
}

/// A point's breaklines go with it: given another elevation, its segments take it; moved, they
/// end at its new place, checked again (a move that would make one cross another breakline is
/// refused, changing nothing); taken away, they go with it. A segment's lesser end moved takes
/// it along as its greater end does, and so does a greater end sharing its x with the lesser.
#[tokio::test]
async fn a_point_takes_its_breaklines_along() {
    let stack = Stack::with_big().await;
    let lines = json!([
        [corner(5000, 5000), corner(25_000, 15_000)],
        [corner(5000, 25_000), corner(25_000, 35_000)],
    ]);
    stack
        .edit(
            "site.breaklines",
            json!({ "element": "S-1", "lines": lines }),
        )
        .await
        .unwrap();
    let other = [steps(5000, 25_000, 600), steps(25_000, 35_000, 100)];
    let higher = json!({ "element": "S-1", "x": "25 m", "y": "15 m", "elevation": "900" });
    stack.edit("site.point", higher).await.unwrap();
    assert_eq!(
        stack.record("S-1.p.0_0").await.recipe.args["breaks"],
        json!([[steps(5000, 5000, 0), steps(25_000, 15_000, 900)], other])
    );
    let moved = json!({ "element": "S-1", "x": "35 m", "y": "12 m", "elevation": "800",
                        "from_x": "25 m", "from_y": "15 m" });
    stack.edit("site.point", moved).await.unwrap();
    assert_eq!(
        stack.record("S-1.p.0_0").await.recipe.args["breaks"],
        json!([[steps(5000, 5000, 0), steps(35_000, 12_000, 800)], other])
    );
    let before = stack.rows("piece").await;
    let across = json!({ "element": "S-1", "x": "14 m", "y": "45 m", "elevation": "0",
                         "from_x": "35 m", "from_y": "12 m" });
    assert_eq!(
        stack.edit("site.point", across).await,
        Err(
            "Site: the breakline from x 5000 mm, y 5000 mm to x 14000 mm, y 45000 mm crosses \
             the breakline from x 5000 mm, y 25000 mm to x 25000 mm, y 35000 mm: breaklines meet \
             only at their corners"
                .to_owned()
        )
    );
    assert_eq!(stack.rows("piece").await, before);
    let gone = json!({ "element": "S-1", "x": "35 m", "y": "12 m" });
    stack.edit("site.point.delete", gone).await.unwrap();
    assert_eq!(
        stack.record("S-1.p.0_0").await.recipe.args["breaks"],
        json!([other])
    );
    let lesser = json!({ "element": "S-1", "x": "6 m", "y": "26 m", "elevation": "600",
                         "from_x": "5 m", "from_y": "25 m" });
    stack.edit("site.point", lesser).await.unwrap();
    let other = [steps(6000, 26_000, 600), steps(25_000, 35_000, 100)];
    assert_eq!(
        stack.record("S-1.p.0_0").await.recipe.args["breaks"],
        json!([other])
    );
    let upright = json!([[corner(45_000, 5000), corner(45_000, 15_000)]]);
    stack
        .edit(
            "site.breaklines",
            json!({ "element": "S-1", "lines": upright }),
        )
        .await
        .unwrap();
    let greater = json!({ "element": "S-1", "x": "46 m", "y": "16 m", "elevation": "500",
                          "from_x": "45 m", "from_y": "15 m" });
    stack.edit("site.point", greater).await.unwrap();
    assert_eq!(
        stack.record("S-1.p.0_0").await.recipe.args["breaks"],
        json!([
            other,
            [steps(45_000, 5000, 600), steps(46_000, 16_000, 500)]
        ])
    );
}

/// A new cell size keeps every breakline, each segment in the cells of the new size it meets.
#[tokio::test]
async fn a_new_cell_size_keeps_the_breaklines() {
    let stack = Stack::with_big().await;
    let kerb = json!([[corner(5000, 5000), corner(65_000, 15_000)]]);
    stack
        .edit(
            "site.breaklines",
            json!({ "element": "S-1", "lines": kerb }),
        )
        .await
        .unwrap();
    stack
        .edit("site.set", json!({ "element": "S-1", "cell": "20 m" }))
        .await
        .unwrap();
    let segment = json!([[steps(5000, 5000, 0), steps(65_000, 15_000, 100)]]);
    for id in ["S-1.p.0_0", "S-1.p.1_0", "S-1.p.2_0", "S-1.p.3_0"] {
        assert_eq!(
            stack.record(id).await.recipe.args["breaks"],
            segment,
            "{id}"
        );
    }
    assert!(
        !stack
            .record("S-1.p.0_1")
            .await
            .recipe
            .args
            .contains_key("breaks")
    );
}

// ---------------------------------------------------------------------------------------------
// Sub-divisions

/// A sub-division's outline as `site.subdivision` sends it: one ring, the rectangle from `x0`,
/// `y0` to `x1`, `y1` millimetres, anticlockwise from its least corner.
fn rectangle(x0: i64, y0: i64, x1: i64, y1: i64) -> Value {
    json!([[
        corner(x0, y0),
        corner(x1, y0),
        corner(x1, y1),
        corner(x0, y1)
    ]])
}

/// The ID of the list of block `a`, `b` of the site `S-1`: `S-1.d.<a>_<b>`.
fn list_id(a: i64, b: i64) -> String {
    index_id(&i("S-1"), Block { i: a, j: b })
        .unwrap()
        .to_string()
}

/// The blocks from `low` to `high` each way, in order.
fn blocks(low: i64, high: i64) -> BTreeSet<Block> {
    (low..=high)
        .flat_map(|a| (low..=high).map(move |b| Block { i: a, j: b }))
        .collect()
}

/// The pieces a command writes for the sub-division `sub` coming to or leaving a site with no
/// other: its record, the lists of `reached`, the listing and the site's own record (its mark).
fn first_written(sub: &str, reached: &BTreeSet<Block>) -> Vec<String> {
    let mut out = vec![sub.to_owned()];
    out.extend(reached.iter().map(|b| list_id(b.i, b.j)));
    out.extend(["S-1.d".to_owned(), "S-1".to_owned()]);
    out
}

/// The path on the big grid: `D-1`, from 60 m to 140 m each way, of concrete.
fn path() -> Value {
    json!({ "element": "S-1", "subdivision": "D-1", "name": "Path",
            "material": "concrete-regular", "rings": rectangle(60_000, 60_000, 140_000, 140_000) })
}

/// Every tile of `S-1` filled by the regenerator: the stand-in refuses the operation, as it does
/// any it does not know, and never with `BadSite`, which a tile it could not fill would give.
async fn every_tile_filled(stack: &Stack) {
    for id in stack.pieces("S-1.t.").await {
        match stack.built(&id).await.result {
            BuiltResult::Failed { code, message } => {
                assert_eq!(code, "UnknownOperation", "{id}: {message}");
            }
            BuiltResult::Shape { .. } => panic!("the stand-in built a site"),
        }
    }
    assert!(stack.regen.verify(&i("p")).await.is_ok());
}

/// A pad is a sub-division with an elevation: `site.subdivision` with `elevation` keeps it in
/// the sub-division's record, from the project's zero; sent alone, it writes that record alone (the
/// blocks it reaches are the same); left out, the elevation is kept when the material changes; an
/// empty one makes it plain ground again, its record as a sub-division's that never had one. An
/// elevation that does not read, one past the elevation limit, or one whose bottom (the site's
/// metre under it) would be past the limit is refused in words, and nothing changes.
#[tokio::test]
async fn a_pad_is_a_sub_division_with_an_elevation() {
    let stack = Stack::with_big().await;
    stack.edit("site.subdivision", path()).await.unwrap();
    let plain = stack.record("D-1").await;
    let level = |stack_record: &Element| subdivision_of(stack_record).unwrap().elevation();
    let raise = json!({ "element": "S-1", "subdivision": "D-1", "elevation": "1.5 m" });
    let seq = stack.edit("site.subdivision", raise).await.unwrap();
    assert_eq!(stack.changed(seq).await, ["D-1".to_owned()]);
    assert_eq!(
        level(&stack.record("D-1").await),
        Some(Length::from_mm(1_500))
    );
    let stone = json!({ "element": "S-1", "subdivision": "D-1", "material": "earth-average" });
    stack.edit("site.subdivision", stone).await.unwrap();
    let kept = stack.record("D-1").await;
    assert_eq!(level(&kept), Some(Length::from_mm(1_500)));
    assert_eq!(
        subdivision_of(&kept).unwrap().material().as_str(),
        "earth-average"
    );
    let back = json!({ "element": "S-1", "subdivision": "D-1", "material": "concrete-regular",
        "elevation": "" });
    stack.edit("site.subdivision", back).await.unwrap();
    assert_eq!(stack.record("D-1").await, plain);
    let made = json!({ "element": "S-1", "subdivision": "D-2", "material": "concrete-regular",
        "elevation": "-2 m", "rings": rectangle(150_000, 10_000, 190_000, 40_000) });
    stack.edit("site.subdivision", made).await.unwrap();
    assert_eq!(
        level(&stack.record("D-2").await),
        Some(Length::from_mm(-2_000))
    );
    let pieces = stack.rows("piece").await;
    let limit = ELEVATION_LIMIT.steps() / 6_400;
    let typed = |text: &str| parse_length(text, &Units::metric()).unwrap_err();
    for (elevation, words) in [
        (
            "abc".to_owned(),
            format!("Its elevation: {}.", typed("abc")),
        ),
        (
            format!("{} mm", limit + 1),
            format!(
                "Site: a pad's elevation is more than {ELEVATION_LIMIT} above or below the \
                 project's zero"
            ),
        ),
        (
            format!("{} mm", 1_000 - limit - 1),
            format!(
                "Site: the bottom under a pad, the site's thickness under its elevation, is more \
                 than {ELEVATION_LIMIT} below the project's zero"
            ),
        ),
    ] {
        let args = json!({ "element": "S-1", "subdivision": "D-1", "elevation": elevation });
        assert_eq!(
            stack.edit("site.subdivision", args).await.unwrap_err(),
            words,
            "{elevation}"
        );
        assert_eq!(stack.rows("piece").await, pieces, "{elevation}");
    }
    // As deep as the limit allows, and as high.
    for elevation in [format!("{} mm", 1_000 - limit), format!("{limit} mm")] {
        let args = json!({ "element": "S-1", "subdivision": "D-1", "elevation": elevation });
        stack.edit("site.subdivision", args).await.unwrap();
    }
}

/// `site.subdivision` keeps a sub-division in its own record, lists it in each block it reaches,
/// lists those blocks in the site's listing and marks the site, in one entry in that order: on the
/// big grid (one block, 0, 0, of 4 by 4 cells of 50 m), the path's sides from 60 m to 140 m each
/// way pass through block 0, 0 alone, so it is listed there and in the eight blocks round it, each
/// list named after the site. Every tile is filled with it there. Drawn again in another material
/// it writes its own record alone (the blocks it reaches are the same, its name is kept); taken
/// away, it writes the same pieces and leaves every record of the site as it was before it.
#[tokio::test]
async fn a_sub_division_is_listed_in_every_block_it_reaches() {
    let stack = Stack::with_big().await;
    let original = stored(&stack).await;
    let seq = stack.edit("site.subdivision", path()).await.unwrap();
    let round = blocks(-1, 1);
    assert_eq!(stack.changed(seq).await, first_written("D-1", &round));
    let record = stack.record("D-1").await;
    assert_eq!(
        (record.kind.as_str(), record.name.as_str()),
        ("site.subdivision", "Path")
    );
    let m = |mm: i64| mm * 6_400;
    let ring = vec![
        [m(60_000), m(60_000)],
        [m(140_000), m(60_000)],
        [m(140_000), m(140_000)],
        [m(60_000), m(140_000)],
    ];
    let concrete = MaterialId::parse("concrete-regular").unwrap();
    let expected = Subdivision::new(i("S-1"), concrete, vec![ring]).unwrap();
    assert_eq!(subdivision_of(&record).unwrap(), expected);
    for b in &round {
        let list = stack.record(&list_id(b.i, b.j)).await;
        assert_eq!(list.name, "Site");
        assert_eq!(
            index_of(&list, &i("S-1"), *b).unwrap(),
            BTreeSet::from([i("D-1")])
        );
    }
    let listing = stack.record("S-1.d").await;
    assert_eq!(listing_of(&listing, &i("S-1")).unwrap(), round);
    assert_eq!(
        stack.record("S-1").await.recipe.args["subdivided"],
        json!(true)
    );
    every_tile_filled(&stack).await;
    let other = json!({ "element": "S-1", "subdivision": "D-1", "material": "earth-average" });
    let seq = stack.edit("site.subdivision", other).await.unwrap();
    assert_eq!(stack.changed(seq).await, ["D-1"]);
    let record = stack.record("D-1").await;
    assert_eq!(record.name, "Path");
    assert_eq!(
        subdivision_of(&record).unwrap().material(),
        &MaterialId::parse("earth-average").unwrap()
    );
    let taken = json!({ "element": "S-1", "subdivision": "D-1" });
    let seq = stack.edit("site.subdivision.delete", taken).await.unwrap();
    assert_eq!(stack.changed(seq).await, first_written("D-1", &round));
    assert_eq!(stored(&stack).await, original);
    assert!(!stack.exists("D-1").await);
}

/// Two sub-divisions of a site may share a side but no ground: a bed from 140 m to 180 m beside
/// the path shares its side at 140 m and is kept, in the same nine blocks, each list written again
/// with both (the listing and the site's mark as they were, so not written); one from 100 m to
/// 160 m across both is refused, naming the path, the first of the two by ID, and changes nothing.
/// The path taken away leaves the lists holding the bed, and every tile filled.
#[tokio::test]
async fn sub_divisions_share_sides_but_no_ground() {
    let stack = Stack::with_big().await;
    stack.edit("site.subdivision", path()).await.unwrap();
    let bed = json!({ "element": "S-1", "subdivision": "D-2", "name": "Bed",
        "material": "earth-average", "rings": rectangle(140_000, 60_000, 180_000, 140_000) });
    let seq = stack.edit("site.subdivision", bed).await.unwrap();
    let round = blocks(-1, 1);
    let lists: Vec<String> = round.iter().map(|b| list_id(b.i, b.j)).collect();
    let mut written = vec!["D-2".to_owned()];
    written.extend(lists.iter().cloned());
    assert_eq!(stack.changed(seq).await, written);
    let pieces = stack.rows("piece").await;
    let across = json!({ "element": "S-1", "subdivision": "D-3", "material": "earth-average",
        "rings": rectangle(100_000, 100_000, 160_000, 120_000) });
    assert_eq!(
        stack.edit("site.subdivision", across).await.unwrap_err(),
        "Site: it overlaps Path: sub-divisions of one site may share sides but no ground"
    );
    assert_eq!(stack.rows("piece").await, pieces);
    let taken = json!({ "element": "S-1", "subdivision": "D-1" });
    let seq = stack.edit("site.subdivision.delete", taken).await.unwrap();
    let mut written = vec!["D-1".to_owned()];
    written.extend(lists.iter().cloned());
    assert_eq!(stack.changed(seq).await, written);
    for b in &round {
        let list = stack.record(&list_id(b.i, b.j)).await;
        assert_eq!(
            index_of(&list, &i("S-1"), *b).unwrap(),
            BTreeSet::from([i("D-2")])
        );
    }
    every_tile_filled(&stack).await;
}

/// The site's cells made 20 m list each sub-division again in blocks of 4 by 4 of those cells
/// (80 m across): the path's sides at 60 m and 140 m pass through blocks 0 and 1 each way, so it is
/// listed in blocks -1 to 2 each way, sixteen; its own record stays as it was, the site keeps its
/// mark, and every tile is filled. A new name names the lists and the listing after it. The site
/// deleted takes every record of it away, the path's too.
#[tokio::test]
async fn a_sites_cells_and_name_changed_list_its_sub_divisions_again() {
    let stack = Stack::with_big().await;
    stack.edit("site.subdivision", path()).await.unwrap();
    let kept = stack.record("D-1").await;
    let cells = json!({ "element": "S-1", "cell": "20 m" });
    stack.edit("site.set", cells).await.unwrap();
    let reached = blocks(-1, 2);
    let mut ids: BTreeSet<String> = reached.iter().map(|b| list_id(b.i, b.j)).collect();
    ids.insert("S-1.d".to_owned());
    assert_eq!(stack.pieces("S-1.d").await, ids);
    let listing = stack.record("S-1.d").await;
    assert_eq!(listing_of(&listing, &i("S-1")).unwrap(), reached);
    assert_eq!(stack.record("D-1").await, kept);
    assert_eq!(
        stack.record("S-1").await.recipe.args["subdivided"],
        json!(true)
    );
    every_tile_filled(&stack).await;
    let named = json!({ "element": "S-1", "name": "Ground" });
    stack.edit("site.set", named).await.unwrap();
    for id in &ids {
        assert_eq!(stack.record(id).await.name, "Ground", "{id}");
    }
    stack
        .edit("site.delete", json!({ "element": "S-1" }))
        .await
        .unwrap();
    assert!(stack.pieces("S-1").await.is_empty());
    assert!(!stack.exists("D-1").await);
}

/// Every refusal of the sub-division commands, by name, each changing nothing: a missing ID, an ID
/// kept for the site's records, an ID of another kind of element or of another site's
/// sub-division, a new one with no outline or no material, a material not in the library, a ring
/// of two corners and a corner whose length does not read (construct-site's and construct-params'
/// words after the site's name), a 140 km square reaching more than 8,192 blocks of 200 m (each
/// side passes through 701 blocks, listed with those beside them, 2,109 a side less the corners
/// shared, 8,400), a sub-division sent as the site, one there already sent with nothing to change,
/// and a delete of none or of one the site does not have.
#[tokio::test]
async fn the_sub_division_commands_refuse_what_they_cannot_do_by_name() {
    let stack = Stack::with_big().await;
    stack.edit("site.subdivision", path()).await.unwrap();
    let tri = json!([pt("0", "0", "0"), pt("1 m", "0", "0"), pt("0", "1 m", "0")]);
    let made = json!({ "element": "S-3", "name": "Tri", "points": tri });
    stack.edit("site.create", made).await.unwrap();
    let small = json!({ "element": "S-3", "subdivision": "D-5", "material": "earth-average",
        "rings": rectangle(100, 100, 400, 400) });
    stack.edit("site.subdivision", small).await.unwrap();
    let pieces = stack.rows("piece").await;
    let typed = |text: &str| parse_length(text, &Units::metric()).unwrap_err();
    let new = |key: &str, value: Value| {
        let mut args = json!({ "element": "S-1", "subdivision": "D-2", "material": "earth-average",
            "rings": rectangle(150_000, 10_000, 190_000, 40_000) });
        if value.is_null() {
            args.as_object_mut().unwrap().remove(key);
        } else {
            args[key] = value;
        }
        args
    };
    let no_id = "This command needs a sub-division's ID.".to_owned();
    let unread = json!([[{ "x": "abc", "y": "0" }, corner(1000, 0), corner(0, 1000)]]);
    for (cmd, args, words) in [
        (
            "site.subdivision",
            new("subdivision", Value::Null),
            no_id.clone(),
        ),
        (
            "site.subdivision",
            new("subdivision", json!("S-1.x")),
            "S-1.x is kept for Site's own records: give the sub-division another ID.".to_owned(),
        ),
        (
            "site.subdivision",
            new("subdivision", json!("L-g")),
            "L-g is not a sub-division of Site.".to_owned(),
        ),
        (
            "site.subdivision",
            new("subdivision", json!("D-5")),
            "D-5 is not a sub-division of Site.".to_owned(),
        ),
        (
            "site.subdivision",
            new("rings", Value::Null),
            "This command needs the sub-division's outline.".to_owned(),
        ),
        (
            "site.subdivision",
            new("material", Value::Null),
            "This command needs a material.".to_owned(),
        ),
        (
            "site.subdivision",
            new("material", json!("gold")),
            "There is no material gold.".to_owned(),
        ),
        (
            "site.subdivision",
            new("rings", json!([[corner(0, 0), corner(1000, 0)]])),
            "Site: each ring of a sub-division's outline needs three corners or more, each once, \
             not all on one line"
                .to_owned(),
        ),
        (
            "site.subdivision",
            new("rings", unread),
            format!("Site: Its ring 1's corner 1's x: {}.", typed("abc")),
        ),
        (
            "site.subdivision",
            new("rings", rectangle(0, 0, 140_000_000, 140_000_000)),
            "Site: the outline reaches more than 8192 blocks of the site's cells: draw it in parts"
                .to_owned(),
        ),
        (
            "site.subdivision",
            new("element", json!("D-1")),
            "D-1 is part of the site S-1: send the site's own ID.".to_owned(),
        ),
        (
            "site.subdivision",
            json!({ "element": "S-1", "subdivision": "D-1" }),
            "This command needs an outline, a material, an elevation or a name.".to_owned(),
        ),
        (
            "site.subdivision.delete",
            json!({ "element": "S-1" }),
            no_id,
        ),
        (
            "site.subdivision.delete",
            json!({ "element": "S-1", "subdivision": "D-9" }),
            "Site has no sub-division D-9.".to_owned(),
        ),
        (
            "site.subdivision.delete",
            json!({ "element": "S-1", "subdivision": "D-5" }),
            "D-5 is not a sub-division of Site.".to_owned(),
        ),
    ] {
        assert_eq!(
            stack.edit(cmd, args.clone()).await.unwrap_err(),
            words,
            "{cmd} {args}"
        );
        assert_eq!(stack.rows("piece").await, pieces, "{cmd} {args}");
    }
}

/// The generic commands do not go behind a sub-division: `element.create` of its records' kinds,
/// or with one of their recipes, and `element.set` of a new element with one, are refused pointing
/// at `site.subdivision`; `element.set`, `element.move` and `element.delete` of its record are
/// refused pointing at the sub-division commands, and of a block's list or the listing at the
/// site's own; each changes nothing.
#[tokio::test]
async fn the_generic_commands_do_not_go_behind_a_sub_division() {
    let stack = Stack::with_big().await;
    stack.edit("site.subdivision", path()).await.unwrap();
    let pieces = stack.rows("piece").await;
    let block = json!({ "owner": "construct", "schema": 1, "op": "block", "op_version": 1,
                        "args": { "width": 900, "depth": 900, "height": 900 } });
    let made = |kind: &str, recipe: &Value| {
        json!({ "element": "S-9", "kind": kind, "level": 0,
                "placement": { "x": 0, "y": 0, "z": 0 }, "recipe": recipe })
    };
    let sub = serde_json::to_value(&stack.record("D-1").await.recipe).unwrap();
    let list = serde_json::to_value(&stack.record(&list_id(0, 0)).await.recipe).unwrap();
    let listing = serde_json::to_value(&stack.record("S-1.d").await.recipe).unwrap();
    let by_subdivision =
        "A sub-division is made with site.subdivision, which checks it against its site's others.";
    for (cmd, args) in [
        ("element.create", made("site.subdivision", &block)),
        ("element.create", made("site.subdivisions", &block)),
        ("element.create", made("site.subdivisions.listing", &block)),
        ("element.create", made("block", &sub)),
        ("element.create", made("block", &list)),
        ("element.create", made("block", &listing)),
        ("element.set", json!({ "element": "S-9", "recipe": sub })),
    ] {
        assert_eq!(
            stack.edit(cmd, args.clone()).await.unwrap_err(),
            by_subdivision,
            "{cmd} {args}"
        );
    }
    let path_words = "Path is a sub-division of a site: its outline, material and name are changed \
                      with site.subdivision, and it is deleted with site.subdivision.delete, which \
                      keep its ground in step.";
    let part_words = "Site is part of a site, changed and deleted only with the site's own \
                      commands, which keep its ground in step.";
    let moved = |id: &str| json!({ "element": id, "placement": { "x": 1000, "y": 0, "z": 0 } });
    for (cmd, args, words) in [
        (
            "element.set",
            json!({ "element": "D-1", "name": "Lawn" }),
            path_words,
        ),
        ("element.move", moved("D-1"), path_words),
        ("element.delete", json!({ "element": "D-1" }), path_words),
        (
            "element.delete",
            json!({ "element": list_id(0, 0) }),
            part_words,
        ),
        ("element.move", moved("S-1.d"), part_words),
    ] {
        assert_eq!(
            stack.edit(cmd, args.clone()).await.unwrap_err(),
            words,
            "{cmd} {args}"
        );
    }
    assert_eq!(stack.rows("piece").await, pieces);
    assert!(!stack.exists("S-9").await);
}

/// A site's import is one step: the `site.create` and the `site.points` and `site.breaklines`
/// parts of that site sent right after it are taken back by one undo and put back by one redo. An
/// entry of the same person between them ends the run: the parts after it are a step of their own.
#[tokio::test]
async fn an_import_sent_in_parts_is_undone_in_one_step() {
    let stack = Stack::new().await;
    let before = stack.rows("piece").await;
    let made = json!({ "element": "S-1", "name": "Site", "points": hill() });
    stack.edit("site.create", made.clone()).await.unwrap();
    let more = json!({ "element": "S-1", "points": [at(1000, 1000, 250), at(9000, 3000, 100)] });
    stack.edit("site.points", more.clone()).await.unwrap();
    let kerb = json!({ "element": "S-1", "lines": [[corner(6000, 0), corner(3000, 3000)]] });
    stack.edit("site.breaklines", kerb.clone()).await.unwrap();
    let after = stack.rows("piece").await;
    assert_eq!(
        stack.state("anna").await.undo.map(|step| step.cmd),
        Some("site.breaklines".to_owned())
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(
        stack.rows("piece").await,
        before,
        "one undo takes the import back"
    );
    // What is left to undo is the document's own making: its levels.
    assert_eq!(
        stack.state("anna").await.undo.map(|step| step.cmd),
        Some("level.create".to_owned())
    );
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(stack.rows("piece").await, after, "one redo puts it back");

    // Another site's parts, or another entry of the same person, end the run.
    let stack = Stack::new().await;
    stack.edit("site.create", made).await.unwrap();
    let made = stack.rows("piece").await;
    let args = json!({ "level": "L-2", "name": "Second", "elevation": "6 m" });
    stack.edit("level.create", args).await.unwrap();
    let levelled = stack.rows("piece").await;
    stack.edit("site.points", more).await.unwrap();
    stack.edit("site.breaklines", kerb).await.unwrap();
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(
        stack.rows("piece").await,
        levelled,
        "the parts after the level are one step"
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.rows("piece").await, made, "then the level");
}
