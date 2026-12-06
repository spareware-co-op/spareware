//! Profiles through the edit log, on the test store (job 14.1c, piece A126): made, changed,
//! renamed and taken out by their own commands, every refusal in words; a curtain wall type made
//! from them, its walls built from them and built again when one changes; the curtain wall
//! commands refusing a profile the document lacks or a corner profile off a wall's ends; the
//! profile commands refused where a type made from the profile would not take the change; the
//! generic commands refused on a profile's record; and undo and redo of every profile command,
//! refused where it would leave a type without its profile; and the page's listing of the kinds
//! and the document's profiles (job 14.1d), each shape as the commands take it back. The builder
//! is the stand-in.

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

use construct_api::cloud::profiles::{ProfilesView, read_profiles, shape_args};
use construct_api::cloud::undo::{self, State};
use construct_api::cloud::{Access, ProjectCommands, curtains, walls};
use construct_model::element::Element;
use construct_model::geometry::Geometry;
use construct_model::keys::Place;
use construct_model::rows::{BuiltElement, BuiltResult, Project, Team};
use construct_params::Length;
use construct_profiles::{KIND, Profile, Shape, read_record};
use construct_regen::parameters as records;
use construct_regen::regenerator::Regenerator;
use construct_regen::stand_in::Boxes;
use kit_core::Id;
use kit_ops::{Decider, Edit, Question};
use kit_store::memory::{Memory, MemoryFiles};
use kit_store::{Kv, Place as StorePlace, Reader, Scope, Txn, read_row, to_row};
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

/// The orderer's time, moved on by each edit.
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
    /// A store with the rows the directory would have written, and the document `doc`.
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

    async fn edit(&self, cmd: &str, args: Value) -> Result<u64, String> {
        self.edit_as("anna", cmd, args).await
    }

    /// A refusal's words; an edit that is taken is a failure.
    async fn refused(&self, cmd: &str, args: Value) -> String {
        match self.edit(cmd, args.clone()).await {
            Ok(_) => panic!("{cmd} {args} was taken"),
            Err(why) => why,
        }
    }

    async fn record(&self, id: &str) -> Option<Element> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        records::read_element(&mut snapshot, &i("p"), &i(DOCUMENT), &i(id))
            .await
            .unwrap()
            .map(|(_, record)| record)
    }

    /// The built row of an element, once the regenerator has caught up; none for a record with
    /// no shape.
    async fn built(&self, id: &str) -> Option<BuiltElement> {
        self.regen.catch_up(&i("p")).await.unwrap();
        let place = Place::Built {
            project: i("p"),
            document: i(DOCUMENT),
            element: i(id),
        };
        let mut snapshot = self.store.snapshot().await.unwrap();
        read_row(&mut snapshot, &place.key()).await.unwrap()
    }

    /// An element's built bounds, in whole millimetres, or its failure in words.
    async fn bounds(&self, id: &str) -> Result<([i64; 3], [i64; 3]), String> {
        match self.built(id).await.unwrap().result {
            BuiltResult::Shape { bounds, .. } => Ok((bounds.min, bounds.max)),
            BuiltResult::Failed { code, message } => Err(format!("{code}: {message}")),
        }
    }

    /// Every piece of the project, as bytes.
    async fn pieces(&self) -> BTreeMap<String, Vec<u8>> {
        let mut snapshot = self.store.snapshot().await.unwrap();
        let prefix = Scope::Project(i("p")).table_prefix("piece", &[]);
        snapshot
            .scan(&prefix)
            .await
            .unwrap()
            .into_iter()
            .map(|(key, value)| (key.as_str().to_owned(), value))
            .collect()
    }

    async fn state(&self, person: &str) -> State {
        let mut snapshot = self.store.snapshot().await.unwrap();
        undo::state(&mut snapshot, &i("p"), &i(DOCUMENT), &i(person))
            .await
            .unwrap()
    }

    /// The clock moved on past every claim's length, so the claims taken so far lapse.
    fn lapse_claims(&self) {
        self.clock.0.fetch_add(CLAIM_MS, Ordering::SeqCst);
    }

    /// The profile a record holds, read strictly.
    async fn profile(&self, id: &str) -> Profile {
        read_record(&self.record(id).await.unwrap()).unwrap()
    }
}

fn mm(v: i64) -> Length {
    Length::checked_from_mm(v).unwrap()
}

/// `profile.create`'s arguments: a tee `depth` mm deep, 60 mm wide, as a person types it.
fn tee(id: &str, depth: i64) -> Value {
    json!({ "profile": id, "name": "Tee", "shape": { "shape": "tee", "width": "60 mm",
            "depth": format!("{depth} mm"), "flange": "10 mm", "web": "8 mm" } })
}

/// `profile.create`'s arguments: a corner angle 100 mm each way.
fn corner(id: &str) -> Value {
    json!({ "profile": id, "name": "Corner", "shape": { "shape": "corner-angle",
            "width": "100 mm", "depth": "100 mm", "thickness": "10 mm" } })
}

/// A mullion slot made from the profile `id`.
fn from(id: &str) -> Value {
    json!({ "profile": id, "material": "timber-douglas-fir" })
}

/// A rectangular mullion slot 50 mm by 150 mm.
fn rectangle() -> Value {
    json!({ "width": "50 mm", "depth": "150 mm", "material": "timber-douglas-fir" })
}

/// A grid of lines every 1.5 m and 1 m with these mullions, as a person sends it.
fn grid(mullions: &Value) -> Value {
    json!({ "vertical": { "layout": "spacing", "spacing": "1.5 m" },
            "horizontal": { "layout": "spacing", "spacing": "1 m" },
            "panel": { "kind": "glazed", "thickness": "24 mm", "material": "glass-plate" },
            "mullions": mullions })
}

/// The curtain wall type `CW-tee`: the tee on its interior vertical lines, the corner angle on its
/// vertical borders, rectangles on its horizontal lines.
fn tee_type() -> Value {
    json!({ "type": "CW-tee", "name": "Tee mullions", "spec": grid(&json!({
        "interior-vertical": from("tee-60"), "border-vertical": from("corner-100"),
        "interior-horizontal": rectangle(), "border-horizontal": rectangle() })) })
}

/// A stack holding the tee and the corner angle, the type `CW-tee` made from them, and the 6 m by
/// 3 m curtain wall `CW-1` of it.
async fn with_wall() -> Stack {
    let stack = Stack::new().await;
    stack
        .edit("profile.create", tee("tee-60", 120))
        .await
        .unwrap();
    stack
        .edit("profile.create", corner("corner-100"))
        .await
        .unwrap();
    stack.edit("curtain.type.create", tee_type()).await.unwrap();
    let draw = json!({ "element": "CW-1", "type": "CW-tee", "start": ["0", "0"],
                       "end": ["6 m", "0"], "height": "3 m" });
    stack.edit("curtain.draw", draw).await.unwrap();
    stack
}

/// Each shape a person types is made as construct-profiles checks it, under its id and name (the
/// id when none is given), as a record of its own kind with no shape of its own; it is changed,
/// renamed and taken out by its own commands.
#[tokio::test]
async fn profiles_are_made_changed_renamed_and_taken_out() {
    let stack = Stack::new().await;
    stack
        .edit("profile.create", tee("tee-60", 120))
        .await
        .unwrap();
    let record = stack.record("tee-60").await.unwrap();
    assert_eq!(record.kind, KIND);
    assert_eq!(record.name, "Tee");
    let made = Profile::new(
        Shape::of_lengths(
            "tee",
            &[
                ("width", mm(60)),
                ("depth", mm(120)),
                ("flange", mm(10)),
                ("web", mm(8)),
            ],
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(stack.profile("tee-60").await, made);
    assert!(
        stack.built("tee-60").await.is_none(),
        "a profile has no shape"
    );

    let shapes = [
        json!({ "shape": "rectangle", "width": "50 mm", "depth": "150 mm" }),
        json!({ "shape": "circle", "diameter": "60 mm" }),
        json!({ "shape": "angle", "width": "100 mm", "depth": "60 mm", "thickness": "10 mm" }),
        json!({ "shape": "i", "width": "100 mm", "depth": "200 mm", "flange": "10 mm",
                "web": "6 mm" }),
        json!({ "shape": "box", "width": "60 mm", "depth": "120 mm", "wall": "5 mm" }),
        json!({ "shape": "own", "outline": [["0", "0"], ["20 mm", "0"], ["10 mm", "40 mm"]] }),
        json!({ "shape": "corner-v", "size": "100 mm", "thickness": "10 mm" }),
        json!({ "shape": "corner-trapezoid", "size": "80 mm", "cut": "20 mm" }),
        json!({ "shape": "corner-round", "radius": "100 mm" }),
    ];
    for (n, shape) in shapes.iter().enumerate() {
        let id = format!("p{n}");
        stack
            .edit("profile.create", json!({ "profile": id, "shape": shape }))
            .await
            .unwrap_or_else(|why| panic!("{shape}: {why}"));
        let record = stack.record(&id).await.unwrap();
        assert_eq!(record.name, id, "named by its id");
        assert_eq!(
            read_record(&record).unwrap().shape().word(),
            shape["shape"].as_str().unwrap()
        );
    }
    let own = stack.profile("p5").await;
    assert_eq!(own.width(), mm(20));
    assert_eq!(own.depth(), mm(40));

    let deeper = tee("tee-60", 200)["shape"].clone();
    stack
        .edit(
            "profile.change",
            json!({ "profile": "tee-60", "shape": deeper }),
        )
        .await
        .unwrap();
    assert_eq!(stack.profile("tee-60").await.depth(), mm(200));
    assert_eq!(stack.record("tee-60").await.unwrap().name, "Tee");
    stack
        .edit(
            "profile.rename",
            json!({ "profile": "tee-60", "name": "Tee 60" }),
        )
        .await
        .unwrap();
    assert_eq!(stack.record("tee-60").await.unwrap().name, "Tee 60");
    assert_eq!(stack.profile("tee-60").await.depth(), mm(200));
    stack
        .edit("profile.delete", json!({ "profile": "tee-60" }))
        .await
        .unwrap();
    assert!(stack.record("tee-60").await.is_none());
}

/// Every refusal of the profile commands is in words, and changes nothing; the generic commands do
/// not go behind them.
#[tokio::test]
async fn the_profile_commands_refuse_in_words() {
    let stack = Stack::new().await;
    stack
        .edit("profile.create", tee("tee-60", 120))
        .await
        .unwrap();
    let pieces = stack.pieces().await;
    let wide_web = json!({ "profile": "t2", "shape": { "shape": "tee", "width": "60 mm",
                           "depth": "120 mm", "flange": "10 mm", "web": "70 mm" } });
    for (cmd, args, words) in [
        ("profile.create", tee("tee-60", 120), "already the id"),
        (
            "profile.create",
            json!({ "profile": "t2" }),
            "needs a shape",
        ),
        (
            "profile.create",
            json!({ "shape": tee("x", 1)["shape"] }),
            "needs a profile",
        ),
        (
            "profile.create",
            json!({ "profile": "t2", "name": " ", "shape": tee("x", 120)["shape"] }),
            "can't be empty",
        ),
        (
            "profile.create",
            json!({ "profile": "t2", "shape": { "shape": "oval", "width": "1 m" } }),
            "\"oval\" is not a profile shape; the shapes are rectangle, circle",
        ),
        (
            "profile.create",
            json!({ "profile": "t2", "shape": { "diameter": "60 mm" } }),
            "needs its word",
        ),
        (
            "profile.create",
            json!({ "profile": "t2", "shape": { "shape": "circle" } }),
            "A circle needs its diameter.",
        ),
        (
            "profile.create",
            json!({ "profile": "t2", "shape": { "shape": "circle", "diameter": "60 mm",
                    "web": "1 mm" } }),
            "A circle has no size web.",
        ),
        (
            "profile.create",
            json!({ "profile": "t2", "shape": { "shape": "circle", "diameter": 60 } }),
            "The diameter is typed text.",
        ),
        (
            "profile.create",
            json!({ "profile": "t2", "shape": { "shape": "own", "outline": "0" } }),
            "The outline is a list of corners.",
        ),
        (
            "profile.create",
            json!({ "profile": "t2", "shape": { "shape": "own",
                    "outline": [["0", "0"], ["20 mm"], ["0", "20 mm"]] } }),
            "Each corner of the outline is a pair of lengths.",
        ),
        (
            "profile.create",
            json!({ "profile": "t2", "shape": { "shape": "own",
                    "outline": [["0", "0"], ["20 mm", "wide"], ["0", "20 mm"]] } }),
            "wide",
        ),
        (
            "profile.create",
            json!({ "profile": "t2", "shape": { "shape": "circle", "diameter": "wide" } }),
            "wide",
        ),
        ("profile.create", wide_web, "do not fit"),
        (
            "profile.create",
            json!({ "profile": "t2", "shape": { "shape": "own",
                    "outline": [["0", "0"], ["20 mm", "0"], ["0", "20 mm"], ["20 mm", "20 mm"]] } }),
            "not one closed outline",
        ),
        (
            "profile.change",
            json!({ "profile": "tee-60", "shape": tee("x", 120)["shape"] }),
            "already so",
        ),
        (
            "profile.change",
            json!({ "profile": "gone", "shape": tee("x", 120)["shape"] }),
            "no profile gone",
        ),
        (
            "profile.change",
            json!({ "profile": "tee-60" }),
            "needs a shape",
        ),
        (
            "profile.rename",
            json!({ "profile": "tee-60" }),
            "needs a name",
        ),
        (
            "profile.rename",
            json!({ "profile": "tee-60", "name": "" }),
            "can't be empty",
        ),
        (
            "profile.delete",
            json!({ "profile": "gone" }),
            "no profile gone",
        ),
        ("profile.delete", json!({}), "needs a profile"),
        (
            "element.create",
            json!({ "element": "t3", "kind": KIND, "recipe": { "owner": "construct",
                    "schema": 1, "op": "profile", "op_version": 1, "args": {} } }),
            "profile.create",
        ),
        (
            "element.move",
            json!({ "element": "tee-60", "by": [1, 0, 0] }),
            "profile.change",
        ),
        (
            "element.delete",
            json!({ "element": "tee-60" }),
            "profile.delete",
        ),
    ] {
        let why = stack.refused(cmd, args).await;
        assert!(why.contains(words), "{cmd}: {why}");
    }
    assert_eq!(stack.pieces().await, pieces, "nothing written");
    // The claim the person who made it holds refuses another's change, and taking it out.
    let deeper = tee("tee-60", 200)["shape"].clone();
    for (cmd, args) in [
        (
            "profile.change",
            json!({ "profile": "tee-60", "shape": deeper }),
        ),
        ("profile.delete", json!({ "profile": "tee-60" })),
    ] {
        let held = stack.edit_as("ben", cmd, args).await.unwrap_err();
        assert_eq!(held, "anna is working on this.", "{cmd}");
    }
    assert_eq!(stack.pieces().await, pieces, "nothing written");
}

/// A curtain wall type made from the document's profiles is built from them: its mullions are the
/// profiles' boxes, and a change to a profile builds every wall of the type again. The type's view
/// names each profile as the commands take it.
#[tokio::test]
async fn a_curtain_wall_is_built_from_its_types_profiles() {
    let stack = with_wall().await;
    // The rectangles across, 150 mm deep, are the deepest part.
    assert_eq!(
        stack.bounds("CW-1").await,
        Ok(([0, -75, 0], [6000, 75, 3000]))
    );
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let view = curtains::read_curtain_types(&mut snapshot, &i("p"), &i(DOCUMENT))
        .await
        .unwrap()
        .unwrap();
    let ty = view.types.iter().find(|t| t.id == "CW-tee").unwrap();
    let slot = &ty.spec["mullions"]["interior-vertical"];
    assert_eq!(slot["profile"], "tee-60");
    assert_eq!(slot["material"], "timber-douglas-fir");
    assert!(slot.get("width").is_none(), "{slot}");
    assert_eq!(ty.spec["mullions"]["interior-horizontal"]["width"], "50 mm");
    // A deeper tee: the wall is built again, deeper.
    let deeper = tee("tee-60", 200)["shape"].clone();
    stack
        .edit(
            "profile.change",
            json!({ "profile": "tee-60", "shape": deeper }),
        )
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("CW-1").await,
        Ok(([0, -100, 0], [6000, 100, 3000]))
    );
    // The type's grid made of rectangles only: the profiles may go.
    let plain = json!({ "type": "CW-tee", "spec": grid(&json!({
        "interior-vertical": rectangle(), "border-vertical": rectangle() })) });
    stack.edit("curtain.type.spec", plain).await.unwrap();
    stack
        .edit("profile.delete", json!({ "profile": "tee-60" }))
        .await
        .unwrap();
    stack
        .edit("profile.delete", json!({ "profile": "corner-100" }))
        .await
        .unwrap();
    assert!(stack.bounds("CW-1").await.is_ok());
}

/// Two curtain walls drawn to meet square at a corner build one corner member between them (job
/// 14.1c, round 1): drawing the second builds the first again with the member past its end (the
/// first's end meets the second's start, so it owns the corner, its box out to 6050 mm), the
/// second leaving its own border there out, so nothing of it stands nearer the first's line than
/// its 24 mm glass, which starts on the mitre at its inner face, 12 mm along; what a page is
/// handed to build (`joins::recipe_at`) holds the same corners; taking the second away builds the
/// first as it was.
#[tokio::test]
async fn two_curtain_walls_at_a_corner_build_one_member() {
    let stack = with_wall().await;
    assert_eq!(
        stack.bounds("CW-1").await,
        Ok(([0, -75, 0], [6000, 75, 3000]))
    );
    let draw = json!({ "element": "CW-2", "type": "CW-tee", "start": ["6 m", "0"],
                       "end": ["6 m", "4 m"], "height": "3 m" });
    stack.edit("curtain.draw", draw).await.unwrap();
    assert_eq!(
        stack.bounds("CW-1").await,
        Ok(([0, -75, 0], [6050, 75, 3000]))
    );
    assert_eq!(
        stack.bounds("CW-2").await,
        Ok(([5925, 12, 0], [6075, 4000, 3000]))
    );
    let mut snapshot = stack.store.snapshot().await.unwrap();
    for (id, end, owner) in [("CW-1", "end", true), ("CW-2", "start", false)] {
        let record = stack.record(id).await.unwrap();
        let filled = construct_regen::joins::recipe_at(
            &mut snapshot,
            &i("p"),
            &i(DOCUMENT),
            &record,
            records::At::Now,
        )
        .await
        .unwrap()
        .unwrap();
        let corner = &filled.args[construct_curtain::CORNERS_ARG][end];
        assert_eq!(corner["owner"], owner, "{id}");
        assert_eq!(corner["member"]["profile"], "corner-100", "{id}");
        assert!(filled.args["profiles"]["corner-100"].is_string(), "{id}");
    }
    stack
        .edit("element.delete", json!({ "element": "CW-2" }))
        .await
        .unwrap();
    assert_eq!(
        stack.bounds("CW-1").await,
        Ok(([0, -75, 0], [6000, 75, 3000]))
    );
}

/// A curtain wall type is refused a profile the document lacks, a corner profile anywhere but its
/// vertical borders, a slot both a rectangle and a profile, and a profile on sloped glazing; a
/// profile is refused a change a type made from it would not take, and taking it out while one is.
#[tokio::test]
async fn curtain_types_and_profiles_refuse_each_other_in_words() {
    let stack = with_wall().await;
    let pieces = stack.pieces().await;
    let typed = |mullions: Value| json!({ "type": "CW-2", "name": "Two", "spec": grid(&mullions) });
    let mut both = from("tee-60");
    both["width"] = json!("50 mm");
    both["depth"] = json!("150 mm");
    let mut sloped = typed(json!({ "interior-vertical": from("tee-60") }));
    sloped["sloped"] = json!(true);
    for (cmd, args, words) in [
        (
            "curtain.type.create",
            typed(json!({ "interior-vertical": from("gone") })),
            "the profile gone is not in this document",
        ),
        (
            "curtain.type.create",
            typed(json!({ "interior-horizontal": from("corner-100") })),
            "is a corner profile",
        ),
        (
            "curtain.type.create",
            typed(json!({ "interior-vertical": both })),
            "one or the other",
        ),
        (
            "curtain.type.create",
            typed(json!({ "interior-vertical": { "material": "timber-douglas-fir" } })),
            "one or the other",
        ),
        ("curtain.type.create", sloped, "sloped glazing"),
        (
            "curtain.type.spec",
            json!({ "type": "CW-tee", "spec": grid(&json!({ "border-horizontal": from("gone") })) }),
            "the profile gone is not in this document",
        ),
        (
            "profile.change",
            json!({ "profile": "tee-60", "shape": corner("x")["shape"] }),
            "Tee mullions: the profile tee-60 is a corner profile",
        ),
        (
            "profile.delete",
            json!({ "profile": "corner-100" }),
            "The mullions of Tee mullions are made from this profile",
        ),
    ] {
        let why = stack.refused(cmd, args).await;
        assert!(why.contains(words), "{cmd}: {why}");
    }
    assert_eq!(stack.pieces().await, pieces, "nothing written");
    // A corner profile changed to another corner profile is still taken on the borders.
    let other_corner = json!({ "shape": "corner-v", "size": "100 mm", "thickness": "10 mm" });
    stack
        .edit(
            "profile.change",
            json!({ "profile": "corner-100", "shape": other_corner }),
        )
        .await
        .unwrap();
    assert!(stack.bounds("CW-1").await.is_ok());
}

/// A horizontal mullion made from a profile that does not fill its box is swept along its wall,
/// which stands on the kernel's grid only along x or y: a type change or a profile change that
/// would make one along a wall off those axes is refused, naming the wall and the profile, and a
/// wall drawn so is refused in the builders' words. A profile that fills its box is a box there.
#[tokio::test]
async fn a_profiled_horizontal_off_the_axes_is_refused_by_name() {
    let stack = with_wall().await;
    let flat = json!({ "profile": "flat", "name": "Flat", "shape": { "shape": "rectangle",
                       "width": "50 mm", "depth": "150 mm" } });
    stack.edit("profile.create", flat).await.unwrap();
    let ty = json!({ "type": "CW-flat", "name": "Flat across", "spec": grid(&json!({
        "interior-horizontal": from("flat"), "border-vertical": rectangle() })) });
    stack.edit("curtain.type.create", ty).await.unwrap();
    // 3 m along x and 4 m along y: off both axes.
    let slant = |element: &str, ty: &str| {
        json!({ "element": element, "type": ty, "start": ["0", "5 m"], "end": ["3 m", "9 m"],
                "height": "3 m" })
    };
    stack
        .edit("curtain.draw", slant("CW-2", "CW-tee"))
        .await
        .unwrap();
    stack
        .edit("curtain.draw", slant("CW-3", "CW-flat"))
        .await
        .unwrap();
    let pieces = stack.pieces().await;
    let across = |profile: &str| {
        format!(
            "the horizontal mullions of profile {profile} run along a curtain wall that runs off \
             the plan's x and y axes"
        )
    };
    let tee_across = json!({ "type": "CW-tee", "spec": grid(&json!({
        "interior-vertical": from("tee-60"), "border-vertical": from("corner-100"),
        "interior-horizontal": from("tee-60"), "border-horizontal": rectangle() })) });
    let why = stack.refused("curtain.type.spec", tee_across).await;
    assert!(why.contains("CW-2: "), "{why}");
    assert!(why.contains(&across("tee-60")), "{why}");
    let deeper = tee("flat", 120)["shape"].clone();
    let why = stack
        .refused(
            "profile.change",
            json!({ "profile": "flat", "shape": deeper }),
        )
        .await;
    assert!(why.contains("CW-3: "), "{why}");
    assert!(why.contains(&across("flat")), "{why}");
    assert_eq!(stack.pieces().await, pieces, "nothing written");
    let drawn = json!({ "type": "CW-tee-across", "name": "Tee across", "spec": grid(&json!({
        "interior-horizontal": from("tee-60") })) });
    stack.edit("curtain.type.create", drawn).await.unwrap();
    let pieces_typed = stack.pieces().await;
    let why = stack
        .refused("curtain.draw", slant("CW-4", "CW-tee-across"))
        .await;
    assert!(why.contains(&across("tee-60")), "{why}");
    assert_eq!(stack.pieces().await, pieces_typed, "nothing written");
    // The same changes stand where every wall runs along an axis.
    stack
        .edit("element.delete", json!({ "element": "CW-2" }))
        .await
        .unwrap();
    stack
        .edit("element.delete", json!({ "element": "CW-3" }))
        .await
        .unwrap();
    let tee_across = json!({ "type": "CW-tee", "spec": grid(&json!({
        "interior-horizontal": from("tee-60") })) });
    stack.edit("curtain.type.spec", tee_across).await.unwrap();
    let deeper = tee("flat", 120)["shape"].clone();
    stack
        .edit(
            "profile.change",
            json!({ "profile": "flat", "shape": deeper }),
        )
        .await
        .unwrap();
    assert!(stack.bounds("CW-1").await.is_ok());
}

async fn undone_and_redone(stack: &Stack, cmd: &str, args: Value) {
    let before = stack.pieces().await;
    stack
        .edit(cmd, args)
        .await
        .unwrap_or_else(|why| panic!("{cmd}: {why}"));
    let after = stack.pieces().await;
    assert_ne!(before, after, "{cmd} changed something");
    assert_eq!(
        stack.state("anna").await.undo.map(|step| step.cmd),
        Some(cmd.to_owned())
    );
    stack.edit("edit.undo", json!({})).await.unwrap();
    assert_eq!(stack.pieces().await, before, "{cmd} undone");
    stack.edit("edit.redo", json!({})).await.unwrap();
    assert_eq!(stack.pieces().await, after, "{cmd} redone");
}

/// Every profile command is one step: undone, it puts back every piece it wrote; redone, it writes
/// them again. An undo that would leave a curtain wall type made from a profile the document no
/// longer holds is turned back.
#[tokio::test]
async fn every_profile_command_is_undone_and_redone() {
    let stack = Stack::new().await;
    undone_and_redone(&stack, "profile.create", tee("tee-60", 120)).await;
    let deeper = tee("tee-60", 200)["shape"].clone();
    undone_and_redone(
        &stack,
        "profile.change",
        json!({ "profile": "tee-60", "shape": deeper }),
    )
    .await;
    undone_and_redone(
        &stack,
        "profile.rename",
        json!({ "profile": "tee-60", "name": "Tee 60" }),
    )
    .await;
    undone_and_redone(&stack, "profile.delete", json!({ "profile": "tee-60" })).await;

    stack
        .edit("profile.create", corner("corner-100"))
        .await
        .unwrap();
    stack
        .edit("profile.create", tee("tee-80", 80))
        .await
        .unwrap();
    let ty = json!({ "type": "CW-b", "name": "Ben's", "spec": grid(&json!({
        "interior-vertical": from("tee-80") })) });
    stack
        .edit_as("ben", "curtain.type.create", ty)
        .await
        .unwrap();
    let why = stack.edit("edit.undo", json!({})).await.unwrap_err();
    assert!(why.contains("Ben's would be left so"), "{why}");
    assert!(why.contains("tee-80"), "{why}");
    assert!(stack.record("tee-80").await.is_some());
}

/// An undo that writes a profile back as it was, where a curtain wall type made from it since
/// would not take it (a corner profile on its interior lines), is turned back too, naming the
/// type; the profile stays as it is.
#[tokio::test]
async fn an_undo_writing_back_a_profile_a_type_would_not_take_is_turned_back() {
    let stack = Stack::new().await;
    stack
        .edit("profile.create", corner("corner-1"))
        .await
        .unwrap();
    let shape = tee("corner-1", 120)["shape"].clone();
    stack
        .edit(
            "profile.change",
            json!({ "profile": "corner-1", "shape": shape }),
        )
        .await
        .unwrap();
    let ty = json!({ "type": "CW-b", "name": "Ben's", "spec": grid(&json!({
        "interior-vertical": from("corner-1") })) });
    stack
        .edit_as("ben", "curtain.type.create", ty)
        .await
        .unwrap();
    let why = stack.edit("edit.undo", json!({})).await.unwrap_err();
    assert!(why.contains("Ben's would be left so"), "{why}");
    assert!(why.contains("corner profile"), "{why}");
    assert_eq!(stack.profile("corner-1").await.shape().word(), "tee");
}

/// A curtain wall type `id` with lines every 1.5 m along and none up, 50 by 150 mm rectangles on
/// its interior vertical lines, sills and heads, 24 mm glass, and `border` on its vertical
/// borders (none for null).
fn corner_type(id: &str, border: Value) -> Value {
    let mut mullions =
        json!({ "interior-vertical": rectangle(), "border-horizontal": rectangle() });
    if !border.is_null() {
        mullions["border-vertical"] = border;
    }
    json!({ "type": id, "name": id, "spec": {
        "vertical": { "layout": "spacing", "spacing": "1.5 m" },
        "horizontal": { "layout": "none" },
        "panel": { "kind": "glazed", "thickness": "24 mm", "material": "glass-plate" },
        "mullions": mullions } })
}

/// A rectangular mullion slot 100 mm square.
fn square() -> Value {
    json!({ "width": "100 mm", "depth": "100 mm", "material": "timber-douglas-fir" })
}

/// `curtain.draw`'s arguments: `id` of `ty` from `start` to `end` (whole millimetres), 3 m high.
fn wall_of(id: &str, ty: &str, start: [i64; 2], end: [i64; 2]) -> Value {
    let at = |[x, y]: [i64; 2]| [format!("{x} mm"), format!("{y} mm")];
    json!({ "element": id, "type": ty, "start": at(start), "end": at(end), "height": "3 m" })
}

/// The grid line of `CW-1` 100 mm from its end, as `curtain.grid.add` and `.remove` take it.
fn near_the_end() -> Value {
    json!({ "element": "CW-1", "direction": "vertical", "at": "5900 mm" })
}

/// What `CW-1` is refused in at the corner its end makes with `CW-2`: its sill there, between the
/// grid line 100 mm from its end and the corner member, has no room.
const AT_THE_CORNER: &str = "at its end, where it meets CW-2 at a corner, between the corner \
                             member and the vertical grid line at 5900 mm: ";

/// A stack with the types `CW-plain` (no border on its vertical lines), `CW-closed` (100 mm square
/// ones) and `CW-open` (as `CW-plain`), and `CW-1` of `CW-plain` from (0, 0) to (6 m, 0) with a
/// grid line of its own 100 mm from its end: alone, its glass and sill have room there.
async fn with_plain_wall() -> Stack {
    let stack = Stack::new().await;
    for (id, border) in [
        ("CW-plain", Value::Null),
        ("CW-closed", square()),
        ("CW-open", Value::Null),
    ] {
        let ty = corner_type(id, border);
        stack.edit("curtain.type.create", ty).await.unwrap();
    }
    let first = wall_of("CW-1", "CW-plain", [0, 0], [6000, 0]);
    stack.edit("curtain.draw", first).await.unwrap();
    stack
        .edit("curtain.grid.add", near_the_end())
        .await
        .unwrap();
    assert!(stack.bounds("CW-1").await.is_ok());
    stack
}

/// `CW-1`'s refusal at its corner with `CW-2`, in words naming the wall, the corner and the line.
fn breaks_the_first(refused: &str) {
    assert!(refused.starts_with("CW-1: "), "{refused}");
    assert!(refused.contains(AT_THE_CORNER), "{refused}");
}

/// Two walls of the default curtain wall type, 3.2 m long, drawn to meet square (job 14.1c,
/// review 2): the second is refused at `curtain.draw`, in words naming the corner, since the
/// default type's 50 by 150 mm border cannot close it. The draw was taken before, and the
/// regenerator failed the walls.
#[tokio::test]
async fn two_default_walls_drawn_to_a_square_corner_are_refused_at_the_draw() {
    let stack = Stack::new().await;
    stack.edit("curtain.defaults", json!({})).await.unwrap();
    let ty = "curtain-1500x1000";
    let first = wall_of("CW-1", ty, [0, 0], [3200, 0]);
    stack.edit("curtain.draw", first).await.unwrap();
    let second = wall_of("CW-2", ty, [3200, 0], [3200, 3200]);
    let refused = stack.refused("curtain.draw", second).await;
    assert!(refused.starts_with("CW-2: "), "{refused}");
    assert!(
        refused.contains("at its start, where it meets CW-1 at a corner, the corner member is"),
        "{refused}"
    );
    assert!(
        refused.contains(
            "so the type of CW-1, which owns the corner, needs a corner mullion at least as deep \
             as both bands"
        ),
        "{refused}"
    );
    assert!(stack.record("CW-2").await.is_none());
    assert!(stack.bounds("CW-1").await.is_ok());
}

/// A wall drawn into a corner reshapes the wall already standing there (job 14.1c, review 2):
/// `CW-2`'s 100 mm square border becomes the corner's member, `CW-1`'s sill now ends 75 mm from
/// the corner, and between its grid line 100 mm from its end and the member it has no room, so
/// the draw is refused in words naming `CW-1`, the corner and the grid line. Without the line the
/// draw is taken, and adding the line again is refused in the same words. Both were taken before,
/// and the regenerator failed `CW-1`.
#[tokio::test]
async fn a_wall_drawn_into_a_corner_is_refused_where_it_breaks_the_other() {
    let stack = with_plain_wall().await;
    let second = wall_of("CW-2", "CW-closed", [6000, 0], [6000, 4000]);
    breaks_the_first(&stack.refused("curtain.draw", second.clone()).await);
    assert!(stack.record("CW-2").await.is_none());
    stack
        .edit("curtain.grid.remove", near_the_end())
        .await
        .unwrap();
    stack.edit("curtain.draw", second).await.unwrap();
    assert!(stack.bounds("CW-1").await.is_ok());
    assert!(stack.bounds("CW-2").await.is_ok());
    breaks_the_first(&stack.refused("curtain.grid.add", near_the_end()).await);
}

/// A corner made by a command other than a draw is asked the same (job 14.1c, review 2): `CW-2`
/// retyped to one with a border, and its type given one, are each refused in words naming `CW-1`,
/// the corner and the grid line; and the profile a corner's member is made from changed to one
/// 50 mm wide and 150 mm deep, which cannot close it, is refused naming the wall. Each was taken
/// before. The modify commands make no corner: they do not move a curtain wall.
#[tokio::test]
async fn a_corner_made_by_a_retype_a_type_or_a_profile_is_refused_where_it_breaks() {
    let stack = with_plain_wall().await;
    // Neither has a border: no corner, and both build.
    let second = wall_of("CW-2", "CW-open", [6000, 0], [6000, 4000]);
    stack.edit("curtain.draw", second).await.unwrap();
    let retype = json!({ "element": "CW-2", "type": "CW-closed" });
    breaks_the_first(&stack.refused("curtain.retype", retype).await);
    let spec = json!({ "type": "CW-open", "spec": corner_type("CW-open", square())["spec"] });
    breaks_the_first(&stack.refused("curtain.type.spec", spec).await);
    let moved = json!({ "elements": ["CW-2"], "by": ["0", "100 mm"] });
    let refused = stack.refused("modify.move", moved).await;
    assert!(
        refused.contains("which the modify tools do not move"),
        "{refused}"
    );
    // A border made from a profile 100 mm square closes the corner; one 50 by 150 mm does not.
    let square_profile = |width: i64, depth: i64| {
        json!({ "shape": "rectangle", "width": format!("{width} mm"),
                "depth": format!("{depth} mm") })
    };
    let made = json!({ "profile": "sq-100", "name": "Square", "shape": square_profile(100, 100) });
    stack.edit("profile.create", made).await.unwrap();
    stack
        .edit("element.delete", json!({ "element": "CW-2" }))
        .await
        .unwrap();
    stack
        .edit("curtain.grid.remove", near_the_end())
        .await
        .unwrap();
    let ty = corner_type("CW-made", from("sq-100"));
    stack.edit("curtain.type.create", ty).await.unwrap();
    let fourth = wall_of("CW-4", "CW-made", [6000, 0], [6000, 4000]);
    stack.edit("curtain.draw", fourth).await.unwrap();
    let narrow = json!({ "profile": "sq-100", "shape": square_profile(50, 150) });
    let refused = stack.refused("profile.change", narrow).await;
    assert!(refused.starts_with("CW-4: "), "{refused}");
    assert!(
        refused.contains("at its start, where it meets CW-1 at a corner, the corner member is"),
        "{refused}"
    );
    assert!(
        refused.contains("at least as deep as both bands"),
        "{refused}"
    );
}

/// `CW-3` of `CW-plain` running on from `CW-1`'s end to (12 m, 0): a straight run, no corner.
fn run_on() -> Value {
    wall_of("CW-3", "CW-plain", [6000, 0], [12000, 0])
}

/// `CW-2` of `ty` from `CW-1`'s end to (6 m, 4 m), square to it.
fn square_to_the_first(ty: &str) -> Value {
    wall_of("CW-2", ty, [6000, 0], [6000, 4000])
}

/// What an undo or a redo that leaves `CW-1` broken at its corner with `CW-2` is turned back in.
fn undo_breaks_the_first(refused: &str) {
    let words = refused
        .strip_prefix("That can't be undone: ")
        .unwrap_or_else(|| panic!("{refused}"));
    breaks_the_first(words);
}

/// A wall taken away from three that end at one point (job 14.1c, review 3): `CW-1`, `CW-3`
/// running on from it and `CW-2` square to both each keep their own border; with `CW-3` gone,
/// `CW-2`'s border becomes the corner's member and `CW-1`'s sill has no room beside its grid line
/// 100 mm from its end, so `element.delete` and `curtain.delete` of `CW-3` are each refused in
/// words naming `CW-1`, the corner and the line. `CW-2` taken away leaves a straight run, and is
/// taken. Both deletes of `CW-3` were taken before, and the regenerator failed `CW-1`.
#[tokio::test]
async fn a_wall_deleted_from_three_at_a_point_is_refused_where_the_other_two_break() {
    let stack = with_plain_wall().await;
    stack.edit("curtain.draw", run_on()).await.unwrap();
    let second = square_to_the_first("CW-closed");
    stack.edit("curtain.draw", second).await.unwrap();
    assert!(stack.bounds("CW-1").await.is_ok());
    let third = json!({ "element": "CW-3" });
    breaks_the_first(&stack.refused("element.delete", third.clone()).await);
    breaks_the_first(&stack.refused("curtain.delete", third).await);
    assert!(stack.record("CW-3").await.is_some());
    stack
        .edit("element.delete", json!({ "element": "CW-2" }))
        .await
        .unwrap();
    assert!(stack.bounds("CW-1").await.is_ok());
}

/// `element.type` of a curtain wall is asked its corners as `curtain.retype` is (job 14.1c,
/// review 3): `CW-2`, square to `CW-1` with no border on either, given `CW-closed`'s 100 mm square
/// border is refused in words naming `CW-1`, the corner and the grid line, and keeps its type. It
/// was taken before, and the regenerator failed `CW-1`.
#[tokio::test]
async fn element_type_making_a_corner_that_does_not_build_is_refused() {
    let stack = with_plain_wall().await;
    stack
        .edit("curtain.draw", square_to_the_first("CW-open"))
        .await
        .unwrap();
    let before = stack.record("CW-2").await;
    let retype = json!({ "element": "CW-2", "type": "CW-closed" });
    breaks_the_first(&stack.refused("element.type", retype).await);
    assert_eq!(stack.record("CW-2").await, before);
}

/// Only a curtain wall type's corners are asked before `element.type` (job 14.1c, review 3): a
/// curtain wall at a corner given a wall type is refused in the command's own words, the other
/// category, never built as a curtain wall of a wall type first.
#[tokio::test]
async fn element_type_of_another_category_at_a_corner_is_refused_in_its_own_words() {
    let stack = with_plain_wall().await;
    stack
        .edit("curtain.draw", square_to_the_first("CW-open"))
        .await
        .unwrap();
    let partition = walls::default_type_args().unwrap().remove(0);
    let wall_type = partition["type"].as_str().unwrap().to_owned();
    stack.edit("wall.type.create", partition).await.unwrap();
    let retype = json!({ "element": "CW-2", "type": wall_type });
    let refused = stack.refused("element.type", retype).await;
    assert!(
        refused.contains("cannot take a type of category"),
        "{refused}"
    );
}

/// An undo is asked the corners of what it takes away (job 14.1c, review 3): Ben's undo of his
/// `CW-3` running on from `CW-1`, with Anna's `CW-2` square to both since, leaves `CW-1` and `CW-2`
/// at a corner where `CW-1`'s sill has no room, so it is turned back, naming `CW-1`, the corner
/// and the grid line. It was taken before, and the regenerator failed `CW-1`.
#[tokio::test]
async fn an_undo_taking_a_wall_from_three_at_a_point_is_turned_back() {
    let stack = with_plain_wall().await;
    stack
        .edit_as("ben", "curtain.draw", run_on())
        .await
        .unwrap();
    stack
        .edit("curtain.draw", square_to_the_first("CW-closed"))
        .await
        .unwrap();
    let refused = stack
        .edit_as("ben", "edit.undo", json!({}))
        .await
        .unwrap_err();
    undo_breaks_the_first(&refused);
    assert!(stack.record("CW-3").await.is_some());
}

/// A redo is asked the corners of what it writes (job 14.1c, review 3): Anna's redo of `CW-2`,
/// after Ben gave `CW-1` back its grid line 100 mm from its end, would leave `CW-1`'s sill no room
/// at the corner, so it is turned back, naming `CW-1`, the corner and the grid line. It was taken
/// before, and the regenerator failed `CW-1`.
#[tokio::test]
async fn a_redo_drawing_a_wall_into_a_corner_that_does_not_build_is_turned_back() {
    let stack = with_plain_wall().await;
    stack
        .edit("curtain.grid.remove", near_the_end())
        .await
        .unwrap();
    stack
        .edit("curtain.draw", square_to_the_first("CW-closed"))
        .await
        .unwrap();
    stack.edit("edit.undo", json!({})).await.unwrap();
    stack.lapse_claims();
    stack
        .edit_as("ben", "curtain.grid.add", near_the_end())
        .await
        .unwrap();
    undo_breaks_the_first(&stack.edit("edit.redo", json!({})).await.unwrap_err());
    assert!(stack.record("CW-2").await.is_none());
}

/// An undo is asked the corners of the walls of a type it writes (job 14.1c, review 3): Ben's
/// undo of his taking the border off `CW-open` again gives `CW-2`, of that type, a member at its
/// corner with `CW-1`, beside which `CW-1`'s sill has no room since Anna gave it back its grid
/// line, so it is turned back, naming `CW-1`, the corner and the grid line. It was taken before,
/// and the regenerator failed `CW-1`.
#[tokio::test]
async fn an_undo_giving_a_type_back_its_border_where_a_corner_breaks_is_turned_back() {
    let stack = with_plain_wall().await;
    stack
        .edit("curtain.grid.remove", near_the_end())
        .await
        .unwrap();
    stack
        .edit("curtain.draw", square_to_the_first("CW-open"))
        .await
        .unwrap();
    stack.lapse_claims();
    for border in [square(), Value::Null] {
        let spec = json!({ "type": "CW-open", "spec": corner_type("CW-open", border)["spec"] });
        stack
            .edit_as("ben", "curtain.type.spec", spec)
            .await
            .unwrap();
    }
    stack
        .edit("curtain.grid.add", near_the_end())
        .await
        .unwrap();
    undo_breaks_the_first(
        &stack
            .edit_as("ben", "edit.undo", json!({}))
            .await
            .unwrap_err(),
    );
}

impl Stack {
    /// The page's listing of the kinds and the document's profiles, as the document is now.
    async fn listing(&self) -> ProfilesView {
        let mut snapshot = self.store.snapshot().await.unwrap();
        read_profiles(&mut snapshot, &i("p"), &i(DOCUMENT))
            .await
            .unwrap()
            .unwrap()
    }

    /// What is made from the profile `id`, as the listing says.
    async fn used(&self, id: &str) -> Vec<String> {
        let listing = self.listing().await;
        listing
            .profiles
            .into_iter()
            .find(|p| p.id == id)
            .unwrap()
            .used
    }

    /// `record` written into the store as it is, past the commands: a record written by other
    /// code, under a hash of its own.
    async fn write_as_is(&self, record: &Element, hash: &str) {
        let mut txn = self.store.begin().await.unwrap();
        let held = StorePlace::Record {
            project: i("p"),
            hash: i(hash),
        };
        txn.put(held.key(), to_row(record).unwrap()).await.unwrap();
        let pointer = StorePlace::Piece {
            project: i("p"),
            document: i(DOCUMENT),
            piece: record.id.clone(),
        };
        txn.put(pointer.key(), to_row(&hash).unwrap())
            .await
            .unwrap();
        txn.commit().await.unwrap();
    }
}

/// Twice a ring's area, signed: over 0 for a ring that turns anticlockwise.
fn twice_area(ring: &[[i64; 2]]) -> i64 {
    (0..ring.len())
        .map(|n| {
            let ([u0, v0], [u1, v1]) = (ring[n], ring[(n + 1) % ring.len()]);
            u0 * v1 - u1 * v0
        })
        .sum()
}

/// The page's listing (job 14.1d). The kinds are construct-profiles' own, in its order, each with
/// its sizes and what each holds, and the limits are its limits. A document's profiles are listed
/// by name, then ID, each with its shape as `profile.create` takes it, whether it is a corner
/// profile, its box, and its outline in grid steps: the outer ring anticlockwise, then each hole
/// clockwise. A person's own outline is listed as it is kept (anticlockwise, about its box's
/// middle, a corner on a straight line kept), its ring drawn without that corner, and a size typed
/// in half millimetres is listed as it reads back. Every listed shape, sent back as it is, is the
/// same profile: `profile.change` with it says nothing changes, and a new profile made from it
/// holds the same.
#[tokio::test]
async fn the_page_is_listed_the_kinds_and_the_profiles_as_the_commands_take_them() {
    let stack = Stack::new().await;
    let empty = stack.listing().await;
    assert_eq!(empty.profiles.len(), 0);
    assert_eq!(
        (
            empty.least.as_str(),
            empty.most.as_str(),
            empty.most_corners
        ),
        ("1 mm", "2000 mm", 256)
    );
    let words: Vec<&str> = construct_profiles::words().collect();
    assert_eq!(
        empty.kinds.iter().map(|k| k.shape).collect::<Vec<_>>(),
        words
    );
    assert_eq!(words.len(), 11, "every kind FORMAT.md lists");
    assert_eq!(
        empty.kinds.iter().map(|k| k.name).collect::<Vec<_>>(),
        [
            "Rectangle",
            "Circle",
            "Angle",
            "Tee",
            "I section",
            "Box",
            "Own outline",
            "Corner angle",
            "Corner V",
            "Corner trapezoid",
            "Corner round"
        ],
        "each kind by its own name, as a person reads it"
    );
    for kind in &empty.kinds {
        let fields = construct_profiles::fields(kind.shape).unwrap();
        assert_eq!(kind.sizes.len(), fields.len(), "{}", kind.shape);
        for (size, field) in kind.sizes.iter().zip(fields) {
            assert_eq!(size.name, field.name, "{}", kind.shape);
            let holds = match field.holds {
                construct_profiles::Holds::Length => "length",
                construct_profiles::Holds::Corners => "corners",
            };
            assert_eq!(size.holds, holds, "{} {}", kind.shape, size.name);
        }
    }
    let as_sent = serde_json::to_value(&empty.kinds).unwrap();
    assert_eq!(
        as_sent[3],
        json!({ "shape": "tee", "name": "Tee", "sizes": [
            { "name": "width", "holds": "length" }, { "name": "depth", "holds": "length" },
            { "name": "flange", "holds": "length" }, { "name": "web", "holds": "length" } ] })
    );
    assert_eq!(
        as_sent[6],
        json!({ "shape": "own", "name": "Own outline",
                "sizes": [{ "name": "outline", "holds": "corners" }] })
    );

    // Made in no order of name: a rectangle in half millimetres, two profiles of one name, a
    // hollow box, a corner profile, and a person's own outline given clockwise, away from the
    // origin, its last corner on a straight line between its first and third.
    let made = [
        json!({ "profile": "z-rect", "name": "Alpha",
                "shape": { "shape": "rectangle", "width": "12.5 mm", "depth": "150 mm" } }),
        tee("tee-60", 120),
        json!({ "profile": "a-tee", "name": "Tee",
                "shape": { "shape": "tee", "width": "80 mm", "depth": "100 mm",
                           "flange": "10 mm", "web": "8 mm" } }),
        json!({ "profile": "box-60", "name": "Box",
                "shape": { "shape": "box", "width": "60 mm", "depth": "120 mm",
                           "wall": "5 mm" } }),
        corner("corner-100"),
        json!({ "profile": "own-1", "name": "Wedge",
                "shape": { "shape": "own", "outline":
                    [["100 mm", "100 mm"], ["110 mm", "140 mm"], ["120 mm", "100 mm"],
                     ["110 mm", "100 mm"]] } }),
    ];
    for args in &made {
        stack.edit("profile.create", args.clone()).await.unwrap();
    }
    let listing = stack.listing().await;
    assert_eq!(listing.kinds, empty.kinds);
    let order: Vec<(&str, &str)> = listing
        .profiles
        .iter()
        .map(|p| (p.name.as_str(), p.id.as_str()))
        .collect();
    assert_eq!(
        order,
        [
            ("Alpha", "z-rect"),
            ("Box", "box-60"),
            ("Corner", "corner-100"),
            ("Tee", "a-tee"),
            ("Tee", "tee-60"),
            ("Wedge", "own-1"),
        ]
    );
    let sent = serde_json::to_value(&listing).unwrap();
    let of = |id: &str| {
        sent["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == id)
            .unwrap()
            .clone()
    };

    // The rectangle 12.5 mm by 150 mm, whole: 80,000 by 960,000 steps about its middle.
    assert_eq!(
        of("z-rect"),
        json!({ "id": "z-rect", "name": "Alpha", "refusal": null, "used": [],
                "shape": { "shape": "rectangle", "width": "12.5 mm", "depth": "150 mm" },
                "corner": false, "width": "12.5 mm", "depth": "150 mm",
                "outline": [[[-40_000, -480_000], [40_000, -480_000], [40_000, 480_000],
                             [-40_000, 480_000]]] })
    );

    // The box: its outer ring anticlockwise, then its hollow, 5 mm in all round, clockwise.
    let boxed = of("box-60");
    assert_eq!(
        boxed["shape"],
        json!({ "shape": "box", "width": "60 mm", "depth": "120 mm", "wall": "5 mm" })
    );
    let rings: Vec<Vec<[i64; 2]>> = serde_json::from_value(boxed["outline"].clone()).unwrap();
    assert_eq!(rings.len(), 2);
    assert_eq!(
        rings[0],
        [
            [-192_000, -384_000],
            [192_000, -384_000],
            [192_000, 384_000],
            [-192_000, 384_000]
        ]
    );
    assert_eq!(twice_area(&rings[0]), 2 * 384_000 * 768_000);
    assert_eq!(twice_area(&rings[1]), -2 * 320_000 * 704_000);
    let mut hollow = rings[1].clone();
    hollow.sort_unstable();
    assert_eq!(
        hollow,
        [
            [-160_000, -352_000],
            [-160_000, 352_000],
            [160_000, -352_000],
            [160_000, 352_000]
        ]
    );

    // The corner profile says so; no other does.
    assert_eq!(of("corner-100")["corner"], true);
    assert_eq!(
        (
            of("corner-100")["width"].clone(),
            of("corner-100")["depth"].clone()
        ),
        (json!("100 mm"), json!("100 mm"))
    );
    for id in ["z-rect", "box-60", "a-tee", "tee-60", "own-1"] {
        assert_eq!(of(id)["corner"], false, "{id}");
    }

    // The tees: each its own sizes and box.
    assert_eq!(
        of("tee-60")["shape"],
        json!({ "shape": "tee", "width": "60 mm", "depth": "120 mm", "flange": "10 mm",
                "web": "8 mm" })
    );
    assert_eq!(of("a-tee")["width"], "80 mm");
    assert_eq!(of("a-tee")["depth"], "100 mm");
    let tee_ring: Vec<Vec<[i64; 2]>> =
        serde_json::from_value(of("tee-60")["outline"].clone()).unwrap();
    assert_eq!(tee_ring.len(), 1);
    assert_eq!(tee_ring[0].len(), 8);
    // Twice the flange's 60 by 10 mm and the web's 8 by 110 mm, in square steps.
    assert_eq!(
        twice_area(&tee_ring[0]),
        2 * (384_000 * 64_000 + 51_200 * 704_000)
    );

    // A person's own outline is listed as it is kept: anticlockwise, about its box's middle. One
    // given clockwise is kept reversed, so it starts at the last corner given (construct-profiles'
    // `own` kind), and a corner on a straight line through its neighbours stays in what is kept.
    // The ring drawn is what is kept, in its order, less that corner.
    let own = of("own-1");
    assert_eq!(
        (own["width"].clone(), own["depth"].clone()),
        (json!("20 mm"), json!("40 mm"))
    );
    let kept: Vec<[String; 2]> = serde_json::from_value(own["shape"]["outline"].clone()).unwrap();
    let corner = |u: &str, v: &str| [u.to_owned(), v.to_owned()];
    assert_eq!(
        kept,
        [
            corner("0 mm", "-20 mm"),
            corner("10 mm", "-20 mm"),
            corner("0 mm", "20 mm"),
            corner("-10 mm", "-20 mm")
        ]
    );
    let own_ring: Vec<Vec<[i64; 2]>> = serde_json::from_value(own["outline"].clone()).unwrap();
    assert_eq!(
        own_ring,
        [[[64_000, -128_000], [0, 128_000], [-64_000, -128_000]]],
        "what is kept, in its order, less the corner on a straight line"
    );
    assert_eq!(twice_area(&own_ring[0]), 128_000 * 256_000);

    // Every listed shape is the profile's own, and sent back as it is, is the same profile.
    for listed in &listing.profiles {
        let id = listed.id.as_str();
        let read = listed.read.as_ref().unwrap();
        assert_eq!(listed.refusal, None, "{id}");
        let held = stack.profile(id).await;
        assert_eq!(read.shape, shape_args(held.shape()), "{id}");
        assert_eq!(read.width, held.width().to_string(), "{id}");
        assert_eq!(read.depth, held.depth().to_string(), "{id}");
        let same = stack
            .refused(
                "profile.change",
                json!({ "profile": id, "shape": read.shape }),
            )
            .await;
        assert_eq!(same, format!("{} is already so.", listed.name), "{id}");
        let copy = format!("copy-of-{id}");
        stack
            .edit(
                "profile.create",
                json!({ "profile": copy, "shape": read.shape }),
            )
            .await
            .unwrap();
        assert_eq!(stack.profile(&copy).await, held, "{id}");
    }

    // A change, a new name and a deletion show in the next listing.
    stack
        .edit(
            "profile.change",
            json!({ "profile": "z-rect",
                    "shape": { "shape": "circle", "diameter": "60 mm" } }),
        )
        .await
        .unwrap();
    stack
        .edit(
            "profile.rename",
            json!({ "profile": "z-rect", "name": "Zeta" }),
        )
        .await
        .unwrap();
    stack
        .edit("profile.delete", json!({ "profile": "box-60" }))
        .await
        .unwrap();
    let after = stack.listing().await;
    assert!(after.profiles.iter().all(|p| p.id != "box-60"));
    let place = |id: &str| after.profiles.iter().position(|p| p.id == id).unwrap();
    assert_eq!(after.profiles[place("z-rect")].name, "Zeta");
    assert_eq!(
        place("z-rect"),
        place("own-1") + 1,
        "Zeta comes after Wedge"
    );
    let round = after.profiles[place("z-rect")].read.as_ref().unwrap();
    assert_eq!(
        round.shape,
        json!({ "shape": "circle", "diameter": "60 mm" })
    );
    assert_eq!(
        (round.width.as_str(), round.depth.as_str()),
        ("60 mm", "60 mm")
    );
    assert_eq!(round.outline.len(), 1);
    assert_eq!(round.outline[0].len(), 48, "a round is 48 corners, for now");
}

/// A profile's record that does not read (its shape's text torn to `{}`, as written by other code)
/// is listed with why, and still renamed (kept as it is but for its name), given a new shape, and
/// taken out by the profile commands; the generic commands still send a person to them.
#[tokio::test]
async fn a_profile_record_that_does_not_read_is_renamed_changed_and_taken_out() {
    let stack = Stack::new().await;
    for id in ["torn", "torn-2"] {
        stack.edit("profile.create", tee(id, 120)).await.unwrap();
        let mut torn = stack.record(id).await.unwrap();
        torn.props
            .insert(construct_profiles::SHAPE_KEY.to_owned(), "{}".to_owned());
        stack
            .write_as_is(&torn, &format!("{id}-written-elsewhere"))
            .await;
    }
    let listing = stack.listing().await;
    let listed = listing.profiles.iter().find(|p| p.id == "torn").unwrap();
    assert!(listed.read.is_none() && listed.refusal.is_some());
    let torn = stack.record("torn").await.unwrap();

    stack
        .edit(
            "profile.rename",
            json!({ "profile": "torn", "name": "Torn tee" }),
        )
        .await
        .unwrap();
    let renamed = stack.record("torn").await.unwrap();
    assert_eq!(renamed.name, "Torn tee");
    assert_eq!(
        Element {
            name: torn.name.clone(),
            ..renamed.clone()
        },
        torn,
        "kept as it was, but for its name"
    );
    assert!(read_record(&renamed).is_err(), "it still does not read");
    assert_eq!(
        stack
            .refused(
                "profile.rename",
                json!({ "profile": "torn", "name": "Torn tee" })
            )
            .await,
        "Torn tee is already so."
    );

    let refused = stack
        .refused("element.delete", json!({ "element": "torn" }))
        .await;
    assert!(refused.contains("profile.delete"), "{refused}");
    stack
        .edit("profile.delete", json!({ "profile": "torn" }))
        .await
        .unwrap();
    assert!(stack.record("torn").await.is_none());

    let shape = json!({ "shape": "rectangle", "width": "50 mm", "depth": "150 mm" });
    stack
        .edit(
            "profile.change",
            json!({ "profile": "torn-2", "shape": shape }),
        )
        .await
        .unwrap();
    assert_eq!(stack.profile("torn-2").await.width(), mm(50));
    assert_eq!(stack.record("torn-2").await.unwrap().name, "Tee");
}

/// What is made from a profile is listed beside it, by the tool that makes it, each type by name
/// with its mullions made from it. Taken out with another profile in its place, every type made
/// from it is made from that one where it stood, in the same entry, its walls built again; a
/// corner profile off the ends, the profile itself and one the document lacks are refused in
/// words, and without one in its place it is refused while a type is made from it. One undo puts
/// the profile and the type back.
#[tokio::test]
async fn a_profile_in_use_is_listed_and_taken_out_with_another_in_its_place() {
    let stack = with_wall().await;
    stack
        .edit("profile.create", tee("tee-80", 200))
        .await
        .unwrap();
    assert_eq!(
        stack.used("tee-60").await,
        ["The curtain wall type Tee mullions: its interior vertical mullions"]
    );
    assert_eq!(
        stack.used("corner-100").await,
        ["The curtain wall type Tee mullions: its start border and end border mullions"]
    );
    assert_eq!(stack.used("tee-80").await, Vec::<String>::new());
    let before = stack.bounds("CW-1").await.unwrap();

    assert_eq!(
        stack
            .refused("profile.delete", json!({ "profile": "tee-60" }))
            .await,
        "The mullions of Tee mullions are made from this profile: make them of another first, \
         or take it out with another in its place."
    );
    let corner_there = stack
        .refused(
            "profile.delete",
            json!({ "profile": "tee-60", "instead": "corner-100" }),
        )
        .await;
    assert!(
        corner_there.starts_with("Tee mullions: ") && corner_there.contains("is a corner profile"),
        "{corner_there}"
    );
    assert_eq!(
        stack
            .refused(
                "profile.delete",
                json!({ "profile": "tee-60", "instead": "tee-60" })
            )
            .await,
        "A profile can't be taken out with itself in its place."
    );
    assert_eq!(
        stack
            .refused(
                "profile.delete",
                json!({ "profile": "tee-60", "instead": "nope" })
            )
            .await,
        "There is no profile nope in this document."
    );
    assert!(stack.record("tee-60").await.is_some(), "nothing changed");

    stack
        .edit(
            "profile.delete",
            json!({ "profile": "tee-60", "instead": "tee-80" }),
        )
        .await
        .unwrap();
    assert!(stack.record("tee-60").await.is_none());
    assert_eq!(
        stack.used("tee-80").await,
        ["The curtain wall type Tee mullions: its interior vertical mullions"]
    );
    // The wall is built again with the tees 200 mm deep, the deepest part now.
    assert_eq!(
        stack.bounds("CW-1").await,
        Ok(([0, -100, 0], [6000, 100, 3000]))
    );

    stack.edit("edit.undo", json!({})).await.unwrap();
    assert!(stack.record("tee-60").await.is_some());
    assert_eq!(
        stack.used("tee-60").await,
        ["The curtain wall type Tee mullions: its interior vertical mullions"]
    );
    assert_eq!(stack.used("tee-80").await, Vec::<String>::new());
    assert_eq!(stack.bounds("CW-1").await.unwrap(), before);
}

/// A record that is not a profile is no profile to the profile commands: the curtain wall is
/// neither renamed nor taken out by them. And a profile in use taken out with another in its place
/// holds each type it changes for the person who sent it, as any command holds what it writes: the
/// log's entry says so, for every page to show who is at work on what.
#[tokio::test]
async fn a_wall_is_no_profile_and_a_type_changed_by_a_delete_is_held() {
    let stack = with_wall().await;
    let wall = stack.record("CW-1").await;
    assert!(wall.is_some());
    for (cmd, args) in [
        (
            "profile.rename",
            json!({ "profile": "CW-1", "name": "Renamed" }),
        ),
        ("profile.delete", json!({ "profile": "CW-1" })),
    ] {
        assert_eq!(
            stack.refused(cmd, args).await,
            "There is no profile CW-1 in this document.",
            "{cmd}"
        );
    }
    assert_eq!(stack.record("CW-1").await, wall, "the wall is as it was");

    stack
        .edit("profile.create", tee("tee-80", 200))
        .await
        .unwrap();
    let gone = stack
        .edit(
            "profile.delete",
            json!({ "profile": "tee-60", "instead": "tee-80" }),
        )
        .await
        .unwrap();
    let mut snapshot = stack.store.snapshot().await.unwrap();
    let entry = read_log(&mut snapshot, &Scope::Project(i("p")), 0, gone)
        .await
        .unwrap()
        .into_iter()
        .find(|entry| entry.seq == gone)
        .unwrap();
    let held: Vec<(Id, Option<Id>)> = entry
        .claims
        .iter()
        .map(|change| {
            (
                change.piece.clone(),
                change.claim.as_ref().map(|claim| claim.person.clone()),
            )
        })
        .collect();
    assert_eq!(held, [(i("CW-tee"), Some(i("anna")))]);
}
