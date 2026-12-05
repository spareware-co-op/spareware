//! A beam through the log and the regenerator, on the test store (job 18.1): built from its type's
//! section and its levels between two points or grid crossings, its ends cut back where they meet
//! a column or frame into another beam, and built again when what it meets is placed, moved,
//! changed or deleted, its record never written; kept and reported when it cannot be built (no
//! beam type, a grid that is gone, cut back to nothing) and built again when that is put right.
//! The records go in as they are, through commands of this file's own that only store or delete
//! them: the commands that place beams are construct-api's.
//!
//! The builder is the stand-in, which draws a beam as its section swept along its line; the
//! kernel's own beam is the kernel suite's (`tests/kernel_suite`).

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

use construct_beams::{Beam, BeamSection, BeamSpec, End, beam_record, new_beam_type, with_beam};
use construct_categories::CategoryTable;
use construct_columns::{
    Column, ColumnSpec, Position, Section, Top, column_record, new_column_type,
};
use construct_grids::{Grid, Point, Shape};
use construct_levels::{Level, Tie};
use construct_materials::MaterialId;
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Model, Reads};
use construct_params::{Angle, Length, Units, Value};
use construct_regen::beams;
use construct_regen::parameters::{At, ParameterView};
use construct_regen::regenerator::Regenerator;
use construct_regen::stand_in::Boxes;
use kit_core::Id;
use kit_ops::{Change, Edit};
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Scope, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Clock, Commands, Context as Moment, Orderers, Outcome, Reply};
use serde_json::{Value as Json, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const PROJECT: &str = "p";
const DOCUMENT: &str = "doc";

fn i(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn mm(v: i64) -> Length {
    Length::checked_from_mm(v).unwrap()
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
    /// A document with levels L-0 at 0 and L-1 at 3000 mm, the grid lines g1, g2 (vertical, at
    /// x = 0 and 6000 mm) and ga, gb (horizontal, at y = 0 and 5000 mm), the column type `t400`,
    /// 400 by 400 mm, and the beam type `b300`, 300 by 600 mm, both of concrete.
    async fn new() -> Self {
        let store = Memory::new();
        let orderers = Orderers::new(store.clone(), Arc::new(Puts), Arc::new(Fixed), 50);
        let regen = Regenerator::new(store.clone(), MemoryFiles::default(), Arc::new(Boxes));
        let stack = Self {
            store,
            orderers,
            regen,
            next: AtomicU64::new(0),
        };
        stack.run("model", json!({})).await;
        for (id, elevation) in [("L-0", 0), ("L-1", 3000)] {
            stack
                .put(&level(id, elevation).to_record(&i(DOCUMENT)))
                .await;
        }
        for (id, x) in [("g1", 0), ("g2", 6000)] {
            stack.put(&grid(id, line(x, -1000, x, 6000))).await;
        }
        for (id, y) in [("ga", 0), ("gb", 5000)] {
            stack.put(&grid(id, line(-1000, y, 8000, y))).await;
        }
        stack.put(&column_type("t400")).await;
        stack
            .put(&beam_type(
                "b300",
                BeamSection::rectangle(mm(300), mm(600)).unwrap(),
            ))
            .await;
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

    /// Where a beam's built shape runs along x, from its least to its greatest.
    async fn run_x(&self, id: &str) -> [i64; 2] {
        let (lo, hi) = self.bounds(id).await.unwrap();
        [lo[0], hi[0]]
    }

    /// What an element's `reads` row lists.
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

    /// The read-only parameters a page shows of an element, as the document stands now.
    async fn rows(&self, record: &Element) -> Vec<ParameterView> {
        self.regen.catch_up(&i(PROJECT)).await.unwrap();
        let mut snapshot = self.store.snapshot().await.unwrap();
        beams::view_rows_at(
            &mut snapshot,
            &i(PROJECT),
            &i(DOCUMENT),
            record,
            &Units::default(),
            At::Now,
        )
        .await
        .unwrap()
    }
}

fn level(id: &str, elevation_mm: i64) -> Level {
    Level::new(i(id), id, mm(elevation_mm), true).unwrap()
}

fn line(x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape::line(Point::new(mm(x0), mm(y0)), Point::new(mm(x1), mm(y1))).unwrap()
}

fn grid(id: &str, shape: Shape) -> Element {
    Grid::new(i(id), id, shape).unwrap().to_record(&i(DOCUMENT))
}

fn concrete() -> MaterialId {
    MaterialId::parse("concrete-regular").unwrap()
}

fn column_type(id: &str) -> Element {
    let spec = ColumnSpec {
        section: Section::rectangular(mm(400), mm(400)).unwrap(),
        material: concrete(),
    };
    new_column_type(i(id), "Concrete 400 x 400", &spec, &CategoryTable::new())
        .unwrap()
        .to_record(&i(DOCUMENT))
}

fn beam_type(id: &str, section: BeamSection) -> Element {
    let spec = BeamSpec {
        section,
        material: concrete(),
    };
    new_beam_type(i(id), id, &spec, &CategoryTable::new())
        .unwrap()
        .to_record(&i(DOCUMENT))
}

fn tie(level: &str, offset_mm: i64) -> Tie {
    Tie {
        level: i(level),
        offset: mm(offset_mm),
    }
}

fn at(x: i64, y: i64) -> End {
    End::Point { x: mm(x), y: mm(y) }
}

fn on(first: &str, second: &str) -> End {
    End::Grids {
        first: i(first),
        second: i(second),
        cross: 0,
    }
}

/// A column of type `t400` from L-0 to L-1 at `position`.
fn column(id: &str, position: Position) -> Element {
    column_record(
        &i(id),
        &i(DOCUMENT),
        id,
        &i("t400"),
        &tie("L-0", 0),
        &Column {
            position,
            turn: Angle::from_units(0),
            top: Top::Level(tie("L-1", 0)),
        },
    )
}

fn column_at(id: &str, x: i64, y: i64) -> Element {
    column(id, Position::Point { x: mm(x), y: mm(y) })
}

/// A level beam of type `b300` from `start` to `end`, its top at L-1 and `offset_mm` above it.
fn beam(id: &str, start: End, end: End, offset_mm: i64) -> Element {
    beam_record(
        &i(id),
        &i(DOCUMENT),
        id,
        &i("b300"),
        &tie("L-1", offset_mm),
        &Beam {
            start,
            end,
            rise: mm(0),
        },
    )
}

/// A beam between the crossings of g1 and g2 with ga, with a column on each, runs from face to
/// face: 200 to 5800 mm along x, 300 mm wide about the grid, its top on L-1 (its built row's
/// elevation, 3000 mm) and its section 600 mm below. Its `reads` row names its type, its level and
/// the three grid lines. With no columns a beam between the crossings with gb runs from grid to
/// grid.
#[tokio::test]
async fn a_beam_between_grid_crossings_is_cut_back_at_the_columns_there() {
    let stack = Stack::new().await;
    stack.put(&column("c-1a", grid_position("g1", "ga"))).await;
    stack.put(&column("c-2a", grid_position("g2", "ga"))).await;
    stack
        .put(&beam("B-a", on("g1", "ga"), on("g2", "ga"), 0))
        .await;
    assert_eq!(
        stack.bounds("B-a").await.unwrap(),
        ([200, -150, -600], [5800, 150, 0])
    );
    let built = stack.built("B-a").await;
    assert_eq!(built.level, Some(i("L-1")));
    assert_eq!(built.elevation, Some(Value::Length(mm(3000)).stored()));
    let reads = stack.reads("B-a").await;
    for read in ["b300", "L-1", "g1", "g2", "ga"] {
        assert!(reads.contains(&read.to_owned()), "{read} in {reads:?}");
    }
    stack
        .put(&beam("B-b", on("g1", "gb"), on("g2", "gb"), 0))
        .await;
    assert_eq!(
        stack.bounds("B-b").await.unwrap(),
        ([0, 4850, -600], [6000, 5150, 0])
    );
}

fn grid_position(first: &str, second: &str) -> Position {
    Position::Grids {
        first: i(first),
        second: i(second),
        cross: 0,
    }
}

/// A column placed at a beam's end cuts it back to its face, moved 100 mm on moves the cut with
/// it, moved 14 m away (beyond where it could reach the beam from) lets the beam run to its end,
/// and placed back and deleted does the same: the beam's own record never changes.
#[tokio::test]
async fn a_column_placed_moved_or_deleted_at_a_beams_end_moves_its_cut() {
    let stack = Stack::new().await;
    stack.put(&beam("B", at(0, 0), at(6000, 0), 0)).await;
    assert_eq!(stack.run_x("B").await, [0, 6000]);
    stack.put(&column_at("c2", 6000, 0)).await;
    assert_eq!(stack.run_x("B").await, [0, 5800]);
    stack.put(&column_at("c2", 6100, 0)).await;
    assert_eq!(stack.run_x("B").await, [0, 5900]);
    stack.put(&column_at("c2", 20_000, 0)).await;
    assert_eq!(stack.run_x("B").await, [0, 6000]);
    stack.put(&column_at("c2", 6000, 0)).await;
    assert_eq!(stack.run_x("B").await, [0, 5800]);
    stack.delete("c2").await;
    assert_eq!(stack.run_x("B").await, [0, 6000]);
}

/// A column a grid line moves to a beam's end cuts the beam back, though the beam met nothing
/// before and reads no grid: the column on the crossing of g2 and ga, moved with g2 to 6500 mm,
/// stands at the end of a beam running from the origin to 6500 mm.
#[tokio::test]
async fn a_column_moved_by_its_grid_to_a_beams_end_cuts_it() {
    let stack = Stack::new().await;
    stack.put(&column("c", grid_position("g2", "ga"))).await;
    stack.put(&beam("B", at(0, 0), at(6500, 0), 0)).await;
    assert_eq!(stack.run_x("B").await, [0, 6500]);
    stack.put(&grid("g2", line(6500, -1000, 6500, 6000))).await;
    assert_eq!(stack.run_x("B").await, [0, 6300]);
}

/// The beams a column or a beam can meet, as the plan holds them: a column reaches a beam's end
/// within 5 m of its centre each way, its edge included; a beam reaches one within 1 m of the box
/// of its line's ends; neither reaches itself; a record of another kind, or one standing on a grid
/// the plan lacks, reaches none.
#[test]
fn meeting_finds_the_beams_with_an_end_within_reach() {
    let mut plan = construct_regen::pass_plan::Plan::new(construct_rooms::Bounds::NONE);
    let post = column_at("c", 6000, 0);
    let girder = beam("girder", at(0, 0), at(6000, 0), 0);
    let mut records = vec![post.clone(), girder.clone()];
    for (id, x, y) in [
        ("in-right", 11_000, 0),
        ("out-right", 11_001, 0),
        ("in-left", 1000, 0),
        ("out-left", 999, 0),
        ("in-top", 6000, 5000),
        ("out-top", 6000, 5001),
        ("in-bottom", 6000, -5000),
        ("out-bottom", 6000, -5001),
    ] {
        records.push(beam(id, at(x, y), at(x, y + 20_000), 0));
    }
    for (id, x, y) in [("near", 7000, 1000), ("far", 7001, 0), ("below", 0, -1001)] {
        records.push(beam(id, at(x - 30_000, y), at(x, y), 0));
    }
    for record in &records {
        plan.listed(record, None);
    }
    let ids = |found: Vec<Id>| -> Vec<String> { found.iter().map(ToString::to_string).collect() };
    assert_eq!(
        ids(beams::meeting(&plan, &post)),
        [
            "far",
            "girder",
            "in-bottom",
            "in-left",
            "in-right",
            "in-top",
            "near"
        ]
    );
    assert_eq!(
        ids(beams::meeting(&plan, &girder)),
        ["in-left", "near", "out-left"]
    );
    let other = level("L-0", 0).to_record(&i(DOCUMENT));
    assert_eq!(beams::meeting(&plan, &other), Vec::<Id>::new());
    let lost = column("lost", grid_position("g1", "ga"));
    assert_eq!(beams::meeting(&plan, &lost), Vec::<Id>::new());
}

/// A joist whose start stands in a girder frames into it: cut back to the girder's side, 150 mm
/// from the girder's line on g1, the girder itself not cut. With g1 moved 500 mm away the girder
/// moves with it and the joist runs from its start again.
#[tokio::test]
async fn a_joist_frames_into_a_girder_and_follows_it() {
    let stack = Stack::new().await;
    stack
        .put(&beam("G", on("g1", "ga"), on("g1", "gb"), 0))
        .await;
    stack.put(&beam("J", at(0, 2500), at(6000, 2500), 0)).await;
    assert_eq!(stack.run_x("J").await, [150, 6000]);
    assert_eq!(
        stack.bounds("G").await.unwrap(),
        ([-150, 0, -600], [150, 5000, 0])
    );
    stack.put(&grid("g1", line(-500, -1000, -500, 6000))).await;
    assert_eq!(stack.run_x("G").await, [-650, -350]);
    assert_eq!(stack.run_x("J").await, [0, 6000]);
}

/// A beam reads the grid lines the column it met stands on: with that column's grid moved 6 m
/// away (beyond where any column could reach the beam's end from) the beam is built again and
/// runs to its end.
#[tokio::test]
async fn a_beam_follows_the_grids_of_what_it_met() {
    let stack = Stack::new().await;
    stack.put(&column("c", grid_position("g2", "gb"))).await;
    stack.put(&beam("B", at(0, 5000), at(6000, 5000), 0)).await;
    assert_eq!(stack.run_x("B").await, [0, 5800]);
    let reads = stack.reads("B").await;
    assert!(reads.contains(&"g2".to_owned()), "{reads:?}");
    assert!(reads.contains(&"gb".to_owned()), "{reads:?}");
    stack
        .put(&grid("g2", line(12_000, -1000, 12_000, 6000)))
        .await;
    assert_eq!(stack.run_x("B").await, [0, 6000]);
}

/// A beam whose top stands 1000 mm above L-1, clear of the column's top there, runs past the
/// column; one 200 mm below L-1 is cut back at it.
#[tokio::test]
async fn a_beam_meets_a_column_only_where_their_heights_share_room() {
    let stack = Stack::new().await;
    stack.put(&column_at("c", 6000, 0)).await;
    stack.put(&beam("high", at(0, 0), at(6000, 0), 1000)).await;
    assert_eq!(stack.run_x("high").await, [0, 6000]);
    stack.put(&beam("low", at(0, 0), at(6000, 0), -200)).await;
    assert_eq!(stack.run_x("low").await, [0, 5800]);
    assert_eq!(
        stack.built("low").await.elevation,
        Some(Value::Length(mm(2800)).stored())
    );
}

/// A beam 300 mm long between two columns is cut back from both ends past each other and fails by
/// name, naming them; with one column gone it is built from the other's face to its end.
#[tokio::test]
async fn a_beam_cut_back_to_nothing_fails_by_name_and_recovers() {
    let stack = Stack::new().await;
    stack.put(&column_at("c1", 0, 0)).await;
    stack.put(&column_at("c2", 300, 0)).await;
    stack.put(&beam("B", at(0, 0), at(300, 0), 0)).await;
    assert_eq!(
        stack.bounds("B").await.unwrap_err(),
        "CutToNothing: the beam is cut back where its start meets c1 and where its end meets c2 \
         until nothing is left of it"
    );
    stack.delete("c2").await;
    assert_eq!(stack.run_x("B").await, [200, 300]);
}

/// A beam that names no type, or names a column type, fails by name in construct-beams' words.
#[tokio::test]
async fn a_beam_without_a_beam_type_fails_by_name() {
    let stack = Stack::new().await;
    let mut record = beam("B", at(0, 0), at(6000, 0), 0);
    record.props.remove("@type");
    stack.put(&record).await;
    let none = stack.bounds("B").await.unwrap_err();
    assert_eq!(
        none,
        "NoBeamType: its section is read from its beam type, and it names none"
    );
    let mut record = beam("B", at(0, 0), at(6000, 0), 0);
    record.props.insert("@type".to_owned(), "t400".to_owned());
    stack.put(&record).await;
    let wrong = stack.bounds("B").await.unwrap_err();
    assert!(wrong.starts_with("BadBeamType: its type t400: "), "{wrong}");
}

/// A beam on a grid that is deleted fails by name; put back, the beam is built again.
#[tokio::test]
async fn a_beam_on_a_grid_that_is_gone_fails_by_name_and_recovers() {
    let stack = Stack::new().await;
    stack
        .put(&beam("B", on("g1", "ga"), on("g2", "ga"), 0))
        .await;
    assert_eq!(stack.run_x("B").await, [0, 6000]);
    stack.delete("g2").await;
    assert_eq!(
        stack.bounds("B").await.unwrap_err(),
        "BadGrid: the beam ends on grid g2, which is not in this model"
    );
    stack.put(&grid("g2", line(6000, -1000, 6000, 6000))).await;
    assert_eq!(stack.run_x("B").await, [0, 6000]);
}

/// A changed type changes its beams: `b300` made 400 by 800 mm is 400 wide and 800 deep. A beam of
/// a type made from the document's hollow box profile, 200 by 400 mm, is that box swept, and reads
/// the profile.
#[tokio::test]
async fn a_beam_follows_its_type_and_its_profile() {
    let stack = Stack::new().await;
    stack.put(&beam("B", at(0, 0), at(6000, 0), 0)).await;
    stack
        .put(&beam_type(
            "b300",
            BeamSection::rectangle(mm(400), mm(800)).unwrap(),
        ))
        .await;
    assert_eq!(
        stack.bounds("B").await.unwrap(),
        ([0, -200, -800], [6000, 200, 0])
    );
    let shape = construct_profiles::Shape::of_lengths(
        "box",
        &[("width", mm(200)), ("depth", mm(400)), ("wall", mm(10))],
    )
    .unwrap();
    let profile = construct_profiles::Profile::new(shape).unwrap();
    let record =
        construct_profiles::record(&i(DOCUMENT), &i("box-200"), "Box 200", &profile).unwrap();
    stack.put(&record).await;
    stack
        .put(&beam_type("b-box", BeamSection::Profile(i("box-200"))))
        .await;
    let mut boxed = beam("H", at(0, 3000), at(6000, 3000), 0);
    boxed.props.insert("@type".to_owned(), "b-box".to_owned());
    stack.put(&boxed).await;
    assert_eq!(
        stack.bounds("H").await.unwrap(),
        ([0, 2900, -400], [6000, 3100, 0])
    );
    assert!(stack.reads("H").await.contains(&"box-200".to_owned()));
}

/// The read-only parameters of a beam cut back between two columns: its cut length 5600 mm, its
/// section 180,000 mm2 and its volume 1,008,000,000 mm3, marked read-only; not a beam, none.
#[tokio::test]
async fn the_read_only_rows_are_the_cut_beams() {
    let stack = Stack::new().await;
    stack.put(&column("c-1a", grid_position("g1", "ga"))).await;
    stack.put(&column("c-2a", grid_position("g2", "ga"))).await;
    let record = beam("B", on("g1", "ga"), on("g2", "ga"), 0);
    stack.put(&record).await;
    let rows = stack.rows(&record).await;
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row.from == "read-only"), "{rows:?}");
    let shown = |id: &str| {
        rows.iter()
            .find(|row| row.id == id)
            .and_then(|row| row.shown.clone())
    };
    assert_eq!(shown("beam.length").as_deref(), Some("5600 mm"));
    let value = |id: &str| {
        rows.iter()
            .find(|row| row.id == id)
            .and_then(|row| row.value.clone())
    };
    assert_eq!(
        value("beam.volume").as_deref(),
        Some(
            Value::Volume(construct_params::Volume::from_mm3(1_008_000_000))
                .stored()
                .as_str()
        )
    );
    assert_eq!(
        value("beam.area").as_deref(),
        Some(
            Value::Area(construct_params::Area::from_mm2(180_000))
                .stored()
                .as_str()
        )
    );
    let other = level("L-0", 0).to_record(&i(DOCUMENT));
    assert_eq!(stack.rows(&other).await.len(), 0);
    let moved = with_beam(
        record,
        &Beam {
            start: on("g1", "gb"),
            end: on("g2", "gb"),
            rise: mm(0),
        },
    )
    .unwrap();
    stack.put(&moved).await;
    assert_eq!(
        stack
            .rows(&moved)
            .await
            .first()
            .and_then(|row| row.shown.clone())
            .as_deref(),
        Some("6000 mm")
    );
}

/// The recipe a page is handed for a beam read on its own is the one the regenerator builds: its
/// line cut back at the columns, 200 to 5800 mm along x (in steps), its base on L-1; a column's
/// recipe is handed back as it is, with no line, and so is a beam's once its line is worked out.
/// The beam's own recipe reads its type and the parameter table; the finished one reads neither.
#[tokio::test]
async fn a_beam_read_on_its_own_is_finished_as_it_is_built() {
    let stack = Stack::new().await;
    let post = column("c-1a", grid_position("g1", "ga"));
    stack.put(&post).await;
    stack.put(&column("c-2a", grid_position("g2", "ga"))).await;
    let record = beam("B-a", on("g1", "ga"), on("g2", "ga"), 0);
    stack.put(&record).await;
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let (p, d) = (i(PROJECT), i(DOCUMENT));
    let filled = construct_regen::levels::recipe_at(&mut snapshot, &p, &d, &record, At::Now)
        .await
        .unwrap()
        .unwrap();
    let done = beams::finished_at(&mut snapshot, &p, &d, &record, filled, At::Now)
        .await
        .unwrap()
        .unwrap();
    let line = construct_beams::filled_line(&done).unwrap();
    assert_eq!(
        (line.start, line.end),
        ([200 * 6400, 0, 0], [5800 * 6400, 0, 0])
    );
    let again = beams::finished_at(&mut snapshot, &p, &d, &record, done.clone(), At::Now)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again, done);
    assert!(construct_regen::parameters::reads_records(&record.recipe));
    assert!(!construct_regen::parameters::reads_records(&done));
    let own = post.recipe.clone();
    let kept = beams::finished_at(&mut snapshot, &p, &d, &post, own.clone(), At::Now)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kept, own);
}
