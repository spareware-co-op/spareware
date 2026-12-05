//! A site (job 14.16) as the regenerator fills it and both builders read it: each tile filled from
//! its site's record and the points of the cells round it, read from the store as it stands now
//! and as regenerated; a change to a cell's points building again only the tiles round it; a tile
//! that cannot be filled saying why, and built again once what it lacked is there; a tile built
//! once from the whole entry that changes its site, never between two of its changes; on a site
//! over a kilometre across, an edit building again only the tiles round it; the filled
//! recipe read strictly ([`SitePlan`]), every refusal with its code; and the stand-in's answer.
//! The kernel's own site is the kernel suite's (`tests/kernel_suite`), run on the server's engine.
//!
//! The records go in as they are, through a command of this file's own that only stores them: the
//! site's own commands are construct-api's. The builder is the stand-in, except that a tile is
//! built as a box round its filled ground.

#![cfg(feature = "server")]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "test code; the rules are for the crate's own code"
)]

use construct_materials::MaterialId;
use construct_model::element::Element;
use construct_model::geometry::{Bounds, Built, Edition, Geometry, GeometryError, Recipe};
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Model};
use construct_params::Length;
use construct_regen::parameters::{self, At};
use construct_regen::regenerator::Regenerator;
use construct_regen::site_plan::{OP, OP_VERSION, SitePlan, is_site};
use construct_regen::stand_in::Boxes;
use construct_regen::{joins, levels, sites};
use construct_site::{
    Cell, ContourRule, DEFAULT_CELL, Fill, Point, Points, Settings, Site, SitePoint, fill,
    filled_reads, points_record, site_record, tile_recipe, tile_record,
};
use kit_core::Id;
use kit_ops::{Change, Edit};
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Scope, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Clock, Commands, Context as Moment, Orderers, Outcome, Reply};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

const MM: i64 = 6400;
const PROJECT: &str = "p";
const DOCUMENT: &str = "doc";
const SITE: &str = "s1";

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn at(x: i64, y: i64, z: i64) -> SitePoint {
    SitePoint {
        at: Point {
            x: x * MM,
            y: y * MM,
        },
        elevation: Length::from_steps(z * MM),
    }
}

/// Cells 50 m across, 1 m thick, average earth, a contour every metre.
fn settings() -> Settings {
    Settings {
        cell: DEFAULT_CELL,
        thickness: Length::from_mm(1000),
        material: MaterialId::parse("earth-average").unwrap(),
        contours: ContourRule::DEFAULT,
    }
}

/// A 6 m square at 0 with a 3 m hill at its middle: all in one cell.
fn hill_points() -> Points {
    Points::new(vec![
        at(0, 0, 0),
        at(6000, 0, 0),
        at(6000, 6000, 0),
        at(0, 6000, 0),
        at(3000, 3000, 3000),
    ])
    .unwrap()
}

/// A site of `points` with its records: the site's, one per cell's points, one per tile.
struct Records {
    site: Site,
    record: Element,
    points: BTreeMap<Cell, Element>,
    tiles: BTreeMap<Cell, Element>,
}

fn records(points: &Points) -> Records {
    let site = Site::of_points(settings(), points).unwrap();
    let (s, d) = (i(SITE), i(DOCUMENT));
    let width = site.cell().steps();
    let mut by_cell: BTreeMap<Cell, Vec<SitePoint>> = BTreeMap::new();
    for p in points.points() {
        by_cell.entry(site.cell_of(p.at)).or_default().push(*p);
    }
    let points = by_cell
        .into_iter()
        .map(|(cell, held)| {
            let held = Points::new(held).unwrap();
            (
                cell,
                points_record(&s, &d, "Site", width, cell, &held).unwrap(),
            )
        })
        .collect();
    let tiles = site
        .tiles()
        .unwrap()
        .into_iter()
        .map(|cell| (cell, tile_record(&s, &d, "Site", cell).unwrap()))
        .collect();
    Records {
        record: site_record(&s, &d, "Site", &site).unwrap(),
        site,
        points,
        tiles,
    }
}

/// 20 by 20 points 10 m apart from 5 m, so 4 by 4 cells with points well inside each, at
/// elevations from 0 to 1 m.
fn big() -> Points {
    let mut out = Vec::new();
    for a in 0..20 {
        for b in 0..20 {
            out.push(at(
                5000 + a * 10_000,
                5000 + b * 10_000,
                (a * 7 + b * 3) % 11 * 100,
            ));
        }
    }
    Points::new(out).unwrap()
}

/// The hill's one tile, filled with its one cell's points.
fn filled() -> Recipe {
    let records = records(&hill_points());
    let cell = Cell { i: 0, j: 0 };
    let mut loaded = BTreeMap::new();
    loaded.insert(cell, hill_points());
    for di in -1..=0 {
        for dj in -1..=0 {
            loaded
                .entry(Cell { i: di, j: dj })
                .or_insert_with(Points::default);
        }
    }
    let Fill::Built(full) = fill(
        &tile_recipe(&i(SITE), cell),
        &i(SITE),
        &records.site,
        &loaded,
    )
    .unwrap() else {
        panic!("the hill's cells are all loaded");
    };
    full
}

/// A recipe's code and words when it is refused.
fn refused(recipe: &Recipe) -> (String, String) {
    let e = SitePlan::of(recipe).unwrap_err();
    (e.code, e.message)
}

/// The stand-in, except that a tile is built as a box round its filled ground, its body the
/// filled recipe's arguments, counting the tiles it builds.
struct Ground {
    tiles: Arc<AtomicUsize>,
}

impl Geometry for Ground {
    fn edition(&self) -> Edition {
        Boxes.edition()
    }

    fn build(&self, recipe: &Recipe) -> Result<Built, GeometryError> {
        if !is_site(recipe) {
            return Boxes.build(recipe);
        }
        self.tiles.fetch_add(1, Ordering::SeqCst);
        let plan = SitePlan::of(recipe)?;
        let corners: Vec<[i64; 3]> = plan.faces.iter().flatten().copied().collect();
        let low = |k: usize| corners.iter().map(|c| c[k]).min().unwrap();
        let high = |k: usize| corners.iter().map(|c| c[k]).max().unwrap();
        Ok(Built {
            body: serde_json::to_vec(&recipe.args).unwrap(),
            bounds: Bounds {
                min: [low(0) / MM, low(1) / MM, plan.bottom / MM],
                max: [high(0) / MM, high(1) / MM, high(2) / MM],
            },
            names: Vec::new(),
            displays: Vec::new(),
        })
    }
}

/// The only commands here: `put` stores a record as it is (`{"record": ...}`), `puts` several in
/// one entry in the order sent (`{"records": [...]}`), and `model` makes the document on the
/// stand-in's edition.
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
        let sent = if edit.cmd == "puts" {
            edit.args["records"].as_array().unwrap().clone()
        } else {
            vec![edit.args["record"].clone()]
        };
        let mut changes = Vec::new();
        for record in sent {
            let record: Element = serde_json::from_value(record).unwrap();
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
            changes.push(Change {
                piece: record.id,
                before: before.map(|h| i(&h)),
                after: Some(hash),
            });
        }
        Ok(Ok(Applied {
            changes,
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
    /// How many tiles the builder has built.
    tiles: Arc<AtomicUsize>,
}

impl Stack {
    async fn new() -> Self {
        let store = Memory::new();
        let orderers = Orderers::new(store.clone(), Arc::new(Puts), Arc::new(Fixed), 50);
        let tiles = Arc::new(AtomicUsize::new(0));
        let ground = Ground {
            tiles: tiles.clone(),
        };
        let regen = Regenerator::new(store.clone(), MemoryFiles::default(), Arc::new(ground));
        let stack = Self {
            store,
            orderers,
            regen,
            next: AtomicU64::new(0),
            tiles,
        };
        stack.run("model", json!({})).await;
        stack
    }

    async fn run(&self, cmd: &str, args: Value) {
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

    /// Stores `record` and brings the shapes up to date: the elements that one pass built.
    async fn put(&self, record: &Element) -> BTreeSet<String> {
        self.run("put", json!({ "record": record })).await;
        let pass = self.regen.catch_up(&i(PROJECT)).await.unwrap();
        pass.bodies
            .get(&i(DOCUMENT))
            .map(|built| built.keys().map(ToString::to_string).collect())
            .unwrap_or_default()
    }

    /// Stores `records` in one entry, in that order, and brings the shapes up to date: the
    /// elements that one pass built, and how many tiles the builder built.
    async fn puts(&self, records: &[&Element]) -> (BTreeSet<String>, usize) {
        let before = self.tiles.load(Ordering::SeqCst);
        self.run("puts", json!({ "records": records })).await;
        let pass = self.regen.catch_up(&i(PROJECT)).await.unwrap();
        let built = pass
            .bodies
            .get(&i(DOCUMENT))
            .map(|built| built.keys().map(ToString::to_string).collect())
            .unwrap_or_default();
        (built, self.tiles.load(Ordering::SeqCst) - before)
    }

    async fn built(&self, id: &Id) -> BuiltElement {
        self.regen.catch_up(&i(PROJECT)).await.unwrap();
        let place = Place::Built {
            project: i(PROJECT),
            document: i(DOCUMENT),
            element: id.clone(),
        };
        let mut snapshot = self.store.snapshot().await.unwrap();
        read_row(&mut snapshot, &place.key())
            .await
            .unwrap()
            .unwrap()
    }

    /// An element's built bounds, or its failure's code and words.
    async fn bounds(&self, id: &Id) -> Result<([i64; 3], [i64; 3]), String> {
        match self.built(id).await.result {
            BuiltResult::Shape { bounds, .. } => Ok((bounds.min, bounds.max)),
            BuiltResult::Failed { code, message } => Err(format!("{code}: {message}")),
        }
    }

    /// The tile `record`'s recipe filled from the store as it stands `at` that state.
    async fn filled(&self, record: &Element, at: At) -> Result<Recipe, GeometryError> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        parameters::recipe_at(&mut snapshot, &i(PROJECT), &i(DOCUMENT), record, at)
            .await
            .unwrap()
    }
}

/// The IDs of these tiles.
fn ids(records: &Records, cells: &[(i64, i64)]) -> BTreeSet<String> {
    cells
        .iter()
        .map(|(a, b)| records.tiles[&Cell { i: *a, j: *b }].id.to_string())
        .collect()
}

/// A recipe's arguments but what it was worked from.
fn ground_of(recipe: &Recipe) -> BTreeMap<String, Value> {
    let mut args = recipe.args.clone();
    args.remove("reads");
    args
}

/// Only the tiles have a shape: the site's own record and its cells' points are read, not built.
#[test]
fn only_a_sites_tiles_have_a_shape() {
    let records = records(&hill_points());
    assert!(!parameters::has_shape(&records.record));
    assert!(!parameters::has_shape(
        &records.points[&Cell { i: 0, j: 0 }]
    ));
    assert!(parameters::has_shape(&records.tiles[&Cell { i: 0, j: 0 }]));
}

/// A tile is filled from its site's record and the points of the cells round it, read from the
/// store, now and as regenerated alike, through the parameters, the levels and the joins: the
/// same ground as with every cell's points loaded, having read only the cells it needed (a
/// corner's four, a middle tile's nine), and listing them with its site in what it reads.
#[tokio::test]
async fn a_tile_is_filled_from_its_site_and_the_cells_round_it() {
    let records = records(&big());
    assert_eq!(records.tiles.len(), 16);
    let stack = Stack::new().await;
    stack.put(&records.record).await;
    for record in records.points.values() {
        stack.put(record).await;
    }
    let all: BTreeMap<Cell, Points> = records
        .points
        .iter()
        .map(|(cell, record)| {
            let width = records.site.cell().steps();
            let held = construct_site::points_of(record, &i(SITE), width, *cell).unwrap();
            (*cell, held)
        })
        .collect();
    let (p, d) = (i(PROJECT), i(DOCUMENT));
    for (cell, wanted) in [
        (
            Cell { i: 0, j: 0 },
            vec!["s1", "s1.p.0_0", "s1.p.0_1", "s1.p.1_0", "s1.p.1_1"],
        ),
        (
            Cell { i: 1, j: 2 },
            vec![
                "s1", "s1.p.0_1", "s1.p.0_2", "s1.p.0_3", "s1.p.1_1", "s1.p.1_2", "s1.p.1_3",
                "s1.p.2_1", "s1.p.2_2", "s1.p.2_3",
            ],
        ),
    ] {
        let tile = &records.tiles[&cell];
        let Fill::Built(expected) = fill(&tile.recipe, &i(SITE), &records.site, &all).unwrap()
        else {
            panic!("every cell is loaded");
        };
        for when in [At::Now, At::Regenerated] {
            let full = stack.filled(tile, when).await.unwrap();
            assert_eq!(ground_of(&full), ground_of(&expected), "{cell:?}");
            assert_eq!(filled_reads(&full), wanted, "{cell:?}");
            assert_eq!(
                sites::read(&tile.recipe, Some(&full)),
                [
                    construct_site::tile_reads(&tile.recipe),
                    filled_reads(&full)
                ]
                .concat()
            );
        }
        let mut snapshot = stack.store.snapshot().await.unwrap();
        let by_levels = levels::recipe_at(&mut snapshot, &p, &d, tile, At::Now)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(ground_of(&by_levels), ground_of(&expected));
        let by_joins = joins::recipe_at(&mut snapshot, &p, &d, tile, At::Now)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(ground_of(&by_joins), ground_of(&expected));
    }
    assert!(sites::is_tile(&records.tiles[&Cell { i: 0, j: 0 }].recipe));
    assert!(!sites::is_tile(&records.record.recipe));
    assert_eq!(
        sites::read(&records.record.recipe, None),
        Vec::<String>::new()
    );
}

/// The regenerator builds every tile; a change to one cell's points builds again only the tiles
/// round it, and a change to the site's record every tile.
#[tokio::test]
async fn a_change_builds_again_only_the_tiles_it_reaches() {
    let records = records(&big());
    let stack = Stack::new().await;
    stack.put(&records.record).await;
    for record in records.points.values() {
        stack.put(record).await;
    }
    for record in records.tiles.values() {
        stack.put(record).await;
    }
    let corner = &records.tiles[&Cell { i: 0, j: 0 }];
    assert_eq!(
        stack.bounds(&corner.id).await,
        Ok(([5000, 5000, -1000], [50_000, 50_000, 1000]))
    );
    for record in records.tiles.values() {
        assert!(stack.bounds(&record.id).await.is_ok(), "{}", record.id);
    }
    // The point at 25 m, 25 m, inside the cell at the origin and not on the outline, from 900 mm
    // to 500 mm: neither the lowest nor the highest, so the site's record is as it was.
    let cell = Cell { i: 0, j: 0 };
    let width = records.site.cell().steps();
    let mut held: Vec<SitePoint> =
        construct_site::points_of(&records.points[&cell], &i(SITE), width, cell)
            .unwrap()
            .points()
            .to_vec();
    let moved = held
        .iter_mut()
        .find(|p| {
            p.at == Point {
                x: 25_000 * MM,
                y: 25_000 * MM,
            }
        })
        .unwrap();
    assert_eq!(moved.elevation, Length::from_mm(900));
    moved.elevation = Length::from_mm(500);
    let changed = points_record(
        &i(SITE),
        &i(DOCUMENT),
        "Site",
        width,
        cell,
        &Points::new(held).unwrap(),
    )
    .unwrap();
    assert_eq!(
        stack.put(&changed).await,
        ids(&records, &[(0, 0), (0, 1), (1, 0), (1, 1)])
    );
    // A thicker site: every tile.
    let thicker = records
        .site
        .with_settings(Settings {
            thickness: Length::from_mm(2000),
            ..settings()
        })
        .unwrap();
    let record = construct_site::with_site(records.record.clone(), &thicker).unwrap();
    let every: BTreeSet<String> = records.tiles.values().map(|t| t.id.to_string()).collect();
    assert_eq!(stack.put(&record).await, every);
    assert_eq!(
        stack.bounds(&corner.id).await,
        Ok(([5000, 5000, -2000], [50_000, 50_000, 1000]))
    );
}

/// A tile is built from the whole entry that changes its site, never between two of its changes,
/// and once. The big grid made in one entry (its record, its cells' points, its tiles): each tile
/// built once. Then a point added at 250 m, 100 m, in one entry that writes the site's record
/// first (its outline now reaching the column of cells from 200 m), then the new cell's points,
/// then that column's four tiles: the 16 tiles there were built again and the 4 new ones built,
/// once each, every one standing. Built between the two changes, the tile from 150 m, 0 would read
/// the new outline without the new point, and fail.
#[tokio::test]
async fn a_tile_is_built_once_from_the_whole_entry() {
    let before = records(&big());
    let mut points = big().points().to_vec();
    points.push(at(250_000, 100_000, 300));
    let after = records(&Points::new(points).unwrap());
    assert_eq!(after.tiles.len(), 20);
    let stack = Stack::new().await;
    let mut made = vec![&before.record];
    made.extend(before.points.values());
    made.extend(before.tiles.values());
    let every: BTreeSet<String> = before.tiles.values().map(|t| t.id.to_string()).collect();
    assert_eq!(stack.puts(&made).await, (every, 16));
    let mut added = vec![&after.record, &after.points[&Cell { i: 5, j: 2 }]];
    added.extend((0..4).map(|j| &after.tiles[&Cell { i: 4, j }]));
    let every: BTreeSet<String> = after.tiles.values().map(|t| t.id.to_string()).collect();
    assert_eq!(stack.puts(&added).await, (every, 20));
    for tile in after.tiles.values() {
        assert!(stack.bounds(&tile.id).await.is_ok(), "{}", tile.id);
    }
}

/// A site 1.2 km square in cells 50 m across: a point every 25 m, each a little off its grid
/// place, and along its bottom a long gentle curve with a point a millimetre inside each pair of
/// its corners, as a survey along a fence has them (each makes a triangle a millimetre high whose
/// circle is kilometres across).
fn wide() -> Points {
    let mut out = Vec::new();
    for k in 0..=48_i64 {
        let y = if k % 2 == 0 {
            2 * (k - 24).pow(2)
        } else {
            2 * ((k - 24).pow(2) + 1) + 1
        };
        out.push(at(k * 25_000, y, (k * 37) % 7 * 100));
    }
    for a in 0..48 {
        for b in 0..48 {
            out.push(at(
                12_500 + a * 25_000 + (a * 7 + b * 3) % 5 * 100,
                12_500 + b * 25_000 + (a * 3 + b * 7) % 5 * 100,
                (a * 7 + b * 3) % 11 * 100,
            ));
        }
    }
    Points::new(out).unwrap()
}

/// The tiles of the cells `i0..=i1` by `j0..=j1`.
fn block(records: &Records, i0: i64, i1: i64, j0: i64, j1: i64) -> BTreeSet<String> {
    let mut cells = Vec::new();
    for a in i0..=i1 {
        for b in j0..=j1 {
            cells.push((a, b));
        }
    }
    ids(records, &cells)
}

/// `records`' cell `cell` with the point at `x`, `y` millimetres given `z` millimetres.
fn changed_point(records: &Records, cell: Cell, x: i64, y: i64, z: i32) -> Element {
    let width = records.site.cell().steps();
    let mut held: Vec<SitePoint> =
        construct_site::points_of(&records.points[&cell], &i(SITE), width, cell)
            .unwrap()
            .points()
            .to_vec();
    let point = held
        .iter_mut()
        .find(|p| {
            p.at == Point {
                x: x * MM,
                y: y * MM,
            }
        })
        .unwrap();
    assert_ne!(point.elevation, Length::from_mm(z));
    point.elevation = Length::from_mm(z);
    points_record(
        &i(SITE),
        &i(DOCUMENT),
        "Site",
        width,
        cell,
        &Points::new(held).unwrap(),
    )
    .unwrap()
}

/// On a site over a kilometre across, made in one entry with every tile built once, a change
/// builds again only the tiles round it, never the whole site: a point moved in the middle, the
/// nine tiles round its cell; a point changed on the long curved edge, inside its pair of corners,
/// its triangle's circle reaching right over the site, the eight tiles within two cells of it along
/// the edge and one row in.
#[tokio::test]
async fn an_edit_on_a_wide_site_builds_again_only_the_tiles_round_it() {
    let records = records(&wide());
    assert!(records.tiles.len() >= 576, "{}", records.tiles.len());
    let stack = Stack::new().await;
    let mut made = vec![&records.record];
    made.extend(records.points.values());
    made.extend(records.tiles.values());
    let every: BTreeSet<String> = records.tiles.values().map(|t| t.id.to_string()).collect();
    assert_eq!(stack.puts(&made).await, (every, records.tiles.len()));
    // The point at 612.5 m, 612.5 m, in the cell from 600 m, 600 m: 900 mm to 450 mm, neither
    // the lowest nor the highest, so the site's record is as it was.
    let middle = changed_point(&records, Cell { i: 12, j: 12 }, 612_500, 612_500, 450);
    assert_eq!(stack.put(&middle).await, block(&records, 11, 13, 11, 13));
    // The point 1 mm inside the corners at 600 m and 650 m on the bottom edge: 100 mm to 450 mm.
    let edge = changed_point(&records, Cell { i: 12, j: 0 }, 625_000, 5, 450);
    let mut along = block(&records, 10, 14, 0, 0);
    along.extend(block(&records, 11, 13, 1, 1));
    assert_eq!(stack.put(&edge).await, along);
}

/// A tile that cannot be filled says why under `BadSite`, in construct-site's words: its site not
/// in the document, a site record not in its one spelling, a cell's record holding another cell's
/// points. It is built again once what it lacked is stored, missing records being among what it
/// reads.
#[tokio::test]
async fn a_tile_that_cannot_be_filled_says_why_and_builds_once_it_can() {
    let records = records(&hill_points());
    let tile = &records.tiles[&Cell { i: 0, j: 0 }];
    let stack = Stack::new().await;
    stack.put(tile).await;
    assert_eq!(
        stack.bounds(&tile.id).await,
        Err("BadSite: site s1 is not in this document".to_owned())
    );
    // Built again, still failing, now for want of points (records out of step, as only a test
    // stores them): a failure has no body to list.
    assert_eq!(stack.put(&records.record).await, BTreeSet::new());
    assert_eq!(
        stack.bounds(&tile.id).await,
        Err(
            "BadSite: the points could not be joined up: every cell is loaded and the ground \
             still does not reach the cell"
                .to_owned()
        )
    );
    let held = &records.points[&Cell { i: 0, j: 0 }];
    assert_eq!(stack.put(held).await, BTreeSet::from([tile.id.to_string()]));
    assert_eq!(
        stack.bounds(&tile.id).await,
        Ok(([0, 0, -1000], [6000, 6000, 3000]))
    );
    // A site record not in its one spelling.
    let mut odd = records.record.clone();
    odd.recipe.args.insert("note".to_owned(), json!("x"));
    let words = construct_site::site_of_record(&odd)
        .unwrap_err()
        .to_string();
    stack.put(&odd).await;
    let failed = stack.filled(tile, At::Now).await.unwrap_err();
    assert_eq!((failed.code.as_str(), failed.message), ("BadSite", words));
    stack.put(&records.record).await;
    // A cell's record holding another site's points.
    let width = records.site.cell().steps();
    let mut other = points_record(
        &i("s2"),
        &i(DOCUMENT),
        "Site",
        width,
        Cell { i: 0, j: 0 },
        &hill_points(),
    )
    .unwrap();
    other.id = held.id.clone();
    stack.put(&other).await;
    let failed = stack.filled(tile, At::Regenerated).await.unwrap_err();
    assert_eq!(failed.code, "BadSite");
    assert_eq!(
        failed.message,
        "the site's stored form does not read: s1.p.0_0 holds another site's or cell's points"
    );
    // A tile of no cell's spelling.
    let mut broken = tile.clone();
    broken.recipe.args.insert("note".to_owned(), json!("x"));
    assert_eq!(
        stack.filled(&broken, At::Now).await.unwrap_err().code,
        "BadSite"
    );
}

/// The filled recipe read: its faces, outline, bottom and material as construct-site worked them
/// out, and its face names' roles.
#[test]
fn the_filled_tile_reads_as_its_plan() {
    let full = filled();
    assert!(is_site(&full));
    assert_eq!((OP, OP_VERSION), ("site.tile", 1));
    let plan = SitePlan::of(&full).unwrap();
    let site = records(&hill_points()).site;
    assert_eq!(plan.faces.len(), 4);
    assert_eq!(plan.outline, site.outline());
    assert_eq!(plan.bottom, -1000 * MM);
    assert_eq!(plan.material, "earth-average");
    assert_eq!(
        plan.roles(),
        ["bottom", "top", "side.0", "side.1", "side.2", "side.3"]
    );
}

/// What the builders refuse, each with its code: another operation or version, a tile not filled
/// yet, and each argument not as it is written.
#[test]
fn a_filled_tile_not_as_written_is_refused_with_its_code() {
    let with = |key: &str, value: Value| {
        let mut recipe = filled();
        recipe.args.insert(key.to_owned(), value);
        recipe
    };
    let mut other = filled();
    other.op = "room".to_owned();
    assert_eq!(
        refused(&other),
        (
            "NotASite".to_owned(),
            "a recipe of construct/room version 1 is not a site's".to_owned()
        )
    );
    let mut later = filled();
    later.op_version = 2;
    assert_eq!(refused(&later).0, "NotASite");
    assert_eq!(
        refused(&tile_recipe(&i(SITE), Cell { i: 0, j: 0 })),
        (
            "Unfilled".to_owned(),
            "its ground is worked out from its points, and was not before building".to_owned()
        )
    );
    let far = 1_099_511_627_776_i64;
    for (recipe, code, words) in [
        (
            with("faces", json!({})),
            "MissingArgument",
            "faces must be triangles of three grid points [x,y,z]",
        ),
        (
            with("faces", json!([[[0, 0, 0], [1, 0, 0]]])),
            "MissingArgument",
            "faces must be triangles of three grid points [x,y,z]",
        ),
        (
            with("faces", json!([[[0, 0, 0], [1, 0, 0], [0, 1]]])),
            "MissingArgument",
            "faces must be triangles of three grid points [x,y,z]",
        ),
        (
            with("faces", json!([[[0, 0, 0], [far, 0, 0], [0, 1, 0]]])),
            "MissingArgument",
            "faces must be triangles of three grid points [x,y,z]",
        ),
        (
            with("faces", json!([[[0, 0, 0], [1, 0, 0.5], [0, 1, 0]]])),
            "MissingArgument",
            "faces must be triangles of three grid points [x,y,z]",
        ),
        (
            with("outline", json!([[0, 0]])),
            "MissingArgument",
            "outline must be grid points [x,y,z]",
        ),
        (
            with("outline", json!("x")),
            "MissingArgument",
            "outline must be grid points [x,y,z]",
        ),
        (
            with("bottom", json!("-1")),
            "MissingArgument",
            "bottom must be a height in grid steps",
        ),
        (
            with("bottom", json!(-far)),
            "MissingArgument",
            "bottom must be a height in grid steps",
        ),
        (
            with("material", json!("")),
            "MissingArgument",
            "material must be a material's ID",
        ),
        (
            with("material", json!(5)),
            "MissingArgument",
            "material must be a material's ID",
        ),
    ] {
        assert_eq!(
            refused(&recipe),
            (code.to_owned(), words.to_owned()),
            "{:?}",
            recipe.args
        );
    }
}

/// A filled tile whose ground could not stand is refused with its code: no face, too short an
/// outline, a face clockwise or flat, and a bottom not below every corner, the outline's too.
#[test]
fn a_filled_tile_that_cannot_stand_is_refused_with_its_code() {
    let with = |key: &str, value: Value| {
        let mut recipe = filled();
        recipe.args.insert(key.to_owned(), value);
        recipe
    };
    for (recipe, code, words) in [
        (
            with("faces", json!([])),
            "EmptyShape",
            "a site has at least one face",
        ),
        (
            with("outline", json!([[0, 0, 0], [1, 0, 0]])),
            "EmptyShape",
            "a site's outline has at least three corners",
        ),
        (
            with("faces", json!([[[0, 0, 0], [0, 1, 0], [1, 0, 0]]])),
            "NotAnticlockwise",
            "each face of a site runs anticlockwise seen from above",
        ),
        (
            with("faces", json!([[[0, 0, 0], [1, 0, 0], [2, 0, 0]]])),
            "NotAnticlockwise",
            "each face of a site runs anticlockwise seen from above",
        ),
        (
            with("bottom", json!(0)),
            "NoDepth",
            "a site's bottom is below every point of its ground",
        ),
        (
            with("bottom", json!(1)),
            "NoDepth",
            "a site's bottom is below every point of its ground",
        ),
    ] {
        assert_eq!(
            refused(&recipe),
            (code.to_owned(), words.to_owned()),
            "{:?}",
            recipe.args
        );
    }
    // The bottom is checked against the outline's corners as well as the faces'.
    let mut low_rim = filled();
    low_rim.args.insert("bottom".to_owned(), json!(-10));
    low_rim.args.insert(
        "outline".to_owned(),
        json!([[0, 0, -10], [1, 0, 0], [0, 1, 0]]),
    );
    assert_eq!(refused(&low_rim).0, "NoDepth");
    low_rim.args.insert("bottom".to_owned(), json!(-11));
    assert!(SitePlan::of(&low_rim).is_ok());
}

/// The stand-in builds no site: it answers as it does for any operation it does not know, as the
/// browser's stand-in does, so the two never differ; the kernel builds it.
#[test]
fn the_stand_in_does_not_build_a_site() {
    let failed = construct_regen::geometry().build(&filled()).unwrap_err();
    assert_eq!(failed.code, "UnknownOperation");
}
