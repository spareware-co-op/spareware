//! Curtain wall types and curtain walls through the edit log, on the test store: the default types
//! made where the document lacks them, and types made and changed by their own commands; a curtain
//! wall drawn on its own line, its grid lines added and removed, segments left out and put back,
//! panels swapped (a door of the library among them), its quantities read back; one embedded in a
//! layered wall, cutting the opening the kernel builder's rules for openings allow; the generic
//! commands refused where a curtain wall's own exist; every refusal in words; undo and redo of
//! every curtain command; and the log replayed from empty to the same bytes. The builder is the
//! stand-in; the kernel's own solids are construct-regen's kernel suite's.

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

use construct_api::cloud::undo::{self, State};
use construct_api::cloud::{Access, ProjectCommands, curtains, walls};
use construct_categories::{CURTAIN_WALLS, ROOFS};
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Team};
use construct_regen::parameters::{self as records, At, Context};
use construct_regen::regenerator::Regenerator;
use construct_regen::stand_in::Boxes;
use construct_types::ElementType;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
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
/// The default 1.5 m by 1 m type, with 50 by 150 mm mullions everywhere.
const GRID: &str = "curtain-1500x1000";
/// The default storefront type.
const STOREFRONT: &str = "curtain-storefront";
/// The library's single-swing door, by its permanent ID.
const DOOR: &str = "library.doors-windows.single-swing-door";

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

    async fn new() -> Self {
        let stack = Self::bare().await;
        let args = json!({ "team": "t", "name": "Doc", "package": "Doc package" });
        stack.edit("model.add", args).await.unwrap();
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

    async fn record(&self, id: &str) -> Option<Element> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        records::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
            .await
            .unwrap()
            .map(|(_, record)| record)
    }

    async fn context(&self) -> Context {
        let mut snapshot = self.store.snapshot().await.unwrap();
        records::read_context(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap()
            .unwrap()
    }

    /// A type of the document, read as construct-types reads it.
    async fn type_of(&self, id: &str) -> ElementType {
        let context = self.context().await;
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

impl Stack {
    /// A curtain wall's read-only quantities, by parameter ID, in stored text: what a page shows
    /// and a schedule lists, from its filled recipe as it is now.
    async fn quantities(&self, id: &str) -> BTreeMap<String, String> {
        let record = self.record(id).await.unwrap();
        let mut snapshot = self.store.snapshot().await.unwrap();
        let filled = construct_regen::levels::recipe_at(
            &mut snapshot,
            &i("p"),
            &i(DOCUMENT),
            &record,
            At::Now,
        )
        .await
        .unwrap()
        .unwrap();
        construct_regen::curtains::read_only_view(&filled, &construct_params::Units::default())
            .into_iter()
            .map(|row| (row.id, row.value.unwrap()))
            .collect()
    }

    /// The document's curtain wall types view.
    async fn view(&self) -> curtains::CurtainTypesView {
        let mut snapshot = self.store.snapshot().await.unwrap();
        curtains::read_curtain_types(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap()
            .unwrap()
    }
}

/// A stored count.
fn count(n: i64) -> String {
    construct_params::Value::number(construct_params::Decimal::new(n, 0)).stored()
}

/// A stored area of whole square millimetres.
fn mm2(n: i64) -> String {
    construct_params::Value::Area(construct_params::Area::from_mm2(n)).stored()
}

/// A stored length of whole millimetres.
fn mm(n: i64) -> String {
    construct_params::Value::Length(construct_params::Length::checked_from_mm(n).unwrap()).stored()
}

/// `curtain.draw`'s arguments: `id` of type `ty`, from the origin `length` along x, 3 m high, on
/// no level.
fn draw(id: &str, ty: &str, length: &str) -> Value {
    json!({ "element": id, "type": ty, "start": ["0", "0"], "end": [length, "0"], "height": "3 m" })
}

/// A stack with the default curtain wall types and the 6 m by 3 m wall `CW-1` of the 1.5 m by
/// 1 m type.
async fn with_wall() -> Stack {
    let stack = Stack::new().await;
    stack.edit("curtain.defaults", json!({})).await.unwrap();
    stack
        .edit("curtain.draw", draw("CW-1", GRID, "6 m"))
        .await
        .unwrap();
    stack
}

/// A grid of 4 equal columns and no rows, solid 50 mm panels and no mullions, as a person sends it.
fn four_columns() -> Value {
    json!({ "vertical": { "layout": "count", "count": 4 }, "horizontal": { "layout": "none" },
            "panel": { "kind": "solid", "thickness": "50 mm", "material": "plaster-gypsum" } })
}

/// The default types are made where the document lacks them, in one entry; asked again, nothing is
/// written. A type is made, its grid and parts changed, renamed, copied and deleted by its own
/// commands; the view lists each with its grid and parts as the commands take them, and the
/// defaults. The type commands do not go behind them, and a grid the data crate refuses is refused
/// in its words.
#[tokio::test]
async fn curtain_types_are_made_and_changed_by_their_own_commands() {
    let stack = Stack::new().await;
    stack.edit("curtain.defaults", json!({})).await.unwrap();
    let pieces = stack.rows("piece").await;
    stack.edit("curtain.defaults", json!({})).await.unwrap();
    assert_eq!(stack.rows("piece").await, pieces, "nothing more to make");
    let view = stack.view().await;
    let names: Vec<&str> = view.types.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Curtain wall 1500 x 1000", "Glazing", "Storefront"]);
    assert_eq!(view.defaults.len(), 3);
    assert_eq!(
        view.types[0].spec["vertical"],
        json!({ "layout": "spacing", "spacing": "1500 mm", "justify": "centre" })
    );
    assert_eq!(
        view.types[0].spec["mullions"]["border-vertical"]["width"],
        "50 mm"
    );

    let own = json!({ "type": "CW-own", "name": "Own", "spec": four_columns() });
    stack.edit("curtain.type.create", own).await.unwrap();
    let ty = stack.type_of("CW-own").await;
    assert_eq!(ty.category(), CURTAIN_WALLS);
    let spec = construct_curtain::spec_of(&ty).unwrap();
    assert_eq!(
        spec.layout(construct_curtain::Direction::Vertical),
        construct_curtain::Layout::Count { count: 4 }
    );
    let mut most = four_columns();
    most["vertical"] = json!({ "layout": "most", "spacing": "1.2 m" });
    most["crossing"] = json!("horizontal");
    stack
        .edit(
            "curtain.type.spec",
            json!({ "type": "CW-own", "spec": most }),
        )
        .await
        .unwrap();
    let spec = construct_curtain::spec_of(&stack.type_of("CW-own").await).unwrap();
    assert_eq!(spec.crossing(), construct_curtain::Crossing::Horizontal);

    stack
        .edit(
            "curtain.type.rename",
            json!({ "type": GRID, "name": "Grid" }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "curtain.type.duplicate",
            json!({ "type": "CW-own", "new": "CW-copy", "name": "Copy" }),
        )
        .await
        .unwrap();
    assert_eq!(
        construct_curtain::spec_of(&stack.type_of("CW-copy").await).unwrap(),
        spec
    );
    stack
        .edit("curtain.type.delete", json!({ "type": "CW-copy" }))
        .await
        .unwrap();
    assert!(stack.record("CW-copy").await.is_none());

    let generic = stack
        .edit(
            "type.create",
            json!({ "type": "CW-x", "name": "X", "category": CURTAIN_WALLS.0 }),
        )
        .await
        .unwrap_err();
    assert!(generic.contains("curtain.type.create"), "{generic}");
    let rename = stack
        .edit("type.rename", json!({ "type": GRID, "name": "Other" }))
        .await
        .unwrap_err();
    assert!(rename.contains("curtain.type.rename"), "{rename}");
    let mut zero = four_columns();
    zero["vertical"] = json!({ "layout": "spacing", "spacing": "0" });
    let refused = stack
        .edit(
            "curtain.type.create",
            json!({ "type": "CW-0", "name": "Zero", "spec": zero }),
        )
        .await
        .unwrap_err();
    assert!(refused.contains("vertical spacing"), "{refused}");
    let partition = walls::default_type_args().unwrap().remove(0);
    let wall_type = partition["type"].as_str().unwrap().to_owned();
    stack.edit("wall.type.create", partition).await.unwrap();
    let other = stack
        .edit(
            "curtain.type.spec",
            json!({ "type": wall_type, "spec": four_columns() }),
        )
        .await
        .unwrap_err();
    assert!(other.contains("category"), "{other}");
}

/// Each border of a type is sent on its own (`border-start`, `border-end`, `border-foot`,
/// `border-head`), or a pair once (`border-vertical`, `border-horizontal`), never both; the view
/// lists a pair that is alike once and each border that differs on its own, and the type's text is
/// version 4 only while a pair differs.
#[tokio::test]
async fn each_border_of_a_type_is_sent_and_listed_on_its_own() {
    let stack = Stack::new().await;
    let rect = |width: &str| json!({ "width": width, "depth": "150 mm", "material": "timber-douglas-fir" });
    let listed = |width: &str| json!({ "width": width, "depth": "150 mm", "offset": "0 mm", "material": "timber-douglas-fir" });
    let with = |mullions: Value| {
        let mut spec = four_columns();
        spec["mullions"] = mullions;
        spec
    };
    let both = stack
        .edit(
            "curtain.type.create",
            json!({ "type": "CW-own", "name": "Own",
                    "spec": with(json!({ "border-vertical": rect("50 mm"), "border-end": rect("80 mm") })) }),
        )
        .await
        .unwrap_err();
    assert!(
        both.contains("`border-vertical` for both its borders, or `border-start` and `border-end`"),
        "{both}"
    );
    let feet = stack
        .edit(
            "curtain.type.create",
            json!({ "type": "CW-own", "name": "Own",
                    "spec": with(json!({ "border-horizontal": rect("50 mm"), "border-head": rect("80 mm") })) }),
        )
        .await
        .unwrap_err();
    assert!(feet.contains("`border-foot` and `border-head`"), "{feet}");
    stack
        .edit(
            "curtain.type.create",
            json!({ "type": "CW-own", "name": "Own",
                    "spec": with(json!({ "border-start": rect("50 mm"), "border-end": rect("80 mm"),
                                         "border-foot": rect("60 mm"), "border-head": rect("60 mm") })) }),
        )
        .await
        .unwrap();
    let view = stack.view().await;
    let own = view.types.iter().find(|t| t.id == "CW-own").unwrap();
    assert_eq!(
        own.spec["mullions"],
        json!({ "border-start": listed("50 mm"), "border-end": listed("80 mm"),
                "border-horizontal": listed("60 mm") })
    );
    let ty = stack.type_of("CW-own").await;
    let text = ty.system().unwrap().data().to_owned();
    assert!(text.starts_with(r#"{"version":4,"#), "{text}");
    let spec = construct_curtain::spec_of(&ty).unwrap();
    let widths = construct_curtain::Slot::ALL.map(|slot| {
        spec.mullions()
            .get(slot)
            .map(|p| p.width().whole_mm().unwrap())
    });
    assert_eq!(widths, [None, None, Some(50), Some(80), Some(60), Some(60)]);
    // Its two ends made alike again: listed as one pair, and its text back to version 1.
    stack
        .edit(
            "curtain.type.spec",
            json!({ "type": "CW-own",
                    "spec": with(json!({ "border-start": rect("50 mm"), "border-end": rect("50 mm"),
                                         "border-horizontal": rect("60 mm") })) }),
        )
        .await
        .unwrap();
    let view = stack.view().await;
    let own = view.types.iter().find(|t| t.id == "CW-own").unwrap();
    assert_eq!(
        own.spec["mullions"],
        json!({ "border-vertical": listed("50 mm"), "border-horizontal": listed("60 mm") })
    );
    let text = stack
        .type_of("CW-own")
        .await
        .system()
        .unwrap()
        .data()
        .to_owned();
    assert!(text.starts_with(r#"{"version":1,"#), "{text}");
}

/// Worked by hand: the 6 m by 3 m wall of the 1.5 m by 1 m type, 50 mm mullions everywhere, is 12
/// panels (16.1 m2 between the mullions) and 31 mullions (38 m), built as the stand-in's box of its
/// whole extent; each grid edit changes what it reads back, and a type's change builds it again.
#[tokio::test]
async fn a_curtain_wall_is_drawn_and_its_grid_changed_by_its_own_commands() {
    let stack = with_wall().await;
    assert_eq!(
        stack.bounds("CW-1").await,
        Ok(([0, -75, 0], [6000, 75, 3000]))
    );
    let q = stack.quantities("CW-1").await;
    assert_eq!(q["curtain.length"], mm(6000));
    assert_eq!(q["curtain.panels"], count(12));
    assert_eq!(q["curtain.panel-area"], mm2(16_100_000));
    assert_eq!(q["curtain.glazed-area"], mm2(16_100_000));
    assert_eq!(q["curtain.mullions"], count(31));
    assert_eq!(q["curtain.mullion-length"], mm(38_000));
    let record = stack.record("CW-1").await.unwrap();
    assert_eq!(record.kind, "curtain");
    assert_eq!(records::stored_category(&record), Some(CURTAIN_WALLS));

    let edit = |cmd: &'static str, args: Value| {
        let mut args = args;
        args["element"] = json!("CW-1");
        (cmd, args)
    };
    for ((cmd, args), panels) in [
        (
            edit(
                "curtain.grid.add",
                json!({ "direction": "vertical", "at": "750 mm" }),
            ),
            15,
        ),
        (
            edit(
                "curtain.grid.remove",
                json!({ "direction": "vertical", "at": "3 m" }),
            ),
            12,
        ),
        (
            edit(
                "curtain.segment.omit",
                json!({ "direction": "vertical", "at": "1.5 m", "from": "0" }),
            ),
            11,
        ),
        (
            edit(
                "curtain.segment.restore",
                json!({ "direction": "vertical", "at": "1.5 m", "from": "0" }),
            ),
            12,
        ),
        (
            edit(
                "curtain.grid.add",
                json!({ "direction": "horizontal", "at": "2.5 m" }),
            ),
            16,
        ),
    ] {
        stack
            .edit(cmd, args)
            .await
            .unwrap_or_else(|e| panic!("{cmd}: {e}"));
        let q = stack.quantities("CW-1").await;
        assert_eq!(q["curtain.panels"], count(panels), "after {cmd}");
        assert!(stack.bounds("CW-1").await.is_ok(), "{cmd} builds");
    }
    let solid = json!({ "kind": "solid", "thickness": "50 mm", "material": "plaster-gypsum" });
    let before = stack.quantities("CW-1").await;
    stack
        .edit(
            "curtain.panel",
            json!({ "element": "CW-1", "at": ["4.5 m", "0"], "panel": solid }),
        )
        .await
        .unwrap();
    let after = stack.quantities("CW-1").await;
    assert_ne!(after["curtain.glazed-area"], before["curtain.glazed-area"]);
    assert_eq!(after["curtain.panel-area"], before["curtain.panel-area"]);
    stack
        .edit(
            "curtain.panel",
            json!({ "element": "CW-1", "at": ["4.5 m", "0"], "panel": null }),
        )
        .await
        .unwrap();
    assert_eq!(stack.quantities("CW-1").await, before);

    // The type's change builds every curtain wall of it again: no mullions, no room taken.
    let mut bare = four_columns();
    bare["panel"] = json!({ "kind": "glazed", "thickness": "24 mm", "material": "glass-plate" });
    stack
        .edit("curtain.type.spec", json!({ "type": GRID, "spec": bare }))
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("CW-1").await,
        Ok(([0, -12, 0], [6000, 12, 3000]))
    );
    let q = stack.quantities("CW-1").await;
    assert_eq!(q["curtain.mullions"], count(0));
    assert_eq!(q["curtain.panel-area"], mm2(18_000_000));
}

/// A door of the library is swapped into a cell, sized to it: a storefront 6 m by 3 m with a
/// horizontal line added at 2.1 m (its type has no horizontal mullions), the door in the cell from
/// 1.2 m along, its family's steps drawn as parts. A family the library lacks, or a type its family
/// lacks, is refused, naming it.
#[tokio::test]
async fn a_door_of_the_library_is_swapped_into_a_cell() {
    let stack = Stack::new().await;
    stack.edit("curtain.defaults", json!({})).await.unwrap();
    stack
        .edit("curtain.draw", draw("CW-1", STOREFRONT, "6 m"))
        .await
        .unwrap();
    stack
        .edit(
            "curtain.grid.add",
            json!({ "element": "CW-1", "direction": "horizontal", "at": "2.1 m" }),
        )
        .await
        .unwrap();
    let door = json!({ "kind": "door", "family": DOOR, "type": "d900x2100" });
    stack
        .edit(
            "curtain.panel",
            json!({ "element": "CW-1", "at": ["1.2 m", "0"], "panel": door }),
        )
        .await
        .unwrap();
    assert!(stack.bounds("CW-1").await.is_ok());
    let q = stack.quantities("CW-1").await;
    assert_eq!(q["curtain.panels"], count(10));
    for (panel, words) in [
        (
            json!({ "kind": "door", "family": "no-such-family", "type": "d900x2100" }),
            "no family",
        ),
        (
            json!({ "kind": "door", "family": DOOR, "type": "x1" }),
            "has no type",
        ),
    ] {
        let refused = stack
            .edit(
                "curtain.panel",
                json!({ "element": "CW-1", "at": ["2.4 m", "0"], "panel": panel }),
            )
            .await
            .unwrap_err();
        assert!(refused.contains(words), "{refused}");
    }
}

/// A curtain wall embedded in a layered wall stands on the wall's line from where its hosting puts
/// it and is built there; the wall is built with it. One that would overlap another, reaching past
/// the wall's end or as high as the wall, is refused by the kernel builder's rules for openings,
/// naming it (one at the wall's end or as high as it, alone, cuts the wall clean through there,
/// piece A106); a curtain wall hosts nothing.
#[tokio::test]
async fn a_curtain_wall_is_embedded_in_a_wall() {
    let stack = Stack::new().await;
    stack.edit("curtain.defaults", json!({})).await.unwrap();
    let partition = walls::default_type_args().unwrap().remove(0);
    let wall_type = partition["type"].clone();
    stack.edit("wall.type.create", partition).await.unwrap();
    let wall = json!({ "element": "W-1", "type": wall_type, "start": ["0", "0"],
                       "end": ["6 m", "0"], "height": "3 m" });
    stack.edit("wall.draw", wall).await.unwrap();
    let embed = |id: &str, length: &str, height: &str| {
        json!({ "element": id, "type": GRID, "host": "W-1", "along": "1 m", "length": length,
                "height": height })
    };
    stack
        .edit("curtain.embed", embed("CW-1", "4 m", "2.4 m"))
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("CW-1").await,
        Ok(([1000, -75, 0], [5000, 75, 2400]))
    );
    assert!(stack.bounds("W-1").await.is_ok());
    let q = stack.quantities("CW-1").await;
    assert_eq!(q["curtain.length"], mm(4000));
    assert_eq!(q["curtain.height"], mm(2400));
    stack
        .edit(
            "curtain.grid.add",
            json!({ "element": "CW-1", "direction": "vertical", "at": "1 m" }),
        )
        .await
        .unwrap();
    assert!(stack.bounds("CW-1").await.is_ok());
    for (id, length, height) in [("CW-2", "5.5 m", "2.4 m"), ("CW-3", "1 m", "3 m")] {
        let refused = stack
            .edit("curtain.embed", embed(id, length, height))
            .await
            .unwrap_err();
        assert!(
            refused.contains(id) && refused.contains("overlap"),
            "{refused}"
        );
    }
    let on_curtain = json!({ "element": "CW-4", "type": GRID, "host": "CW-1", "along": "0",
                             "length": "1 m", "height": "1 m" });
    let refused = stack.edit("curtain.embed", on_curtain).await.unwrap_err();
    assert!(refused.contains("not a wall"), "{refused}");
}

/// Every refusal is the command's result, in words, and writes nothing.
#[tokio::test]
async fn curtain_walls_refuse_in_words() {
    let stack = with_wall().await;
    let pieces = stack.rows("piece").await;
    let partition = walls::default_type_args().unwrap().remove(0);
    let wall_type = partition["type"].as_str().unwrap().to_owned();
    stack.edit("wall.type.create", partition).await.unwrap();
    let pieces_with_wall_type = stack.rows("piece").await;
    assert_ne!(pieces, pieces_with_wall_type);
    let on = |args: Value| {
        let mut args = args;
        args["element"] = json!("CW-1");
        args
    };
    let curtain_recipe = construct_curtain::curtain_recipe(
        [construct_params::Length::from_mm(0); 2],
        [
            construct_params::Length::from_mm(1000),
            construct_params::Length::from_mm(0),
        ],
        json!(mm(3000)),
        &construct_curtain::Edits::new(),
    )
    .unwrap();
    for (cmd, args, words) in [
        (
            "curtain.draw",
            json!({ "element": "CW-2", "type": GRID, "start": ["1 m", "0"], "end": ["1 m", "0"],
                    "height": "3 m" }),
            "has a length",
        ),
        ("curtain.draw", draw("CW-2", &wall_type, "6 m"), "category"),
        (
            "curtain.draw",
            json!({ "element": "CW-2", "type": GRID, "start": ["0", "0"], "end": ["6 m", "0"] }),
            "top tied to a level or a height",
        ),
        ("curtain.draw", draw("CW-1", GRID, "6 m"), "already exists"),
        // 30 mm long: its 50 mm border mullions leave no room, as the builders lay it out.
        ("curtain.draw", draw("CW-2", GRID, "30 mm"), "no room"),
        (
            "curtain.grid.add",
            on(json!({ "direction": "vertical", "at": "6 m" })),
            "not inside the curtain wall",
        ),
        (
            "curtain.grid.add",
            on(json!({ "direction": "vertical", "at": "1.5 m" })),
            "within 0.01 mm",
        ),
        (
            "curtain.grid.add",
            on(json!({ "direction": "diagonal", "at": "1 m" })),
            "not a direction",
        ),
        (
            "curtain.grid.remove",
            on(json!({ "direction": "horizontal", "at": "1.5 m" })),
            "no horizontal grid line at 1500 mm",
        ),
        (
            "curtain.segment.omit",
            on(json!({ "direction": "vertical", "at": "1.5 m", "from": "500 mm" })),
            "no segment starting at 500 mm",
        ),
        (
            "curtain.panel",
            on(json!({ "at": ["1 m", "0"], "panel": null })),
            "no panel's cell starts at",
        ),
        (
            "curtain.grid.add",
            json!({ "element": "missing", "direction": "vertical", "at": "1 m" }),
            "no longer exists",
        ),
        (
            "element.create",
            json!({ "element": "CW-9", "kind": "curtain", "recipe": curtain_recipe }),
            "curtain.draw",
        ),
        (
            "element.set",
            on(json!({ "recipe": curtain_recipe })),
            "curtain.grid",
        ),
        (
            "hosted.place",
            json!({ "element": "CW-9", "host": "CW-1", "face": "box.exterior", "along": "0",
                    "recipe": curtain_recipe }),
            "curtain.embed",
        ),
    ] {
        let refused = stack.edit(cmd, args).await.unwrap_err();
        assert!(refused.contains(words), "{cmd}: {refused}");
        assert_eq!(
            stack.rows("piece").await,
            pieces_with_wall_type,
            "{cmd} wrote nothing"
        );
    }
    // Leaving out two segments round one corner would make a panel that is no rectangle.
    stack
        .edit(
            "curtain.segment.omit",
            on(json!({ "direction": "vertical", "at": "1.5 m", "from": "0" })),
        )
        .await
        .unwrap();
    let refused = stack
        .edit(
            "curtain.segment.omit",
            on(json!({ "direction": "horizontal", "at": "1 m", "from": "0" })),
        )
        .await
        .unwrap_err();
    assert!(refused.contains("would not be a rectangle"), "{refused}");
}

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

/// Every curtain command is one step: undone, it puts back every piece it wrote; redone, it
/// writes them again.
#[tokio::test]
async fn every_curtain_command_is_undone_and_redone() {
    let stack = Stack::new().await;
    undone_and_redone(&stack, "curtain.defaults", json!({})).await;
    let partition = walls::default_type_args().unwrap().remove(0);
    let wall_type = partition["type"].clone();
    stack.edit("wall.type.create", partition).await.unwrap();
    let wall = json!({ "element": "W-1", "type": wall_type, "start": ["0", "0"],
                       "end": ["6 m", "0"], "height": "3 m" });
    stack.edit("wall.draw", wall).await.unwrap();
    // A second wall for the curtain system: none stands over a curtain wall embedded in W-1.
    let other = json!({ "element": "W-2", "type": wall_type, "start": ["0", "5 m"],
                        "end": ["6 m", "5 m"], "height": "3 m" });
    stack.edit("wall.draw", other).await.unwrap();
    for (cmd, args) in [
        (
            "curtain.type.create",
            json!({ "type": "CW-own", "name": "Own", "spec": four_columns() }),
        ),
        ("curtain.draw", draw("CW-1", GRID, "6 m")),
        (
            "curtain.embed",
            json!({ "element": "CW-2", "type": GRID, "host": "W-1", "along": "1 m",
                    "length": "3 m", "height": "2 m" }),
        ),
        (
            "curtain.grid.add",
            json!({ "element": "CW-1", "direction": "vertical", "at": "750 mm" }),
        ),
        (
            "curtain.grid.remove",
            json!({ "element": "CW-1", "direction": "horizontal", "at": "1 m" }),
        ),
        (
            "curtain.segment.omit",
            json!({ "element": "CW-1", "direction": "vertical", "at": "1.5 m", "from": "0" }),
        ),
        (
            "curtain.segment.restore",
            json!({ "element": "CW-1", "direction": "vertical", "at": "1.5 m", "from": "0" }),
        ),
        (
            "curtain.panel",
            json!({ "element": "CW-1", "at": ["3 m", "0"], "panel": { "kind": "empty" } }),
        ),
        (
            "curtain.retype",
            json!({ "element": "CW-1", "type": "CW-own" }),
        ),
        (
            "curtain.type.spec",
            json!({ "type": "CW-own", "spec": { "vertical": { "layout": "most", "spacing": "1.2 m" },
                    "horizontal": { "layout": "none" }, "panel": { "kind": "empty" } } }),
        ),
        (
            "curtain.type.rename",
            json!({ "type": "CW-own", "name": "Renamed" }),
        ),
        (
            "curtain.type.duplicate",
            json!({ "type": "CW-own", "new": "CW-copy", "name": "Copy" }),
        ),
        ("curtain.type.delete", json!({ "type": "CW-copy" })),
        (
            "curtain.face",
            json!({ "element": "CS-1", "type": GRID, "host": "W-2", "side": "interior" }),
        ),
        ("curtain.delete", json!({ "element": "CS-1" })),
        ("curtain.delete", json!({ "element": "CW-2" })),
        ("curtain.delete", json!({ "element": "CW-1" })),
    ] {
        undone_and_redone(&stack, cmd, args).await;
    }
}

#[tokio::test]
async fn replaying_the_log_from_empty_gives_the_same_bytes() {
    let stack = Stack::new().await;
    let partition = walls::default_type_args().unwrap().remove(0);
    let wall_type = partition["type"].clone();
    for (cmd, args) in [
        ("curtain.defaults", json!({})),
        ("wall.type.create", partition),
        (
            "wall.draw",
            json!({ "element": "W-1", "type": wall_type, "start": ["0", "0"],
                    "end": ["6 m", "0"], "height": "3 m" }),
        ),
        ("curtain.draw", draw("CW-1", GRID, "6 m")),
        (
            "curtain.embed",
            json!({ "element": "CW-2", "type": STOREFRONT, "host": "W-1", "along": "1 m",
                    "length": "3 m", "height": "2 m" }),
        ),
        (
            "curtain.grid.add",
            json!({ "element": "CW-1", "direction": "vertical", "at": "750 mm" }),
        ),
        (
            "curtain.segment.omit",
            json!({ "element": "CW-1", "direction": "vertical", "at": "1.5 m", "from": "0" }),
        ),
        ("edit.undo", json!({})),
        (
            "curtain.grid.add",
            json!({ "element": "CW-1", "direction": "vertical", "at": "6 m" }),
        ),
        (
            "curtain.panel",
            json!({ "element": "CW-1", "at": ["3 m", "1 m"], "panel": { "kind": "empty" } }),
        ),
        (
            "curtain.type.spec",
            json!({ "type": GRID, "spec": four_columns() }),
        ),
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

/// The default sloped glazing type, 1.2 m bars from the middle of each face.
const SLOPED: &str = "glazing-1200";

/// A stack with the default curtain wall and wall types, the 6 m partition `W-1` 3 m high from the
/// origin along x, and the curtain system `CS-1` of the 1.5 m by 1 m type on its exterior face.
async fn with_system() -> (Stack, Value) {
    let stack = Stack::new().await;
    stack.edit("curtain.defaults", json!({})).await.unwrap();
    let partition = walls::default_type_args().unwrap().remove(0);
    let wall_type = partition["type"].clone();
    stack.edit("wall.type.create", partition).await.unwrap();
    let wall = json!({ "element": "W-1", "type": wall_type, "start": ["0", "0"],
                       "end": ["6 m", "0"], "height": "3 m" });
    stack.edit("wall.draw", wall).await.unwrap();
    stack
        .edit(
            "curtain.face",
            json!({ "element": "CS-1", "type": GRID, "host": "W-1" }),
        )
        .await
        .unwrap();
    (stack, wall_type)
}

/// A curtain system is as long and as high as its wall's face (CON-A4-F6-P2): it is not moved,
/// copied or moved along its wall alone, each refused by name; moved with its wall it follows. It
/// stands on its wall's level: tied alone it is refused, and its wall tied to a level ties it too,
/// in the same entry; its wall's top tied to a level 4 m above, it is 4 m high.
#[tokio::test]
async fn a_curtain_system_moves_and_is_tied_with_its_wall() {
    let (stack, _) = with_system().await;
    let alone = "Curtain system CS-1 covers a face of W-1: it moves and is copied with W-1, not \
                 alone.";
    let by = json!(["1 m", "0"]);
    let moved = json!({ "elements": ["CS-1"], "by": by });
    assert_eq!(stack.edit("modify.move", moved).await.unwrap_err(), alone);
    let copied = json!({ "elements": ["CS-1"], "by": by, "copy": "k" });
    assert_eq!(stack.edit("modify.copy", copied).await.unwrap_err(), alone);
    assert_eq!(
        stack
            .edit("hosted.move", json!({ "element": "CS-1", "along": "1 m" }))
            .await
            .unwrap_err(),
        "Curtain system CS-1 covers its wall's whole face: it does not move along it."
    );
    let before = stack.bounds("CS-1").await.unwrap();
    let both = json!({ "elements": ["W-1", "CS-1"], "by": ["0", "1 m"] });
    stack.edit("modify.move", both).await.unwrap();
    let after = stack.bounds("CS-1").await.unwrap();
    assert_eq!(after.0[1], before.0[1] + 1000);
    assert_eq!(after.1[1], before.1[1] + 1000);
    // Its level is its wall's.
    for (level, elevation) in [("L-1", "1 m"), ("L-2", "5 m")] {
        let args = json!({ "level": level, "name": level, "elevation": elevation });
        stack.edit("level.create", args).await.unwrap();
    }
    assert_eq!(
        stack
            .edit("level.tie", json!({ "element": "CS-1", "level": "L-1" }))
            .await
            .unwrap_err(),
        "CS-1 stands on W-1's level: tie W-1 and it follows."
    );
    let before_tie = stack.record("CS-1").await.unwrap();
    stack
        .edit(
            "level.tie",
            json!({ "element": "W-1", "level": "L-1", "offset": "0" }),
        )
        .await
        .unwrap();
    assert!(!before_tie.props.contains_key("@level"));
    let tied = stack.record("CS-1").await.unwrap();
    assert_eq!(tied.props["@level"], "L-1");
    assert_eq!(
        tied.props["@level"],
        stack.record("W-1").await.unwrap().props["@level"]
    );
    // Its wall's top tied to L-2, 4 m above its base: the system is 4 m high too (bounds are
    // from the base).
    stack
        .edit("level.top", json!({ "element": "W-1", "level": "L-2" }))
        .await
        .unwrap();
    let (min, max) = stack.bounds("CS-1").await.unwrap();
    assert_eq!((min[2], max[2]), (0, 4000));
}

/// A change to a wall that would leave a curtain system on it no room is refused, naming the
/// system, and leaves the model as it was (CON-A4-F6-P2): the 1 m rows from the bottom of a wall
/// raised to 3.02 m leave a top row of 20 mm, narrower than its mullions, its top tied to a level
/// that high, and to 3.01 m a row of 10 mm, the level its top is tied to moved up (a building
/// storey, so not to 3.02 m, where another one is); and a wall drawn or
/// moved on its level to meet it at its end, whose joint runs its exterior face on to 6.0575 m,
/// moves the 1.5 m bars measured from its middle to leave a first bay of 28.75 mm. A curtain wall
/// embedded in another wall is no curtain system: tying that wall does not tie it, and that wall
/// raised as high is not refused.
#[tokio::test]
async fn a_wall_change_that_leaves_a_curtain_system_no_room_is_refused() {
    let (stack, wall_type) = with_system().await;
    for (level, elevation) in [("L-0", "0"), ("L-1", "3 m"), ("L-2", "3.02 m")] {
        let args = json!({ "level": level, "name": level, "elevation": elevation });
        stack.edit("level.create", args).await.unwrap();
    }
    let other = json!({ "element": "W-3", "type": wall_type, "start": ["0", "-10 m"],
                        "end": ["6 m", "-10 m"], "height": "3 m" });
    stack.edit("wall.draw", other).await.unwrap();
    let embedded = json!({ "element": "CW-1", "type": GRID, "host": "W-3", "along": "1 m",
                           "length": "4 m", "height": "2.4 m" });
    stack.edit("curtain.embed", embedded).await.unwrap();
    let away = json!({ "element": "W-2", "type": wall_type, "start": ["20 m", "0"],
                       "end": ["20 m", "4 m"], "height": "3 m" });
    stack.edit("wall.draw", away).await.unwrap();
    for wall in ["W-1", "W-2", "W-3"] {
        let tie = json!({ "element": wall, "level": "L-0" });
        stack.edit("level.tie", tie).await.unwrap();
    }
    // A curtain system is tied with its wall; a curtain wall embedded in one is not.
    assert_eq!(stack.record("CS-1").await.unwrap().props["@level"], "L-0");
    assert!(
        !stack
            .record("CW-1")
            .await
            .unwrap()
            .props
            .contains_key("@level")
    );
    stack
        .edit("level.top", json!({ "element": "W-1", "level": "L-1" }))
        .await
        .unwrap();
    stack
        .edit("level.top", json!({ "element": "W-3", "level": "L-2" }))
        .await
        .unwrap();
    let before = stack.rows("piece").await;
    let no_room = |refused: String| {
        assert!(
            refused.starts_with("Curtain system CS-1: ") && refused.contains("no room"),
            "{refused}"
        );
    };
    no_room(
        stack
            .edit("level.top", json!({ "element": "W-1", "level": "L-2" }))
            .await
            .unwrap_err(),
    );
    no_room(
        stack
            .edit(
                "level.elevation",
                json!({ "level": "L-1", "elevation": "3.01 m" }),
            )
            .await
            .unwrap_err(),
    );
    let corner = json!({ "element": "W-4", "type": wall_type, "start": ["6 m", "0"],
                         "end": ["6 m", "4 m"], "height": "3 m", "level": "L-0" });
    no_room(stack.edit("wall.draw", corner).await.unwrap_err());
    let moved = json!({ "elements": ["W-2"], "by": ["-14 m", "0"] });
    no_room(stack.edit("modify.move", moved).await.unwrap_err());
    assert_eq!(stack.rows("piece").await, before);
}

/// A wall edit in the entry right after a curtain system is made, before the regenerator has
/// reached that entry, still checks the system (CON-A4-F6-P2): one person puts it on a wall's face
/// and another draws a wall to meet that wall at its end in the next entry, and the drawing is
/// refused as it is once the system is listed, leaving the model as it was.
#[tokio::test]
async fn a_wall_edit_in_the_entry_after_a_system_is_made_is_refused() {
    let (stack, wall_type) = with_system().await;
    let before = stack.rows("piece").await;
    let corner = json!({ "element": "W-2", "type": wall_type, "start": ["6 m", "0"],
                         "end": ["6 m", "4 m"], "height": "3 m" });
    let refused = stack.edit("wall.draw", corner).await.unwrap_err();
    assert!(
        refused.starts_with("Curtain system CS-1: ") && refused.contains("no room"),
        "{refused}"
    );
    assert_eq!(stack.rows("piece").await, before);
}

/// Sloped glazing follows its roof (CON-A4-F6-P2): the lean-to of 1.5 m bars pitched at 15 in 8
/// instead is 8.5 m along its slope, so 4 columns by 9 rows of panels, its bars 3 in each of 9
/// rows, its transoms 8 across 4 columns and its 4 borders; its footprint made 8 m deep at 3 in 4,
/// 10 m along the slope, 4 by 10. A retype to a glazing type it cannot lay (bars every 40 mm, each
/// 50 mm wide, leave no panel room between them) is refused as `roof.create` refuses one, in the
/// builders' words, and leaves the roof as it was.
#[tokio::test]
async fn sloped_glazing_follows_its_roof_and_refuses_a_type_it_cannot_lay() {
    let stack = Stack::new().await;
    let level = json!({ "level": "L-1", "name": "First", "elevation": "3 m" });
    stack.edit("level.create", level).await.unwrap();
    stack
        .edit("curtain.defaults", json!({ "sloped": true }))
        .await
        .unwrap();
    for (ty, bars) in [("SG-own", "1.5 m"), ("SG-bad", "40 mm")] {
        let own = json!({ "type": ty, "name": ty, "spec": sloped_grid(bars), "sloped": true });
        stack.edit("curtain.type.create", own).await.unwrap();
    }
    let footprint = json!({ "outer": [corner("r0", 0, 0), corner("r1", 6000, 0),
                                      corner("r2", 6000, 4000), corner("r3", 0, 4000)] });
    let roof = json!({ "element": "R-1", "type": "SG-own", "level": "L-1",
                       "footprint": footprint, "form": "mono", "pitch": "3:4", "eaves": ["r0"] });
    stack.edit("roof.create", roof).await.unwrap();
    assert_eq!(
        stack.glazing_quantities("R-1").await["curtain.panels"],
        count(20)
    );
    stack
        .edit("roof.pitch", json!({ "element": "R-1", "pitch": "15:8" }))
        .await
        .unwrap();
    let q = stack.glazing_quantities("R-1").await;
    assert_eq!(q["curtain.panels"], count(4 * 9));
    assert_eq!(q["curtain.mullions"], count(3 * 9 + 8 * 4 + 4));
    assert!(stack.bounds("R-1").await.is_ok());
    stack
        .edit("roof.pitch", json!({ "element": "R-1", "pitch": "3:4" }))
        .await
        .unwrap();
    let deeper = json!({ "outer": [corner("r0", 0, 0), corner("r1", 6000, 0),
                                   corner("r2", 6000, 8000), corner("r3", 0, 8000)] });
    stack
        .edit(
            "roof.footprint",
            json!({ "element": "R-1", "footprint": deeper }),
        )
        .await
        .unwrap();
    let q = stack.glazing_quantities("R-1").await;
    assert_eq!(q["curtain.panels"], count(4 * 10));
    assert!(stack.bounds("R-1").await.is_ok());
    let before = stack.rows("piece").await;
    let refused = stack
        .edit("roof.retype", json!({ "element": "R-1", "type": "SG-bad" }))
        .await
        .unwrap_err();
    assert!(refused.starts_with("R-1: "), "{refused}");
    assert!(refused.contains("no room"), "{refused}");
    assert_eq!(stack.rows("piece").await, before);
}

/// A footprint corner as `roof.create` takes it: its edge's ID and where it is, in millimetres.
fn corner(id: &str, x: i64, y: i64) -> Value {
    json!({ "id": id, "at": [x.to_string(), y.to_string()] })
}

/// A sloped glazing type's grid as a person sends it: bars every `bars` mm up the slope and
/// transoms every 1 m along it, both from the start, 24 mm glazing, 50 by 120 mm aluminium
/// mullions on every line and edge.
fn sloped_grid(bars: &str) -> Value {
    let bar = json!({ "width": "50 mm", "depth": "120 mm", "material": "aluminium-6061" });
    json!({ "vertical": { "layout": "spacing", "spacing": bars },
            "horizontal": { "layout": "spacing", "spacing": "1 m" },
            "panel": { "kind": "glazed", "thickness": "24 mm", "material": "glass-plate" },
            "mullions": { "interior-vertical": bar, "interior-horizontal": bar,
                          "border-vertical": bar, "border-horizontal": bar } })
}

impl Stack {
    /// Where the server seats curtain wall `id`, as the page is told ([`curtains::read_seat`]).
    async fn seat_of(&self, id: &str) -> Option<curtains::Seat> {
        let record = self.record(id).await.unwrap();
        let mut snapshot = self.store.snapshot().await.unwrap();
        let filled = construct_regen::levels::recipe_at(
            &mut snapshot,
            &i("p"),
            &i(DOCUMENT),
            &record,
            At::Now,
        )
        .await
        .unwrap()
        .unwrap();
        curtains::read_seat(&mut snapshot, &i("p"), &i(DOCUMENT), &record, &filled)
            .await
            .unwrap()
            .unwrap()
    }

    /// Sloped glazing's read-only quantities, by parameter ID, in stored text.
    async fn glazing_quantities(&self, id: &str) -> BTreeMap<String, String> {
        let record = self.record(id).await.unwrap();
        let ty = self.type_of(record.props["@type"].as_str()).await;
        construct_regen::roofs::read_only_view(
            &record,
            Some(&ty),
            &construct_params::Units::default(),
        )
        .into_iter()
        .map(|row| (row.id, row.value.unwrap()))
        .collect()
    }
}

/// Sloped glazing through the commands (CON-A4-F6-P2): the default sloped glazing type is made with
/// the curtain wall types, as a roof type; a roof of it is made by `roof.create` and builds; a type
/// of its own is made by `curtain.type.create` with `sloped`; the roof changed to it reads back its
/// panels and mullions as worked by hand (the lean-to 6 m by 4 m at 3 in 4, 5 m along its slope:
/// 4 by 5 panels and 35 mullions); its spacing changed by `curtain.type.spec` builds it again
/// (bars every 2 m: 3 by 5 panels and 26 mullions), and undone, it is as it was. A turn is taken by
/// a sloped glazing type and refused on a curtain wall type; the roof types view lists the glazing
/// types with their grids.
#[tokio::test]
async fn sloped_glazing_is_a_roof_of_a_glazing_type() {
    let stack = Stack::new().await;
    let level = json!({ "level": "L-1", "name": "First", "elevation": "3 m" });
    stack.edit("level.create", level).await.unwrap();
    stack.edit("curtain.defaults", json!({})).await.unwrap();
    // The curtain wall defaults make no sloped glazing type; asked for, its own are made.
    assert!(stack.record(SLOPED).await.is_none());
    stack
        .edit("curtain.defaults", json!({ "sloped": true }))
        .await
        .unwrap();
    assert_eq!(stack.type_of(SLOPED).await.category(), ROOFS);
    assert_eq!(
        stack.view().await.types.len(),
        3,
        "the curtain wall types alone"
    );
    let footprint = json!({ "outer": [corner("r0", 0, 0), corner("r1", 6000, 0),
                                      corner("r2", 6000, 4000), corner("r3", 0, 4000)] });
    let roof = json!({ "element": "R-1", "type": SLOPED, "level": "L-1", "footprint": footprint,
                       "form": "mono", "pitch": "3:4", "eaves": ["r0"] });
    stack.edit("roof.create", roof).await.unwrap();
    // 4 m deep at 3 in 4 rises 3 m above its base; the default mullions are 100 mm deep, 50 mm
    // either side of the slope square to it, 62.5 mm upright, the bounds rounded outward.
    assert_eq!(
        stack.bounds("R-1").await,
        Ok(([0, 0, -63], [6000, 4000, 3063]))
    );
    let own = json!({ "type": "SG-own", "name": "Own glazing", "spec": sloped_grid("1.5 m"),
                      "sloped": true });
    stack.edit("curtain.type.create", own).await.unwrap();
    assert_eq!(stack.type_of("SG-own").await.category(), ROOFS);
    stack
        .edit("roof.retype", json!({ "element": "R-1", "type": "SG-own" }))
        .await
        .unwrap();
    let q = stack.glazing_quantities("R-1").await;
    assert_eq!(q["curtain.panels"], count(20));
    assert_eq!(q["curtain.mullions"], count(35));
    assert_eq!(q["roof.area"], mm2(24_000_000));
    assert_eq!(q["roof.slope-area"], mm2(30_000_000));
    // Bars up the slope 3 x 4.9 m, transoms 4 x 5.75 m, the borders 6 + 5 + 6 + 5 m.
    assert_eq!(
        q["curtain.mullion-length"],
        mm(3 * 4900 + 4 * 5750 + 22_000)
    );
    let before = stack.rows("piece").await;
    stack
        .edit(
            "curtain.type.spec",
            json!({ "type": "SG-own", "spec": sloped_grid("2 m") }),
        )
        .await
        .unwrap();
    let q = stack.glazing_quantities("R-1").await;
    assert_eq!(q["curtain.panels"], count(15));
    assert_eq!(q["curtain.mullions"], count(26));
    assert!(stack.bounds("R-1").await.is_ok());
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.rows("piece").await, before);
    assert_eq!(
        stack.glazing_quantities("R-1").await["curtain.panels"],
        count(20)
    );
    // A turn: a sloped glazing type takes one, and still builds; a curtain wall type refuses it.
    let mut turned = sloped_grid("1.5 m");
    turned["angle"] = json!("30°");
    stack
        .edit(
            "curtain.type.spec",
            json!({ "type": "SG-own", "spec": turned }),
        )
        .await
        .unwrap();
    let spec = construct_curtain::glazing_spec_of(&stack.type_of("SG-own").await).unwrap();
    assert_eq!(
        spec.turn(),
        construct_params::Angle::from_units(30 * construct_params::Angle::UNITS_PER_DEGREE)
    );
    assert!(stack.bounds("R-1").await.is_ok());
    let refused = stack
        .edit("curtain.type.spec", json!({ "type": GRID, "spec": turned }))
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        construct_curtain::CurtainError::TurnedOnWall(spec.turn()).to_string()
    );
    // The generic type commands name the curtain ones for a glazing type too.
    let rename = stack
        .edit("type.rename", json!({ "type": "SG-own", "name": "Other" }))
        .await
        .unwrap_err();
    assert_eq!(
        rename,
        "A curtain wall type is renamed with curtain.type.rename, which checks it as a curtain wall."
    );
    stack
        .edit(
            "curtain.type.rename",
            json!({ "type": "SG-own", "name": "Renamed glazing" }),
        )
        .await
        .unwrap();
    // The roof types view lists the glazing types with their grids, as the curtain commands take
    // them.
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let view = construct_api::cloud::roofs::read_roof_types(&mut snapshot, &i("p"), &i(DOCUMENT))
        .await
        .unwrap()
        .unwrap();
    let glazing: Vec<&str> = view
        .types
        .iter()
        .filter(|t| t.glazing.is_some())
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(glazing, ["Renamed glazing", "Sloped glazing 1200"]);
    let renamed = view.types.iter().find(|t| t.id == "SG-own").unwrap();
    assert_eq!(renamed.glazing.as_ref().unwrap()["angle"], "30°");
}

/// A curtain system on a wall's face (CON-A4-F6-P2): it covers the face of the 6 m wall 3 m high,
/// the wall still builds, its grid is changed by the curtain wall's own commands, and it is
/// refused on what is not a layered wall. A second system on the same face is refused, naming the
/// first, and so is a curtain wall embedded under it; a system over an embedded curtain wall is
/// refused, naming it. An opening in the wall is fitted as if the system were not there.
#[tokio::test]
async fn a_curtain_system_covers_a_walls_face() {
    let stack = Stack::new().await;
    stack.edit("curtain.defaults", json!({})).await.unwrap();
    stack
        .edit("curtain.defaults", json!({ "sloped": true }))
        .await
        .unwrap();
    let partition = walls::default_type_args().unwrap().remove(0);
    let wall_type = partition["type"].clone();
    stack.edit("wall.type.create", partition).await.unwrap();
    let wall = json!({ "element": "W-1", "type": wall_type, "start": ["0", "0"],
                       "end": ["6 m", "0"], "height": "3 m" });
    stack.edit("wall.draw", wall).await.unwrap();
    let (wall_min, wall_max) = stack.bounds("W-1").await.unwrap();
    stack
        .edit(
            "curtain.face",
            json!({ "element": "CS-1", "type": GRID, "host": "W-1" }),
        )
        .await
        .unwrap();
    let (min, max) = stack.bounds("CS-1").await.unwrap();
    assert_eq!((min[0], max[0], min[2], max[2]), (0, 6000, 0, 3000));
    // On the exterior face, the right of the wall's line, 57.5 mm from it: its 150 mm mullions
    // half either side of the face, from -132.5 to 17.5 mm, the bounds rounded outward.
    assert_eq!(wall_min[1], -58);
    assert_eq!((min[1], max[1]), (-133, 18));
    assert_eq!(stack.bounds("W-1").await, Ok((wall_min, wall_max)));
    stack
        .edit(
            "curtain.grid.add",
            json!({ "element": "CS-1", "direction": "vertical", "at": "750 mm" }),
        )
        .await
        .unwrap();
    assert!(stack.bounds("CS-1").await.is_ok());
    // An opening in the wall is fitted as if the curtain system were not there: it cuts nothing.
    let opening = json!({ "element": "OP-1", "host": "W-1", "along": "1 m", "width": "1 m",
                          "height": "2 m" });
    stack.edit("opening.place", opening).await.unwrap();
    assert!(stack.bounds("W-1").await.is_ok());
    assert!(stack.bounds("CS-1").await.is_ok());
    // Nothing lies over it: no curtain wall embedded under it, no second system on its face; on
    // the other face a system stands.
    let embed = json!({ "element": "CW-9", "type": GRID, "host": "W-1", "along": "3 m",
                        "length": "2 m", "height": "2 m" });
    assert_eq!(
        stack.edit("curtain.embed", embed).await.unwrap_err(),
        "Curtain system CS-1 covers a face of W-1: no curtain wall is embedded under it."
    );
    let again = json!({ "element": "CS-4", "type": GRID, "host": "W-1" });
    assert_eq!(
        stack.edit("curtain.face", again).await.unwrap_err(),
        "Curtain system CS-1 already covers that face of W-1."
    );
    let inside = json!({ "element": "CS-5", "type": GRID, "host": "W-1", "side": "interior" });
    stack.edit("curtain.face", inside).await.unwrap();
    // A curtain wall embedded in another wall: a system on that wall's face is refused.
    let other = json!({ "element": "W-2", "type": wall_type, "start": ["0", "5 m"],
                        "end": ["6 m", "5 m"], "height": "3 m" });
    stack.edit("wall.draw", other).await.unwrap();
    let embed = json!({ "element": "CW-9", "type": GRID, "host": "W-2", "along": "1 m",
                        "length": "2 m", "height": "2 m" });
    stack.edit("curtain.embed", embed).await.unwrap();
    let over = json!({ "element": "CS-6", "type": GRID, "host": "W-2", "side": "interior" });
    assert_eq!(
        stack.edit("curtain.face", over).await.unwrap_err(),
        "Curtain wall CW-9 is embedded in W-2: a curtain system on its face would cover it."
    );
    // The page is told where each is seated: the system on the wall's face with no cut, the
    // embedded one on the wall's line with the opening it cuts, a free one not at all.
    let system = stack.seat_of("CS-1").await.unwrap();
    assert!(system.cut.is_none());
    assert!(system.recipe.args.contains_key("start") && !system.recipe.args.contains_key("system"));
    let embedded = stack.seat_of("CW-9").await.unwrap();
    assert_eq!(embedded.cut.unwrap().1.op, "opening.wall");
    stack
        .edit("curtain.draw", draw("CW-10", GRID, "2 m"))
        .await
        .unwrap();
    assert!(stack.seat_of("CW-10").await.is_none());
    let refused = stack
        .edit(
            "curtain.face",
            json!({ "element": "CS-2", "type": GRID, "host": "CS-1" }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        "CS-1 is not a wall: only a wall hosts a curtain system."
    );
    let refused = stack
        .edit(
            "curtain.face",
            json!({ "element": "CS-3", "type": SLOPED, "host": "W-1" }),
        )
        .await
        .unwrap_err();
    assert_eq!(
        refused,
        construct_types::TypeError::OtherCategory {
            from: CURTAIN_WALLS,
            to: ROOFS
        }
        .to_string()
    );
}
